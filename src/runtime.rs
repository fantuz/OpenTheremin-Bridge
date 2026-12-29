//! Blocking bridge runtime with bounded parser state and reconnect support.

use std::fmt::Write as _;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use midir::{MidiOutput, MidiOutputConnection};
use serialport::{DataBits, FlowControl, Parity, StopBits};

use crate::parser::{MidiMessage, MidiParser, ParserStats};
use crate::ports::{
    PortSelectionError, numbered_com_port, resolve_serial, select_name, serial_ports,
};

mod notes;
use notes::ActiveNotes;

#[cfg(any(test, all(windows, feature = "windows-midi-services")))]
mod ump;
#[cfg(all(windows, feature = "windows-midi-services"))]
mod windows_midi;
#[cfg(all(windows, feature = "windows-midi-services"))]
pub use windows_midi::windows_virtual_status;

#[cfg(test)]
mod session_tests;
#[cfg(test)]
#[path = "../tests/fixtures/uart_contract.rs"]
mod uart_contract;
#[cfg(all(
    test,
    any(
        target_os = "macos",
        target_os = "linux",
        all(windows, feature = "windows-midi-services")
    )
))]
mod virtual_midi;

const MIDI_CLIENT_NAME: &str = "OpenTheremin Bridge";
const MIDI_CONNECTION_NAME: &str = "OpenTheremin serial input";
pub const DEFAULT_VIRTUAL_PORT_NAME: &str = "OpenTheremin MIDI";
const INITIAL_RECONNECT_DELAY: Duration = Duration::from_millis(250);
const MAX_RECONNECT_DELAY: Duration = Duration::from_secs(5);
const USB_PROBE_INTERVAL: Duration = Duration::from_millis(500);
const USB_PROBE_WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MonitorMode {
    #[default]
    Off,
    Decoded,
    Hex,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MessageProfile {
    #[default]
    OpenTheremin,
    GenericMidi,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DtrMode {
    Preserve,
    #[default]
    Assert,
    Deassert,
}

impl DtrMode {
    const fn label(self) -> &'static str {
        match self {
            Self::Preserve => "preserved",
            Self::Assert => "asserted",
            Self::Deassert => "deasserted",
        }
    }
}

/// A destination owned by the receiving software, or a source owned by Bridge.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MidiTarget {
    Existing(String),
    Virtual(String),
}

impl MidiTarget {
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Existing(name) | Self::Virtual(name) => name,
        }
    }
}

impl From<String> for MidiTarget {
    fn from(name: String) -> Self {
        Self::Existing(name)
    }
}

impl From<&str> for MidiTarget {
    fn from(name: &str) -> Self {
        Self::Existing(name.to_owned())
    }
}

#[derive(Clone, Debug)]
pub struct BridgeConfig {
    pub serial_selector: String,
    pub midi_output_selector: MidiTarget,
    pub baud: u32,
    pub dtr: DtrMode,
    pub monitor: MonitorMode,
    pub profile: MessageProfile,
    pub read_timeout: Duration,
    pub startup_grace: Duration,
    pub stats_interval: Duration,
    pub reconnect: bool,
    pub max_sysex_len: usize,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BridgeStats {
    pub sessions: u64,
    pub reconnects: u64,
    pub serial_bytes: u64,
    pub startup_discarded_bytes: u64,
    pub parsed_messages: u64,
    pub forwarded_messages: u64,
    pub forwarded_midi_bytes: u64,
    pub filtered_messages: u64,
    pub output_errors: u64,
    pub parser: ParserStats,
}

impl BridgeStats {
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "sessions={}, reconnects={}, serial={} bytes ({} startup-discarded), \
             parsed={} messages, forwarded={} messages/{} bytes, filtered={}, \
             invalid={}, truncated={}, SysEx-overflow={}, output-errors={}",
            self.sessions,
            self.reconnects,
            self.serial_bytes,
            self.startup_discarded_bytes,
            self.parsed_messages,
            self.forwarded_messages,
            self.forwarded_midi_bytes,
            self.filtered_messages,
            self.parser.invalid_bytes,
            self.parser.truncated_messages,
            self.parser.sysex_overflows,
            self.output_errors
        )
    }

    fn absorb_parser(&mut self, parser: ParserStats) {
        self.parser.bytes_received = self
            .parser
            .bytes_received
            .saturating_add(parser.bytes_received);
        self.parser.messages_emitted = self
            .parser
            .messages_emitted
            .saturating_add(parser.messages_emitted);
        self.parser.invalid_bytes = self
            .parser
            .invalid_bytes
            .saturating_add(parser.invalid_bytes);
        self.parser.truncated_messages = self
            .parser
            .truncated_messages
            .saturating_add(parser.truncated_messages);
        self.parser.sysex_overflows = self
            .parser
            .sysex_overflows
            .saturating_add(parser.sysex_overflows);
        self.parser.running_status_messages = self
            .parser
            .running_status_messages
            .saturating_add(parser.running_status_messages);
    }

    fn with_live_parser(mut self, parser: ParserStats) -> Self {
        self.absorb_parser(parser);
        self
    }
}

