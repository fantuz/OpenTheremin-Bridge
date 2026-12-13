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
    type Midi = MidiOutputConnection;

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

fn subscribe(name: &str, tx: mpsc::Sender<Vec<u8>>) -> MidiInputConnection<mpsc::Sender<Vec<u8>>> {
    let input = MidiInput::new("Bridge test receiver").unwrap();
    let source = input
        .ports()
        .into_iter()
        .find(|port| input.port_name(port).is_ok_and(|n| n.contains(name)))
        .expect("the new virtual source must be visible as an input");
    input
        .connect(
            &source,
            "Bridge test subscription",
            |_, bytes, sender| {
                let _ = sender.send(bytes.to_vec());
            },
            tx,
        )
        .unwrap()
}

#[test]
#[cfg_attr(target_os = "linux", ignore = "requires ALSA Sequencer")]
fn virtual_source_survives_serial_reconnect() {
    let name = format!("Bridge loopback {}", std::process::id());
    let config = BridgeConfig {
        serial_selector: "simulated serial".into(),
        midi_output_selector: MidiTarget::Virtual(name.clone()),
        baud: 31_250,
        dtr: DtrMode::Assert,
        monitor: MonitorMode::Off,
        profile: MessageProfile::OpenTheremin,
        read_timeout: Duration::from_millis(10),
        startup_grace: Duration::ZERO,
        stats_interval: Duration::ZERO,
        reconnect: true,
        max_sysex_len: 128,
    };
    // CC7 and CC18 on channel 2 with running status, held pedal and note on
    // channel 16, then unplug mid-message. Cleanup must reach this subscriber.
    let first = [0xB1, 7, 56, 18, 89, 0xBF, 64, 127, 0x9F, 60, 92, 0xB0, 7];
    let expected_first = [
        [0xB1, 7, 56],
        [0xB1, 18, 89],
        [0xBF, 64, 127],
        [0x9F, 60, 92],
        [0x8F, 60, 0],
        [0xBF, 64, 0],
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
    let mut expected = [expected_first.as_slice(), second.as_slice()].into_iter();
    let stats = run_bridge_reporting(&config, &AtomicBool::new(false), &mut backend, |event| {
        match event {
            BridgeEvent::Connected { .. } if listener.is_none() => {
                listener = Some(subscribe(&name, tx.clone()));
            }
            BridgeEvent::Retrying { error, .. } => {
                assert!(listener.is_some(), "failed to open the source: {error:#}");
                // Wait before allowing the runtime to drop the output. Delivery
                // to this independent native client may be asynchronous.
                for message in expected.next().expect("unexpected retry") {
                    let bytes = rx
                        .recv_timeout(Duration::from_secs(3))
                        .expect("missing MIDI");
                    assert_eq!(bytes.as_slice(), message);
                }
            }
            _ => {}
        }
    })
    .unwrap();
    assert_eq!(stats.sessions, 2);
    assert_eq!(stats.forwarded_messages, 20);
    assert_eq!(stats.parser.truncated_messages, 1);
    assert_eq!(stats.output_errors, 0);
    assert_eq!(expected.len(), 0);
}
