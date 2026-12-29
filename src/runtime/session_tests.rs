use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use super::*;

// One script spans multiple connections. Only serial reads advance the
// simulated clock during a connection, so startup tests never race real time.
enum Step {
    MidiMissing,
    #[cfg(all(windows, feature = "windows-midi-services"))]
    HostFailure,
    SerialBusy,
    #[cfg(windows)]
    Missing,
    #[cfg(windows)]
    ProbeError,
    #[cfg(windows)]
    Visible,
    Bytes(&'static [u8]),
    Timeout,
    Unplug,
    FailSend,
    FailFinish,
    #[cfg(all(windows, feature = "windows-midi-services"))]
    IdleExit,
    Stop,
}

use Step::{Bytes, FailSend, MidiMissing, SerialBusy, Stop, Timeout, Unplug};

struct Script {
    steps: RefCell<VecDeque<Step>>,
    now: Cell<Instant>,
    stop: AtomicBool,
    output: RefCell<Vec<Vec<Vec<u8>>>>,
}

struct FakeBackend {
    script: Rc<Script>,
    delays: Vec<Duration>,
    virtual_connected: bool,
}

impl FakeBackend {
    fn new(steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            script: Rc::new(Script {
                steps: RefCell::new(steps.into_iter().collect()),
                now: Cell::new(Instant::now()),
                stop: AtomicBool::new(false),
                output: RefCell::default(),
            }),
            delays: Vec::new(),
            virtual_connected: false,
        }
    }

    fn run(&mut self, config: &BridgeConfig) -> Result<BridgeStats> {
        let script = Rc::clone(&self.script);
        let result = run_bridge_reporting(config, &script.stop, self, |_| {});
        assert!(script.steps.borrow().is_empty(), "unused transport events");
        assert_eq!(Rc::strong_count(&script), 2, "leaked a transport handle");
        result
    }
}

struct SerialInput(Rc<Script>);
struct Output(Rc<Script>);

impl Read for SerialInput {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let script = &self.0;
        script.now.set(script.now.get() + Duration::from_millis(10));
        match script
            .steps
            .borrow_mut()
            .pop_front()
            .expect("unexpected read")
        {
            Bytes(bytes) => {
                buffer[..bytes.len()].copy_from_slice(bytes);
                Ok(bytes.len())
            }
            Timeout => Err(io::ErrorKind::TimedOut.into()),
            Unplug => Err(io::ErrorKind::BrokenPipe.into()),
            Stop => {
                script.stop.store(true, Ordering::Relaxed);
                Ok(0)
            }
            _ => panic!("expected a port or send operation before this read"),
        }
    }
}

impl MidiSink for Output {
    #[cfg(all(windows, feature = "windows-midi-services"))]
    fn check_health(&mut self) -> Result<()> {
        let mut steps = self.0.steps.borrow_mut();
        if matches!(steps.front(), Some(Step::IdleExit)) {
            steps.pop_front();
            return Err(anyhow!("idle child exited")).context(windows_midi::HostFailure);
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        let mut steps = self.0.steps.borrow_mut();
        if matches!(steps.front(), Some(Step::FailFinish)) {
            steps.pop_front();
            bail!("simulated close failure");
        }
        Ok(())
    }

    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        let mut steps = self.0.steps.borrow_mut();
        #[cfg(all(windows, feature = "windows-midi-services"))]
        if matches!(steps.front(), Some(Step::HostFailure)) {
            steps.pop_front();
            return Err(io::Error::from(io::ErrorKind::BrokenPipe))
                .context(windows_midi::HostFailure);
        }
        if matches!(steps.front(), Some(FailSend)) {
            steps.pop_front();
            bail!("MIDI endpoint disappeared");
        }
        self.0
            .output
            .borrow_mut()
            .last_mut()
            .unwrap()
            .push(bytes.to_vec());
        Ok(())
    }
}

impl Backend for FakeBackend {
    type Serial = SerialInput;
    type Midi = Output;

    fn serial_name(&self, selector: &str) -> Result<String> {
        #[cfg(windows)]
        {
            let mut steps = self.script.steps.borrow_mut();
            match steps.front() {
                Some(Step::Missing) => {
                    steps.pop_front();
                    return Err(PortSelectionError::NotFound {
                        kind: "serial port",
                        query: selector.into(),
                        available: vec!["COM110".into()],
                    }
                    .into());
                }
                Some(Step::ProbeError) => {
                    steps.pop_front();
                    bail!("could not enumerate serial ports");
                }
                Some(Step::Visible) => {
                    steps.pop_front();
                }
                _ => {}
            }
        }
        Ok(selector.to_owned())
    }

