use std::io;
use std::process::{Command, ExitStatus, Stdio};

use crate::config::{self, Step};
use crate::process;

pub fn run(step: &Step, on_line: impl FnMut(String)) -> io::Result<ExitStatus> {
    let mut child = process::spawn(
        Command::new("bash")
            .arg("-c")
            .arg(format!("exec 2>&1\n{}", step.command))
            .envs(config::SCRIPT_ENV)
            .stdin(Stdio::null())
            .stdout(Stdio::piped()),
    )?;

    let stdout = child.stdout.take().expect("stdout is piped");
    let read = process::for_each_line(stdout, on_line);
    let status = process::wait(&mut child)?;
    read?;
    Ok(status)
}
