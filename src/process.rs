use std::io::{self, BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::Mutex;

use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;

static GROUPS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

pub fn spawn(command: &mut Command) -> io::Result<Child> {
    let child = command.process_group(0).spawn()?;
    GROUPS.lock().unwrap().push(child.id());
    Ok(child)
}

pub fn wait(child: &mut Child) -> io::Result<ExitStatus> {
    let status = child.wait();
    GROUPS.lock().unwrap().retain(|&pid| pid != child.id());
    status
}

pub fn stop_group(pid: u32) -> io::Result<()> {
    killpg(Pid::from_raw(pid as i32), Signal::SIGTERM)?;
    Ok(())
}

pub fn stop_all() {
    for &pid in GROUPS.lock().unwrap().iter() {
        let _ = stop_group(pid);
    }
}

pub fn for_each_line(reader: impl Read, mut on_line: impl FnMut(String)) -> io::Result<()> {
    for line in BufReader::new(reader).split(b'\n') {
        on_line(String::from_utf8_lossy(&line?).into_owned());
    }
    Ok(())
}
