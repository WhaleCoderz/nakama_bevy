//! `cargo xtask itest`: run the `#[ignore]`d integration tests against a
//! Dockerised Nakama server, always tearing the server down afterwards.

use std::process::{Child, Command, ExitCode, ExitStatus};
use std::time::{Duration, Instant};

use crate::server::with_server;

const EXAMPLE_TIMEOUT: Duration = Duration::from_secs(60);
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

/// Runs the desktop login example against the live server, bounded by a timeout.
fn run_login_example() -> Result<(), String> {
    let mut child = Command::new("cargo")
        .args(["run", "-p", "bevy_nakama", "--example", "login"])
        .spawn()
        .map_err(|e| format!("failed to run the login example: {e}"))?;
    match wait_with_timeout(&mut child, EXAMPLE_TIMEOUT) {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("login example failed: {status}")),
        Err(e) => Err(format!("login example: {e}")),
    }
}

pub fn run(test_args: &[String]) -> ExitCode {
    with_server(|| {
        let status = Command::new("cargo")
            .args(["test", "--workspace", "--", "--ignored"])
            .args(test_args)
            .status();
        match status {
            Ok(status) if status.success() => match run_login_example() {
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
