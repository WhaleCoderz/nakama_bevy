//! Shared Docker Compose lifecycle for the test server.

use std::process::{Command, ExitCode};

const COMPOSE_FILE: &str = "tests/server/docker-compose.yml";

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

/// Starts the test server, runs `body` while it is up, and always tears it down.
pub fn with_server(body: impl FnOnce() -> ExitCode) -> ExitCode {
    // Swallow SIGINT/SIGTERM so we are not killed before `Teardown` runs. The
    // child process is in our process group and receives the signal too,
    // exits, and control returns here normally.
    if let Err(e) = ctrlc::set_handler(|| {}) {
        eprintln!("failed to install signal handler: {e}");
        return ExitCode::FAILURE;
    }
    // Created before `up` so a partial start is cleaned up as well.
    let _teardown = Teardown;

    match compose(&["up", "-d", "--build", "--wait"]).status() {
        Ok(status) if status.success() => body(),
        Ok(status) => {
            eprintln!("docker compose up failed: {status}");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("failed to run docker compose up: {e}");
            ExitCode::FAILURE
        }
    }
}
