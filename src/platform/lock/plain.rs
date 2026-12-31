use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Stdio;

use super::{Begun, Stream};
use crate::bounds::Bounds;
use crate::platform::shell;

const GENTLE: i32 = 5;

pub struct Hold {
    group: u32,
}

impl Hold {
    pub fn end(&self, now: bool) {
        let signal = if now { libc::SIGKILL } else { libc::SIGTERM };
        unsafe {
            libc::kill(-(self.group as i32), signal);
        }
    }

    pub fn memory(&self) -> u64 {
        crate::platform::weight::of_group(self.group)
    }
}

pub fn begin(command: &str, folder: Option<&Path>, bounds: &Bounds) -> Result<Begun, String> {
    let shell = shell::shell(command);
    #[cfg(target_os = "macos")]
    let shell = super::macos::locked(shell, &bounds.lock);
    #[cfg(not(target_os = "macos"))]
    let _ = &bounds.lock;
    let mut process = shell;
    if let Some(folder) = folder {
        process.current_dir(folder);
    }
    let mut child = process
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("The command could not start: {e}"))?;
    let group = child.id();
    unsafe {
        libc::setpriority(libc::PRIO_PGRP, group, GENTLE);
    }
    let out = child.stdout.take().map(|stream| Box::new(stream) as Stream);
    let err = child.stderr.take().map(|stream| Box::new(stream) as Stream);
    Ok(Begun { streams: [out, err], hold: Hold { group }, end: Box::new(move || child.wait()) })
}
