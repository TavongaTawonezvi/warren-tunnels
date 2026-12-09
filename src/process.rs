use std::io::{self, BufRead, BufReader, Read};

use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;

pub fn for_each_line(reader: impl Read, mut on_line: impl FnMut(String)) -> io::Result<()> {
    for line in BufReader::new(reader).split(b'\n') {
        on_line(String::from_utf8_lossy(&line?).into_owned());
    }
    Ok(())
}

pub fn stop_group(pid: u32) -> io::Result<()> {
    killpg(Pid::from_raw(pid as i32), Signal::SIGTERM)?;
    Ok(())
}
