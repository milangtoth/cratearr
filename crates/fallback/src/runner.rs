//! Runs one external program without a shell, in its own process group, and
//! kills the whole group on cancel, timeout, stall or when the future is dropped.

use std::{ffi::OsString, path::PathBuf, process::Stdio, time::Duration};

use rustix::process::{Pid, Signal, kill_process_group};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    time::{Instant, sleep, sleep_until},
};
use tokio_util::sync::CancellationToken;

use crate::Error;

/// A single line may not grow beyond this (a whole `-J` answer is one line).
const MAX_LINE: usize = 64 * 1024 * 1024;
const STDERR_KEEP: usize = 40;
/// After the program exited, wait this long for a pipe that a stray child holds open.
const DRAIN: Duration = Duration::from_secs(2);

pub struct Spec {
    /// Shown in `Error::Missing`.
    pub name: &'static str,
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub envs: Vec<(&'static str, OsString)>,
    /// Longest the whole run may take.
    pub total: Duration,
    /// Longest without any output line.
    pub stall: Duration,
    /// Keep stdout (for `-J`); otherwise lines only go to the callback.
    pub collect: bool,
}

#[derive(Debug, Default)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
    /// The last lines of stderr.
    pub stderr: Vec<String>,
}

/// Kills the process group when dropped while armed.
struct Group(Option<Pid>);

impl Group {
    fn kill(&self) {
        if let Some(pid) = self.0 {
            let _ = kill_process_group(pid, Signal::KILL);
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.kill();
    }
}

pub async fn run(
    spec: Spec,
    cancel: &CancellationToken,
    mut on_line: impl FnMut(&str),
) -> Result<Output, Error> {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true);
    for (key, value) in &spec.envs {
        command.env(key, value);
    }
    // "Text file busy" happens when a script was written a moment ago and another
    // thread's fork still holds its file; it passes at once.
    let mut tries = 0;
    let mut child = loop {
        match command.spawn() {
            Ok(child) => break child,
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 5 => {
                tries += 1;
                sleep(Duration::from_millis(20)).await;
            }
            Err(error) => {
                return Err(match error.kind() {
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => {
                        Error::Missing(spec.name)
                    }
                    _ => Error::Io(error),
                });
            }
        }
    };
    // The child leads its own group, so the group id is its pid.
    let mut group = Group(child.id().and_then(|id| Pid::from_raw(id as i32)));

    let mut stdout = BufReader::new(child.stdout.take().expect("piped"));
    let mut stderr = BufReader::new(child.stderr.take().expect("piped"));
    let (mut out_buf, mut err_buf) = (Vec::new(), Vec::new());
    let (mut out_open, mut err_open) = (true, true);
    let mut output = Output::default();
    let mut exit = None;
    let mut drain_until: Option<Instant> = None;

    let total = sleep(spec.total);
    let stall = sleep(spec.stall);
    tokio::pin!(total, stall);

    let failure = loop {
        if exit.is_some() && !out_open && !err_open {
            break None;
        }
        tokio::select! {
            biased;
            () = cancel.cancelled() => break Some(Error::Cancelled),
            () = &mut total => break Some(Error::TimedOut),
            () = &mut stall, if exit.is_none() => break Some(Error::TimedOut),
            () = async { sleep_until(drain_until.unwrap()).await }, if drain_until.is_some() => break None,
            status = child.wait(), if exit.is_none() => {
                exit = Some(status?);
                drain_until = Some(Instant::now() + DRAIN);
            }
            read = stdout.read_until(b'\n', &mut out_buf), if out_open => {
                if read? == 0 {
                    out_open = false;
                    continue;
                }
                if out_buf.ends_with(b"\n") {
                    stall.as_mut().reset(Instant::now() + spec.stall);
                    let line = String::from_utf8_lossy(&out_buf);
                    let line = line.trim_end_matches(['\r', '\n']);
                    on_line(line);
                    if spec.collect {
                        output.stdout.push_str(line);
                        output.stdout.push('\n');
                    }
                    out_buf.clear();
                } else if out_buf.len() > MAX_LINE {
                    break Some(Error::Failed("output too large".into()));
                }
            }
            read = stderr.read_until(b'\n', &mut err_buf), if err_open => {
                if read? == 0 {
                    err_open = false;
                    continue;
                }
                if err_buf.ends_with(b"\n") {
                    stall.as_mut().reset(Instant::now() + spec.stall);
                    let line = String::from_utf8_lossy(&err_buf);
                    let line = line.trim_end_matches(['\r', '\n']).to_string();
                    on_line(&line);
                    if output.stderr.len() == STDERR_KEEP {
                        output.stderr.remove(0);
                    }
                    output.stderr.push(line);
                    err_buf.clear();
                } else if err_buf.len() > MAX_LINE {
                    break Some(Error::Failed("output too large".into()));
                }
            }
        }
    };

    if let Some(error) = failure {
        // Kill the group (yt-dlp and its ffmpeg), then reap so no zombie stays.
        group.kill();
        let _ = child.wait().await;
        group.0 = None;
        return Err(error);
    }
    // A last line without a newline.
    for (buf, is_err) in [(&out_buf, false), (&err_buf, true)] {
        if !buf.is_empty() {
            let line = String::from_utf8_lossy(buf).trim_end().to_string();
            on_line(&line);
            if is_err {
                output.stderr.push(line);
            } else if spec.collect {
                output.stdout.push_str(&line);
            }
        }
    }
    if drain_until.is_some() && (out_open || err_open) {
        // A stray child still holds a pipe: end it.
        group.kill();
    }
    group.0 = None;
    output.success = exit.is_some_and(|status| status.success());
    Ok(output)
}
