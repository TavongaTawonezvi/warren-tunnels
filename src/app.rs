use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Color32};

use crate::config::{self, Env};
use crate::startup;

#[derive(Clone, PartialEq)]
enum StepState {
    Waiting,
    Running,
    Passed,
    Failed(String),
    Skipped,
}

enum Event {
    Step(usize, StepState),
    Log(String),
    Done,
}

pub struct App {
    steps: Vec<StepState>,
    busy: bool,
    log: Vec<String>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = App {
            steps: vec![StepState::Waiting; config::STARTUP.len()],
            busy: false,
            log: Vec::new(),
            tx,
            rx,
        };
        app.run_steps(ctx);
        app
    }

    fn run_steps(&mut self, ctx: &egui::Context) {
        self.steps.fill(StepState::Waiting);
        self.busy = true;

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let send = |event: Event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            };

            for (i, step) in config::STARTUP.iter().enumerate() {
                send(Event::Step(i, StepState::Running));
                let result = startup::run(step, |line| {
                    send(Event::Log(format!("[{}] {line}", step.name)));
                });
                let state = match result {
                    Ok(status) if status.success() => StepState::Passed,
                    Ok(status) => StepState::Failed(status.to_string()),
                    Err(e) => StepState::Failed(e.to_string()),
                };
                let failed = state != StepState::Passed;
                send(Event::Step(i, state));

                if failed {
                    for rest in i + 1..config::STARTUP.len() {
                        send(Event::Step(rest, StepState::Skipped));
                    }
                    break;
                }
            }
            send(Event::Done);
        });
    }

    fn handle_events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Step(i, state) => self.steps[i] = state,
                Event::Log(line) => self.log.push(line),
                Event::Done => self.busy = false,
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.handle_events();

        egui::Panel::bottom("log")
            .resizable(true)
            .default_size(180.0)
            .show(ui, |ui| {
                ui.heading("Log");
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for line in &self.log {
                            ui.monospace(line);
                        }
                    });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Startup");
                if ui.add_enabled(!self.busy, egui::Button::new("Run again")).clicked() {
                    self.run_steps(ui.ctx());
                }
            });

            for (step, state) in config::STARTUP.iter().zip(&self.steps) {
                ui.horizontal(|ui| {
                    match state {
                        StepState::Waiting => ui.label("○"),
                        StepState::Running => ui.spinner(),
                        StepState::Passed => ui.colored_label(Color32::GREEN, "✔"),
                        StepState::Failed(_) => ui.colored_label(Color32::RED, "✖"),
                        StepState::Skipped => ui.weak("–"),
                    };
                    ui.label(step.name);
                    if let StepState::Failed(reason) = state {
                        ui.weak(reason);
                    }
                });
            }

            ui.separator();
            ui.heading("Tunnels");
            egui::Grid::new("tunnels")
                .striped(true)
                .num_columns(5)
                .show(ui, |ui| {
                    for tunnel in config::TUNNELS {
                        ui.label(tunnel.rds_id);
                        match tunnel.env {
                            Env::Prod => ui.colored_label(Color32::LIGHT_RED, "prod"),
                            Env::Test => ui.label("test"),
                        };
                        ui.label(tunnel.port.to_string());
                        ui.weak("Closed");
                        ui.add_enabled(false, egui::Button::new("Open"));
                        ui.end_row();
                    }
                });
        });
    }
}