    fn connect_midi(&mut self, target: &MidiTarget) -> Result<(Output, String)> {
        let mut steps = self.script.steps.borrow_mut();
        #[cfg(all(windows, feature = "windows-midi-services"))]
        if matches!(steps.front(), Some(Step::HostFailure)) {
            steps.pop_front();
            return Err(anyhow!("host failed to start")).context(windows_midi::HostFailure);
        }
        if matches!(steps.front(), Some(MidiMissing)) {
            steps.pop_front();
            bail!("MIDI endpoint unavailable");
        }
        self.script.output.borrow_mut().push(Vec::new());
        self.virtual_connected = matches!(target, MidiTarget::Virtual(_));
        Ok((Output(Rc::clone(&self.script)), target.name().to_owned()))
    }

    fn open_serial(&mut self, config: &BridgeConfig, name: &str) -> Result<SerialInput> {
        assert_eq!(name, config.serial_selector);
        let mut steps = self.script.steps.borrow_mut();
        if matches!(steps.front(), Some(SerialBusy)) {
            steps.pop_front();
            bail!("serial port busy");
        }
        Ok(SerialInput(Rc::clone(&self.script)))
    }

    fn now(&self) -> Instant {
        self.script.now.get()
    }

    fn wait(&mut self, delay: Duration, stop: &AtomicBool) {
        // Only a healthy virtual source can survive serial backoff.
        let owners = Rc::strong_count(&self.script);
        assert!(owners == 2 || (self.virtual_connected && owners == 3));
        self.delays.push(delay);
        self.script.now.set(self.now() + delay);
        if matches!(self.script.steps.borrow().front(), Some(Stop)) {
            self.script.steps.borrow_mut().pop_front();
            stop.store(true, Ordering::Relaxed);
        }
    }
}

fn config() -> BridgeConfig {
    BridgeConfig {
        serial_selector: "test serial".into(),
        midi_output_selector: "test output".into(),
        baud: 31_250,
        dtr: DtrMode::Assert,
        monitor: MonitorMode::Off,
        profile: MessageProfile::OpenTheremin,
        read_timeout: Duration::from_millis(10),
        startup_grace: Duration::ZERO,
        stats_interval: Duration::ZERO,
        reconnect: true,
        max_sysex_len: 128,
    }
}

#[test]
fn stopping_between_cc_bytes_counts_the_partial_frame_without_forwarding_it() {
    for (bytes, truncated) in [
        (&[0xb1, 7, 64][..], 0),
        (&[0xb1, 7, 64, 0xb1][..], 1),
        (&[0xb1, 7, 64, 0xb1, 18][..], 1),
    ] {
        let mut backend = FakeBackend::new([Bytes(bytes), Stop]);
        let stats = backend.run(&config()).unwrap();
        assert_eq!(backend.script.output.borrow()[0], [vec![0xb1, 7, 64]]);
        assert_eq!(stats.serial_bytes, bytes.len() as u64);
        assert_eq!(stats.parsed_messages, 1);
        assert_eq!(stats.forwarded_messages, 1);
        assert_eq!(stats.parser.truncated_messages, truncated);
        assert_eq!(stats.parser.invalid_bytes, 0);
        assert_eq!(stats.output_errors, 0);
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    all(windows, feature = "windows-midi-services")
))]
#[test]
fn virtual_port_is_only_reported_connected_after_midi_and_serial_open() {
    let mut backend = FakeBackend::new([MidiMissing, SerialBusy, Bytes(&[0xb1, 18, 42]), Stop]);
    let script = Rc::clone(&backend.script);
    let mut actions = Vec::new();
    let stats =
        run_bridge_reporting(
            &virtual_config(),
            &script.stop,
            &mut backend,
            |event| match event {
                BridgeEvent::Retrying { .. } => actions.push("retry"),
                BridgeEvent::Connected { serial, midi } => {
                    assert_eq!(serial, "test serial");
                    assert_eq!(midi, DEFAULT_VIRTUAL_PORT_NAME);
                    assert!(matches!(script.steps.borrow().front(), Some(Bytes(_))));
                    actions.push("connected");
                }
                _ => {}
            },
        )
        .unwrap();
    assert_eq!(actions, ["retry", "retry", "connected"]);
    assert_eq!(stats.forwarded_messages, 1);
    assert!(script.steps.borrow().is_empty());
}

