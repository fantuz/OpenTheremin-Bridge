use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use anyhow::{Result, anyhow, ensure};
use eframe::egui;
use opentheremin_bridge::runtime::MonitorMode;

use super::worker::{Event, Worker};

const POLL_INTERVAL: Duration = Duration::from_millis(75);
const MONITOR_LINES: usize = 120;

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Discovering,
    Connecting,
    Connected,
    Reconnecting,
    Stopping,
}

#[derive(Default)]
struct BridgeWindow {
    phase: Phase,
    worker: Option<Worker>,
    serial: Vec<(String, bool)>,
    midi: Vec<String>,
    serial_selection: Option<usize>,
    midi_selection: Option<usize>,
    monitor: MonitorMode,
    monitor_lines: VecDeque<String>,
    forwarded: u64,
    output_errors: u64,
    status: String,
    closing: bool,
    smoke: Option<Rc<Cell<bool>>>,
}

pub(super) fn run(smoke: bool) -> Result<()> {
    let completion = smoke.then(|| Rc::new(Cell::new(false)));
    let app_completion = completion.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OpenTheremin Bridge")
            .with_inner_size([510.0, 470.0])
            .with_min_inner_size([400.0, 424.0]),
        ..Default::default()
    };
    eframe::run_native(
        "io.github.fantuz.OpenThereminBridge",
        options,
        Box::new(move |creation| {
            creation.egui_ctx.style_mut(|style| {
                style.spacing.item_spacing = egui::vec2(8.0, 8.0);
                style.spacing.interact_size.y = 30.0;
                style
                    .text_styles
                    .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Heading, egui::FontId::proportional(26.0));
            });
            let mut app = BridgeWindow {
                smoke: app_completion,
                ..BridgeWindow::default()
            };
            app.discover();
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| anyhow!("Could not open the Bridge window: {error}"))?;
    ensure!(
        completion.is_none_or(|complete| complete.get()),
        "Bridge window closed before port discovery finished"
    );
    Ok(())
}

impl BridgeWindow {
    fn discover(&mut self) {
        self.launch(Worker::discover(), Phase::Discovering);
    }

    fn launch(&mut self, worker: Result<Worker>, phase: Phase) {
        self.status.clear();
        match worker {
            Ok(worker) => {
                self.worker = Some(worker);
                self.phase = phase;
            }
            Err(error) => {
                self.status = format!("{error:#}");
                self.closing = self.smoke.is_some();
            }
        }
    }

    fn start(&mut self) {
        let (Some(serial), Some(midi)) = (self.serial_selection, self.midi_selection) else {
            return;
        };
        self.forwarded = 0;
        self.output_errors = 0;
        self.monitor_lines.clear();
        let worker = Worker::start(&self.serial[serial].0, &self.midi[midi], self.monitor);
        self.launch(worker, Phase::Connecting);
    }

    fn stop(&mut self) {
        if let Some(worker) = &mut self.worker {
            worker.stop();
            self.phase = Phase::Stopping;
            self.status.clear();
        }
    }

    fn poll(&mut self) {
        let events = self.worker.as_mut().map(Worker::poll).unwrap_or_default();
        for event in events {
            match event {
                Event::Ports { serial, midi } => self.set_ports(serial, midi),
                Event::Connected if self.phase != Phase::Stopping => {
                    self.phase = Phase::Connected;
                    self.status.clear();
                }
                Event::SerialPorts(_) | Event::Connecting | Event::Connected => {}
                Event::Stats {
                    forwarded,
                    output_errors,
                } => {
                    self.forwarded = forwarded;
                    self.output_errors = output_errors;
                }
                Event::Monitor(line) => {
                    if self.monitor_lines.len() == MONITOR_LINES {
                        self.monitor_lines.pop_front();
                    }
                    self.monitor_lines.push_back(line);
                }
                Event::Status(status) => {
                    self.status = status;
                    if matches!(self.phase, Phase::Connecting | Phase::Connected) {
                        self.phase = Phase::Reconnecting;
                    }
                }
                Event::Finished => {
                    if let Some(complete) = &self.smoke {
                        complete.set(self.phase == Phase::Discovering);
                        self.closing = true;
                    }
                    self.worker = None;
                    self.phase = Phase::Idle;
                    break;
                }
            }
        }
    }

