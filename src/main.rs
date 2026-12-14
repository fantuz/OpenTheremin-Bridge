#![forbid(unsafe_code)]

use std::io::{self, Write as _};
use std::process::{Child, Command as ProcessCommand, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Parser, Subcommand, ValueEnum};
use opentheremin_bridge::ports::{
    format_midi_outputs, format_serial_ports, midi_output_names, serial_ports,
};
use opentheremin_bridge::runtime::{
    BridgeConfig, DEFAULT_VIRTUAL_PORT_NAME, DtrMode, MessageProfile, MidiTarget, MonitorMode,
    run_bridge,
};

const MIDI_DISCOVERY_TIMEOUT: Duration = Duration::from_secs(3);
const MIDI_DISCOVERY_POLL_INTERVAL: Duration = Duration::from_millis(20);
const MIDI_DISCOVERY_COMMAND: &str = "list-midi-outputs";

#[derive(Debug, Parser)]
#[command(
    name = "opentheremin-bridge",
    version = opentheremin_bridge::BUILD_VERSION,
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
    /// Write the bundled phone and desktop theremin to a new HTML file.
    Companion {
        /// Existing files are never replaced.
        #[arg(default_value = "phone-theremin.html")]
        output: std::path::PathBuf,
    },
    #[command(name = MIDI_DISCOVERY_COMMAND, hide = true)]
    ListMidiOutputs,
    /// Run the one-way serial-to-MIDI bridge.
    Run(RunArgs),
}

#[derive(Debug, Args)]
struct RunArgs {
    /// Serial port name, a unique substring, or "auto" for CH340 discovery.
    /// A numbered Windows COM port such as COM11 must match exactly.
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

    /// Create a source on macOS, Linux or a Windows MIDI Services build.
    #[arg(long, value_name = "NAME", num_args = 0..=1,
          default_missing_value = DEFAULT_VIRTUAL_PORT_NAME, conflicts_with = "midi_out")]
    virtual_midi: Option<String>,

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
        Command::Companion { output } => {
            export_companion(&output)?;
            println!("Open {} in your desktop browser.", output.display());
            println!("Phone: https://fantuz.github.io/OpenTheremin-Bridge/");
            Ok(())
        }
        Command::ListMidiOutputs => {
            match midi_output_names() {
                Ok(midi) => print!("{}", format_midi_outputs(&midi)),
                Err(error) => println!("MIDI outputs unavailable: {error:#}"),
            }
            Ok(())
        }
        Command::Run(args) => run_command(args),
    }
}

fn export_companion(path: &std::path::Path) -> Result<()> {
    std::fs::File::create_new(path)
        .with_context(|| format!("choose a new, writable file: {}", path.display()))?
        .write_all(include_bytes!("../companion/phone-theremin.html"))
        .context("could not write the browser companion")
}

fn list_ports() -> Result<()> {
    let serial = serial_ports()?;
    println!("{}", format_serial_ports(&serial));
    io::stdout()
        .flush()
        .context("could not flush serial port listing")?;

    if let Err(error) = probe_midi_outputs() {
        println!("MIDI outputs unavailable: {error:#}");
    }
    #[cfg(all(windows, feature = "windows-midi-services"))]
    match opentheremin_bridge::runtime::windows_virtual_status() {
        Ok(status) => println!("Virtual MIDI available: {status}"),
        Err(error) => println!("Virtual MIDI unavailable: {error:#}"),
    }
    Ok(())
}

fn probe_midi_outputs() -> Result<()> {
    // A native backend can block indefinitely. A separate process lets list
    // end the probe without waiting for the backend to return.
    let executable = std::env::current_exe().context("could not locate the bridge executable")?;
    let mut probe = ProcessCommand::new(executable)
        .arg(MIDI_DISCOVERY_COMMAND)
        .stdin(Stdio::null())
        .spawn()
        .context("could not start MIDI output discovery")?;
    wait_for_midi_probe(&mut probe, MIDI_DISCOVERY_TIMEOUT)
}