#[test]
fn controller_values_keep_all_sixteen_channels_including_running_status() {
    let mut backend = FakeBackend::new([
        Bytes(&[
            0xB0, 7, 0, 18, 1, 0xB1, 7, 2, 18, 3, 0xB2, 7, 4, 18, 5, 0xB3, 7, 6, 18, 7,
        ]),
        Bytes(&[
            0xB4, 7, 8, 18, 9, 0xB5, 7, 10, 18, 11, 0xB6, 7, 12, 18, 13, 0xB7, 7, 14, 18, 15,
        ]),
        Bytes(&[
            0xB8, 7, 16, 18, 17, 0xB9, 7, 18, 18, 19, 0xBA, 7, 20, 18, 21, 0xBB, 7, 22, 18, 23,
        ]),
        Bytes(&[
            0xBC, 7, 24, 18, 25, 0xBD, 7, 26, 18, 27, 0xBE, 7, 28, 18, 29, 0xBF, 7, 30, 18, 31,
        ]),
        Stop,
    ]);
    let stats = backend.run(&config()).unwrap();
    assert_eq!(stats.forwarded_messages, 32);
    assert_eq!(stats.parser.running_status_messages, 16);
    let output = backend.script.output.borrow();
    for channel in 0_u8..16 {
        let index = usize::from(channel) * 2;
        assert_eq!(output[0][index], [0xB0 | channel, 7, channel * 2]);
        assert_eq!(output[0][index + 1], [0xB0 | channel, 18, channel * 2 + 1]);
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    all(windows, feature = "windows-midi-services")
))]
fn virtual_config() -> BridgeConfig {
    BridgeConfig {
        midi_output_selector: MidiTarget::Virtual(DEFAULT_VIRTUAL_PORT_NAME.into()),
        ..config()
    }
}

#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    all(windows, feature = "windows-midi-services")
))]
#[test]
fn virtual_source_keeps_subscribers_and_releases_notes_across_serial_loss() {
    let mut backend = FakeBackend::new([
        SerialBusy,
        Bytes(&[0x91, 60, 70, 0xB1, 64, 127, 0xB1, 18]),
        Unplug,
        Bytes(&[12, 0xBF, 18, 46]),
        Stop,
    ]);
    let stats = backend.run(&virtual_config()).unwrap();
    assert_eq!(stats.reconnects, 2);
    assert_eq!(stats.forwarded_messages, 3);
    assert_eq!(stats.parser.truncated_messages, 1);
    let output = backend.script.output.borrow();
    assert_eq!(output.len(), 1);
    assert_eq!(output[0][0..2], [[0x91, 60, 70], [0xB1, 64, 127]]);
    assert_eq!(output[0].len(), 5);
    assert!(output[0][2..4].contains(&vec![0x81, 60, 0]));
    assert!(output[0][2..4].contains(&vec![0xB1, 64, 0]));
    assert_eq!(output[0][4], [0xBF, 18, 46]);
}

#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    all(windows, feature = "windows-midi-services")
))]
#[test]
fn virtual_source_is_recreated_after_midi_failure_without_replay() {
    let mut backend = FakeBackend::new([
        MidiMissing,
        Bytes(&[0xB1, 7, 80]),
        FailSend,
        Bytes(&[0xB1, 18, 10]),
        Stop,
    ]);
    let stats = backend.run(&virtual_config()).unwrap();
    assert_eq!(stats.output_errors, 1);
    assert_eq!(stats.reconnects, 2);
    let output = backend.script.output.borrow();
    assert_eq!(output.as_slice(), [vec![], vec![vec![0xB1, 18, 10]]]);
}

