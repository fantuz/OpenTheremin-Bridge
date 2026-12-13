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
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug)]
pub(super) struct HostFailure;

impl std::fmt::Display for HostFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Windows virtual MIDI stopped")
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

    fn check_health(&mut self) -> Result<()> {
        if let Self::Virtual(source) = self {
            source.check_running().context(HostFailure)?;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        match self {
            Self::Existing(_) => Ok(()),
            Self::Virtual(source) => {
                source.close(CLOSE_TIMEOUT)?;
                windows_virtual_status().context("Port closed but Windows MIDI did not pass its health check. Refresh before retrying")?;
                Ok(())
            }
        }
    }
}

/// Check service, API mode and transport without publishing an endpoint.
///
/// # Errors
/// Returns the host's diagnostic if unavailable or the probe times out.
pub fn windows_virtual_status() -> Result<String> {
    let (mut host, status) = Source::start(&["--probe"], PROBE_TIMEOUT)?;
    host.close(Duration::from_millis(300))?;
    Ok(status
        .strip_prefix("OK ")
        .context("Invalid MIDI probe response")?
        .to_owned())
}

pub(super) struct Source {
    child: Child,
    input: Option<ChildStdin>,
    replies: Receiver<u8>,
    closed: bool,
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
        let mut command = Command::new(path);
        command
            .args(args)
            .arg("--parent")
            .arg(std::process::id().to_string());
        Self::spawn(&mut command, timeout, args.first() == Some(&"--serve"))
    }

    fn spawn(command: &mut Command, timeout: Duration, owns_port: bool) -> Result<(Self, String)> {
        let mut child = command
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
            closed: false,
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
        let line = match status.recv_timeout(timeout) {
            Ok(line) => line,
            Err(error) => {
                // A slow --serve can already own a transient pair. Give it
                // EOF and a bounded chance to remove the pair before killing
                // it. A read-only probe has nothing to clean up.
                if owns_port {
                    let _ = source.close(Duration::from_secs(1));
                } else {
                    source.terminate();
                }
                match error {
                    mpsc::RecvTimeoutError::Timeout => bail!(
                        "Windows MIDI timed out. Check the service and Windows Update before retrying"
                    ),
                    mpsc::RecvTimeoutError::Disconnected => {
                        bail!("Windows MIDI host exited before startup. Check the runtime files")
                    }
                }
            }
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

    fn check_running(&mut self) -> Result<()> {
        if let Some(status) = self.child.try_wait()? {
            bail!("Windows MIDI host exited unexpectedly ({status})");
        }
        Ok(())
    }

    fn terminate(&mut self) {
        drop(self.input.take());
        if self.child.kill().is_ok() {
            let _ = self.child.wait();
        }
        self.closed = true;
    }

    fn close(&mut self, timeout: Duration) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        drop(self.input.take());
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait()? {
                self.closed = true;
                ensure!(status.success(), "Windows MIDI host exited with {status}");
                return Ok(());
            }
            thread::sleep(Duration::from_millis(5));
        }
        self.terminate();
        bail!("Windows MIDI shutdown timed out. Save work and restart Windows if MIDI stalls")
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = self.close(Duration::from_millis(300));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A real child process drives the pipe protocol on Windows Server CI.
    // Never load the native API or open a serial or MIDI device here.
    fn mock(script: &str, timeout: Duration) -> Result<Source> {
        let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut child = Command::new(shell);
        child.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ]);
        let (source, status) = Source::spawn(&mut child, timeout, true)?;
        ensure!(status == "READY", "unexpected response {status}");
        Ok(source)
    }

    const START: Duration = Duration::from_secs(10);
    const SLOW: &str = "[Threading.Thread]::Sleep(30000)";

    #[test]
    fn host_start_errors_distinguish_exit_stall_and_service_refusal() {
        let start = |script, timeout| mock(script, timeout).err().unwrap().to_string();
        assert!(start("exit 1", START).contains("exited before startup"));
        assert!(start(SLOW, Duration::from_millis(100)).contains("timed out"));
        assert_eq!(
            start("[Console]::WriteLine('ERROR no transport')", START),
            "no transport"
        );
    }

    #[test]
    fn host_accepts_little_endian_frames_once_and_eof_completes_shutdown() {
        let mut source = mock(
            r"
            [Console]::WriteLine('READY')
            $inputPipe = [IO.BinaryReader]::new([Console]::OpenStandardInput())
            foreach ($frame in @('41-12-B1-20-00-00-00-00', '01-7D-03-30-00-00-00-02')) {
                if ([BitConverter]::ToString($inputPipe.ReadBytes(8)) -ne $frame) {exit 2}
                [Console]::Write('+')
            }
            if ($inputPipe.BaseStream.ReadByte() -ne -1) {exit 3}
        ",
            START,
        )
        .unwrap();
        source.packet(0x20B1_1241, None).unwrap();
        source.packet(0x3003_7D01, Some(0x0200_0000)).unwrap();
        source.close(CLOSE_TIMEOUT).unwrap();
        assert!(source.child.try_wait().unwrap().unwrap().success());
        source.close(Duration::ZERO).unwrap();
    }

    #[test]
    fn a_stalled_send_or_negative_ack_disables_further_writes() {
        for (reply, reason) in [(SLOW, "timed out"), ("[Console]::Write('-')", "rejected")] {
            let script = format!("[Console]::WriteLine('READY'); {reply}");
            let mut source = mock(&script, START).unwrap();
            assert!(
                source
                    .packet(0x20B1_1241, None)
                    .unwrap_err()
                    .to_string()
                    .contains(reason)
            );
            assert!(source.input.is_none());
            assert!(
                source
                    .packet(0x20B1_1241, None)
                    .unwrap_err()
                    .to_string()
                    .contains("Closed")
            );
        }
    }

    #[test]
    fn slow_startup_gets_eof_for_cleanup() {
        let marker =
            std::env::temp_dir().join(format!("otb-startup-eof-{}.txt", std::process::id()));
        let shell = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut child = Command::new(shell);
        child
            .env("OTB_TEST_MARKER", &marker)
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "if ([Console]::In.Read() -eq -1) { [IO.File]::WriteAllText($env:OTB_TEST_MARKER, 'eof') }"]);
        let err = Source::spawn(&mut child, Duration::from_secs(2), true)
            .err()
            .unwrap();
        assert!(err.to_string().contains("timed out"));
        let observed = std::fs::read_to_string(&marker).unwrap();
        std::fs::remove_file(marker).unwrap();
        assert_eq!(observed, "eof");
    }

    #[test]
    fn hung_shutdown_is_reported_and_reaped() {
        let script = format!("[Console]::WriteLine('READY'); {SLOW}");
        let mut source = mock(&script, START).unwrap();
        let error = source.close(Duration::from_millis(80)).unwrap_err();
        assert!(error.to_string().contains("shutdown timed out"));
        assert!(source.child.try_wait().unwrap().is_some());
    }
}
