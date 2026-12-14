use std::collections::VecDeque;
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use opentheremin_bridge::ports::{midi_output_names, serial_ports};
use opentheremin_bridge::runtime::{
    BridgeConfig, BridgeEvent, BridgeStats, DtrMode, MessageProfile, MidiTarget, MonitorMode,
    describe_message, hex_bytes, run_bridge_with_events,
};
use serde::{Deserialize, Serialize};

pub(super) const DISCOVER_COMMAND: &str = "--internal-discover";
pub(super) const RUN_COMMAND: &str = "--internal-forward";
#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    all(windows, feature = "windows-midi-services")
))]
pub(super) const RUN_VIRTUAL_COMMAND: &str = "--internal-forward-virtual";
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(3);
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(6);
const STOP_TIMEOUT: Duration = Duration::from_millis(750);
#[cfg(all(windows, feature = "windows-midi-services"))]
const VIRTUAL_STOP_TIMEOUT: Duration = Duration::from_secs(12);
const MONITOR_QUEUE: usize = 120;
const HEX_PREVIEW_BYTES: usize = 32;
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
    Monitor(String),
    Finished,
}

pub(super) struct Worker {
    child: Child,
    events: Receiver<Event>,
    monitor_lines: Arc<Mutex<VecDeque<String>>>,
    deadline: Option<(Instant, &'static str)>,
    serial: Vec<(String, bool)>,
    discovering: bool,
    stopping: bool,
    reported_error: bool,
    stop_timeout: Duration,
}

// The optional host probe has its own timeout and must never hold up WinMM
// discovery. Each refresh replaces the receiver so stale results are ignored.
#[cfg(all(windows, feature = "windows-midi-services"))]
#[derive(Default)]
pub(super) enum VirtualDiscovery {
    #[default]
    Idle,
    Checking(Receiver<Result<String>>),
    Ready(String),
    Unavailable(String),
}

#[cfg(all(windows, feature = "windows-midi-services"))]
impl VirtualDiscovery {
    pub(super) fn start() -> Self {
        let (send, receive) = channel();
        match thread::Builder::new()
            .name("windows-midi-discovery".into())
            .spawn(move || {
                let _ = send.send(opentheremin_bridge::runtime::windows_virtual_status());
            }) {
            Ok(_) => Self::Checking(receive),
            Err(error) => Self::Unavailable(format!("Could not check Windows MIDI. {error}")),
        }
    }

    pub(super) fn poll(&mut self) -> bool {
        let Self::Checking(receive) = self else {
            return false;
        };
        *self = match receive.try_recv() {
            Ok(Ok(status)) => Self::Ready(status),
            Ok(Err(error)) => Self::Unavailable(error.to_string()),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Self::Unavailable("Windows MIDI check stopped. Select Refresh ports.".into())
            }
        };
        true
    }
}

impl Worker {
    pub(super) fn discover() -> Result<Self> {
        Self::spawn(&[DISCOVER_COMMAND], true)
    }

    pub(super) fn start(serial: &str, midi: &str, mode: MonitorMode) -> Result<Self> {
        Self::forward(RUN_COMMAND, serial, midi, mode)
    }

