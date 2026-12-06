//! Builds the integration-test examples once, outside any timer, and finds
//! their executables from cargo's JSON build messages.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Extracts `example name -> executable path` from `cargo build
/// --message-format=json*` output. Lines that are not JSON, are not
/// `compiler-artifact` messages, or are not example targets are ignored.
pub fn parse_example_executables(json_lines: &str) -> BTreeMap<String, PathBuf> {
    json_lines
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|msg| msg["reason"] == "compiler-artifact")
        .filter(|msg| {
            msg["target"]["kind"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|k| k == "example"))
        })
        .filter_map(|msg| {
            let name = msg["target"]["name"].as_str()?;
            let exe = msg["executable"].as_str()?;
            Some((name.to_owned(), PathBuf::from(exe)))
        })
        .collect()
}

/// Returns the executable for each of `wanted`, in order, or an error naming
/// the first example missing from `found`.
pub fn resolve_examples(
    found: &BTreeMap<String, PathBuf>,
    wanted: &[&str],
) -> Result<Vec<(String, PathBuf)>, String> {
    wanted
        .iter()
        .map(|name| {
            found
                .get(*name)
                .map(|exe| ((*name).to_owned(), exe.clone()))
                .ok_or_else(|| format!("{name} example: no executable in the cargo build output"))
        })
        .collect()
}

/// Builds every `bevy_nakama` example, untimed, and returns the executables
/// of `wanted` in order. Compiler diagnostics go to this process's stderr.
pub fn build_examples(wanted: &[&str]) -> Result<Vec<(String, PathBuf)>, String> {
    let output = Command::new("cargo")
        .args([
            "build",
            "-p",
            "bevy_nakama",
            "--examples",
            "--message-format=json-render-diagnostics",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("failed to build the examples: {e}"))?;
    if !output.status.success() {
        return Err(format!("building the examples failed: {}", output.status));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    resolve_examples(&parse_example_executables(&stdout), wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"{"reason":"compiler-artifact","target":{"kind":["example"],"name":"login"},"executable":"/t/debug/examples/login"}"#;
    const LIB: &str = r#"{"reason":"compiler-artifact","target":{"kind":["lib"],"name":"bevy_nakama"},"executable":null}"#;
    const TEST_BIN: &str = r#"{"reason":"compiler-artifact","target":{"kind":["test"],"name":"it"},"executable":"/t/debug/deps/it-1"}"#;
    const FINISHED: &str = r#"{"reason":"build-finished","success":true}"#;

    #[test]
    fn picks_up_example_artifacts() {
        let out = format!("{LIB}\n{EXAMPLE}\n{FINISHED}\n");
        let found = parse_example_executables(&out);
        assert_eq!(found.len(), 1);
        assert_eq!(found["login"], PathBuf::from("/t/debug/examples/login"));
    }

    #[test]
    fn ignores_lib_test_and_non_artifact_messages() {
        let out = format!("{LIB}\n{TEST_BIN}\n{FINISHED}\nnot json\n\n");
        assert!(parse_example_executables(&out).is_empty());
    }

    #[test]
    fn resolves_in_wanted_order() {
        let out = EXAMPLE.replace("login", "b") + "\n" + &EXAMPLE.replace("login", "a");
        let found = parse_example_executables(&out);
        let names: Vec<_> = resolve_examples(&found, &["b", "a"])
            .unwrap()
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(names, ["b", "a"]);
    }

    #[test]
    fn errors_when_a_wanted_example_is_missing() {
        let found = parse_example_executables(EXAMPLE);
        let err = resolve_examples(&found, &["login", "realtime_chat"]).unwrap_err();
        assert!(err.contains("realtime_chat"), "{err}");
    }
}
