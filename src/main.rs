mod config;

fn main() {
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