/// Runs until `stop` becomes true or a non-reconnecting session fails.
///
/// # Errors
///
/// Returns the current connection error when reconnect is disabled.
pub fn run_bridge(config: &BridgeConfig, stop: &AtomicBool) -> Result<BridgeStats> {
    run_bridge_reporting(
        config,
        stop,
        &mut NativeBackend::new(PortMatch::Selector),
        |event| match event {
            BridgeEvent::Connecting => {}
            BridgeEvent::Connected { serial, midi } => {
                eprintln!(
                    "connected: {serial} at {} baud (DTR {}) -> MIDI output {midi:?}",
                    config.baud,
                    config.dtr.label()
                );
                if matches!(config.midi_output_selector, MidiTarget::Virtual(_)) {
                    eprintln!("Select {midi:?} as the MIDI input in your receiving app.");
                    #[cfg(all(windows, feature = "windows-midi-services"))]
                    eprintln!("If that input was already open and stays silent, reopen it now.");
                }
            }
            BridgeEvent::Retrying { error, delay } => eprintln!(
                "bridge disconnected: {error:#}; retrying in up to {:.2}s",
                delay.as_secs_f64()
            ),
            BridgeEvent::Stats(stats) => eprintln!("stats: {}", stats.summary()),
            BridgeEvent::SerialBytes { elapsed, bytes } => {
                println!("{:>10.3} ms  serial  {}", millis(elapsed), hex_bytes(bytes));
            }
            BridgeEvent::MidiMessage {
                elapsed,
                message,
                allowed,
            } => {
                if allowed {
                    println!(
                        "{:>10.3} ms  MIDI     {}",
                        millis(elapsed),
                        describe_message(message)
                    );
                } else {
                    println!(
                        "{:>10.3} ms  filtered {}",
                        millis(elapsed),
                        describe_message(message)
                    );
                }
            }
        },
    )
}

/// Connection state and periodic forwarding counts from the bridge runtime.
pub enum BridgeEvent<'a> {
    Connecting,
    Connected {
        serial: &'a str,
        midi: &'a str,
    },
    /// Scheduled delay. A previously connected Windows COM port may wake it early.
    Retrying {
        error: &'a anyhow::Error,
        delay: Duration,
    },
    Stats(BridgeStats),
    SerialBytes {
        elapsed: Duration,
        bytes: &'a [u8],
    },
    MidiMessage {
        elapsed: Duration,
        message: &'a MidiMessage,
        allowed: bool,
    },
}

/// Runs the bridge using exact port names and sends updates to `report`.
///
/// # Errors
///
/// Returns an error for an invalid configuration or a non-recoverable connection failure.
pub fn run_bridge_with_events(
    config: &BridgeConfig,
    stop: &AtomicBool,
    report: impl FnMut(BridgeEvent<'_>),
) -> Result<BridgeStats> {
    run_bridge_reporting(
        config,
        stop,
        &mut NativeBackend::new(PortMatch::Exact),
        report,
    )
}

#[derive(Clone, Copy)]
enum PortMatch {
    Selector,
    Exact,
}

trait MidiSink {
    fn send(&mut self, bytes: &[u8]) -> Result<()>;

    fn check_health(&mut self) -> Result<()> {
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        Ok(())
    }
}

impl MidiSink for MidiOutputConnection {
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        MidiOutputConnection::send(self, bytes).map_err(|error| anyhow!("{error}"))
    }
}

// Keep timing and device access injectable at the edges of the same session
// loop used by the CLI and the GUI. Serial input deliberately exposes only Read.
trait Backend {
    type Serial: Read;
    type Midi: MidiSink;

