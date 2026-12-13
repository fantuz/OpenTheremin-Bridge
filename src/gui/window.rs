use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::Result;
use native_windows_gui as nwg;
use opentheremin_bridge::runtime::{DEFAULT_VIRTUAL_PORT_NAME, MidiTarget, MonitorMode};

#[cfg(feature = "windows-midi-services")]
use super::worker::VirtualDiscovery;
use super::worker::{Event, Worker};

const WINDOW_WIDTH: u32 = 534;
const COMPACT_HEIGHT: u32 = 462;
const MONITOR_HEIGHT: u32 = 625;
const MONITOR_LINES: usize = 120;

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Discovering,
    Starting,
    Connected,
    Reconnecting,
    Stopping,
}

#[derive(Default)]
struct State {
    phase: Phase,
    worker: Option<Worker>,
    serial_ports: Vec<(String, bool)>,
    midi_targets: Vec<MidiTarget>,
    #[cfg(feature = "windows-midi-services")]
    virtual_discovery: VirtualDiscovery,
    close_requested: bool,
    stop_warning: Option<Instant>,
    has_detail: bool,
    monitor_lines: VecDeque<String>,
}

#[derive(Default)]
struct BridgeWindow {
    state: RefCell<State>,
    refresh: nwg::Button,
    start: nwg::Button,
    stop: nwg::Button,
    serial: nwg::ComboBox<String>,
    midi: nwg::ComboBox<String>,
    monitor: nwg::ComboBox<String>,
    heading: nwg::Label,
    baud: nwg::Label,
    serial_label: nwg::Label,
    midi_label: nwg::Label,
    monitor_label: nwg::Label,
    monitor_output: nwg::TextBox,
    status: nwg::Label,
    detail: nwg::Label,
    counters: nwg::Label,
    timer: nwg::AnimationTimer,
    window: nwg::Window,
    body_font: nwg::Font,
    heading_font: nwg::Font,
    strong_font: nwg::Font,
    monitor_font: nwg::Font,
    smoke: bool,
}

pub(super) fn run(smoke: bool) -> Result<()> {
    nwg::init()?;
    let window = Rc::new(BridgeWindow::build(smoke)?);
    let weak_window = Rc::downgrade(&window);
    let handler =
        nwg::full_bind_event_handler(&window.window.handle, move |event, data, handle| {
            if let Some(window) = weak_window.upgrade() {
                window.handle(event, &data, handle);
            }
        });

    window.discover();
    window.window.set_visible(true);
    nwg::dispatch_thread_events();
    let smoke_succeeded = !smoke || window.state.borrow().phase == Phase::Idle;
    nwg::unbind_event_handler(&handler);
    anyhow::ensure!(
        smoke_succeeded,
        "Bridge window closed before port discovery finished"
    );
    Ok(())
}

impl BridgeWindow {
    fn build(smoke: bool) -> Result<Self> {
        let mut ui = Self {
            smoke,
            ..Self::default()
        };
        nwg::Font::builder()
            .family("Segoe UI")
            .size(16)
            .build(&mut ui.body_font)?;
        nwg::Font::builder()
            .family("Segoe UI")
            .size(28)
            .weight(600)
            .build(&mut ui.heading_font)?;
        nwg::Font::builder()
            .family("Segoe UI")
            .size(16)
            .weight(600)
            .build(&mut ui.strong_font)?;
        nwg::Window::builder()
            .title(&format!(
                "OpenTheremin Bridge {}",
                opentheremin_bridge::BUILD_VERSION
            ))
            .size((534, 462))
            .center(true)
            .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::MINIMIZE_BOX)
            .build(&mut ui.window)?;

        let label = |text, x, y, width, height, font| {
            nwg::Label::builder()
                .text(text)
                .position((x, y))
                .size((width, height))
                .font(Some(font))
                .parent(&ui.window)
        };
        label("USB MIDI routing", 24, 24, 350, 38, &ui.heading_font).build(&mut ui.heading)?;
        label(
            "OpenTheremin serial  •  31,250 baud",
            24,
            66,
            474,
            25,
            &ui.body_font,
        )
        .build(&mut ui.baud)?;
        label("Theremin serial input", 24, 108, 474, 24, &ui.strong_font)
            .build(&mut ui.serial_label)?;
        label("MIDI output destination", 24, 181, 474, 24, &ui.strong_font)
            .build(&mut ui.midi_label)?;
        label("Monitor", 24, 258, 115, 24, &ui.strong_font).build(&mut ui.monitor_label)?;
        label("Stopped", 24, 353, 248, 24, &ui.strong_font).build(&mut ui.status)?;
        label("", 24, 379, 474, 44, &ui.body_font)
            .v_align(nwg::VTextAlign::Top)
            .build(&mut ui.detail)?;
        label("", 285, 353, 213, 24, &ui.body_font)
            .h_align(nwg::HTextAlign::Right)
            .build(&mut ui.counters)?;

