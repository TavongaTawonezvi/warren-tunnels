use std::io::{self, BufRead, BufReader};
use std::process::{Command, ExitStatus, Stdio};

use crate::config::{self, Step};

pub fn run(step: &Step, mut on_line: impl FnMut(String)) -> io::Result<ExitStatus> {
    let mut child = Command::new("bash")
        .arg("-c")
        .arg(format!("exec 2>&1\n{}", step.command))
        .envs(config::SCRIPT_ENV)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;

    let stdout = child.stdout.take().expect("stdout is piped");
    for line in BufReader::new(stdout).split(b'\n') {
        on_line(String::from_utf8_lossy(&line?).into_owned());
    }
    child.wait()
}