    #[cfg(any(
        target_os = "macos",
        target_os = "linux",
        all(windows, feature = "windows-midi-services")
    ))]
    pub(super) fn start_virtual(serial: &str, name: &str, mode: MonitorMode) -> Result<Self> {
        Self::forward(RUN_VIRTUAL_COMMAND, serial, name, mode)
    }

    fn forward(command: &str, serial: &str, midi: &str, mode: MonitorMode) -> Result<Self> {
        let mode = match mode {
            MonitorMode::Off => "off",
            MonitorMode::Decoded => "decoded",
            MonitorMode::Hex => "hex",
        };
        Self::spawn(&[command, serial, midi, mode], false)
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
        let monitor_lines = Arc::new(Mutex::new(VecDeque::with_capacity(MONITOR_QUEUE)));
        let incoming_lines = Arc::clone(&monitor_lines);
        let reader = thread::Builder::new()
            .name("bridge-events".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    match serde_json::from_str(&line) {
                        Ok(Event::Monitor(line)) => {
                            let mut pending = incoming_lines.lock().expect("monitor buffer lock");
                            if pending.len() == MONITOR_QUEUE {
                                pending.pop_front();
                            }
                            pending.push_back(line);
                        }
                        Ok(event) => {
                            if send.send(event).is_err() {
                                break;
                            }
                        }
                        Err(_) => {}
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
                if cfg!(target_os = "macos") {
                    "MIDI discovery timed out. Check Audio MIDI Setup and select Refresh ports."
                } else if cfg!(windows) {
                    "MIDI output discovery timed out. Check loopMIDI and refresh."
                } else {
                    "MIDI discovery timed out. Check ALSA Sequencer and select Refresh ports."
                },
            )
        } else {
            (CONNECTION_TIMEOUT, CONNECTION_TIMEOUT_MESSAGE)
        };
        Ok(Self {
            child,
            events,
            monitor_lines,
            deadline: Some((Instant::now() + timeout, message)),
            serial: Vec::new(),
            discovering,
            stopping: false,
            reported_error: false,
            // Stop can arrive during the 4 s host startup. Leave time for
            // disconnect (5 s), the 1.5 s service probe and status reporting.
            stop_timeout: {
                #[cfg(all(windows, feature = "windows-midi-services"))]
                if arguments.first() == Some(&RUN_VIRTUAL_COMMAND) {
                    VIRTUAL_STOP_TIMEOUT
                } else {
                    STOP_TIMEOUT
                }
                #[cfg(not(all(windows, feature = "windows-midi-services")))]
                STOP_TIMEOUT
            },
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
                        Event::Connected if !self.stopping => {
                            self.deadline = None;
                            self.reported_error = false;
                        }
                        Event::Status(_) => self.reported_error = true,
                        _ => {}
                    }
                    updates.push(event);
                }
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        {
            let mut pending = self.monitor_lines.lock().expect("monitor buffer lock");
            updates.extend(pending.drain(..).map(Event::Monitor));
        }

        if stream_closed {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() && !self.reported_error {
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
                } else {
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
        if self.stopping {
            return;
        }
        self.stopping = true;
        self.reported_error = false;
        self.child.stdin.take();
        self.deadline = Some((
            Instant::now() + self.stop_timeout,
            "Stopping timed out. Check the MIDI service before restarting Bridge.",
        ));
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Window close can drop a running worker without polling Stop. Let
        // the child release its notes before falling back to termination.
        if self.discovering {
            let _ = terminate(&mut self.child);
            return;
        }
        if !self.stopping {
            self.stop();
        }
        if let Some((deadline, _)) = self.deadline {
            let _ = wait_for_shutdown(&mut self.child, deadline);
        }
    }
}

fn wait_for_shutdown(child: &mut Child, deadline: Instant) -> io::Result<()> {
    while Instant::now() < deadline {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(10));
    }
    terminate(child)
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

fn monitor_line(event: &BridgeEvent<'_>) -> Option<String> {
    match event {
        BridgeEvent::SerialBytes { elapsed, bytes } => {
            let limit = bytes.len().min(HEX_PREVIEW_BYTES);
            let mut line = format!(
                "{:>9.3} ms  {}",
                elapsed.as_secs_f64() * 1_000.0,
                hex_bytes(&bytes[..limit])
            );
            if limit < bytes.len() {
                use std::fmt::Write as _;
                let _ = write!(line, "  … (+{} bytes)", bytes.len() - limit);
            }
            Some(line)
        }
        BridgeEvent::MidiMessage {
            elapsed,
            message,
            allowed,
        } => {
            let description =
                if matches!(message, opentheremin_bridge::parser::MidiMessage::SysEx(_)) {
                    format!("F0 … F7  System Exclusive ({} bytes)", message.len())
                } else {
                    describe_message(message)
                };
            let prefix = if *allowed { "" } else { "Filtered   " };
            Some(format!(
                "{:>9.3} ms  {prefix}{description}",
                elapsed.as_secs_f64() * 1_000.0
            ))
        }
        _ => None,
    }
}

fn enqueue_monitor(events: &SyncSender<String>, event: &BridgeEvent<'_>) {
    if let Some(line) = monitor_line(event) {
        // Drop display lines rather than hold up forwarding for a slow consumer.
        let _ = events.try_send(line);
    }
}

pub(super) fn run_forwarding(serial: &str, midi: MidiTarget, monitor: MonitorMode) -> Result<()> {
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
        midi_output_selector: midi,
        baud: 31_250,
        dtr: DtrMode::Assert,
        monitor,
        profile: MessageProfile::OpenTheremin,
        read_timeout: Duration::from_millis(100),
        startup_grace: Duration::from_millis(1500),
        stats_interval: Duration::from_millis(300),
        reconnect: true,
        max_sysex_len: 65_536,
    };
    let monitor_writer = if monitor == MonitorMode::Off {
        None
    } else {
        let (send, receive) = sync_channel(MONITOR_QUEUE);
        let thread = thread::Builder::new()
            .name("bridge-monitor".into())
            .spawn(move || {
                for line in receive {
                    if emit(&Event::Monitor(line)).is_err() {
                        break;
                    }
                }
            })
            .context("Could not start the monitor display")?;
        Some((send, thread))
    };
    let stats = run_bridge_with_events(&config, &stop, |event| {
        let update = match event {
            BridgeEvent::Connecting => Event::Connecting,
            BridgeEvent::Connected { .. } => Event::Connected,
            BridgeEvent::Retrying { error, delay } => Event::Status(format!(
                "{error:#}. Retrying in up to {:.2}s.",
                delay.as_secs_f64()
            )),
            BridgeEvent::Stats(stats) => stats_event(stats),
            BridgeEvent::SerialBytes { .. } | BridgeEvent::MidiMessage { .. } => {
                if let Some((events, _)) = &monitor_writer {
                    enqueue_monitor(events, &event);
                }
                return;
            }
        };
        if emit(&update).is_err() {
            stop.store(true, Ordering::Relaxed);
        }
    });
    if let Some((events, thread)) = monitor_writer {
        drop(events);
        let _ = thread.join();
    }
    emit(&stats_event(stats?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentheremin_bridge::parser::MidiParser;

    #[cfg(all(windows, feature = "windows-midi-services"))]
    #[test]
    fn virtual_discovery_only_changes_on_result_or_disconnect() {
        let (send, receive) = channel();
        let mut probe = VirtualDiscovery::Checking(receive);
        assert!(!probe.poll());
        send.send(Ok("ready".into())).unwrap();
        assert!(probe.poll());
        assert!(matches!(&probe, VirtualDiscovery::Ready(status) if status == "ready"));
        assert!(!probe.poll());

        let (send, receive) = channel();
        let mut probe = VirtualDiscovery::Checking(receive);
        send.send(Err(anyhow::anyhow!("Install the runtime.")))
            .unwrap();
        assert!(probe.poll());
        assert!(
            matches!(probe, VirtualDiscovery::Unavailable(reason) if reason == "Install the runtime.")
        );

        let mut probe = VirtualDiscovery::Checking(channel().1);
        assert!(probe.poll());
        assert!(matches!(probe, VirtualDiscovery::Unavailable(_)));
    }

    #[test]
    fn shutdown_probe() {
        if let Ok(mode) = std::env::var("OPENTHEREMIN_TEST_STOP_PIPE") {
            println!("ready for stop");
            assert_eq!(io::stdin().read(&mut [0]).unwrap(), 0);
            if mode == "fail" {
                std::process::exit(9);
            }
            println!("cleanup complete");
        }
    }

    fn test_worker(mode: &str) -> (Worker, BufReader<std::process::ChildStdout>) {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "worker::tests::shutdown_probe", "--nocapture"])
            .env("OPENTHEREMIN_TEST_STOP_PIPE", mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        // Exclude process startup from the worker shutdown deadline.
        let mut line = String::new();
        while !line.contains("ready for stop") {
            assert!(output.read_line(&mut line).unwrap() > 0, "{line}");
        }
        let worker = Worker {
            child,
            events: channel().1,
            monitor_lines: Arc::default(),
            deadline: None,
            serial: Vec::new(),
            discovering: false,
            stopping: false,
            reported_error: false,
            stop_timeout: STOP_TIMEOUT,
        };
        (worker, output)
    }

    #[test]
    fn closing_window_waits_for_worker_cleanup() {
        let (worker, mut output) = test_worker("normal");
        drop(worker);
        let mut log = String::new();
        output.read_to_string(&mut log).unwrap();
        assert!(log.contains("cleanup complete"), "{log}");
    }

    #[test]
    fn stopping_does_not_hide_worker_failure_after_a_previous_retry() {
        let (mut worker, _output) = test_worker("fail");
        worker.reported_error = true;
        worker.stop();
        assert!(!worker.child.wait().unwrap().success());
        assert!(matches!(
            worker.poll().as_slice(),
            [Event::Status(reason), Event::Finished] if reason.contains("exited")
        ));
    }

    #[test]
    fn stop_timeout_is_visible_and_repeated_stop_preserves_deadline() {
        let (mut worker, _output) = test_worker("normal");
        // Hold a writable handle open to simulate a stuck shutdown.
        let _input = worker.child.stdin.take();
        worker.stop_timeout = Duration::ZERO;
        worker.stop();
        let deadline = worker.deadline;
        worker.stop();
        assert_eq!(worker.deadline, deadline);
        assert!(matches!(
            worker.poll().as_slice(),
            [Event::Status(reason), Event::Finished] if reason.contains("timed out")
        ));
        assert!(worker.child.try_wait().unwrap().is_some());
    }

    #[test]
    fn monitor_formats_raw_and_decoded_midi() {
        let bytes = [0xB1, 0x07, 0x40];
        let elapsed = Duration::from_millis(2);
        let raw = BridgeEvent::SerialBytes {
            elapsed,
            bytes: &bytes,
        };
        assert_eq!(monitor_line(&raw).unwrap(), "    2.000 ms  B1 07 40");
        let messages = MidiParser::default().feed_slice(&bytes);
        let decoded = BridgeEvent::MidiMessage {
            elapsed,
            message: &messages[0],
            allowed: true,
        };
        let line = monitor_line(&decoded).unwrap();
        assert!(line.contains("B1 07 40"));
        assert!(line.contains("Control Change ch2 cc=7 value=64"));
        assert!(monitor_line(&BridgeEvent::Stats(BridgeStats::default())).is_none());
    }

    #[test]
    fn long_previews_and_full_display_queue_stay_bounded() {
        let bytes = [0xB1; 256];
        let raw = BridgeEvent::SerialBytes {
            elapsed: Duration::ZERO,
            bytes: &bytes,
        };
        let (sender, receiver) = sync_channel(1);
        enqueue_monitor(&sender, &raw);
        enqueue_monitor(&sender, &raw);
        let line = receiver.try_recv().unwrap();
        assert!(line.ends_with("(+224 bytes)"));
        assert!(line.len() < 150);
        assert!(receiver.try_recv().is_err());
    }
}
