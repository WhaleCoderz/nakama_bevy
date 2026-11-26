//! Developer automation entry point (`cargo xtask <subcommand>`).

mod codegen;
mod routes_gen;

use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask <subcommand>\n\nsubcommands:\n  codegen    regenerate protocol types and the REST route table";

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("codegen") => match codegen::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("codegen failed: {e}");
                ExitCode::FAILURE
            }
        },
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
