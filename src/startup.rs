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

pub fn session_expired() -> bool {
    let Ok(mut child) = process::spawn(
        Command::new("aws")
            .args(["sts", "get-caller-identity"])
            .envs(config::SCRIPT_ENV)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped()),
    ) else {
        return false;
    };

    let mut errors = String::new();
    if let Some(stderr) = child.stderr.take() {
        let _ = process::for_each_line(stderr, |line| errors.push_str(&line.to_lowercase()));
    }
    let failed = !process::wait(&mut child).is_ok_and(|status| status.success());
    failed && (errors.contains("expired") || errors.contains("token"))
}
