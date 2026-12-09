use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;

use crate::config::{self, Tunnel};

const SCRIPT: &str = include_str!("../scripts/db-tunnel.sh");

pub fn open(tunnel: &Tunnel) -> io::Result<Child> {
    Command::new("sh")
        .arg("-c")
        .arg(SCRIPT)
        .arg("db-tunnel")
        .arg(tunnel.rds_id)
        .arg(tunnel.port.to_string())
        .env("AWS_PROFILE", config::AWS_PROFILE)
        .env("AWS_REGION", config::REGION)
        .env("NAT_NAME", config::NAT_NAME)
        .process_group(0)
        .spawn()
}

pub fn close(child: &mut Child) -> io::Result<()> {
    if child.try_wait()?.is_some() {
        return Ok(());
    }
    killpg(Pid::from_raw(child.id() as i32), Signal::SIGTERM)?;
    child.wait()?;
    Ok(())
}