#[cfg(all(windows, feature = "windows-midi-services"))]
#[test]
fn windows_host_failure_stops_retries_but_usb_disconnect_reuses_the_source() {
    let mut startup = FakeBackend::new([Step::HostFailure]);
    let error = startup.run(&virtual_config()).unwrap_err();
    assert!(error.is::<windows_midi::HostFailure>());
    assert_eq!(error.root_cause().to_string(), "host failed to start");
    assert_eq!(startup.delays, [] as [Duration; 0]);
    assert!(startup.script.output.borrow().is_empty());

    // Both pipes fail with BrokenPipe. Only the host error carries the typed
    // context, which must survive the runtime's extra MIDI output context.
    let mut backend = FakeBackend::new([
        SerialBusy,
        Bytes(&[0xB1, 7, 80]),
        Unplug,
        Bytes(&[0xB1, 18, 10]),
        Step::HostFailure,
    ]);
    let error = backend.run(&virtual_config()).unwrap_err();
    assert!(error.is::<windows_midi::HostFailure>());
    assert_eq!(
        error.downcast_ref::<io::Error>().unwrap().kind(),
        io::ErrorKind::BrokenPipe
    );
    assert_eq!(backend.delays, [INITIAL_RECONNECT_DELAY; 2]);
    assert_eq!(
        backend.script.output.borrow().as_slice(),
        [vec![vec![0xB1, 7, 80]]]
    );
}

#[test]
fn virtual_target_validation_is_separate_from_existing_destination_names() {
    let validate = |name: &str| {
        validate_config(&BridgeConfig {
            midi_output_selector: MidiTarget::Virtual(name.into()),
            ..config()
        })
    };
    for invalid in ["", "  ", "a\0b", "a\nb", &"ü".repeat(32)] {
        assert!(validate(invalid).is_err());
    }
    assert_eq!(
        validate(&"x".repeat(63)).is_ok(),
        cfg!(any(target_os = "macos", target_os = "linux"))
    );
    #[cfg(all(windows, feature = "windows-midi-services"))]
    {
        assert!(validate(&"x".repeat(31)).is_ok());
        assert!(validate(&"x".repeat(32)).is_err());
        assert!(validate("a\\b").is_err());
    }
    assert!(
        validate_config(&BridgeConfig {
            midi_output_selector: MidiTarget::Existing(DEFAULT_VIRTUAL_PORT_NAME.into()),
            ..config()
        })
        .is_ok()
    );
}

#[test]
fn shutdown_is_checked_on_stop_and_once_and_preserves_primary_cause() {
    let mut stopped = FakeBackend::new([Stop, Step::FailFinish]);
    assert_eq!(
        stopped.run(&config()).unwrap_err().to_string(),
        "simulated close failure"
    );
    for reconnect in [false, true] {
        let mut backend = FakeBackend::new([Unplug, Step::FailFinish]);
        let err = backend
            .run(&BridgeConfig {
                reconnect,
                ..config()
            })
            .unwrap_err();
        assert!(format!("{err:#}").contains("serial read failed"));
        assert!(format!("{err:#}").contains("simulated close failure"));
        assert_eq!(backend.delays.len(), 0);
    }
}

#[cfg(all(windows, feature = "windows-midi-services"))]
#[test]
fn virtual_host_loss_during_cleanup_is_terminal_even_on_usb_disconnect() {
    for (held, end) in [(&[0x91, 64, 90], Unplug), (&[0xB1, 64, 127], Stop)] {
        let mut backend = FakeBackend::new([Bytes(held), end, Step::HostFailure, Step::FailFinish]);
        let err = backend.run(&virtual_config()).unwrap_err();
        assert!(err.is::<windows_midi::HostFailure>());
        let details = format!("{err:#}");
        assert!(details.contains("simulated close failure"));
        assert!(details.contains("MIDI cleanup failed"));
        if held[0] == 0x91 {
            assert!(details.contains("serial read failed"));
        }
        assert_eq!(backend.delays.len(), 0);
        assert_eq!(backend.script.output.borrow().len(), 1);
    }
}

#[cfg(all(windows, feature = "windows-midi-services"))]
#[test]
fn idle_host_loss_is_detected_during_silence_and_usb_backoff() {
    for step in [Timeout, Unplug] {
        let mut backend = FakeBackend::new([step, Step::IdleExit]);
        let err = backend.run(&virtual_config()).unwrap_err();
        assert!(err.is::<windows_midi::HostFailure>());
        assert_eq!(backend.script.output.borrow().len(), 1);
    }
}

