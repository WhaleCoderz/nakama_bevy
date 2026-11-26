//! `cargo xtask itest`: run the `#[ignore]`d integration tests against a
//! Dockerised Nakama server, always tearing the server down afterwards.

use std::process::{Child, Command, ExitCode, ExitStatus};
use std::time::{Duration, Instant};

const COMPOSE_FILE: &str = "tests/server/docker-compose.yml";
const EXAMPLE_TIMEOUT: Duration = Duration::from_secs(60);
const EXAMPLE_POLL: Duration = Duration::from_millis(100);

fn compose(args: &[&str]) -> Command {
    let mut cmd = Command::new("docker");
    cmd.args(["compose", "-f", COMPOSE_FILE]).args(args);
    cmd
}

/// Tears the server down on drop, so it runs on success, failure and panic.
struct Teardown;

impl Drop for Teardown {
    fn drop(&mut self) {
        match compose(&["down", "-v"]).status() {
            Ok(status) if status.success() => {}
            Ok(status) => eprintln!("docker compose down -v exited with {status}"),
            Err(e) => eprintln!("failed to run docker compose down -v: {e}"),
        }
    }
}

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
    // Swallow SIGINT/SIGTERM so we are not killed before `Teardown` runs. The
    // child `cargo test` is in our process group and receives the signal too,
    // exits, and control returns here normally.
    if let Err(e) = ctrlc::set_handler(|| {}) {
        eprintln!("failed to install signal handler: {e}");
        return ExitCode::FAILURE;
    }
    // Created before `up` so a partial start is cleaned up as well.
    let _teardown = Teardown;

    match compose(&["up", "-d", "--build", "--wait"]).status() {
        Ok(status) if status.success() => {}
        Ok(status) => {
            eprintln!("docker compose up failed: {status}");
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("failed to run docker compose up: {e}");
            return ExitCode::FAILURE;
        }
    }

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
}
