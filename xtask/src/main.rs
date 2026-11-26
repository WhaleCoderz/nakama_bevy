//! Developer automation entry point (`cargo xtask <subcommand>`).

mod codegen;
mod itest;
mod parity;
mod routes_gen;

use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask <subcommand>\n\nsubcommands:\n  codegen    regenerate protocol types and the REST route table\n  itest      run ignored integration tests against a Dockerised Nakama server\n  parity     check PARITY.md against the protocol definitions (--write-missing appends todo rows)";

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("codegen") => match codegen::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("codegen failed: {e}");
                ExitCode::FAILURE
            }
        },
        Some("itest") => {
            let test_args: Vec<String> = std::env::args().skip(2).filter(|a| a != "--").collect();
            itest::run(&test_args)
        }
        Some("parity") => parity::run(&std::env::args().skip(2).collect::<Vec<_>>()),
        Some(unknown) => {
            eprintln!("unknown subcommand `{unknown}`\n\n{USAGE}");
            ExitCode::from(2)
        }
        None => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
