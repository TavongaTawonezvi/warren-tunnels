mod config;
mod startup;
mod tunnel;

use std::env;
use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    match args.as_slice() {
        [] => {
            list();
            ExitCode::SUCCESS
        }
        ["start"] => start(),
        ["open", rds_id] => open(rds_id),
        _ => {
            eprintln!("usage: warren-tunnels [start | open <rds-id>]");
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

        let outcome = match startup::run(step) {
            Ok(outcome) => outcome,
            Err(e) => {
                println!("✗ {}: could not run: {e}", step.name);
                return ExitCode::FAILURE;
            }
        };
        for line in outcome.output.lines() {
            println!("    {line}");
        }

        if outcome.status.success() {
            println!("✓ {}", step.name);
        } else {
            println!("✗ {} ({})", step.name, outcome.status);
            for skipped in &config::STARTUP[i + 1..] {
                println!("- {} (skipped)", skipped.name);
            }
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn open(rds_id: &str) -> ExitCode {
    let Some(tunnel) = config::TUNNELS.iter().find(|t| t.rds_id == rds_id) else {
        eprintln!("no tunnel called {rds_id}");
        return ExitCode::FAILURE;
    };

    let mut child = match tunnel::open(tunnel) {
        Ok(child) => child,
        Err(e) => {
            eprintln!("could not start the tunnel: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("Opening {} on 127.0.0.1:{} (pid {}). Press Enter to close it.", tunnel.rds_id, tunnel.port, child.id());

    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);

    if let Ok(Some(status)) = child.try_wait() {
        eprintln!("{} had already stopped: {status}", tunnel.rds_id);
        return ExitCode::FAILURE;
    }
    if let Err(e) = tunnel::close(&mut child) {
        eprintln!("could not close the tunnel: {e}");
        return ExitCode::FAILURE;
    }
    println!("Closed {}", tunnel.rds_id);
    ExitCode::SUCCESS
}