    fn set_ports(&mut self, serial: Vec<(String, bool)>, midi: Vec<String>) {
        self.serial_selection = self
            .serial_selection
            .and_then(|index| self.serial.get(index))
            .and_then(|(name, _)| serial.iter().position(|(candidate, _)| candidate == name))
            .or_else(|| {
                let mut candidates = serial
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, candidate))| *candidate);
                let (index, _) = candidates.next()?;
                candidates.next().is_none().then_some(index)
            });
        self.midi_selection = self
            .midi_selection
            .and_then(|index| self.midi.get(index))
            .and_then(|name| midi.iter().position(|candidate| candidate == name));
        self.serial = serial;
        self.midi = midi;
    }

    fn status(&self) -> (&'static str, &str) {
        let (status, detail) = match self.phase {
            Phase::Discovering => ("Finding ports…", ""),
            Phase::Connecting => ("Connecting…", ""),
            Phase::Connected => ("Connected", "Move a hand near either antenna to send MIDI."),
            Phase::Reconnecting => ("Reconnecting…", ""),
            Phase::Stopping => ("Stopping…", ""),
            Phase::Idle if !self.status.is_empty() => ("Stopped", ""),
            Phase::Idle if self.serial.is_empty() => (
                "No serial input found",
                "Connect the Theremin by USB, then select Refresh ports.",
            ),
            Phase::Idle if self.midi.is_empty() => ("No MIDI output found", midi_hint()),
            Phase::Idle if self.serial_selection.is_none() => (
                "Select a serial input",
                "Choose the USB serial device assigned to your Theremin.",
            ),
            Phase::Idle if self.midi_selection.is_none() => (
                "Select a MIDI output",
                "Choose the destination your receiving app uses as its MIDI input.",
            ),
            Phase::Idle => ("Ready", ""),
        };
        let detail = if self.status.is_empty() {
            detail
        } else {
            &self.status
        };
        (status, detail)
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("USB MIDI routing");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new("31,250 baud").monospace().weak());
            });
        });
        ui.add_space(4.0);
        let idle = self.phase == Phase::Idle;
        ui.add_enabled_ui(idle && !self.serial.is_empty(), |ui| {
            select_port(
                ui,
                "Theremin serial input",
                self.serial.len(),
                &mut self.serial_selection,
                |index| {
                    let (name, candidate) = &self.serial[index];
                    if *candidate {
                        format!("{name} (OpenTheremin candidate)")
                    } else {
                        name.clone()
                    }
                },
            );
        });
        ui.add_enabled_ui(idle && !self.midi.is_empty(), |ui| {
            select_port(
                ui,
                "MIDI output destination",
                self.midi.len(),
                &mut self.midi_selection,
                |index| self.midi[index].clone(),
            );
        });
        let previous_mode = self.monitor;
        select_monitor(ui, idle, &mut self.monitor);
        if self.monitor != previous_mode {
            self.monitor_lines.clear();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(idle, egui::Button::new("Refresh ports"))
                .clicked()
            {
                self.discover();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (label, enabled) = if matches!(self.phase, Phase::Idle | Phase::Discovering) {
                    (
                        "Start bridge",
                        idle && self.serial_selection.is_some() && self.midi_selection.is_some(),
                    )
                } else {
                    ("Stop bridge", self.phase != Phase::Stopping)
                };
                if ui
                    .add_enabled(
                        enabled,
                        egui::Button::new(label).min_size(egui::vec2(106.0, 30.0)),
                    )
                    .clicked()
                {
                    if idle {
                        self.start();
                    } else {
                        self.stop();
                    }
                }
            });
        });
        ui.add_space(4.0);
        ui.separator();
        let (status, detail) = self.status();
        ui.horizontal_wrapped(|ui| {
            ui.strong(status);
            ui.label(
                egui::RichText::new(format!(
                    "{} sent  ·  {} errors",
                    self.forwarded, self.output_errors
                ))
                .monospace()
                .weak(),
            );
        });
        if !detail.is_empty() {
            ui.add(egui::Label::new(detail).wrap().selectable(true));
        }
        self.draw_monitor(ui);
    }

    fn draw_monitor(&self, ui: &mut egui::Ui) {
        if self.monitor == MonitorMode::Off {
            return;
        }
        ui.separator();
        if self.monitor_lines.is_empty() {
            ui.weak(if self.phase == Phase::Idle {
                "Start the bridge to display messages."
            } else {
                "Waiting for MIDI data…"
            });
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("monitor output")
            .max_height(108.0)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in &self.monitor_lines {
                    ui.add(
                        egui::Label::new(egui::RichText::new(line).monospace())
                            .wrap()
                            .selectable(true),
                    );
                }
            });
    }
}

impl eframe::App for BridgeWindow {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        if context.input(|input| input.viewport().close_requested())
            && self.worker.is_some()
            && self.phase != Phase::Discovering
        {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.closing = true;
            if self.phase != Phase::Stopping {
                self.stop();
            }
        }

        self.poll();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .inner_margin(22)
                    .fill(context.style().visuals.panel_fill),
            )
            .show(context, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.draw(ui));
            });
        if self.closing && self.worker.is_none() {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.worker.is_some() {
            context.request_repaint_after(POLL_INTERVAL);
        }
    }
}

fn select_monitor(ui: &mut egui::Ui, enabled: bool, mode: &mut MonitorMode) {
    ui.horizontal(|ui| {
        let label = ui.strong("Monitor");
        ui.add_enabled_ui(enabled, |ui| {
            let selected = match mode {
                MonitorMode::Off => "Off",
                MonitorMode::Decoded => "Decoded",
                MonitorMode::Hex => "Hex",
            };
            egui::ComboBox::from_id_salt("monitor mode")
                .width(104.0)
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    ui.selectable_value(mode, MonitorMode::Off, "Off");
                    ui.selectable_value(mode, MonitorMode::Decoded, "Decoded");
                    ui.selectable_value(mode, MonitorMode::Hex, "Hex");
                })
                .response
                .labelled_by(label.id)
                .on_disabled_hover_text("Stop the bridge to change the monitor mode.");
        });
    });
}

fn select_port(
    ui: &mut egui::Ui,
    label: &str,
    count: usize,
    selection: &mut Option<usize>,
    name: impl Fn(usize) -> String,
) {
    let heading = ui.strong(label);
    egui::ComboBox::from_id_salt(label)
        .width(ui.available_width())
        .selected_text(selection.map_or_else(|| "Choose a port".to_owned(), &name))
        .truncate()
        .show_ui(ui, |ui| {
            for index in 0..count {
                ui.selectable_value(selection, Some(index), name(index));
            }
        })
        .response
        .labelled_by(heading.id);
}

fn midi_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "Audio MIDI Setup → Window → Show MIDI Studio → IAC Driver. Check “Device is online”, add a bus if needed, click Apply, then Refresh ports."
    } else {
        "Start an ALSA Sequencer receiver or connect a MIDI device, then refresh ports."
    }
}