#[test]
fn rc3_drains_startup_on_both_connections_and_keeps_saved_channel() {
    let profiles: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("../../tests/fixtures/v2.4.0-rc.3/fresh.uart"),
            include_bytes!("../../tests/fixtures/v2.4.0-rc.3/saved.uart"),
        ),
        (
            include_bytes!("../../tests/fixtures/v2.4.0-rc.3/audio.uart"),
            include_bytes!("../../tests/fixtures/v2.4.0-rc.3/audio-saved.uart"),
        ),
    ];
    for (fresh, saved) in profiles {
        // Each simulated read advances 10 ms. The prefixes are synthetic.
        let mut backend = FakeBackend::new(
            [Bytes(&[0x2a, 0xf1])]
                .into_iter()
                .chain(fresh.chunks(1).map(Bytes))
                .chain([Bytes(&[0xb1, 7]), Unplug, Bytes(&[0x55, 0xf6])])
                .chain(saved.chunks(1).map(Bytes))
                .chain([Stop]),
        );
        let stats = backend
            .run(&BridgeConfig {
                startup_grace: Duration::from_millis(10),
                ..config()
            })
            .unwrap();
        let outputs = backend.script.output.borrow();
        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].concat(), fresh);
        assert_eq!(outputs[1].concat(), saved);
        assert_eq!(stats.startup_discarded_bytes, 4);
        assert_eq!(stats.parser.truncated_messages, 1);
        assert_eq!(stats.parser.invalid_bytes, 0);
        assert_eq!(stats.filtered_messages, 0);
        assert_eq!(stats.output_errors, 0);
    }
}

#[test]
fn firmware_stream_one_byte_per_read_reaches_the_sink_without_extra_panic() {
    let streams: [(&[u8], usize, u64); 2] = [
        (include_bytes!("../../tests/fixtures/saved.uart"), 64, 185),
        (
            include_bytes!("../../tests/fixtures/v2.3.1/saved.uart"),
            62,
            180,
        ),
    ];
    for (capture, messages, bytes) in streams {
        let mut backend = FakeBackend::new(capture.chunks(1).map(Bytes).chain([Stop]));
        let stats = backend.run(&config()).unwrap();
        let output = backend.script.output.borrow();
        assert_eq!(output[0].concat(), capture);
        assert_eq!(output[0].len(), messages);
        assert_eq!(stats.forwarded_messages, messages as u64);
        assert_eq!(stats.forwarded_midi_bytes, bytes);
        assert_eq!(stats.output_errors, 0);
    }
}

#[test]
fn fragmented_input_and_timeouts_preserve_frames_and_release_only_active_keys() {
    let mut backend = FakeBackend::new([
        Bytes(&[0x91, 60]),
        Timeout,
        Bytes(&[70, 61, 80, 60, 0, 0xD1]),
        Bytes(&[50, 0xB1, 7, 12, 0xF6]),
        Stop,
    ]);
    let stats = backend.run(&config()).unwrap();
    assert_eq!(
        backend.script.output.borrow()[0],
        [
            vec![0x91, 60, 70],
            vec![0x91, 61, 80],
            vec![0x91, 60, 0],
            vec![0xD1, 50],
            vec![0xB1, 7, 12],
            vec![0x81, 61, 0],
        ]
    );
    assert_eq!(stats.parsed_messages, 6);
    assert_eq!(stats.filtered_messages, 1);
    assert_eq!(stats.forwarded_messages, 5);
    assert_eq!(stats.forwarded_midi_bytes, 14);
    assert_eq!(stats.parser.running_status_messages, 2);
    assert_eq!(stats.output_errors, 0);
}

#[test]
fn startup_counts_discarded_bytes_even_on_failure_and_restarts_on_reconnect() {
    let mut backend = FakeBackend::new([
        Bytes(&[0x2A, 0xF1]),
        Unplug,
        Timeout,
        Bytes(&[0x91, 60, 70]),
        Bytes(&[0xB1, 18, 45]),
        Stop,
    ]);
    let stats = backend
        .run(&BridgeConfig {
            startup_grace: Duration::from_millis(20),
            ..config()
        })
        .unwrap();
    assert_eq!(stats.sessions, 2);
    assert_eq!(stats.reconnects, 1);
    assert_eq!(stats.startup_discarded_bytes, 5);
    assert_eq!(stats.serial_bytes, 8);
    assert_eq!(stats.parser.bytes_received, 3);
    assert_eq!(backend.script.output.borrow()[1], [[0xB1, 18, 45]]);
}

