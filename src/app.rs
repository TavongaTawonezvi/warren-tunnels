use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Color32};

use crate::config::{self, Env};
use crate::{process, startup, tunnel};

const LOG_LIMIT: usize = 2000;

#[derive(Clone, PartialEq)]
enum StepState {
    Waiting,
    Running,
    Passed,
    Failed(String),
    Skipped,
}

#[derive(Clone, PartialEq)]
enum TunnelState {
    Closed,
    Opening,
    Open,
    Closing,
    Dropped(String),
    Failed(String),
}

struct Slot {
    state: TunnelState,
    pid: Option<u32>,
}

enum Event {
    Step(usize, StepState),
    StepsDone,
    TunnelExited(usize, String),
    Log(String),
}

pub struct App {
    steps: Vec<StepState>,
    busy: bool,
    tunnels: Vec<Slot>,
    log: VecDeque<String>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = App {
            steps: vec![StepState::Waiting; config::STARTUP.len()],
            busy: false,
            tunnels: config::TUNNELS
                .iter()
                .map(|_| Slot { state: TunnelState::Closed, pid: None })
                .collect(),
            log: VecDeque::new(),
            tx,
            rx,
        };
        app.run_steps(ctx);
        app
    }

    fn ready(&self) -> bool {
        !self.busy && self.steps.iter().all(|s| *s == StepState::Passed)
    }

    fn log(&mut self, line: String) {
        if self.log.len() == LOG_LIMIT {
            self.log.pop_front();
        }
        self.log.push_back(line);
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
            send(Event::StepsDone);
        });
    }

    fn open_tunnel(&mut self, i: usize, ctx: &egui::Context) {
        let target = &config::TUNNELS[i];
        if tunnel::port_in_use(target.port) {
            self.tunnels[i].state = TunnelState::Failed(format!("port {} in use", target.port));
            return;
        }

        let mut child = match tunnel::open(target) {
            Ok(child) => child,
            Err(e) => {
                self.tunnels[i].state = TunnelState::Failed(e.to_string());
                return;
            }
        };
        self.tunnels[i] = Slot { state: TunnelState::Opening, pid: Some(child.id()) };

        let stdout = child.stdout.take().expect("stdout is piped");
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let send = |event: Event| {
                let _ = tx.send(event);
                ctx.request_repaint();
            };
            let name = config::TUNNELS[i].rds_id;

            let _ = process::for_each_line(stdout, |line| {
                send(Event::Log(format!("[{name}] {line}")));
            });
            let status = match child.wait() {
                Ok(status) => status.to_string(),
                Err(e) => e.to_string(),
            };
            send(Event::TunnelExited(i, status));
        });
    }

    fn close_tunnel(&mut self, i: usize) {
        let Some(pid) = self.tunnels[i].pid else { return };
        match process::stop_group(pid) {
            Ok(()) => self.tunnels[i].state = TunnelState::Closing,
            Err(e) => self.log(format!("[{}] could not close: {e}", config::TUNNELS[i].rds_id)),
        }
    }

    fn handle_events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Step(i, state) => self.steps[i] = state,
                Event::StepsDone => self.busy = false,
                Event::Log(line) => self.log(line),
                Event::TunnelExited(i, status) => {
                    let slot = &mut self.tunnels[i];
                    slot.pid = None;
                    slot.state = match slot.state {
                        TunnelState::Closing => TunnelState::Closed,
                        TunnelState::Opening => TunnelState::Failed(status),
                        _ => TunnelState::Dropped(status),
                    };
                }
            }
        }
    }

    fn check_opening(&mut self, ctx: &egui::Context) {
        let mut waiting = false;
        for (slot, target) in self.tunnels.iter_mut().zip(config::TUNNELS) {
            if slot.state == TunnelState::Opening {
                if tunnel::port_in_use(target.port) {
                    slot.state = TunnelState::Open;
                } else {
                    waiting = true;
                }
            }
        }
        if waiting {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn startup_ui(&mut self, ui: &mut egui::Ui) {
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
    }

    fn tunnels_ui(&mut self, ui: &mut egui::Ui) {
        let ready = self.ready();

        ui.horizontal(|ui| {
            ui.heading("Tunnels");
            if ui.add_enabled(ready, egui::Button::new("Open all")).clicked() {
                for i in 0..self.tunnels.len() {
                    if self.tunnels[i].pid.is_none() {
                        self.open_tunnel(i, ui.ctx());
                    }
                }
            }
            if ui.button("Close all").clicked() {
                for i in 0..self.tunnels.len() {
                    self.close_tunnel(i);
                }
            }
        });
        if !ready {
            ui.weak("Tunnels can be opened once every startup step has passed.");
        }

        egui::Grid::new("tunnels")
            .striped(true)
            .num_columns(5)
            .show(ui, |ui| {
                for i in 0..self.tunnels.len() {
                    let target = &config::TUNNELS[i];
                    ui.label(target.rds_id);
                    match target.env {
                        Env::Prod => ui.colored_label(Color32::LIGHT_RED, "prod"),
                        Env::Test => ui.label("test"),
                    };
                    ui.label(target.port.to_string());

                    match &self.tunnels[i].state {
                        TunnelState::Closed => ui.weak("Closed"),
                        TunnelState::Opening => ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Opening");
                        }).response,
                        TunnelState::Open => ui.colored_label(Color32::GREEN, "Open"),
                        TunnelState::Closing => ui.weak("Closing"),
                        TunnelState::Dropped(why) => ui.colored_label(Color32::ORANGE, format!("Dropped ({why})")),
                        TunnelState::Failed(why) => ui.colored_label(Color32::RED, why),
                    };

                    match self.tunnels[i].state {
                        TunnelState::Opening | TunnelState::Open => {
                            if ui.button("Close").clicked() {
                                self.close_tunnel(i);
                            }
                        }
                        TunnelState::Closing => {
                            ui.add_enabled(false, egui::Button::new("Close"));
                        }
                        _ => {
                            if ui.add_enabled(ready, egui::Button::new("Open")).clicked() {
                                self.open_tunnel(i, ui.ctx());
                            }
                        }
                    }
                    ui.end_row();
                }
            });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.handle_events();
        self.check_opening(ui.ctx());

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
            self.startup_ui(ui);
            ui.separator();
            self.tunnels_ui(ui);
        });
    }

    fn on_exit(&mut self) {
        for slot in &self.tunnels {
            if let Some(pid) = slot.pid {
                let _ = process::stop_group(pid);
            }
        }
    }
}