    fn serial_name(&self, selector: &str) -> Result<String>;
    fn connect_midi(&mut self, target: &MidiTarget) -> Result<(Self::Midi, String)>;
    fn open_serial(&mut self, config: &BridgeConfig, name: &str) -> Result<Self::Serial>;
    fn now(&self) -> Instant;
    fn wait(&mut self, delay: Duration, stop: &AtomicBool);
}

struct NativeBackend {
    mode: PortMatch,
    pinned_midi: Option<MidiTarget>,
}

impl NativeBackend {
    fn new(mode: PortMatch) -> Self {
        Self {
            mode,
            pinned_midi: None,
        }
    }

    // One backend lives for one run. Resolve CLI shorthand only until the
    // first successful open, even if serial setup subsequently fails.
    fn connect_target<T>(
        &mut self,
        requested: &MidiTarget,
        open: impl FnOnce(&MidiTarget, PortMatch) -> Result<(T, String)>,
    ) -> Result<(T, String)> {
        if let (MidiTarget::Existing(_), Some(pinned)) = (requested, &self.pinned_midi) {
            return open(pinned, PortMatch::Exact);
        }
        let (output, name) = open(requested, self.mode)?;
        if matches!(requested, MidiTarget::Existing(_)) {
            self.pinned_midi = Some(MidiTarget::Existing(name.clone()));
        }
        Ok((output, name))
    }
}

impl Backend for NativeBackend {
    type Serial = Box<dyn serialport::SerialPort>;
    #[cfg(not(all(windows, feature = "windows-midi-services")))]
    type Midi = MidiOutputConnection;
    #[cfg(all(windows, feature = "windows-midi-services"))]
    type Midi = windows_midi::Output;

    fn serial_name(&self, selector: &str) -> Result<String> {
        match self.mode {
            PortMatch::Selector => resolve_serial(selector),
            // Use the same typed missing-port error for COM addresses in the GUI.
            PortMatch::Exact if numbered_com_port(selector) => resolve_serial(selector),
            PortMatch::Exact => {
                let names = serial_ports()?
                    .into_iter()
                    .map(|port| port.name)
                    .collect::<Vec<_>>();
                select_exact_port(&names, selector, "serial port")?;
                Ok(selector.to_owned())
            }
        }
    }

    fn connect_midi(&mut self, target: &MidiTarget) -> Result<(Self::Midi, String)> {
        self.connect_target(target, |target, mode| {
            #[cfg(all(windows, feature = "windows-midi-services"))]
            return windows_midi::Output::connect(target, mode);
            #[cfg(not(all(windows, feature = "windows-midi-services")))]
            match target {
                MidiTarget::Existing(selector) => connect_midi_output(selector, mode),
                MidiTarget::Virtual(name) => Ok((create_virtual_output(name)?, name.clone())),
            }
        })
    }

