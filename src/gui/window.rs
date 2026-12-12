use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::rc::Rc;
use std::time::Duration;

use anyhow::Result;
use native_windows_gui as nwg;
use opentheremin_bridge::runtime::MonitorMode;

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
    let handler = nwg::full_bind_event_handler(&window.window.handle, move |event, _, handle| {
        if let Some(window) = weak_window.upgrade() {
            window.handle(event, handle);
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
            .title("OpenTheremin Bridge")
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

    fn handle(&self, event: nwg::Event, handle: nwg::ControlHandle) {
        match event {
            nwg::Event::OnWindowClose if handle == self.window.handle => {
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
        self.launch(Worker::discover(), Phase::Discovering, "Finding ports…");
    }

    fn start(&self) {
        if self.state.borrow().phase != Phase::Idle {
            return;
        }
        let Some(serial) = self.selected_serial() else {
            return;
        };
        let Some(midi) = self.midi.selection_string() else {
            return;
        };
        let mode = self.monitor_mode();
        self.clear_monitor();
        if mode != MonitorMode::Off {
            self.monitor_output.set_text("Waiting for MIDI…");
        }
        self.counters.set_text("");
        self.launch(
            Worker::start(&serial, &midi, mode),
            Phase::Starting,
            "Connecting…",
        );
        if self.stop.enabled() {
            self.stop.set_focus();
        }
    }

    fn stop(&self) {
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
                    self.detail
                        .set_text("Move a hand near either antenna to send MIDI.");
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
        let mut state = self.state.borrow_mut();
        state.worker = None;
        let previous = state.phase;
        let has_detail = state.has_detail;
        state.phase = Phase::Idle;
        drop(state);

        if previous == Phase::Discovering {
            if has_detail {
                self.status.set_text("Port scan ended");
            } else {
                self.show_selection_help();
            }
        } else {
            self.status.set_text("Stopped");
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
        let old_midi = self.midi.selection_string();
        let serial_selection = old_serial
            .and_then(|name| serial.iter().position(|(port, _)| *port == name))
            .or_else(|| unique_theremin(&serial));
        let midi_selection = old_midi
            .and_then(|name| midi.iter().position(|port| *port == name))
            .or_else(|| {
                ["loopMIDI Port", "Theremin OUT"]
                    .into_iter()
                    .find_map(|name| midi.iter().position(|port| port.eq_ignore_ascii_case(name)))
            });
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
        self.state.borrow_mut().serial_ports = serial;
        drop(self.serial.set_collection(serial_labels));
        self.serial.set_selection(serial_selection);
        drop(self.midi.set_collection(midi));
        self.midi.set_selection(midi_selection);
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
        self.start.set_enabled(
            idle && self.serial.selection().is_some() && self.midi.selection().is_some(),
        );
        self.stop.set_enabled(matches!(
            phase,
            Phase::Starting | Phase::Connected | Phase::Reconnecting
        ));
    }
}

fn unique_theremin(ports: &[(String, bool)]) -> Option<usize> {
    let mut candidates = ports
        .iter()
        .enumerate()
        .filter(|(_, (_, candidate))| *candidate);
    let (index, _) = candidates.next()?;
    candidates.next().is_none().then_some(index)
}