        let combos = nwg::ComboBoxFlags::VISIBLE | nwg::ComboBoxFlags::TAB_STOP;
        nwg::ComboBox::builder()
            .position((24, 134))
            .size((474, 176))
            .font(Some(&ui.body_font))
            .flags(combos)
            .parent(&ui.window)
            .build(&mut ui.serial)?;
        nwg::ComboBox::builder()
            .position((24, 207))
            .size((474, 176))
            .font(Some(&ui.body_font))
            .flags(combos)
            .parent(&ui.window)
            .build(&mut ui.midi)?;
        ui.build_monitor()?;

        let button = |text, x, width| {
            nwg::Button::builder()
                .text(text)
                .position((x, 304))
                .size((width, 34))
                .font(Some(&ui.body_font))
                .flags(nwg::ButtonFlags::VISIBLE | nwg::ButtonFlags::TAB_STOP)
                .parent(&ui.window)
        };
        button("Refresh ports", 24, 130).build(&mut ui.refresh)?;
        button("Start bridge", 256, 116).build(&mut ui.start)?;
        button("Stop bridge", 382, 116).build(&mut ui.stop)?;

        nwg::AnimationTimer::builder()
            .interval(Duration::from_millis(100))
            .active(true)
            .parent(&ui.window)
            .build(&mut ui.timer)?;
        ui.update_controls();
        Ok(ui)
    }

    fn build_monitor(&mut self) -> Result<()> {
        nwg::Font::builder()
            .family("Consolas")
            .size(14)
            .build(&mut self.monitor_font)?;
        nwg::ComboBox::builder()
            .position((140, 255))
            .size((140, 108))
            .font(Some(&self.body_font))
            .flags(nwg::ComboBoxFlags::VISIBLE | nwg::ComboBoxFlags::TAB_STOP)
            .collection(["Off", "Decoded", "Hex"].map(str::to_owned).to_vec())
            .selected_index(Some(0))
            .parent(&self.window)
            .build(&mut self.monitor)?;
        nwg::TextBox::builder()
            .position((24, 429))
            .size((474, 146))
            .font(Some(&self.monitor_font))
            .flags(nwg::TextBoxFlags::VSCROLL | nwg::TextBoxFlags::TAB_STOP)
            .readonly(true)
            .parent(&self.window)
            .build(&mut self.monitor_output)?;
        Ok(())
    }

    fn handle(&self, event: nwg::Event, data: &nwg::EventData, handle: nwg::ControlHandle) {
        match event {
            nwg::Event::OnWindowClose if handle == self.window.handle => {
                // Keep the message loop responsive during a slow virtual
                // device shutdown. The timer completes the close on success.
                if let nwg::EventData::OnWindowClose(close) = data {
                    if self.state.borrow_mut().request_close() {
                        close.close(false);
                        self.stop();
                        return;
                    }
                }
                drop(self.state.borrow_mut().worker.take());
                nwg::stop_thread_dispatch();
            }
            nwg::Event::OnButtonClick if handle == self.refresh.handle => self.discover(),
            nwg::Event::OnButtonClick if handle == self.start.handle => self.start(),
            nwg::Event::OnButtonClick if handle == self.stop.handle => self.stop(),
            nwg::Event::OnTimerTick if handle == self.timer.handle => self.poll(),
            nwg::Event::OnComboxBoxSelection if handle == self.monitor.handle => {
                self.update_monitor_panel();
            }
            nwg::Event::OnComboxBoxSelection => {
                if self.state.borrow().phase == Phase::Idle {
                    self.show_selection_help();
                }
                self.update_controls();
            }
            _ => {}
        }
    }

    fn discover(&self) {
        if self.state.borrow().phase != Phase::Idle {
            return;
        }
        #[cfg(feature = "windows-midi-services")]
        {
            self.state.borrow_mut().virtual_discovery = VirtualDiscovery::start();
        }
        self.launch(Worker::discover(), Phase::Discovering, "Finding ports…");
    }

    fn start(&self) {
        let Some(serial) = self.selected_serial() else {
            return;
        };
        let Some(midi) = self.available_midi() else {
            return;
        };
        let mode = self.monitor_mode();
        self.clear_monitor();
        if mode != MonitorMode::Off {
            self.monitor_output.set_text("Waiting for MIDI…");
        }
        self.counters.set_text("");
        let worker = match midi {
            MidiTarget::Existing(name) => Worker::start(&serial, &name, mode),
            #[cfg(feature = "windows-midi-services")]
            MidiTarget::Virtual(name) => Worker::start_virtual(&serial, &name, mode),
            #[cfg(not(feature = "windows-midi-services"))]
            MidiTarget::Virtual(_) => return,
        };
        self.launch(worker, Phase::Starting, "Connecting…");
        if self.stop.enabled() {
            self.stop.set_focus();
        }
    }

    fn stop(&self) {
        let virtual_port = self.virtual_selected();
        let mut state = self.state.borrow_mut();
        if !matches!(
            state.phase,
            Phase::Starting | Phase::Connected | Phase::Reconnecting
        ) {
            return;
        }
        let Some(worker) = state.worker.as_mut() else {
            return;
        };
        worker.stop();
        state.phase = Phase::Stopping;
        state.has_detail = false;
        state.stop_warning = virtual_port.then(|| Instant::now() + Duration::from_secs(2));
        drop(state);
        self.status.set_text("Stopping…");
        self.detail.set_text("");
        self.update_controls();
    }

    fn launch(&self, worker: Result<Worker>, phase: Phase, label: &str) {
        match worker {
            Ok(worker) => {
                let mut state = self.state.borrow_mut();
                state.worker = Some(worker);
                state.phase = phase;
                state.has_detail = false;
                drop(state);
                self.status.set_text(label);
                self.detail.set_text("");
            }
            Err(error) => {
                self.status.set_text("Could not start");
                self.detail.set_text(&error.to_string());
                if self.smoke {
                    self.state.borrow_mut().phase = phase;
                    self.window.close();
                }
            }
        }
        self.update_controls();
    }

    fn poll(&self) {
        if self.state.borrow_mut().show_stop_warning(Instant::now()) {
            self.status.set_text("Waiting for Windows MIDI…");
            self.detail.set_text(
                "Closing the port and checking the MIDI service. This can take up to 12 seconds.",
            );
        }
        #[cfg(feature = "windows-midi-services")]
        {
            let changed = self.state.borrow_mut().virtual_discovery.poll();
            if changed && self.state.borrow().phase == Phase::Idle && self.virtual_selected() {
                self.show_selection_help();
                self.update_controls();
            }
        }
        let events = self
            .state
            .borrow_mut()
            .worker
            .as_mut()
            .map(Worker::poll)
            .unwrap_or_default();
        let mut monitor_updated = false;
        for event in events {
            match event {
                Event::SerialPorts(_) => {}
                Event::Ports { serial, midi } => self.set_ports(serial, midi),
                Event::Connecting => {
                    if self.state.borrow().phase == Phase::Reconnecting {
                        self.status.set_text("Reconnecting…");
                    }
                }
                Event::Connected => {
                    let mut state = self.state.borrow_mut();
                    if state.phase == Phase::Stopping {
                        continue;
                    }
                    state.phase = Phase::Connected;
                    state.has_detail = false;
                    drop(state);
                    self.status.set_text("Connected");
                    if self.virtual_selected() {
                        self.detail.set_text(&format!(
                            "Select {DEFAULT_VIRTUAL_PORT_NAME} as input.\r\nIf silent, reopen that input in your MIDI app."
                        ));
                    } else {
                        self.detail
                            .set_text("Move a hand near either antenna to send MIDI.");
                    }
                }
                Event::Stats {
                    forwarded,
                    output_errors,
                } => {
                    self.counters
                        .set_text(&format!("{forwarded} sent  •  {output_errors} errors"));
                }
                Event::Monitor(line) => {
                    let mut state = self.state.borrow_mut();
                    if state.monitor_lines.len() == MONITOR_LINES {
                        state.monitor_lines.pop_front();
                    }
                    state.monitor_lines.push_back(line);
                    monitor_updated = true;
                }
                Event::Status(detail) => {
                    let mut state = self.state.borrow_mut();
                    state.has_detail = true;
                    let is_running = matches!(
                        state.phase,
                        Phase::Starting | Phase::Connected | Phase::Reconnecting
                    );
                    if is_running {
                        state.phase = Phase::Reconnecting;
                    }
                    drop(state);
                    self.detail.set_text(&detail);
                    if is_running {
                        self.status.set_text("Reconnecting…");
                    }
                }
                Event::Finished => {
                    self.worker_finished();
                    break;
                }
            }
        }
        if monitor_updated {
            self.show_monitor_lines();
        }
    }

    fn monitor_mode(&self) -> MonitorMode {
        match self.monitor.selection() {
            Some(1) => MonitorMode::Decoded,
            Some(2) => MonitorMode::Hex,
            _ => MonitorMode::Off,
        }
    }

    fn clear_monitor(&self) {
        self.state.borrow_mut().monitor_lines.clear();
        self.monitor_output.clear();
    }

    fn update_monitor_panel(&self) {
        self.clear_monitor();
        let enabled = self.monitor_mode() != MonitorMode::Off;
        if enabled {
            self.monitor_output
                .set_text("Start the bridge to see MIDI.");
        }
        self.monitor_output.set_visible(enabled);
        self.window.set_size(
            WINDOW_WIDTH,
            if enabled {
                MONITOR_HEIGHT
            } else {
                COMPACT_HEIGHT
            },
        );
    }

    fn show_monitor_lines(&self) {
        let mut text = String::new();
        for line in &self.state.borrow().monitor_lines {
            let _ = writeln!(text, "{line}");
        }
        self.monitor_output.set_text_unix2dos(&text);
        self.monitor_output.scroll_lastline();
    }

    fn worker_finished(&self) {
        let was_virtual = self.virtual_selected();
        let mut state = self.state.borrow_mut();
        state.worker = None;
        let previous = state.phase;
        let has_detail = state.has_detail;
        let close = state.finish(was_virtual);
        drop(state);

        if close {
            self.window.close();
            return;
        }
        if previous == Phase::Discovering {
            if has_detail {
                self.status.set_text("Port scan ended");
            } else {
                self.show_selection_help();
            }
        } else {
            self.status.set_text(if has_detail {
                "Stopped with an error"
            } else {
                "Stopped"
            });
            if !has_detail {
                self.detail.set_text("");
            }
        }
        self.update_controls();
        if self.smoke {
            self.window.close();
        } else if self.start.enabled() {
            self.start.set_focus();
        } else if self.serial.enabled() && self.serial.selection().is_none() {
            self.serial.set_focus();
        } else if self.midi.enabled() && self.midi.selection().is_none() {
            self.midi.set_focus();
        } else {
            self.refresh.set_focus();
        }
    }

    fn set_ports(&self, serial: Vec<(String, bool)>, midi: Vec<String>) {
        let old_serial = self.selected_serial();
        let (targets, midi_selection) = midi_choices(midi, self.selected_midi().as_ref());
        let serial_selection = old_serial
            .and_then(|name| serial.iter().position(|(port, _)| *port == name))
            .or_else(|| unique_theremin(&serial));
        let midi_labels = targets
            .iter()
            .map(|target| match target {
                MidiTarget::Existing(name) => name.clone(),
                MidiTarget::Virtual(name) => format!("Create virtual port — {name}"),
            })
            .collect();
        let serial_labels = serial
            .iter()
            .map(|(name, candidate)| {
                if *candidate {
                    format!("{name}  (OpenTheremin candidate)")
                } else {
                    name.clone()
                }
            })
            .collect();
        let mut state = self.state.borrow_mut();
        state.serial_ports = serial;
        state.midi_targets = targets;
        drop(state);
        drop(self.serial.set_collection(serial_labels));
        self.serial.set_selection(serial_selection);
        drop(self.midi.set_collection(midi_labels));
        self.midi.set_selection(midi_selection);
    }

    fn selected_midi(&self) -> Option<MidiTarget> {
        let index = self.midi.selection()?;
        self.state.borrow().midi_targets.get(index).cloned()
    }

    fn available_midi(&self) -> Option<MidiTarget> {
        self.selected_midi()
            .filter(|target| self.state.borrow().route_available(target))
    }

    fn virtual_selected(&self) -> bool {
        matches!(self.selected_midi(), Some(MidiTarget::Virtual(_)))
    }

    fn selected_serial(&self) -> Option<String> {
        let index = self.serial.selection()?;
        self.state
            .borrow()
            .serial_ports
            .get(index)
            .map(|(name, _)| name.clone())
    }

    fn show_selection_help(&self) {
        #[cfg(feature = "windows-midi-services")]
        if self.virtual_selected() {
            match &self.state.borrow().virtual_discovery {
                VirtualDiscovery::Idle | VirtualDiscovery::Checking(_) => {
                    self.status.set_text("Checking Windows MIDI…");
                    self.detail
                        .set_text("You can still choose an existing MIDI output.");
                    return;
                }
                VirtualDiscovery::Unavailable(reason) => {
                    self.status.set_text("Virtual port unavailable");
                    self.detail.set_text(reason);
                    return;
                }
                VirtualDiscovery::Ready(status) => {
                    let action = if self.serial.len() == 0 {
                        "Connect the Theremin and select Refresh ports."
                    } else if self.serial.selection().is_none() {
                        "Choose your Theremin COM port."
                    } else {
                        "Start Bridge and wait for Connected."
                    };
                    self.status.set_text("Windows MIDI ready");
                    self.detail.set_text(&format!("{status}\r\n{action}"));
                    return;
                }
            }
        }
        if self.serial.len() == 0 {
            self.status.set_text("No serial input found");
            self.detail
                .set_text("Connect the Theremin by USB, then select Refresh ports.");
        } else if self.midi.len() == 0 {
            self.status.set_text("No MIDI output found");
            self.detail
                .set_text("Start loopMIDI, create a MIDI port, then select Refresh ports.");
        } else if self.serial.selection().is_none() {
            self.status.set_text("Select a serial input");
            self.detail
                .set_text("Choose the COM port assigned to your Theremin.");
        } else if self.midi.selection().is_none() {
            self.status.set_text("Select a MIDI output");
            #[cfg(feature = "windows-midi-services")]
            self.detail.set_text(
                "Create a virtual port with Windows MIDI Services or choose an existing output.",
            );
            #[cfg(not(feature = "windows-midi-services"))]
            self.detail
                .set_text("Select the destination. For MIDI-OX, use a loopMIDI port.");
        } else {
            self.status.set_text("Ready");
            self.detail
                .set_text("Start the bridge, then select the same MIDI port in your receiver.");
        }
    }

    fn update_controls(&self) {
        let phase = self.state.borrow().phase;
        let idle = phase == Phase::Idle;
        self.serial.set_enabled(idle && self.serial.len() > 0);
        self.midi.set_enabled(idle && self.midi.len() > 0);
        self.monitor.set_enabled(idle);
        self.refresh.set_enabled(idle);
        self.start
            .set_enabled(self.serial.selection().is_some() && self.available_midi().is_some());
        self.stop.set_enabled(matches!(
            phase,
            Phase::Starting | Phase::Connected | Phase::Reconnecting
        ));
    }
}

