use std::io;
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};

use crate::config::{self, Tunnel};
use crate::process;

const SCRIPT: &str = include_str!("../scripts/db-tunnel.sh");

pub fn open(tunnel: &Tunnel) -> io::Result<Child> {
    process::spawn(
        Command::new("sh")
            .arg("-c")
            .arg(format!("exec 2>&1\n{SCRIPT}"))
            .arg("db-tunnel")
            .arg(tunnel.rds_id)
            .arg(tunnel.port.to_string())
            .envs(config::SCRIPT_ENV)
            .stdin(Stdio::null())
            .stdout(Stdio::piped()),
    )
}

pub fn close(child: &mut Child) -> io::Result<()> {
    if child.try_wait()?.is_none() {
        process::stop_group(child.id())?;
    }
    process::wait(child)?;
    Ok(())
}

pub fn port_in_use(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_err()
}