#[test]
fn stop_during_grace_skips_forwarding_and_retry() {
    let mut backend = FakeBackend::new([Bytes(&[0xB1, 7, 80]), Stop]);
    let stats = backend
        .run(&BridgeConfig {
            startup_grace: Duration::from_secs(1),
            ..config()
        })
        .unwrap();
    assert_eq!(stats.startup_discarded_bytes, 3);
    assert_eq!(stats.parsed_messages, 0);
    assert_eq!(stats.reconnects, 0);
    assert_eq!(backend.script.output.borrow()[0], Vec::<Vec<u8>>::new());
}

#[test]
fn retry_caps_at_five_seconds_and_resets_after_a_connection() {
    let mut backend = FakeBackend::new([
        MidiMissing,
        SerialBusy,
        SerialBusy,
        MidiMissing,
        MidiMissing,
        SerialBusy,
        MidiMissing,
        Bytes(&[0xB1, 7, 34]),
        Unplug,
        Stop,
    ]);
    let stats = backend.run(&config()).unwrap();
    assert_eq!(stats.sessions, 8);
    assert_eq!(stats.reconnects, 8);
    assert_eq!(
        backend.delays,
        [250, 500, 1000, 2000, 4000, 5000, 5000, 250].map(Duration::from_millis)
    );
    assert_eq!(stats.forwarded_messages, 1);
}

#[test]
fn disconnect_releases_notes_on_old_sink_and_forgets_running_and_partial_status() {
    let mut backend = FakeBackend::new([
        Bytes(&[0x9F, 127, 64, 0xB1, 7, 34, 18]),
        Unplug,
        Bytes(&[45, 0xB1, 18, 46]),
        Stop,
    ]);
    let stats = backend.run(&config()).unwrap();
    assert_eq!(stats.parser.truncated_messages, 1);
    assert_eq!(stats.parser.invalid_bytes, 1);
    assert_eq!(stats.forwarded_messages, 3);
    let output = backend.script.output.borrow();
    assert_eq!(output[0], [[0x9F, 127, 64], [0xB1, 7, 34], [0x8F, 127, 0]]);
    assert_eq!(output[1], [[0xB1, 18, 46]]);
}

#[test]
fn output_loss_counts_send_and_cleanup_failures_without_replay() {
    let mut backend = FakeBackend::new([
        Bytes(&[0x91, 60, 70]),
        Bytes(&[0x91, 61, 70, 0xB1, 7, 0]),
        FailSend,
        FailSend,
        MidiMissing,
        Bytes(&[0xB1, 18, 22]),
        Stop,
    ]);
    let stats = backend.run(&config()).unwrap();
    assert_eq!(stats.output_errors, 2);
    assert_eq!(stats.reconnects, 2);
    assert_eq!(stats.parsed_messages, 3);
    assert_eq!(stats.forwarded_messages, 2);
    assert_eq!(stats.forwarded_midi_bytes, 6);
    let output = backend.script.output.borrow();
    assert_eq!(output[0], [[0x91, 60, 70]]);
    assert_eq!(output[1], [[0xB1, 18, 22]]);
}

#[test]
fn once_returns_the_original_disconnect_even_if_cleanup_fails() {
    let mut backend = FakeBackend::new([Bytes(&[0x91, 60, 70]), Unplug, FailSend]);
    let error = backend
        .run(&BridgeConfig {
            reconnect: false,
            ..config()
        })
        .unwrap_err();
    assert!(error.to_string().contains("serial read failed"));
    assert_eq!(backend.delays, Vec::<Duration>::new());
}

#[test]
fn overlapping_note_ons_need_matching_releases() {
    let mut backend = FakeBackend::new([Bytes(&[0x90, 60, 64, 60, 65, 0x80, 60, 0]), Stop]);
    let stats = backend.run(&config()).unwrap();
    assert_eq!(stats.forwarded_messages, 3);
    assert_eq!(backend.script.output.borrow()[0][3..], [[0x80, 60, 0]]);
}