impl State {
    fn request_close(&mut self) -> bool {
        self.close_requested = !matches!(self.phase, Phase::Idle | Phase::Discovering);
        self.close_requested
    }

    fn show_stop_warning(&mut self, now: Instant) -> bool {
        if self.stop_warning.is_some_and(|warning| warning <= now) {
            self.stop_warning = None;
            return self.phase == Phase::Stopping && !self.has_detail;
        }
        false
    }

    fn finish(&mut self, virtual_port: bool) -> bool {
        // Successful shutdown already includes a service health check. On
        // failure invalidate the old probe and require an explicit refresh.
        #[cfg(feature = "windows-midi-services")]
        if virtual_port && self.phase != Phase::Discovering && self.has_detail {
            self.virtual_discovery = VirtualDiscovery::Unavailable(
                "Check Windows MIDI, then select Refresh ports before retrying.".into(),
            );
        }
        #[cfg(not(feature = "windows-midi-services"))]
        let _ = virtual_port;
        self.phase = Phase::Idle;
        self.stop_warning = None;
        std::mem::take(&mut self.close_requested) && !self.has_detail
    }

    fn route_available(&self, target: &MidiTarget) -> bool {
        if self.phase != Phase::Idle {
            return false;
        }
        match target {
            MidiTarget::Existing(_) => true,
            #[cfg(feature = "windows-midi-services")]
            MidiTarget::Virtual(_) => matches!(self.virtual_discovery, VirtualDiscovery::Ready(_)),
            #[cfg(not(feature = "windows-midi-services"))]
            MidiTarget::Virtual(_) => false,
        }
    }
}

