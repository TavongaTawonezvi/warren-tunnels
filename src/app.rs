use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32};

use crate::config::{self, Env};
use crate::{process, startup, tunnel};

const LOG_LIMIT: usize = 2000;
const RETRY_DELAYS: [u64; 6] = [2, 4, 8, 16, 30, 60];
const STABLE_AFTER: Duration = Duration::from_secs(60);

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
    Retrying(String),
    Dropped(String),
    Failed(String),
}

struct Slot {
    state: TunnelState,
    wanted: bool,
    pid: Option<u32>,
    attempts: usize,
    retry_at: Option<Instant>,
    open_since: Option<Instant>,
}

impl Slot {
    fn new() -> Self {
        Slot {
            state: TunnelState::Closed,
            wanted: true,
            pid: None,
            attempts: 0,
            retry_at: None,
            open_since: None,
        }
    }
}

enum Event {
    Step(usize, StepState),
    StepsDone,
    TunnelExited(usize, String),
    SessionExpired(bool),
    Log(String),
}

pub struct App {
    steps: Vec<StepState>,
    busy: bool,
    login_needed: bool,
    checking_session: bool,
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
            login_needed: false,
            checking_session: false,
            tunnels: config::TUNNELS.iter().map(|_| Slot::new()).collect(),
            log: VecDeque::new(),
            tx,
            rx,
        };
        app.run_steps(ctx);
        app
    }

    fn sender(&self, ctx: &egui::Context) -> impl Fn(Event) + Send + 'static {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        move |event| {
            let _ = tx.send(event);
            ctx.request_repaint();
        }
    }

    fn ready(&self) -> bool {
        !self.busy && !self.login_needed && self.steps.iter().all(|s| *s == StepState::Passed)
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

        let send = self.sender(ctx);
        thread::spawn(move || {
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

    fn steps_done(&mut self) {
        self.busy = false;
        if self.steps.iter().all(|s| *s == StepState::Passed) {
            self.login_needed = false;
            for slot in &mut self.tunnels {
                slot.attempts = 0;
                slot.retry_at = None;
            }
        }
    }

    fn want(&mut self, i: usize) {
        let slot = &mut self.tunnels[i];
        slot.wanted = true;
        slot.attempts = 0;
        slot.retry_at = None;
    }

    fn close_tunnel(&mut self, i: usize) {
        let slot = &mut self.tunnels[i];
        slot.wanted = false;
        slot.attempts = 0;
        slot.retry_at = None;
        let Some(pid) = slot.pid else {
            slot.state = TunnelState::Closed;
            return;
        };
        match process::stop_group(pid) {
            Ok(()) => self.tunnels[i].state = TunnelState::Closing,
            Err(e) => self.log(format!("[{}] could not close: {e}", config::TUNNELS[i].rds_id)),
        }
    }

    fn open_tunnel(&mut self, i: usize, ctx: &egui::Context) {
        let target = &config::TUNNELS[i];
        if tunnel::port_in_use(target.port) {
            self.failed(i, TunnelState::Failed(format!("port {} in use", target.port)));
            return;
        }

        let mut child = match tunnel::open(target) {
            Ok(child) => child,
            Err(e) => {
                self.failed(i, TunnelState::Failed(e.to_string()));
                return;
            }
        };
        let slot = &mut self.tunnels[i];
        slot.state = TunnelState::Opening;
        slot.pid = Some(child.id());
        slot.retry_at = None;

        let stdout = child.stdout.take().expect("stdout is piped");
        let send = self.sender(ctx);
        thread::spawn(move || {
            let name = config::TUNNELS[i].rds_id;
            let _ = process::for_each_line(stdout, |line| {
                send(Event::Log(format!("[{name}] {line}")));
            });
            let status = match process::wait(&mut child) {
                Ok(status) => status.to_string(),
                Err(e) => e.to_string(),
            };
            send(Event::TunnelExited(i, status));
        });
    }

    fn failed(&mut self, i: usize, state: TunnelState) {
        let target = &config::TUNNELS[i];
        let slot = &mut self.tunnels[i];

        if target.env == Env::Prod {
            slot.wanted = false;
            slot.state = state;
            return;
        }

        let reason = match state {
            TunnelState::Dropped(why) | TunnelState::Failed(why) => why,
            _ => String::new(),
        };
        let delay = RETRY_DELAYS[slot.attempts.min(RETRY_DELAYS.len() - 1)];
        slot.attempts += 1;
        slot.retry_at = Some(Instant::now() + Duration::from_secs(delay));
        slot.state = TunnelState::Retrying(reason);
        self.log(format!("[{}] retrying in {delay}s", target.rds_id));
    }

    fn tunnel_exited(&mut self, i: usize, status: String, ctx: &egui::Context) {
        let name = config::TUNNELS[i].rds_id;
        let slot = &mut self.tunnels[i];
        let was = std::mem::replace(&mut slot.state, TunnelState::Closed);
        let stable = slot.open_since.take().is_some_and(|t| t.elapsed() >= STABLE_AFTER);
        slot.pid = None;

        if !slot.wanted {
            return;
        }
        if stable {
            slot.attempts = 0;
        }

        match was {
            TunnelState::Open => {
                self.log(format!("[{name}] dropped ({status})"));
                self.failed(i, TunnelState::Dropped(status));
            }
            TunnelState::Opening => {
                self.log(format!("[{name}] could not open ({status})"));
                self.check_session(ctx);
                self.failed(i, TunnelState::Failed(status));
            }
            _ => {}
        }
    }

    fn check_session(&mut self, ctx: &egui::Context) {
        if self.checking_session || self.login_needed {
            return;
        }
        self.checking_session = true;
        let send = self.sender(ctx);
        thread::spawn(move || send(Event::SessionExpired(startup::session_expired())));
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Step(i, state) => self.steps[i] = state,
                Event::StepsDone => self.steps_done(),
                Event::Log(line) => self.log(line),
                Event::TunnelExited(i, status) => self.tunnel_exited(i, status, ctx),
                Event::SessionExpired(expired) => {
                    self.checking_session = false;
                    if expired {
                        self.login_needed = true;
                        self.log("[app] AWS session has expired: log in to resume".to_string());
                    }
                }
            }
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let mut wake = Duration::MAX;

        for (slot, target) in self.tunnels.iter_mut().zip(config::TUNNELS) {
            match slot.state {
                TunnelState::Opening if tunnel::port_in_use(target.port) => {
                    slot.state = TunnelState::Open;
                    slot.open_since = Some(now);
                }
                TunnelState::Opening => wake = wake.min(Duration::from_millis(250)),
                TunnelState::Retrying(_) => wake = wake.min(Duration::from_secs(1)),
                _ => {}
            }
        }

        if self.ready() {
            for i in 0..self.tunnels.len() {
                let slot = &self.tunnels[i];
                if slot.wanted && slot.pid.is_none() && slot.retry_at.is_none_or(|t| t <= now) {
                    self.open_tunnel(i, ctx);
                }
            }
        }

        if wake < Duration::MAX {
            ctx.request_repaint_after(wake);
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
        ui.horizontal(|ui| {
            ui.heading("Tunnels");
            if ui.button("Open all").clicked() {
                for i in 0..self.tunnels.len() {
                    if !self.tunnels[i].wanted {
                        self.want(i);
                    }
                }
            }
            if ui.button("Close all").clicked() {
                for i in 0..self.tunnels.len() {
                    if self.tunnels[i].wanted {
                        self.close_tunnel(i);
                    }
                }
            }
        });

        if self.login_needed {
            ui.horizontal(|ui| {
                ui.colored_label(Color32::ORANGE, "AWS session expired. Reconnects are paused.");
                if ui.add_enabled(!self.busy, egui::Button::new("Log in")).clicked() {
                    self.run_steps(ui.ctx());
                }
            });
        }

        let now = Instant::now();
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

                    let slot = &self.tunnels[i];
                    match &slot.state {
                        TunnelState::Opening => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Opening");
                            });
                        }
                        TunnelState::Open => {
                            ui.colored_label(Color32::GREEN, "Open");
                        }
                        TunnelState::Closing => {
                            ui.weak("Closing");
                        }
                        TunnelState::Closed if !slot.wanted => {
                            ui.weak("Closed");
                        }
                        TunnelState::Closed if self.login_needed => {
                            ui.weak("Paused: log in");
                        }
                        TunnelState::Closed => {
                            ui.weak("Waiting for startup");
                        }
                        TunnelState::Retrying(why) => {
                            let text = match slot.retry_at {
                                _ if self.login_needed => format!("Paused: log in ({why})"),
                                Some(at) => {
                                    let secs = at.saturating_duration_since(now).as_secs_f32().ceil();
                                    format!("Retry {} in {secs}s ({why})", slot.attempts)
                                }
                                None => format!("Retrying ({why})"),
                            };
                            ui.colored_label(Color32::ORANGE, text);
                        }
                        TunnelState::Dropped(why) => {
                            ui.colored_label(Color32::ORANGE, format!("Dropped ({why})"));
                        }
                        TunnelState::Failed(why) => {
                            ui.colored_label(Color32::RED, why);
                        }
                    }

                    let wanted = slot.wanted;
                    let closing = slot.state == TunnelState::Closing;
                    if wanted {
                        if ui.button("Close").clicked() {
                            self.close_tunnel(i);
                        }
                    } else if ui.add_enabled(!closing, egui::Button::new("Open")).clicked() {
                        self.want(i);
                    }
                    ui.end_row();
                }
            });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_events(&ctx);
        self.tick(&ctx);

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
        process::stop_all();
    }
}
