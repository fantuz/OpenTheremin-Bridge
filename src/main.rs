#![forbid(unsafe_code)]

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use opentheremin_bridge::ports::{
    format_midi_outputs, format_serial_ports, midi_output_names, serial_ports,
};
use opentheremin_bridge::runtime::{
    BridgeConfig, DtrMode, MessageProfile, MonitorMode, run_bridge,
};

#[derive(Debug, Parser)]
#[command(
    name = "opentheremin-bridge",
    version,
    about = "Bridge OpenTheremin USB serial MIDI to a native MIDI output"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List serial ports and native MIDI outputs.
    List,
    /// Run the one-way serial-to-MIDI bridge.
    Run(RunArgs),
}

#[derive(Debug, Args)]
struct RunArgs {
    /// Serial port name, a unique substring, or "auto" for CH340 discovery.
    #[arg(long, default_value = "auto")]
    serial: String,

    /// Serial bit rate. The shared `OpenTheremin` firmware uses 31,250.
    #[arg(long, default_value_t = 31_250)]
    baud: u32,

    /// DTR policy. "assert" matches Arduino/Processing and can pulse reset once.
    #[arg(long, value_enum, default_value_t = DtrArg::Assert)]
    dtr: DtrArg,

    /// Existing native MIDI destination, normally a loopMIDI port on Windows.
    #[arg(long, default_value = "Theremin OUT")]
    midi_out: String,

    /// Diagnostic output mode.
    #[arg(long, value_enum, default_value_t = MonitorArg::Off)]
    monitor: MonitorArg,

    /// Message validation profile.
    #[arg(long, value_enum, default_value_t = ProfileArg::OpenTheremin)]
    profile: ProfileArg,

    /// Drain interval after opening the COM port, allowing an Arduino-style reset to finish.
    #[arg(long, default_value_t = 1_500)]
    startup_grace_ms: u64,

    /// Serial read timeout; also bounds Ctrl-C response time.
    #[arg(long, default_value_t = 100)]
    read_timeout_ms: u64,

    /// Print cumulative counters every N seconds; zero disables periodic reports.
    #[arg(long, default_value_t = 5)]
    stats_interval_s: u64,

    /// Maximum complete `SysEx` size, including F0 and F7.
    #[arg(long, default_value_t = 65_536)]
    max_sysex_bytes: usize,

    /// Exit on the first disconnect instead of reconnecting automatically.
    #[arg(long)]
    once: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
enum MonitorArg {
    #[default]
    Off,
    Decoded,
    Hex,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
enum ProfileArg {
    #[default]
    OpenTheremin,
    Generic,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
enum DtrArg {
    Preserve,
    #[default]
    Assert,
    Deassert,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    match Cli::parse().command {
        Command::List => list_ports(),
        Command::Run(args) => run_command(args),
    }
}

fn list_ports() -> Result<()> {
    let serial = serial_ports()?;
    print!("{}\n", format_serial_ports(&serial));
    match midi_output_names() {
        Ok(midi) => print!("{}", format_midi_outputs(&midi)),
        Err(error) => println!("MIDI outputs unavailable: {error:#}"),
    }
    Ok(())
}

fn run_command(args: RunArgs) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let handler_stop = Arc::clone(&stop);
    ctrlc::set_handler(move || handler_stop.store(true, Ordering::Relaxed))
        .context("could not install the Ctrl-C handler")?;

    let config = BridgeConfig {
        serial_selector: args.serial,
        midi_output_selector: args.midi_out,
        baud: args.baud,
        dtr: match args.dtr {
            DtrArg::Preserve => DtrMode::Preserve,
            DtrArg::Assert => DtrMode::Assert,
            DtrArg::Deassert => DtrMode::Deassert,
        },
        monitor: match args.monitor {
            MonitorArg::Off => MonitorMode::Off,
            MonitorArg::Decoded => MonitorMode::Decoded,
            MonitorArg::Hex => MonitorMode::Hex,
        },
        profile: match args.profile {
            ProfileArg::OpenTheremin => MessageProfile::OpenTheremin,
            ProfileArg::Generic => MessageProfile::GenericMidi,
        },
        read_timeout: Duration::from_millis(args.read_timeout_ms),
        startup_grace: Duration::from_millis(args.startup_grace_ms),
        stats_interval: Duration::from_secs(args.stats_interval_s),
        reconnect: !args.once,
        max_sysex_len: args.max_sysex_bytes,
    };

    let stats = run_bridge(&config, stop.as_ref())?;
    eprintln!("bridge stopped: {}", stats.summary());
    Ok(())
}