fn midi_choices(
    names: Vec<String>,
    previous: Option<&MidiTarget>,
) -> (Vec<MidiTarget>, Option<usize>) {
    let mut targets: Vec<_> = names.into_iter().map(MidiTarget::Existing).collect();
    if cfg!(feature = "windows-midi-services") {
        targets.push(MidiTarget::Virtual(DEFAULT_VIRTUAL_PORT_NAME.to_owned()));
    }
    // Only an explicit selection can opt in to creating a port. Preserve that
    // choice on refresh, even if a real endpoint has the same display name.
    let selection = previous
        .and_then(|old| targets.iter().position(|target| target == old))
        .or_else(|| {
            ["loopMIDI Port", "Theremin OUT"]
                .into_iter()
                .find_map(|preferred| {
                    targets.iter().position(|target| {
                        matches!(target, MidiTarget::Existing(name) if name.eq_ignore_ascii_case(preferred))
                    })
                })
        });
    (targets, selection)
}

fn unique_theremin(ports: &[(String, bool)]) -> Option<usize> {
    let mut candidates = ports
        .iter()
        .enumerate()
        .filter(|(_, (_, candidate))| *candidate);
    let (index, _) = candidates.next()?;
    candidates.next().is_none().then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_waits_for_shutdown_and_preserves_failures() {
        let mut state = State::default();
        assert!(!state.request_close());
        state.phase = Phase::Connected;
        assert!(state.request_close());
        state.phase = Phase::Stopping;
        assert!(state.request_close());
        assert!(state.finish(false));
        assert!(!state.request_close());

        state.phase = Phase::Starting;
        assert!(state.request_close());
        state.has_detail = true;
        assert!(!state.finish(true));
        assert!(!state.request_close());
    }

    #[test]
    fn slow_stop_warning_is_once_only_and_never_hides_an_error() {
        let now = Instant::now();
        let warning = now + Duration::from_secs(2);
        let mut state = State {
            phase: Phase::Stopping,
            stop_warning: Some(warning),
            ..State::default()
        };
        assert!(!state.show_stop_warning(now));
        assert!(state.show_stop_warning(warning));
        assert!(!state.show_stop_warning(warning));
        state.stop_warning = Some(warning);
        state.has_detail = true;
        assert!(!state.show_stop_warning(warning));
    }

    #[test]
    fn existing_output_preferences_are_retained() {
        let outputs = vec!["Theremin OUT".into(), "LOOPMIDI PORT".into()];
        assert_eq!(midi_choices(outputs.clone(), None).1, Some(1));
        let selected = MidiTarget::Existing("Theremin OUT".into());
        assert_eq!(midi_choices(outputs, Some(&selected)).1, Some(0));
        assert!(State::default().route_available(&selected));
        assert_eq!(midi_choices(vec!["Other".into()], None).1, None);
        let (targets, selection) = midi_choices(vec![], None);
        assert_eq!(selection, None);
        assert_eq!(
            targets.len(),
            usize::from(cfg!(feature = "windows-midi-services"))
        );
    }

    #[cfg(feature = "windows-midi-services")]
    #[test]
    fn virtual_choice_is_explicit_and_independent_of_probe_and_display_names() {
        let virtual_port = MidiTarget::Virtual(DEFAULT_VIRTUAL_PORT_NAME.to_owned());
        let real_port = MidiTarget::Existing(DEFAULT_VIRTUAL_PORT_NAME.to_owned());
        let names = vec![DEFAULT_VIRTUAL_PORT_NAME.to_owned(), "loopMIDI Port".into()];
        assert_eq!(midi_choices(names.clone(), Some(&real_port)).1, Some(0));
        assert_eq!(midi_choices(names, Some(&virtual_port)).1, Some(2));
        let mut state = State::default();
        assert!(!state.route_available(&virtual_port));
        state.virtual_discovery = VirtualDiscovery::Unavailable("Missing runtime".into());
        assert!(!state.route_available(&virtual_port));
        assert!(state.route_available(&real_port));
        state.virtual_discovery = VirtualDiscovery::Ready("system".into());
        assert!(state.route_available(&virtual_port));

        state.phase = Phase::Discovering;
        state.finish(true);
        assert!(state.route_available(&virtual_port));
        for failed in [false, true] {
            state.virtual_discovery = VirtualDiscovery::Ready("app-local preview".into());
            state.phase = Phase::Stopping;
            state.has_detail = failed;
            state.finish(true);
            assert_eq!(state.route_available(&virtual_port), !failed);
            assert!(state.route_available(&real_port));
        }
    }
}
