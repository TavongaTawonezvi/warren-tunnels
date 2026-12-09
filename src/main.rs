mod app;
mod config;
mod process;
mod startup;
mod tunnel;

use std::env;
use std::io;
use std::process::ExitCode;
use std::thread;

use eframe::egui;

fn main() -> ExitCode {
    let handler = ctrlc::set_handler(|| {
        eprintln!("Stopping tunnels and steps");
        process::stop_all();
        std::process::exit(1);
    });
    if let Err(e) = handler {
        eprintln!("could not install the signal handler: {e}");
        return ExitCode::FAILURE;
    }

    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    match args.as_slice() {
        [] => gui(),
        ["list"] => {
            list();
            ExitCode::SUCCESS
        }
        ["start"] => start(),
        ["open", rds_id] => open(rds_id),
        _ => {
            eprintln!("usage: warren-tunnels [list | start | open <rds-id>]");
            ExitCode::FAILURE
        }
    }
}

fn gui() -> ExitCode {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([520.0, 480.0])
            .with_app_id("warren-tunnels"),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Warren Tunnels",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(&cc.egui_ctx)))),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("could not open the window: {e}");
            ExitCode::FAILURE
        }
    }
}

fn list() {
    println!("Profile: {}", config::AWS_PROFILE);

    println!("\nStartup steps:");
    for step in config::STARTUP {
        println!("  {:<15} {}", step.name, step.command);
    }

    println!("\nTunnels:");
    for tunnel in config::TUNNELS {
        println!("  {:<15} {:<5} {:?}", tunnel.rds_id, tunnel.port, tunnel.env);
    }
}

fn start() -> ExitCode {
    for (i, step) in config::STARTUP.iter().enumerate() {
        println!("… {}", step.name);

        let status = match startup::run(step, |line| println!("    {line}")) {
            Ok(status) => status,
            Err(e) => {
                println!("✗ {}: could not run: {e}", step.name);
                return ExitCode::FAILURE;
            }
        };

        if status.success() {
            println!("✓ {}", step.name);
        } else {
            println!("✗ {} ({status})", step.name);
            for skipped in &config::STARTUP[i + 1..] {
                println!("- {} (skipped)", skipped.name);
            }
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn open(rds_id: &str) -> ExitCode {
    let Some(target) = config::TUNNELS.iter().find(|t| t.rds_id == rds_id) else {
        eprintln!("no tunnel called {rds_id}");
        return ExitCode::FAILURE;
    };
    if tunnel::port_in_use(target.port) {
        eprintln!("port {} is already in use", target.port);
        return ExitCode::FAILURE;
    }

    let mut child = match tunnel::open(target) {
        Ok(child) => child,
        Err(e) => {
            eprintln!("could not start the tunnel: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("Opening {} on 127.0.0.1:{} (pid {}). Press Enter or Ctrl-C to close it.", target.rds_id, target.port, child.id());

    let stdout = child.stdout.take().expect("stdout is piped");
    let printer = thread::spawn(move || process::for_each_line(stdout, |line| println!("    {line}")));

    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);

    if let Ok(Some(status)) = child.try_wait() {
        eprintln!("{} had already stopped: {status}", target.rds_id);
        return ExitCode::FAILURE;
    }
    if let Err(e) = tunnel::close(&mut child) {
        eprintln!("could not close the tunnel: {e}");
        return ExitCode::FAILURE;
    }
    let _ = printer.join();
    println!("Closed {}", target.rds_id);
    ExitCode::SUCCESS
}
