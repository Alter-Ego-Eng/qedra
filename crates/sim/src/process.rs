//! Running the programs conformance needs (compilers, and the code under
//! test) with a time limit and a bound on their output: code under test may
//! loop forever or print without end, and it may be code nobody has read.

use std::io::Read as _;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// How long a program under test may run (all its tests, in one process).
pub const RUN_LIMIT: Duration = Duration::from_secs(10);
/// How long a compiler may take.
pub const COMPILE_LIMIT: Duration = Duration::from_secs(60);
/// The most output read from a program, on each of its two streams, unless
/// the caller expects more ([`run_capped`]).
pub const OUTPUT_LIMIT: u64 = 16 << 20;

/// A program built for conformance, in a work directory that is removed
/// with it.
pub struct Built {
    pub exe: std::path::PathBuf,
    pub args: Vec<std::ffi::OsString>,
    pub work: std::path::PathBuf,
}

impl Built {
    /// A work directory for building, named after what it is for.
    pub fn work(what: &str, class: &str) -> Result<std::path::PathBuf, String> {
        let work = std::env::temp_dir().join(format!("qed-{what}-{}-{class}", std::process::id()));
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        Ok(work)
    }

    /// The command that runs the program.
    pub fn command(&self) -> Command {
        let mut c = Command::new(&self.exe);
        c.args(&self.args);
        c
    }
}

impl Drop for Built {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.work);
    }
}

/// Run `cmd` (`what` names it in messages) with `input` on its standard
/// input; its output once it ends. It is stopped, with every process it
/// started, after `limit`; that is an error.
pub(crate) fn run_within(
    cmd: Command,
    input: Option<String>,
    limit: Duration,
    what: &str,
) -> Result<Output, String> {
    run_capped(cmd, input, limit, what, OUTPUT_LIMIT)
}

/// [`run_within`], reading at most `cap` bytes of each stream.
pub(crate) fn run_capped(
    mut cmd: Command,
    input: Option<String>,
    limit: Duration,
    what: &str,
    cap: u64,
) -> Result<Output, String> {
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    // Its own process group, so that whatever it starts is stopped with it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd.spawn().map_err(|e| format!("cannot run {what}: {e}"))?;
    let pid = child.id();
    // Written and read from threads: a full pipe must not stop the other.
    let writer = child.stdin.take().zip(input).map(|(mut stdin, input)| {
        std::thread::spawn(move || {
            use std::io::Write as _;
            let _ = stdin.write_all(input.as_bytes());
        })
    });
    let reader = |stream: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(s) = stream {
                let _ = s.take(cap).read_to_end(&mut buf);
            }
            buf
        })
    };
    let out = reader(child.stdout.take().map(|s| Box::new(s) as _));
    let err = reader(child.stderr.take().map(|s| Box::new(s) as _));
    let start = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break Some(status),
            None if start.elapsed() >= limit => break None,
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    // Whatever it left running would hold the pipes open.
    stop_group(pid);
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(w) = writer {
        let _ = w.join();
    }
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    match status {
        Some(status) => Ok(Output {
            status,
            stdout,
            stderr,
        }),
        None => Err(format!(
            "{what} did not finish within {} s",
            limit.as_secs()
        )),
    }
}

#[cfg(unix)]
fn stop_group(pid: u32) {
    let _ = Command::new("kill")
        .arg("-KILL")
        .arg("--")
        .arg(format!("-{pid}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(unix))]
fn stop_group(_pid: u32) {}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_does_not_stop_is_stopped() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "sleep 30 & while :; do :; done"]);
        let start = Instant::now();
        let r = run_within(cmd, None, Duration::from_millis(300), "the loop");
        assert_eq!(r.unwrap_err(), "the loop did not finish within 0 s");
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn output_and_input_pass_through() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "cat; echo done >&2"]);
        let r = run_within(cmd, Some("a\nb\n".into()), RUN_LIMIT, "cat").unwrap();
        assert!(r.status.success());
        assert_eq!(r.stdout, b"a\nb\n");
        assert_eq!(r.stderr, b"done\n");
    }

    #[test]
    fn endless_output_is_bounded() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "yes"]);
        // Its pipe closes once the bound is read: it ends there, or by the limit.
        if let Ok(r) = run_within(cmd, None, Duration::from_secs(5), "yes") {
            assert_eq!(r.stdout.len() as u64, OUTPUT_LIMIT);
        }
    }
}