#[test]
fn excessive_retriggers_fall_back_to_one_channel_scoped_all_notes_off() {
    let steps = std::iter::repeat_with(|| Bytes(&[0x94, 72, 127])).take(300);
    let mut backend = FakeBackend::new(steps.chain([Stop]));
    let stats = backend.run(&config()).unwrap();
    assert_eq!(stats.forwarded_messages, 300);
    assert_eq!(backend.script.output.borrow()[0][300..], [[0xB4, 123, 0]]);
}

#[test]
fn panic_note_off_and_sustain_release_are_scoped_to_their_channel() {
    let mut backend = FakeBackend::new([
        Bytes(&[0x90, 1, 90, 0x91, 2, 90, 0x92, 3, 90, 0x93, 4, 90]),
        Bytes(&[0xB0, 120, 0, 0xB1, 123, 0, 0xB2, 64, 127, 0x82, 3, 64]),
        Stop,
    ]);
    let stats = backend.run(&config()).unwrap();
    assert_eq!(stats.forwarded_messages, 8);
    assert_eq!(
        backend.script.output.borrow()[0][8..],
        [[0xB2, 64, 0], [0x83, 4, 0]]
    );
}

#[cfg(windows)]
mod usb_recovery {
    use super::*;
    use Step::{Missing, ProbeError, Visible};

    fn com11() -> BridgeConfig {
        BridgeConfig {
            serial_selector: "COM11".into(),
            ..config()
        }
    }

    #[cfg(feature = "windows-midi-services")]
    #[test]
    fn quiet_checks_wake_one_route_early_and_preserve_both_startup_drains() {
        // Real trace: 34.765 s from read failure to COM11 being listed again.
        // The simulated clock has no driver, scheduling or inventory overhead.
        let steps = [Bytes(&[1, 2]), Bytes(&[0xB1, 7, 64]), Unplug]
            .into_iter()
            .chain((0..70).map(|_| Missing))
            .chain([Visible, Bytes(&[3, 4]), Bytes(&[0xB1, 18, 88]), Stop]);
        let mut backend = FakeBackend::new(steps);
        let stats = backend
            .run(&BridgeConfig {
                serial_selector: "COM11".into(),
                startup_grace: Duration::from_millis(10),
                ..virtual_config()
            })
            .unwrap();
        assert_eq!(
            backend.delays.iter().sum::<Duration>(),
            Duration::from_millis(35_250)
        );
        assert_eq!(stats.sessions, 12);
        assert_eq!(stats.reconnects, 11);
        assert_eq!(stats.startup_discarded_bytes, 4);
        assert_eq!(stats.forwarded_messages, 2);
        assert_eq!(stats.output_errors, 0);
        let output = backend.script.output.borrow();
        assert_eq!(output.len(), 1);
        assert_eq!(output[0], [[0xB1, 7, 64], [0xB1, 18, 88]]);
    }

    #[test]
    fn no_probes_on_cold_start_broad_selectors_busy_or_midi_failure() {
        let expected = [250, 500, 1000, 2000, 4000, 5000].map(Duration::from_millis);
        let mut cold =
            FakeBackend::new([Missing, Missing, Missing, Missing, Missing, Missing, Stop]);
        cold.run(&com11()).unwrap();
        assert_eq!(cold.delays, expected);
        for name in ["auto", "m11"] {
            let mut b =
                FakeBackend::new([Unplug, Missing, Missing, Missing, Missing, Missing, Stop]);
            b.run(&BridgeConfig {
                serial_selector: name.into(),
                ..config()
            })
            .unwrap();
            assert_eq!(b.delays, expected);
        }
        let mut b = FakeBackend::new([
            Unplug,
            SerialBusy,
            SerialBusy,
            MidiMissing,
            ProbeError,
            SerialBusy,
            Stop,
        ]);
        b.run(&com11()).unwrap();
        assert_eq!(b.delays, expected);
    }

    #[test]
    fn only_a_missing_serial_address_can_trigger_inventory_checks() {
        let midi = PortSelectionError::NotFound {
            kind: "MIDI output",
            query: "COM11".into(),
            available: vec![],
        };
        let ambiguous = PortSelectionError::Ambiguous {
            kind: "serial port",
            query: "COM11".into(),
            matches: vec!["COM11".into(), "com11".into()],
        };
        for error in [midi, ambiguous] {
            assert_eq!(missing_serial_port(&error.into()), None);
        }
    }