fn wait_for_midi_probe(probe: &mut Child, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = probe
            .try_wait()
            .context("could not check MIDI discovery status")?
        {
            ensure!(
                status.success(),
                "MIDI discovery process exited with {status}"
            );
            return Ok(());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            probe
                .kill()
                .context("MIDI discovery timed out and could not be stopped")?;
            probe
                .wait()
                .context("could not reap the timed-out MIDI discovery process")?;
            bail!("enumeration timed out after {} ms", timeout.as_millis());
        }
        thread::sleep(remaining.min(MIDI_DISCOVERY_POLL_INTERVAL));
    }
}

fn run_command(args: RunArgs) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let handler_stop = Arc::clone(&stop);
    ctrlc::set_handler(move || handler_stop.store(true, Ordering::Relaxed))
        .context("could not install the Ctrl-C handler")?;

    let config = BridgeConfig {
        serial_selector: args.serial,
        midi_output_selector: args
            .virtual_midi
            .map_or_else(|| MidiTarget::Existing(args.midi_out), MidiTarget::Virtual),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn companion_exports_bundled_html_once() {
        let Command::Companion { output } = Cli::try_parse_from(["bridge", "companion"])
            .unwrap()
            .command
        else {
            panic!("expected companion");
        };
        assert_eq!(output, std::path::Path::new("phone-theremin.html"));
        let path = std::env::temp_dir().join(format!("theremin-test-{}.html", std::process::id()));
        export_companion(&path).unwrap();
        assert!(export_companion(&path).is_err());
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            bytes.as_slice(),
            include_bytes!("../companion/phone-theremin.html")
        );
    }

    #[test]
    fn virtual_port_accepts_a_default_or_custom_name_and_excludes_existing_outputs() {
        let run = |args: &[&str]| {
            let Command::Run(args) = Cli::try_parse_from(args).unwrap().command else {
                panic!("expected run");
            };
            args
        };
        let existing = run(&["bridge", "run"]);
        assert_eq!(existing.midi_out, "Theremin OUT");
        assert!(existing.virtual_midi.is_none());
        let default = run(&["bridge", "run", "--virtual-midi", "--monitor", "decoded"]);
        assert_eq!(
            default.virtual_midi.as_deref(),
            Some(DEFAULT_VIRTUAL_PORT_NAME)
        );
        let custom = run(&["bridge", "run", "--virtual-midi", "Stage Left"]);
        assert_eq!(custom.virtual_midi.as_deref(), Some("Stage Left"));
        assert!(
            Cli::try_parse_from(["bridge", "run", "--virtual-midi", "--midi-out", "IAC Bus 1",])
                .is_err()
        );
    }

    fn probe_fixture(stall: bool) -> Child {
        let mut command = ProcessCommand::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "tests::midi_probe_fixture"])
            .stdout(Stdio::null());
        if stall {
            command.env("OPENTHEREMIN_TEST_STALL_MIDI_PROBE", "1");
        }
        command.spawn().unwrap()
    }

    #[test]
    fn midi_probe_fixture() {
        if std::env::var_os("OPENTHEREMIN_TEST_STALL_MIDI_PROBE").is_some() {
            thread::sleep(Duration::from_secs(30));
        }
    }

    #[test]
    fn completed_probe_succeeds() {
        let mut probe = probe_fixture(false);
        wait_for_midi_probe(&mut probe, Duration::from_secs(10)).unwrap();
    }

    #[test]
    fn stalled_probe_is_terminated_and_reaped() {
        let mut probe = probe_fixture(true);
        let error = wait_for_midi_probe(&mut probe, Duration::from_millis(100)).unwrap_err();
        assert_eq!(error.to_string(), "enumeration timed out after 100 ms");
        assert!(!probe.try_wait().unwrap().unwrap().success());
    }
}