    fn open_serial(&mut self, config: &BridgeConfig, name: &str) -> Result<Self::Serial> {
        open_serial(config, name)
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn wait(&mut self, delay: Duration, stop: &AtomicBool) {
        sleep_interruptibly(delay, stop);
    }
}

fn terminal_midi_error(error: &anyhow::Error) -> bool {
    #[cfg(all(windows, feature = "windows-midi-services"))]
    return error.is::<windows_midi::HostFailure>();
    #[cfg(not(all(windows, feature = "windows-midi-services")))]
    {
        let _ = error;
        false
    }
}

// Finalize even if the serial connection or a cleanup send failed. Preserve
// both diagnostics and never retry after a failed shutdown.
fn finish_output<M: MidiSink>(output: &mut Option<(M, String)>, result: Result<()>) -> Result<()> {
    if let Some((mut midi, _)) = output.take() {
        if let Err(close) = midi.finish() {
            return match result {
                Ok(()) => Err(close),
                Err(primary) => Err(primary.context(format!("MIDI shutdown failed. {close:#}"))),
            };
        }
    }
    result
}

fn run_bridge_reporting(
    config: &BridgeConfig,
    stop: &AtomicBool,
    backend: &mut impl Backend,
    mut report: impl FnMut(BridgeEvent<'_>),
) -> Result<BridgeStats> {
    validate_config(config)?;

    let mut stats = BridgeStats::default();
    let mut reconnect_delay = INITIAL_RECONNECT_DELAY;
    let mut probe_until = None;
    let mut output = None;

    while !stop.load(Ordering::Relaxed) {
        stats.sessions = stats.sessions.saturating_add(1);
        report(BridgeEvent::Connecting);
        let mut connected = false;
        let errors_before = stats.output_errors;
        let result = run_session(
            config,
            stop,
            &mut stats,
            &mut connected,
            &mut output,
            backend,
            &mut report,
        );
        let Err(error) = result else { break };
        if !config.reconnect || stop.load(Ordering::Relaxed) || terminal_midi_error(&error) {
            return finish_output(&mut output, Err(error)).map(|()| stats);
        }
        // Keep subscribers attached across USB-only interruptions. External
        // destinations and failed sources must be reopened on the next attempt.
        if matches!(config.midi_output_selector, MidiTarget::Existing(_))
            || stats.output_errors != errors_before
        {
            if let Err(close) = finish_output(&mut output, Ok(())) {
                return Err(error.context(format!("MIDI shutdown failed. {close:#}")));
            }
        }
        if connected {
            reconnect_delay = INITIAL_RECONNECT_DELAY;
            probe_until = (numbered_com_port(&config.serial_selector)
                && stats.output_errors == errors_before)
                .then(|| backend.now() + USB_PROBE_WINDOW);
        }
        stats.reconnects = stats.reconnects.saturating_add(1);
        report(BridgeEvent::Retrying {
            error: &error,
            delay: reconnect_delay,
        });
        wait_for_retry(backend, stop, reconnect_delay, probe_until, &error);
        reconnect_delay = (reconnect_delay * 2).min(MAX_RECONNECT_DELAY);
    }

    finish_output(&mut output, Ok(()))?;
    Ok(stats)
}

fn missing_serial_port(error: &anyhow::Error) -> Option<&str> {
    match error.downcast_ref::<PortSelectionError>()? {
        PortSelectionError::NotFound {
            kind: "serial port",
            query,
            ..
        } => Some(query),
        _ => None,
    }
}

// Only a positive inventory result can wake an ordinary retry early. The
// session still rechecks the address before opening or touching DTR.
fn wait_for_retry(
    backend: &mut impl Backend,
    stop: &AtomicBool,
    delay: Duration,
    probe_until: Option<Instant>,
    error: &anyhow::Error,
) {
    let (Some(until), Some(query)) = (probe_until, missing_serial_port(error)) else {
        backend.wait(delay, stop);
        return;
    };
    let now = backend.now();
    if delay <= USB_PROBE_INTERVAL || now >= until {
        backend.wait(delay, stop);
        return;
    }
    let deadline = now + delay;
    while backend.now() + USB_PROBE_INTERVAL < deadline.min(until) {
        backend.wait(USB_PROBE_INTERVAL, stop);
        if stop.load(Ordering::Relaxed) {
            return;
        }
        match backend.serial_name(query) {
            Ok(name) if name.eq_ignore_ascii_case(query) => return,
            Err(e) if missing_serial_port(&e) == Some(query) => {}
            _ => break,
        }
    }
    backend.wait(deadline.saturating_duration_since(backend.now()), stop);
}

fn validate_config(config: &BridgeConfig) -> Result<()> {
    if config.serial_selector.trim().is_empty() {
        bail!("Use a nonblank serial port selector");
    }
    if matches!(&config.midi_output_selector, MidiTarget::Existing(name) if name.trim().is_empty())
    {
        bail!("Use a nonblank MIDI output selector");
    }
    if let MidiTarget::Virtual(name) = &config.midi_output_selector {
        if !cfg!(any(
            target_os = "macos",
            target_os = "linux",
            all(windows, feature = "windows-midi-services")
        )) {
            bail!(
                "Virtual MIDI is unavailable in this build. Select an existing output or use a Windows MIDI Services build."
            );
        }
        // Keep names within ALSA's 64-byte buffer, including the terminator.
        if name.trim().is_empty() || name.len() > 63 || name.chars().any(char::is_control) {
            bail!(
                "Use a nonblank virtual MIDI port name of up to 63 bytes without control characters"
            );
        }
        #[cfg(all(windows, feature = "windows-midi-services"))]
        if name.encode_utf16().count() > 31 || name.contains('\\') {
            bail!("Use a Windows MIDI name of up to 31 UTF-16 units without backslashes");
        }
    }
    if config.baud == 0 {
        bail!("serial baud must be greater than zero");
    }
    if config.max_sysex_len < 2 {
        bail!("maximum SysEx length must be at least two bytes");
    }
    if config.read_timeout.is_zero() {
        bail!("serial read timeout must be greater than zero");
    }
    Ok(())
}

fn run_session<B: Backend>(
    config: &BridgeConfig,
    stop: &AtomicBool,
    stats: &mut BridgeStats,
    connected: &mut bool,
    output: &mut Option<(B::Midi, String)>,
    backend: &mut B,
    report: &mut impl FnMut(BridgeEvent<'_>),
) -> Result<()> {
    if let Some((midi, _)) = output {
        midi.check_health()?;
    }
    let serial_name = backend
        .serial_name(&config.serial_selector)
        .with_context(|| format!("could not select serial port {:?}", config.serial_selector))?;
    let (midi, midi_name) = match output {
        Some(connection) => connection,
        None => output.insert(backend.connect_midi(&config.midi_output_selector)?),
    };
    let mut serial = backend.open_serial(config, &serial_name)?;
    *connected = true;

    report(BridgeEvent::Connected {
        serial: &serial_name,
        midi: midi_name,
    });
    start_serial(
        &mut serial,
        &serial_name,
        config.startup_grace,
        stop,
        stats,
        backend,
    )?;

    let mut parser = MidiParser::new(config.max_sysex_len);
    let mut active = ActiveNotes::default();
    let session_started = backend.now();
    let mut last_report = session_started;
    let mut buffer = [0_u8; 256];

    let session_result = 'read_loop: loop {
        if stop.load(Ordering::Relaxed) {
            break Ok(());
        }

        match serial.read(&mut buffer) {
            Ok(0) => {
                if let Err(error) = midi.check_health() {
                    break Err(error);
                }
            }
            Ok(count) => {
                stats.serial_bytes = stats
                    .serial_bytes
                    .saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
                if config.monitor == MonitorMode::Hex {
                    report(BridgeEvent::SerialBytes {
                        elapsed: backend.now().duration_since(session_started),
                        bytes: &buffer[..count],
                    });
                }

                if let Err(error) = forward_serial_chunk(
                    &buffer[..count],
                    &mut parser,
                    config.profile,
                    stats,
                    |message, allowed| {
                        if config.monitor == MonitorMode::Decoded
                            || (!allowed && config.monitor == MonitorMode::Hex)
                        {
                            report(BridgeEvent::MidiMessage {
                                elapsed: backend.now().duration_since(session_started),
                                message,
                                allowed,
                            });
                        }
                    },
                    |message| {
                        midi.send(message.as_bytes())
                            .with_context(|| format!("MIDI output {midi_name:?} failed"))?;
                        active.observe(message.as_bytes());
                        Ok(())
                    },
                ) {
                    break 'read_loop Err(error);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                if let Err(error) = midi.check_health() {
                    break Err(error);
                }
            }
            Err(error) => {
                break Err(error).with_context(|| format!("serial read failed on {serial_name}"));
            }
        }

        if !config.stats_interval.is_zero()
            && backend.now().duration_since(last_report) >= config.stats_interval
        {
            report(BridgeEvent::Stats(stats.with_live_parser(parser.stats())));
            last_report = backend.now();
        }
    };

    parser.reset_stream();
    stats.absorb_parser(parser.stats());
    active.finish(midi, stats, session_result)
}

fn start_serial(
    serial: &mut impl Read,
    name: &str,
    grace: Duration,
    stop: &AtomicBool,
    stats: &mut BridgeStats,
    backend: &impl Backend,
) -> Result<()> {
    if grace.is_zero() {
        return Ok(());
    }
    eprintln!(
        "waiting {:.2}s for the controller startup/reset grace period",
        grace.as_secs_f64()
    );
    let before = stats.startup_discarded_bytes;
    drain_startup_bytes(serial, grace, stop, stats, backend)
        .with_context(|| format!("serial read failed during startup grace on {name}"))?;
    let discarded = stats.startup_discarded_bytes - before;
    if discarded != 0 {
        eprintln!("discarded {discarded} startup byte(s) from {name}");
    }
    Ok(())
}

fn open_serial(
    config: &BridgeConfig,
    serial_name: &str,
) -> Result<Box<dyn serialport::SerialPort>> {
    let builder = serialport::new(serial_name, config.baud)
        .data_bits(DataBits::Eight)
        .parity(Parity::None)
        .stop_bits(StopBits::One)
        .flow_control(FlowControl::None)
        .timeout(config.read_timeout);
    let builder = match config.dtr {
        DtrMode::Preserve => builder.preserve_dtr_on_open(),
        DtrMode::Assert => builder.dtr_on_open(true),
        DtrMode::Deassert => builder.dtr_on_open(false),
    };
    builder
        .open()
        .with_context(|| format!("could not open {serial_name} at {} baud", config.baud))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn create_virtual_output(name: &str) -> Result<MidiOutputConnection> {
    use midir::ext::VirtualOutput as _;

    MidiOutput::new(MIDI_CLIENT_NAME)
        .context("could not open the native MIDI service for a virtual port")?
        .create_virtual(name)
        .map_err(|error| anyhow!("could not create virtual MIDI source {name:?}: {error}"))
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "linux",
    all(windows, feature = "windows-midi-services")
)))]
fn create_virtual_output(_name: &str) -> Result<MidiOutputConnection> {
    bail!("This platform requires an existing MIDI destination")
}

