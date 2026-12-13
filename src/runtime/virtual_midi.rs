//! Native loopback. Only the serial transport and reconnect timer are simulated.

use std::collections::VecDeque;
use std::sync::mpsc;

use midir::{MidiInput, MidiInputConnection};

use super::*;

struct UnplugAfter(VecDeque<u8>);

impl Read for UnplugAfter {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.0.is_empty() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.0.read(buffer)
    }
}

struct Loopback {
    sessions: VecDeque<UnplugAfter>,
    published: bool,
}

impl Backend for Loopback {
    type Serial = UnplugAfter;
    type Midi = <NativeBackend as Backend>::Midi;

    fn serial_name(&self, selector: &str) -> Result<String> {
        Ok(selector.to_owned())
    }

    fn connect_midi(&mut self, target: &MidiTarget) -> Result<(Self::Midi, String)> {
        assert!(!self.published, "recreated the virtual port on reconnect");
        self.published = true;
        NativeBackend(PortMatch::Selector).connect_midi(target)
    }

    fn open_serial(&mut self, _: &BridgeConfig, _: &str) -> Result<UnplugAfter> {
        Ok(self.sessions.pop_front().expect("unexpected reconnect"))
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn wait(&mut self, _: Duration, stop: &AtomicBool) {
        if self.sessions.is_empty() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

type Listener = MidiInputConnection<mpsc::Sender<Vec<u8>>>;

fn try_subscribe(name: &str, tx: mpsc::Sender<Vec<u8>>) -> Result<Listener> {
    let input = MidiInput::new("Bridge test receiver")?;
    let source = input
        .ports()
        .into_iter()
        .find(|port| input.port_name(port).is_ok_and(|n| n.contains(name)))
        .with_context(|| format!("virtual source {name:?} is not visible as an input"))?;
    input
        .connect(
            &source,
            "Bridge test subscription",
            |_, bytes, sender| {
                let _ = sender.send(bytes.to_vec());
            },
            tx,
        )
        .map_err(|e| anyhow!("could not subscribe to {name:?}: {e}"))
}

#[cfg(not(windows))]
fn subscribe(name: &str, tx: mpsc::Sender<Vec<u8>>) -> Listener {
    try_subscribe(name, tx).unwrap()
}

#[cfg(windows)]
fn subscribe(name: &str, tx: mpsc::Sender<Vec<u8>>) -> Listener {
    // Windows publishes the legacy WinMM input asynchronously. Use one worker
    // so even a blocked native discovery call cannot hang the test thread.
    let (ready, result) = mpsc::channel();
    let source = name.to_owned();
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let attempt = try_subscribe(&source, tx.clone());
            if attempt.is_ok() || Instant::now() >= deadline {
                let _ = ready.send(attempt);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    result
        .recv_timeout(Duration::from_secs(12))
        .unwrap_or_else(|error| panic!("WinMM discovery of {name:?} failed: {error}"))
        .unwrap()
}

#[test]
#[cfg_attr(target_os = "linux", ignore = "requires ALSA Sequencer")]
#[cfg_attr(windows, ignore = "requires Windows MIDI Services and a WinMM input")]
fn virtual_source_survives_serial_reconnect() {
    let name = format!("Bridge-{:08X}", std::process::id());
    let config = BridgeConfig {
        serial_selector: "simulated serial".into(),
        midi_output_selector: MidiTarget::Virtual(name.clone()),
        baud: 31_250,
        dtr: DtrMode::Assert,
        monitor: MonitorMode::Off,
        // Forward Timing Clock so the receiver can verify its relative order.
        profile: MessageProfile::GenericMidi,
        read_timeout: Duration::from_millis(10),
        startup_grace: Duration::ZERO,
        stats_interval: Duration::ZERO,
        reconnect: true,
        max_sysex_len: 128,
    };
    // Interleave a clock inside running-status CC18. Include two-byte channel
    // pressure and unplug mid-message with a held pedal and note on channel 16.
    let first = [
        0xB1, 7, 56, 18, 0xF8, 89, 0xD1, 65, 66, 0xBF, 64, 127, 0x9F, 60, 92, 0xB0, 7,
    ];
    let expected_first: &[&[u8]] = &[
        &[0xB1, 7, 56],
        &[0xF8],
        &[0xB1, 18, 89],
        &[0xD1, 65],
        &[0xD1, 66],
        &[0xBF, 64, 127],
        &[0x9F, 60, 92],
        &[0x8F, 60, 0],
        &[0xBF, 64, 0],
    ];
    let second = (0_u8..16).map(|ch| [0xB0 | ch, 18, ch]).collect::<Vec<_>>();
    let mut backend = Loopback {
        sessions: [
            UnplugAfter(first.into()),
            UnplugAfter(second.iter().flatten().copied().collect()),
        ]
        .into(),
        published: false,
    };
    let (tx, rx) = mpsc::channel();
    let mut listener = None;
    let expected_second: Vec<_> = second.iter().map(<[u8; 3]>::as_slice).collect();
    let mut expected = [expected_first, &expected_second].into_iter();
    let stats = run_bridge_reporting(&config, &AtomicBool::new(false), &mut backend, |event| {
        match event {
            BridgeEvent::Connected { .. } if listener.is_none() => {
                listener = Some(subscribe(&name, tx.clone()));
            }
            BridgeEvent::Retrying { error, .. } => {
                assert!(listener.is_some(), "failed to open the source: {error:#}");
                // Wait before allowing the runtime to drop the output. Delivery
                // to this independent native client may be asynchronous.
                for &message in expected.next().expect("unexpected retry") {
                    let bytes = rx
                        .recv_timeout(Duration::from_secs(3))
                        .unwrap_or_else(|e| panic!("missing MIDI {message:02X?}: {e}"));
                    assert_eq!(bytes.as_slice(), message);
                }
            }
            _ => {}
        }
    })
    .unwrap();
    assert_eq!(stats.sessions, 2);
    assert_eq!(stats.forwarded_messages, 23);
    assert_eq!(stats.forwarded_midi_bytes, 65);
    assert_eq!(stats.parser.running_status_messages, 2);
    assert_eq!(stats.parser.truncated_messages, 1);
    assert_eq!(stats.output_errors, 0);
    assert_eq!(expected.len(), 0);
}
