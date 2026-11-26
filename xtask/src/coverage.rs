//! `cargo xtask coverage`: line-coverage gate, run against the Dockerised server.

use std::process::{Command, ExitCode};

use crate::server::with_server;

const IGNORE_REGEX: &str = "(src/generated/|xtask/)";
const MIN_LINES: &str = "80";

fn llvm_cov_installed() -> bool {
    Command::new("cargo")
        .args(["llvm-cov", "--version"])
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn run(extra_args: &[String]) -> ExitCode {
    if !llvm_cov_installed() {
        eprintln!(
            "cargo-llvm-cov is not installed; install it with `cargo install cargo-llvm-cov`"
        );
        return ExitCode::FAILURE;
    }
    with_server(|| {
        let status = Command::new("cargo")
            .args([
                "llvm-cov",
                "--workspace",
                "--ignore-filename-regex",
                IGNORE_REGEX,
            ])
            .args(["--fail-under-lines", MIN_LINES])
            .args(extra_args)
            .args(["--", "--include-ignored"])
            .status();
        match status {
            Ok(status) if status.success() => ExitCode::SUCCESS,
            Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(1, 255) as u8),
            Err(e) => {
                eprintln!("failed to run cargo llvm-cov: {e}");
                ExitCode::FAILURE
            }
        }
    })
}
