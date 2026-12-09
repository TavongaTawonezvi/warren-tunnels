use std::io;
use std::process::{Command, ExitStatus};

use crate::config::{self, Step};

pub struct Outcome {
    pub status: ExitStatus,
    pub output: String,
}

pub fn run(step: &Step) -> io::Result<Outcome> {
    let result = Command::new("bash")
        .arg("-c")
        .arg(format!("exec 2>&1\n{}", step.command))
        .envs(config::SCRIPT_ENV)
        .output()?;

    Ok(Outcome {
        status: result.status,
        output: String::from_utf8_lossy(&result.stdout).into_owned(),
    })
}