    #[test]
    fn early_wake_rechecks_address_and_a_busy_driver_keeps_backoff() {
        let mut b = FakeBackend::new([
            Unplug, Missing, Missing, Visible, Missing, Visible, SerialBusy, Stop,
        ]);
        let stats = b.run(&com11()).unwrap();
        assert_eq!(
            b.delays,
            [250, 500, 500, 500, 4000].map(Duration::from_millis)
        );
        assert_eq!(stats.reconnects, 5);
        // Only the initial connection and the busy open reached MIDI setup.
        assert_eq!(b.script.output.borrow().len(), 2);
    }

    #[test]
    fn stop_during_a_probe_wait_cancels_the_pending_retry() {
        let mut b = FakeBackend::new([Unplug, Missing, Missing, Stop]);
        let stats = b.run(&com11()).unwrap();
        assert_eq!(b.delays, [250, 500, 500].map(Duration::from_millis));
        assert_eq!(stats.sessions, 3);
        assert_eq!(b.script.output.borrow().len(), 1);
    }

    #[test]
    fn probe_failure_falls_back_to_the_original_deadline() {
        let mut b = FakeBackend::new([Unplug, Missing, Missing, ProbeError, Stop]);
        let stats = b.run(&com11()).unwrap();
        assert_eq!(b.delays, [250, 500, 500, 500].map(Duration::from_millis));
        assert_eq!(stats.reconnects, 3);
    }

    #[test]
    fn long_absence_reverts_to_regular_checks_without_extra_sessions() {
        let mut b = FakeBackend::new(
            [Unplug]
                .into_iter()
                .chain((0..122).map(|_| Missing))
                .chain([Stop]),
        );
        let stats = b.run(&com11()).unwrap();
        assert_eq!(b.delays[0], Duration::from_millis(250));
        assert!(
            b.delays[1..120]
                .iter()
                .all(|d| *d == Duration::from_millis(500))
        );
        assert_eq!(
            b.delays[120..],
            [3000, 5000, 5000].map(Duration::from_millis)
        );
        assert_eq!(stats.reconnects, 18);
        assert_eq!(b.script.output.borrow().len(), 1);
    }
}

#[test]
fn cli_keeps_the_first_opened_midi_name_until_the_run_ends() {
    let mut backend = NativeBackend::new(PortMatch::Selector);
    let request = MidiTarget::Existing("loopMIDI Port".into());
    let mut connect = |ports: &[&str]| {
        let names: Vec<String> = ports.iter().map(ToString::to_string).collect();
        backend.connect_target(&request, |target, mode| {
            let MidiTarget::Existing(name) = target else {
                panic!()
            };
            let i = select_output(&names, name, mode)?;
            Ok((i, names[i].clone()))
        })
    };
    assert!(connect(&[]).is_err());
    assert_eq!(connect(&["loopMIDI Port", "loopMIDI Port 1"]).unwrap().0, 0);
    assert!(connect(&["loopMIDI Port 1"]).is_err());
    assert!(connect(&["loopMIDI Port", "loopMIDI Port"]).is_err());
    assert_eq!(connect(&["loopMIDI Port 1", "loopMIDI Port"]).unwrap().0, 1);
}

#[test]
fn cli_shorthand_pins_the_resolved_name_only_after_success() {
    let mut backend = NativeBackend::new(PortMatch::Selector);
    let request = MidiTarget::Existing("left".into());
    assert!(
        backend
            .connect_target::<()>(&request, |_, _| bail!("busy"))
            .is_err()
    );
    backend
        .connect_target(&request, |_, mode| {
            assert!(matches!(mode, PortMatch::Selector));
            Ok(((), "Left controller".to_owned()))
        })
        .unwrap();
    backend
        .connect_target(&request, |target, mode| {
            assert!(matches!(mode, PortMatch::Exact));
            assert!(matches!(target, MidiTarget::Existing(name) if name == "Left controller"));
            Ok(((), "Left controller".to_owned()))
        })
        .unwrap();
}

#[test]
fn blank_selectors_cannot_bind_the_only_available_port() {
    for blank in ["", "  "] {
        let mut serial = config();
        serial.serial_selector = blank.to_owned();
        assert!(validate_config(&serial).is_err());
        let mut midi = config();
        midi.midi_output_selector = MidiTarget::Existing(blank.to_owned());
        assert!(validate_config(&midi).is_err());
    }
}
