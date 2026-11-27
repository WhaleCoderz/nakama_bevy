//! `cargo xtask commits <base-ref>`: lint commit subjects in `<base-ref>..HEAD`.

use std::process::{Command, ExitCode};

const TYPES: [&str; 8] = [
    "feat", "fix", "refactor", "docs", "test", "chore", "perf", "ci",
];

/// Returns true when `subject` matches
/// `^(feat|fix|refactor|docs|test|chore|perf|ci)(\([a-z0-9_-]+\))?!?: .+`.
fn is_conventional(subject: &str) -> bool {
    let Some((head, description)) = subject.split_once(": ") else {
        return false;
    };
    if description.is_empty() {
        return false;
    }
    let head = head.strip_suffix('!').unwrap_or(head);
    let (kind, scope) = match head.split_once('(') {
        Some((kind, rest)) => match rest.strip_suffix(')') {
            Some(scope) => (kind, Some(scope)),
            None => return false,
        },
        None => (head, None),
    };
    let is_scope_char =
        |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-';
    TYPES.contains(&kind) && scope.is_none_or(|s| !s.is_empty() && s.chars().all(is_scope_char))
}

/// Returns the subjects that are not conventional. Merge commits never get
/// here: `run` lists commits with `git log --no-merges`.
fn offending(subjects: &str) -> Vec<&str> {
    subjects
        .lines()
        .filter(|s| !s.is_empty())
        .filter(|s| !is_conventional(s))
        .collect()
}

pub fn run(args: &[String]) -> ExitCode {
    let [base] = args else {
        eprintln!("usage: cargo xtask commits <base-ref>");
        return ExitCode::from(2);
    };
    let range = format!("{base}..HEAD");
    let output = match Command::new("git")
        .args(["log", "--no-merges", "--format=%s", &range])
        .output()
    {
        Ok(output) if output.status.success() => output,
        Ok(output) => {
            eprintln!(
                "git log {range} failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            return ExitCode::FAILURE;
        }
        Err(e) => {
            eprintln!("failed to run git: {e}");
            return ExitCode::FAILURE;
        }
    };
    let log = String::from_utf8_lossy(&output.stdout);
    let bad = offending(&log);
    if bad.is_empty() {
        return ExitCode::SUCCESS;
    }
    eprintln!(
        "commit subjects must look like `type(scope)!: description`, with type one of {}:",
        TYPES.join("|")
    );
    for subject in bad {
        eprintln!("  {subject}");
    }
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid() {
        for s in ["feat: x", "fix(client): y", "refactor!: z", "ci(a_b-1)!: w"] {
            assert!(is_conventional(s), "{s}");
        }
    }

    #[test]
    fn rejects_invalid() {
        for s in [
            "Add stuff",
            "feat:x",
            "feature: x",
            "feat: ",
            "feat(Client): x",
            "feat(): x",
            " feat: x",
        ] {
            assert!(!is_conventional(s), "{s}");
        }
    }

    /// `git log --no-merges` already drops merge commits, so a subject that
    /// only looks like one is linted like any other.
    #[test]
    fn merge_like_subjects_are_linted() {
        let log = "feat: ok\nMerge stuff\nbad subject\n\n";
        assert_eq!(offending(log), vec!["Merge stuff", "bad subject"]);
    }
}
