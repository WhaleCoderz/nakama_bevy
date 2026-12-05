//! `cargo xtask package`: package the published crates as crates.io gets them, and check that
//! every package ships its README, both license texts and the NOTICE, and that the README's
//! links still work on crates.io.

use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

/// The crates published to crates.io.
const CRATES: [&str; 2] = ["nakama-client", "bevy_nakama"];

/// Files every package must ship at its root. crates.io renders the README, and both licenses
/// ask for their text to travel with the code; Apache-2.0 (section 4) also asks for the NOTICE.
/// Cargo adds none of these by itself when they live at the workspace root.
const REQUIRED_FILES: [&str; 4] = ["README.md", "LICENSE-MIT", "LICENSE-APACHE", "NOTICE"];

/// Returns the entries of `required` that `listing`, the output of `cargo package --list`,
/// does not contain.
fn missing<'a>(listing: &str, required: &[&'a str]) -> Vec<&'a str> {
    required
        .iter()
        .copied()
        .filter(|file| !listing.lines().any(|line| line == *file))
        .collect()
}

/// Returns the inline Markdown link targets in `readme` that name a repository file by a
/// relative path. crates.io renders the root README for both crates and resolves such a link
/// from the crate's own directory, so it breaks there.
fn relative_links(readme: &str) -> Vec<&str> {
    const ROOTED: [&str; 5] = ["/", "#", "https://", "http://", "mailto:"];
    readme
        .split("](")
        .skip(1)
        .filter_map(|rest| rest.split_once(')').map(|(target, _)| target))
        .filter(|target| !ROOTED.iter().any(|prefix| target.starts_with(prefix)))
        .collect()
}

/// Checks the workspace README, and prints each link that would break on crates.io.
fn readme_links_rooted() -> bool {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../README.md");
    let readme = match fs::read_to_string(&path) {
        Ok(readme) => readme,
        Err(e) => {
            eprintln!("failed to read {}: {e}", path.display());
            return false;
        }
    };
    let relative = relative_links(&readme);
    for target in &relative {
        eprintln!("README.md links to `{target}`: start it with `/` so it works on crates.io");
    }
    relative.is_empty()
}

/// Runs `cargo package --list` for one crate and returns its file list.
fn list_files(krate: &str, extra_args: &[String]) -> Result<String, String> {
    let output = Command::new("cargo")
        .args(["package", "--list", "-p", krate])
        .args(extra_args)
        .output()
        .map_err(|e| format!("failed to run cargo package --list: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo package --list -p {krate} failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Checks every crate's file list, and prints what each one lacks.
fn required_files_present(extra_args: &[String]) -> bool {
    let mut all_present = true;
    for krate in CRATES {
        match list_files(krate, extra_args) {
            Ok(listing) => {
                let absent = missing(&listing, &REQUIRED_FILES);
                if !absent.is_empty() {
                    eprintln!("the {krate} package lacks {}", absent.join(", "));
                    all_present = false;
                }
            }
            Err(e) => {
                eprintln!("{e}");
                all_present = false;
            }
        }
    }
    all_present
}

/// Checks the README links and the file lists first, since that is quick, then builds and
/// verifies the packages.
/// Extra arguments, such as `--allow-dirty`, go to every `cargo package` call.
pub fn run(extra_args: &[String]) -> ExitCode {
    // Run both checks, so that one run reports every problem.
    let links_ok = readme_links_rooted();
    if !(required_files_present(extra_args) && links_ok) {
        return ExitCode::FAILURE;
    }
    let mut package = Command::new("cargo");
    package.arg("package");
    for krate in CRATES {
        package.args(["-p", krate]);
    }
    match package.args(extra_args).status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(1, 255) as u8),
        Err(e) => {
            eprintln!("failed to run cargo package: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQUIRED: [&str; 4] = REQUIRED_FILES;

    #[test]
    fn complete_listing_misses_nothing() {
        let listing = "Cargo.toml\nLICENSE-APACHE\nLICENSE-MIT\nNOTICE\nREADME.md\nsrc/lib.rs\n";
        assert!(missing(listing, &REQUIRED).is_empty());
    }

    #[test]
    fn reports_each_absent_file_in_required_order() {
        let listing = "Cargo.toml\nLICENSE-MIT\nsrc/lib.rs\n";
        assert_eq!(
            missing(listing, &REQUIRED),
            vec!["README.md", "LICENSE-APACHE", "NOTICE"]
        );
    }

    /// Only a whole line counts: a file in a subdirectory, or one whose name merely contains a
    /// required name, does not ship the license at the package root.
    #[test]
    fn matches_whole_root_paths_only() {
        let listing = "docs/README.md\nLICENSE-MIT.txt\nNOTICE\r\nLICENSE-APACHE\nREADME.md.orig\n";
        assert_eq!(
            missing(listing, &REQUIRED),
            vec!["README.md", "LICENSE-MIT"]
        );
    }

    #[test]
    fn rooted_anchor_and_web_links_pass() {
        let readme = "[a](/PARITY.md) [b](#tls) [c](https://bevy.org) [d](http://x.y) \
                      [e](mailto:a@b.c) [f](/crates/x.rs \"title\")";
        assert!(relative_links(readme).is_empty());
    }

    #[test]
    fn reports_each_relative_link() {
        let readme = "See [p](PARITY.md), [g](./guide.md) and [u](../up.md).\n[ok](/SECURITY.md)";
        assert_eq!(
            relative_links(readme),
            vec!["PARITY.md", "./guide.md", "../up.md"]
        );
    }
}