fn connect_midi_output(
    selector: &str,
    port_match: PortMatch,
) -> Result<(MidiOutputConnection, String)> {
    let output = MidiOutput::new(MIDI_CLIENT_NAME)
        .context("could not initialize the operating system MIDI output API")?;
    let ports = output.ports();
    let names = ports
        .iter()
        .enumerate()
        .map(|(index, port)| {
            output
                .port_name(port)
                .with_context(|| format!("could not read MIDI output name at index {index}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let index = select_output(&names, selector, port_match)?;
    let selected_name = names[index].clone();
    let selected_port = ports[index].clone();
    let connection = output
        .connect(&selected_port, MIDI_CONNECTION_NAME)
        .map_err(|error| anyhow!("could not connect to MIDI output {selected_name:?}: {error}"))?;
    Ok((connection, selected_name))
}

fn select_output(names: &[String], selector: &str, mode: PortMatch) -> Result<usize> {
    match mode {
        PortMatch::Selector => Ok(select_name(names, selector, "MIDI output")?),
        PortMatch::Exact => select_exact_port(names, selector, "MIDI output"),
    }
}

fn select_exact_port(names: &[String], name: &str, kind: &str) -> Result<usize> {
    let mut matches = names
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate.as_str() == name);
    let (index, _) = matches
        .next()
        .with_context(|| format!("{kind} {name:?} is unavailable"))?;
    if matches.next().is_some() {
        bail!("more than one {kind} is named {name:?}");
    }
    Ok(index)
}

fn message_allowed(message: &MidiMessage, profile: MessageProfile) -> bool {
    if profile == MessageProfile::GenericMidi {
        return true;
    }
    matches!(
        message.as_bytes().first().map(|status| status & 0xF0),
        Some(0x80 | 0x90 | 0xB0 | 0xD0 | 0xE0)
    )
}

fn forward_serial_chunk<Monitor, Send>(
    bytes: &[u8],
    parser: &mut MidiParser,
    profile: MessageProfile,
    stats: &mut BridgeStats,
    mut monitor: Monitor,
    mut send: Send,
) -> Result<()>
where
    Monitor: FnMut(&MidiMessage, bool),
    Send: FnMut(&MidiMessage) -> Result<()>,
{
    for byte in bytes {
        let Some(message) = parser.push(*byte) else {
            continue;
        };
        stats.parsed_messages = stats.parsed_messages.saturating_add(1);

        let allowed = message_allowed(&message, profile);
        monitor(&message, allowed);
        if !allowed {
            stats.filtered_messages = stats.filtered_messages.saturating_add(1);
            continue;
        }

        if let Err(error) = send(&message) {
            stats.output_errors = stats.output_errors.saturating_add(1);
            return Err(error);
        }
        stats.forwarded_messages = stats.forwarded_messages.saturating_add(1);
        stats.forwarded_midi_bytes = stats
            .forwarded_midi_bytes
            .saturating_add(u64::try_from(message.len()).unwrap_or(u64::MAX));
    }
    Ok(())
}

#[must_use]
pub fn describe_message(message: &MidiMessage) -> String {
    let bytes = message.as_bytes();
    let hex = hex_bytes(bytes);
    let status = bytes[0];

    let description = match status {
        0x80..=0x8F => format!(
            "Note Off ch{} note={} velocity={}",
            channel(status),
            bytes[1],
            bytes[2]
        ),
        0x90..=0x9F if bytes[2] == 0 => {
            format!(
                "Note Off ch{} note={} velocity=0",
                channel(status),
                bytes[1]
            )
        }
        0x90..=0x9F => format!(
            "Note On ch{} note={} velocity={}",
            channel(status),
            bytes[1],
            bytes[2]
        ),
        0xA0..=0xAF => format!(
            "Poly Pressure ch{} note={} value={}",
            channel(status),
            bytes[1],
            bytes[2]
        ),
        0xB0..=0xBF => format!(
            "Control Change ch{} cc={} value={}",
            channel(status),
            bytes[1],
            bytes[2]
        ),
        0xC0..=0xCF => format!("Program Change ch{} program={}", channel(status), bytes[1]),
        0xD0..=0xDF => format!("Channel Pressure ch{} value={}", channel(status), bytes[1]),
        0xE0..=0xEF => {
            let bend = u16::from(bytes[1]) | (u16::from(bytes[2]) << 7);
            format!("Pitch Bend ch{} value={bend}", channel(status))
        }
        0xF0 => format!("System Exclusive {} bytes", bytes.len()),
        0xF1 => format!("MIDI Time Code Quarter Frame value={}", bytes[1]),
        0xF2 => {
            let position = u16::from(bytes[1]) | (u16::from(bytes[2]) << 7);
            format!("Song Position value={position}")
        }
        0xF3 => format!("Song Select value={}", bytes[1]),
        0xF6 => "Tune Request".to_owned(),
        0xF8 => "Timing Clock".to_owned(),
        0xFA => "Start".to_owned(),
        0xFB => "Continue".to_owned(),
        0xFC => "Stop".to_owned(),
        0xFE => "Active Sensing".to_owned(),
        0xFF => "System Reset".to_owned(),
        _ => "Unknown".to_owned(),
    };
    format!("{hex:<20} {description}")
}

fn channel(status: u8) -> u8 {
    (status & 0x0F) + 1
}

#[must_use]
pub fn hex_bytes(bytes: &[u8]) -> String {
    let mut rendered = String::with_capacity(bytes.len().saturating_mul(3));
    for (index, byte) in bytes.iter().enumerate() {
        if index != 0 {
            rendered.push(' ');
        }
        let _ = write!(rendered, "{byte:02X}");
    }
    rendered
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn sleep_interruptibly(duration: Duration, stop: &AtomicBool) {
    let deadline = Instant::now() + duration;
    while !stop.load(Ordering::Relaxed) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
    }
}

fn drain_startup_bytes(
    serial: &mut impl Read,
    duration: Duration,
    stop: &AtomicBool,
    stats: &mut BridgeStats,
    backend: &impl Backend,
) -> io::Result<()> {
    let started = backend.now();
    let mut buffer = [0_u8; 256];

    while !stop.load(Ordering::Relaxed) && backend.now().duration_since(started) < duration {
        match serial.read(&mut buffer) {
            Ok(count) => {
                let count = u64::try_from(count).unwrap_or(u64::MAX);
                stats.serial_bytes = stats.serial_bytes.saturating_add(count);
                stats.startup_discarded_bytes = stats.startup_discarded_bytes.saturating_add(count);
            }
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use anyhow::anyhow;

    use super::{
        BridgeStats, DtrMode, MessageProfile, describe_message, forward_serial_chunk,
        message_allowed, select_exact_port,
    };
    use crate::parser::MidiParser;

    #[test]
    fn exact_routes_reject_substrings_and_duplicate_names() {
        let names = [
            "COM11".to_owned(),
            "COM11 monitor".to_owned(),
            "COM12".to_owned(),
        ];
        assert_eq!(select_exact_port(&names, "COM11", "port").unwrap(), 0);
        assert!(select_exact_port(&names, "COM1", "port").is_err());
        let duplicate_names = ["COM11".to_owned(), "COM11".to_owned()];
        assert!(select_exact_port(&duplicate_names, "COM11", "port").is_err());
    }

    fn parse_one(bytes: &[u8]) -> crate::parser::MidiMessage {
        let mut parser = MidiParser::default();
        let messages = parser.feed_slice(bytes);
        assert_eq!(messages.len(), 1);
        messages.into_iter().next().expect("one parsed message")
    }

    #[test]
    fn strict_profile_accepts_controller_families_and_rejects_system_messages() {
        assert!(message_allowed(
            &parse_one(&[0xB1, 0x12, 0x40]),
            MessageProfile::OpenTheremin
        ));
        assert!(message_allowed(
            &parse_one(&[0xD1, 0x20]),
            MessageProfile::OpenTheremin
        ));
        assert!(!message_allowed(
            &parse_one(&[0xF6]),
            MessageProfile::OpenTheremin
        ));
        assert!(message_allowed(
            &parse_one(&[0xF6]),
            MessageProfile::GenericMidi
        ));
    }

    #[test]
    fn decoded_output_uses_human_channel_numbers() {
        let decoded = describe_message(&parse_one(&[0xB1, 0x12, 0x40]));
        assert!(decoded.contains("Control Change ch2 cc=18 value=64"));
    }

    #[test]
    fn decoded_pitch_bend_is_fourteen_bit_lsb_first() {
        let decoded = describe_message(&parse_one(&[0xE0, 0x00, 0x40]));
        assert!(decoded.contains("value=8192"));
    }

    #[test]
    fn arduino_compatible_dtr_is_the_default() {
        assert_eq!(DtrMode::default(), DtrMode::Assert);
        assert_eq!(DtrMode::Assert.label(), "asserted");
    }

    #[test]
    fn core_pipeline_forwards_exact_messages_across_read_boundaries() {
        let mut parser = MidiParser::default();
        let mut stats = BridgeStats::default();
        let mut sent = Vec::new();
        let mut filtered = Vec::new();

        forward_serial_chunk(
            &[0xB1, 0x07],
            &mut parser,
            MessageProfile::OpenTheremin,
            &mut stats,
            |message, allowed| {
                if !allowed {
                    filtered.push(message.as_bytes().to_vec());
                }
            },
            |message| {
                sent.push(message.as_bytes().to_vec());
                Ok(())
            },
        )
        .unwrap();
        forward_serial_chunk(
            &[0x40, 0x12, 0x20, 0xD1, 0x55, 0xF6],
            &mut parser,
            MessageProfile::OpenTheremin,
            &mut stats,
            |message, allowed| {
                if !allowed {
                    filtered.push(message.as_bytes().to_vec());
                }
            },
            |message| {
                sent.push(message.as_bytes().to_vec());
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(
            sent,
            vec![
                vec![0xB1, 0x07, 0x40],
                vec![0xB1, 0x12, 0x20],
                vec![0xD1, 0x55]
            ]
        );
        assert_eq!(filtered, vec![vec![0xF6]]);
        assert_eq!(stats.parsed_messages, 4);
        assert_eq!(stats.forwarded_messages, 3);
        assert_eq!(stats.forwarded_midi_bytes, 8);
        assert_eq!(stats.filtered_messages, 1);
        assert_eq!(stats.output_errors, 0);
    }

    #[test]
    fn core_pipeline_counts_output_failure_without_claiming_forwarding() {
        let mut parser = MidiParser::default();
        let mut stats = BridgeStats::default();

        let error = forward_serial_chunk(
            &[0xB1, 0x07, 0x40],
            &mut parser,
            MessageProfile::OpenTheremin,
            &mut stats,
            |_, _| {},
            |_| Err(anyhow!("synthetic MIDI failure")),
        )
        .unwrap_err();

        assert!(error.to_string().contains("synthetic MIDI failure"));
        assert_eq!(stats.parsed_messages, 1);
        assert_eq!(stats.forwarded_messages, 0);
        assert_eq!(stats.output_errors, 1);
    }

    #[test]
    fn parser_reset_prevents_partial_message_replay_between_sessions() {
        let mut parser = MidiParser::default();
        let mut stats = BridgeStats::default();
        let mut sent = Vec::new();

        forward_serial_chunk(
            &[0xB1, 0x07],
            &mut parser,
            MessageProfile::OpenTheremin,
            &mut stats,
            |_, _| {},
            |message| {
                sent.push(message.as_bytes().to_vec());
                Ok(())
            },
        )
        .unwrap();
        parser.reset_stream();
        forward_serial_chunk(
            &[0x40, 0xB1, 0x12, 0x20],
            &mut parser,
            MessageProfile::OpenTheremin,
            &mut stats,
            |_, _| {},
            |message| {
                sent.push(message.as_bytes().to_vec());
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(sent, vec![vec![0xB1, 0x12, 0x20]]);
        assert_eq!(parser.stats().truncated_messages, 1);
        assert_eq!(parser.stats().invalid_bytes, 1);
    }
}
