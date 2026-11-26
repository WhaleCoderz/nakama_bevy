//! Developer automation entry point (`cargo xtask <subcommand>`).

const USAGE: &str = "usage: cargo xtask <subcommand>\n\nNo subcommands are available yet.";

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some(unknown) => println!("unknown subcommand `{unknown}`\n\n{USAGE}"),
        None => println!("{USAGE}"),
    }
}
