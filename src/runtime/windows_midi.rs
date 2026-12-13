//! Windows MIDI Services is optional. Keep the `WinRT` API and its lifetime in a
//! child process so missing components or a stalled service cannot hang Bridge.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use midir::MidiOutputConnection;

use super::{MidiSink, MidiTarget, PortMatch, connect_midi_output, ump};

const HOST: &str = "opentheremin-midi-host.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug)]
pub(super) struct HostFailure;

impl std::fmt::Display for HostFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Windows virtual MIDI stopped. Check Windows MIDI Services or select an existing output")
    }
}

pub(super) enum Output {
    Existing(MidiOutputConnection),
    Virtual(Source),
}

impl Output {
    pub(super) fn connect(target: &MidiTarget, mode: PortMatch) -> Result<(Self, String)> {
        match target {
            MidiTarget::Existing(selector) => {
                connect_midi_output(selector, mode).map(|(sink, name)| (Self::Existing(sink), name))
            }
            MidiTarget::Virtual(name) => Ok((
                Self::Virtual(Source::open(name).context(HostFailure)?),
                name.clone(),
            )),
        }
    }
}

impl MidiSink for Output {
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        match self {
            Self::Existing(sink) => MidiSink::send(sink, bytes),
            Self::Virtual(sink) => {
                ump::encode(bytes, |first, second| sink.packet(first, second)).context(HostFailure)
            }
        }
    }

    fn finish(&mut self) -> Result<()> {
        match self {
            Self::Existing(_) => Ok(()),
            Self::Virtual(source) => source.close(),
        }
    }
}

/// Check service, API mode and transport without publishing an endpoint.
///
/// # Errors
/// Returns the host's diagnostic if unavailable or the probe times out.
pub fn windows_virtual_status() -> Result<String> {
    let (mut host, status) = Source::start(&["--probe"], Duration::from_millis(1500))?;
    host.close()?;
    Ok(status
        .strip_prefix("OK ")
        .context("Invalid MIDI probe response")?
        .to_owned())
}

pub(super) struct Source {
    child: Child,
    input: Option<ChildStdin>,
    replies: Receiver<u8>,
}

impl Source {
    fn open(name: &str) -> Result<Self> {
        let (source, status) = Self::start(&["--serve", name], Duration::from_secs(4))?;
        ensure!(status == "READY", "Unexpected Windows MIDI host response");
        Ok(source)
    }

    fn start(args: &[&str], timeout: Duration) -> Result<(Self, String)> {
        // Never search PATH or the caller's working directory for the helper.
        let path = std::env::current_exe()?.with_file_name(HOST);
        let mut child = Command::new(path)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Cannot start the Windows MIDI host beside Bridge. See Windows setup or select an existing port")?;
        let (start, status) = mpsc::sync_channel(1);
        let (send, replies) = mpsc::sync_channel(1);
        let mut source = Self {
            input: child.stdin.take(),
            child,
            replies,
        };
        let output = source
            .child
            .stdout
            .take()
            .context("No MIDI response pipe")?;
        thread::Builder::new()
            .name("midi-host".into())
            .spawn(move || {
                let mut reader = BufReader::new(output);
                let mut line = String::new();
                if !matches!(reader.by_ref().take(1024).read_line(&mut line), Ok(1..))
                    || start.send(line.trim().to_owned()).is_err()
                {
                    return;
                }
                let mut ack = [0];
                while reader.read_exact(&mut ack).is_ok() && send.send(ack[0]).is_ok() {}
            })?;
        let Ok(line) = status.recv_timeout(timeout) else {
            // No handshake means the service may be stuck before opening
            // a session. Do not also spend the graceful shutdown timeout.
            let _ = source.child.kill();
            bail!("Windows MIDI host stopped or timed out. Check the service before retrying");
        };
        if let Some(error) = line.strip_prefix("ERROR ") {
            bail!("{error}");
        }
        Ok((source, line))
    }

    fn packet(&mut self, first: u32, second: Option<u32>) -> Result<()> {
        // At most one eight-byte request is outstanding. Do not count a write
        // to the pipe as a successful MIDI send until the host acknowledges it.
        let mut frame = [0; 8];
        frame[..4].copy_from_slice(&first.to_le_bytes());
        frame[4..].copy_from_slice(&second.unwrap_or_default().to_le_bytes());
        // On any error leave the pipe closed. Cleanup sends cannot consume a
        // late acknowledgment or spend another timeout on each held note.
        let mut pipe = self.input.take().context("Closed MIDI source")?;
        pipe.write_all(&frame)?;
        let ack = self
            .replies
            .recv_timeout(Duration::from_millis(500))
            .context("Windows MIDI send failed or timed out")?;
        ensure!(ack == b'+', "Windows MIDI Services rejected a packet");
        self.input = Some(pipe);
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        drop(self.input.take());
        let deadline = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait()? {
                ensure!(status.success(), "Windows MIDI host exited with {status}");
                return Ok(());
            }
            thread::sleep(Duration::from_millis(5));
        }
        if self.child.kill().is_ok() {
            let _ = self.child.wait();
        }
        bail!(
            "Windows MIDI shutdown timed out. A stale MIDI port may remain until Windows MIDI Service restarts"
        )
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = self.close();
    }
}
