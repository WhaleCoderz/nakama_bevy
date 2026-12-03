//! `cargo xtask itest`: run the `#[ignore]`d integration tests against a
//! Dockerised Nakama server, always tearing the server down afterwards.

use std::path::Path;
use std::process::{Child, Command, ExitCode, ExitStatus};
use std::time::{Duration, Instant};

use crate::example_build::build_examples;
use crate::server::with_server;

const EXAMPLE_TIMEOUT: Duration = Duration::from_secs(60);
const EXAMPLES: [&str; 3] = ["login", "realtime_match", "realtime_chat"];
const EXAMPLE_POLL: Duration = Duration::from_millis(100);

/// Waits for `child`, killing it if it outlives `timeout`.
fn wait_with_timeout(child: &mut Child, timeout: Duration) -> std::io::Result<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("example did not exit within {}s", timeout.as_secs()),
            ));
        }
        std::thread::sleep(EXAMPLE_POLL);
    }
}

/// Runs one prebuilt example executable against the live server, bounded by
/// a timeout that covers execution only.
fn run_example(name: &str, exe: &Path) -> Result<(), String> {
    let mut child = Command::new(exe)
        .spawn()
        .map_err(|e| format!("failed to run the {name} example: {e}"))?;
    match wait_with_timeout(&mut child, EXAMPLE_TIMEOUT) {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{name} example failed: {status}")),
        Err(e) => Err(format!("{name} example: {e}")),
    }
}

/// Builds every example untimed, then runs each in order, stopping at the
/// first failure.
fn run_examples() -> Result<(), String> {
    build_examples(&EXAMPLES)?
        .iter()
        .try_for_each(|(name, exe)| run_example(name, exe))
}

pub fn run(test_args: &[String]) -> ExitCode {
    with_server(|| {
        let status = Command::new("cargo")
            .args(["test", "--workspace", "--", "--ignored"])
            .args(test_args)
            .status();
        match status {
            Ok(status) if status.success() => match run_examples() {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            },
            Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(1, 255) as u8),
            Err(e) => {
                eprintln!("failed to run cargo test: {e}");
                ExitCode::FAILURE
            }
        }
    })
}
