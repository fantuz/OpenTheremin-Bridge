use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use opentheremin_bridge::ports::{midi_output_names, serial_ports};
use opentheremin_bridge::runtime::{
    BridgeConfig, BridgeEvent, BridgeStats, DtrMode, MessageProfile, MonitorMode,
    run_bridge_with_events,
};
use serde::{Deserialize, Serialize};

pub(super) const DISCOVER_COMMAND: &str = "--internal-discover";
pub(super) const RUN_COMMAND: &str = "--internal-forward";
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(3);
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(6);
const STOP_TIMEOUT: Duration = Duration::from_millis(750);
const CONNECTION_TIMEOUT_MESSAGE: &str =
    "Connecting timed out. Check the MIDI output and serial port.";

#[derive(Debug, Deserialize, Serialize)]
pub(super) enum Event {
    SerialPorts(Vec<(String, bool)>),
    Ports {
        serial: Vec<(String, bool)>,
        midi: Vec<String>,
    },
    Connecting,
    Connected,
    Stats {
        forwarded: u64,
        output_errors: u64,
    },
    Status(String),
    Finished,
}

pub(super) struct Worker {
    child: Child,
    events: Receiver<Event>,
    deadline: Option<(Instant, &'static str)>,
    serial: Vec<(String, bool)>,
    discovering: bool,
    stopping: bool,
    reported_error: bool,
}

impl Worker {
    pub(super) fn discover() -> Result<Self> {
        Self::spawn(&[DISCOVER_COMMAND], true)
    }

    pub(super) fn start(serial: &str, midi: &str) -> Result<Self> {
        Self::spawn(&[RUN_COMMAND, serial, midi], false)
    }

    fn spawn(arguments: &[&str], discovering: bool) -> Result<Self> {
        let executable =
            std::env::current_exe().context("Could not locate the Bridge executable")?;
        let mut command = Command::new(executable);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Could not start the background Bridge process")?;
        let stdout = child
            .stdout
            .take()
            .expect("stdout was configured as a pipe");
        let (send, events) = channel();
        let reader = thread::Builder::new()
            .name("bridge-events".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if let Ok(event) = serde_json::from_str(&line) {
                        if send.send(event).is_err() {
                            break;
                        }
                    }
                }
            });
        if let Err(error) = reader {
            let _ = terminate(&mut child);
            return Err(error).context("Could not read from the background Bridge process");
        }
        let (timeout, message) = if discovering {
            (
                DISCOVERY_TIMEOUT,
                "MIDI output discovery timed out. Check loopMIDI and refresh.",
            )
        } else {
            (CONNECTION_TIMEOUT, CONNECTION_TIMEOUT_MESSAGE)
        };
        Ok(Self {
            child,
            events,
            deadline: Some((Instant::now() + timeout, message)),
            serial: Vec::new(),
            discovering,
            stopping: false,
            reported_error: false,
        })
    }

    pub(super) fn poll(&mut self) -> Vec<Event> {
        let mut updates = Vec::new();
        let stream_closed = loop {
            match self.events.try_recv() {
                Ok(event) => {
                    match &event {
                        Event::SerialPorts(serial) => {
                            self.serial.clone_from(serial);
                            continue;
                        }
                        Event::Connecting if !self.stopping => {
                            self.deadline = Some((
                                Instant::now() + CONNECTION_TIMEOUT,
                                CONNECTION_TIMEOUT_MESSAGE,
                            ));
                        }
                        Event::Connected if !self.stopping => self.deadline = None,
                        Event::Status(_) => self.reported_error = true,
                        _ => {}
                    }
                    updates.push(event);
                }
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };

        if stream_closed {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() && !self.stopping && !self.reported_error {
                        updates.push(Event::Status(format!(
                            "Bridge process exited with {status}."
                        )));
                    }
                    updates.push(Event::Finished);
                    return updates;
                }
                Err(error) => {
                    updates.push(Event::Status(format!(
                        "Could not check the Bridge process: {error}"
                    )));
                    updates.push(Event::Finished);
                    return updates;
                }
                Ok(None) => {}
            }
        }

        if let Some((deadline, message)) = self.deadline {
            if Instant::now() >= deadline {
                if let Err(error) = terminate(&mut self.child) {
                    updates.push(Event::Status(format!(
                        "Could not stop the Bridge process: {error}"
                    )));
                } else if !self.stopping {
                    if self.discovering {
                        updates.push(Event::Ports {
                            serial: std::mem::take(&mut self.serial),
                            midi: Vec::new(),
                        });
                    }
                    updates.push(Event::Status(message.into()));
                }
                updates.push(Event::Finished);
            }
        }
        updates
    }

    pub(super) fn stop(&mut self) {
        self.stopping = true;
        self.child.stdin.take();
        self.deadline = Some((Instant::now() + STOP_TIMEOUT, "Stopping timed out."));
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = terminate(&mut self.child);
    }
}

fn terminate(child: &mut Child) -> io::Result<()> {
    if child.try_wait()?.is_none() {
        let killed = child.kill();
        if killed.is_err() && child.try_wait()?.is_none() {
            killed?;
        }
        child.wait()?;
    }
    Ok(())
}

pub(super) fn emit(event: &Event) -> Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer(&mut output, event)?;
    output.write_all(b"\n")?;
    output.flush()?;
    Ok(())
}

pub(super) fn discover_ports() -> Result<()> {
    let serial = serial_ports()?
        .into_iter()
        .map(|port| {
            let is_theremin = port.is_open_theremin_candidate();
            (port.name, is_theremin)
        })
        .collect::<Vec<_>>();
    emit(&Event::SerialPorts(serial.clone()))?;

    match midi_output_names() {
        Ok(midi) => emit(&Event::Ports { serial, midi }),
        Err(error) => {
            emit(&Event::Ports {
                serial,
                midi: Vec::new(),
            })?;
            emit(&Event::Status(format!(
                "MIDI outputs unavailable. {error:#}"
            )))
        }
    }
}

fn stats_event(stats: BridgeStats) -> Event {
    Event::Stats {
        forwarded: stats.forwarded_messages,
        output_errors: stats.output_errors,
    }
}

pub(super) fn run_forwarding(serial: &str, midi: &str) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_on_close = Arc::clone(&stop);
    // The parent's pipe closes on Stop and if the GUI process exits.
    thread::Builder::new()
        .name("bridge-stop".into())
        .spawn(move || {
            let _ = io::stdin().read(&mut [0]);
            stop_on_close.store(true, Ordering::Relaxed);
        })
        .context("Could not listen for Bridge stop requests")?;

    let config = BridgeConfig {
        serial_selector: serial.into(),
        midi_output_selector: midi.into(),
        baud: 31_250,
        dtr: DtrMode::Assert,
        monitor: MonitorMode::Off,
        profile: MessageProfile::OpenTheremin,
        read_timeout: Duration::from_millis(100),
        startup_grace: Duration::from_millis(1500),
        stats_interval: Duration::from_millis(300),
        reconnect: true,
        max_sysex_len: 65_536,
    };
    let stats = run_bridge_with_events(&config, &stop, |event| {
        let update = match event {
            BridgeEvent::Connecting => Event::Connecting,
            BridgeEvent::Connected { .. } => Event::Connected,
            BridgeEvent::Retrying { error, delay } => Event::Status(format!(
                "{error:#}. Retrying in {:.1}s.",
                delay.as_secs_f64()
            )),
            BridgeEvent::Stats(stats) => stats_event(stats),
        };
        if emit(&update).is_err() {
            stop.store(true, Ordering::Relaxed);
        }
    })?;
    emit(&stats_event(stats))
}
