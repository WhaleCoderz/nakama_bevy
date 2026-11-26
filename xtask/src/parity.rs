//! `cargo xtask parity`: checks `PARITY.md` against the swagger and `realtime.proto`.
//!
//! Pure functions take in-memory inputs; only [`run`] touches the filesystem.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use prost_types::FileDescriptorSet;
use serde_json::Value;

const PARITY_FILE: &str = "PARITY.md";
const HEADER: &str =
    "| Name | Kind | nakama-cpp | Rust | Test | Status |\n|---|---|---|---|---|---|\n";
const STATUSES: [&str; 3] = ["todo", "done", "n/a"];
const OPERATION_PREFIX: &str = "Nakama_";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rest,
    Realtime,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Rest => "REST",
            Kind::Realtime => "Realtime",
        }
    }
}

/// One row of the parity table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub kind: String,
    pub cpp: String,
    pub rust: String,
    pub test: String,
    pub status: String,
}

/// A name the table must contain, derived from the protocol definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    pub name: String,
    pub kind: Kind,
}

/// Parses the markdown table, skipping the header and separator rows.
pub fn parse_table(md: &str) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    for (idx, line) in md.lines().enumerate() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        if cells.len() != 6 {
            return Err(format!(
                "line {}: expected 6 columns, found {}",
                idx + 1,
                cells.len()
            ));
        }
        if cells[0] == "Name" || cells[0].starts_with("---") {
            continue;
        }
        rows.push(Row {
            name: cells[0].trim_matches('`').to_string(),
            kind: cells[1].to_string(),
            cpp: cells[2].to_string(),
            rust: cells[3].to_string(),
            test: cells[4].to_string(),
            status: cells[5].to_string(),
        });
    }
    Ok(rows)
}

/// Returns one message per problem; an empty list means the table is valid.
pub fn validate(rows: &[Row], expected: &[Expected]) -> Vec<String> {
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    for row in rows {
        if !seen.insert(row.name.as_str()) {
            errors.push(format!("duplicate row: {}", row.name));
        }
        errors.extend(row_errors(row));
    }
    let wanted: BTreeMap<&str, Kind> = expected.iter().map(|e| (e.name.as_str(), e.kind)).collect();
    for row in rows {
        match wanted.get(row.name.as_str()) {
            None => errors.push(format!(
                "unknown row (no longer in the protocol): {}",
                row.name
            )),
            Some(kind) if kind.as_str() != row.kind => errors.push(format!(
                "{}: kind is `{}`, expected `{}`",
                row.name,
                row.kind,
                kind.as_str()
            )),
            Some(_) => {}
        }
    }
    for e in expected {
        if !seen.contains(e.name.as_str()) {
            errors.push(format!("missing row: {}", e.name));
        }
    }
    errors
}

fn row_errors(row: &Row) -> Vec<String> {
    let mut errors = Vec::new();
    if !STATUSES.contains(&row.status.as_str()) {
        errors.push(format!("{}: invalid status `{}`", row.name, row.status));
    }
    if row.status == "done" && (row.rust.is_empty() || row.test.is_empty()) {
        errors.push(format!(
            "{}: `done` needs both Rust and Test cells",
            row.name
        ));
    }
    if row.status == "n/a" && row.rust.is_empty() {
        errors.push(format!(
            "{}: `n/a` needs a reason in the Rust cell",
            row.name
        ));
    }
    errors
}

/// REST names from the swagger. Operation ids ending in `2` whose base name exists
/// are extra bindings of the same RPC and do not get a row.
pub fn rest_names(swagger: &Value) -> Vec<String> {
    let mut ids = BTreeSet::new();
    let paths = swagger["paths"].as_object().into_iter().flatten();
    for operations in paths.filter_map(|(_, v)| v.as_object()) {
        for op in operations.values() {
            if let Some(id) = op["operationId"].as_str() {
                ids.insert(id.strip_prefix(OPERATION_PREFIX).unwrap_or(id).to_string());
            }
        }
    }
    ids.iter()
        .filter(|id| !id.strip_suffix('2').is_some_and(|base| ids.contains(base)))
        .cloned()
        .collect()
}

/// Field names of `Envelope`'s `oneof message`, in declaration order.
pub fn realtime_names(fds: &FileDescriptorSet) -> Result<Vec<String>, String> {
    let envelope = fds
        .file
        .iter()
        .flat_map(|f| &f.message_type)
        .find(|m| m.name() == "Envelope")
        .ok_or("Envelope message not found")?;
    let oneof = envelope
        .oneof_decl
        .iter()
        .position(|o| o.name() == "message")
        .ok_or("Envelope has no `message` oneof")?;
    Ok(envelope
        .field
        .iter()
        .filter(|f| f.oneof_index == Some(oneof as i32))
        .map(|f| f.name().to_string())
        .collect())
}

/// Markdown lines (`todo` status, empty cells) for every expected name without a row.
pub fn missing_rows(rows: &[Row], expected: &[Expected]) -> String {
    let present: BTreeSet<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    expected
        .iter()
        .filter(|e| !present.contains(e.name.as_str()))
        .map(|e| format!("| {} | {} |  |  |  | todo |\n", e.name, e.kind.as_str()))
        .collect()
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask has a parent dir")
        .to_path_buf()
}

fn load_expected(root: &Path) -> Result<Vec<Expected>, Box<dyn std::error::Error>> {
    let swagger: Value = serde_json::from_str(&fs::read_to_string(
        root.join("proto/apigrpc.swagger.json"),
    )?)?;
    let fds = protox::compile(["rtapi/realtime.proto"], [root.join("proto")])?;
    let rest = rest_names(&swagger).into_iter().map(|name| Expected {
        name,
        kind: Kind::Rest,
    });
    let realtime = realtime_names(&fds)?.into_iter().map(|name| Expected {
        name,
        kind: Kind::Realtime,
    });
    Ok(rest.chain(realtime).collect())
}

fn check(root: &Path, write_missing: bool) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let path = root.join(PARITY_FILE);
    let mut md = fs::read_to_string(&path).unwrap_or_else(|_| HEADER.to_string());
    let expected = load_expected(root)?;
    if write_missing {
        let added = missing_rows(&parse_table(&md)?, &expected);
        if !md.ends_with('\n') {
            md.push('\n');
        }
        md.push_str(&added);
        fs::write(&path, &md)?;
    }
    Ok(validate(&parse_table(&md)?, &expected))
}

/// Entry point for `cargo xtask parity [--write-missing]`.
pub fn run(args: &[String]) -> ExitCode {
    let write_missing = args.iter().any(|a| a == "--write-missing");
    match check(&workspace_root(), write_missing) {
        Ok(errors) if errors.is_empty() => {
            println!("PARITY.md is consistent with the protocol definitions");
            ExitCode::SUCCESS
        }
        Ok(errors) => {
            errors.iter().for_each(|e| eprintln!("{e}"));
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("parity failed: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn expected(names: &[&str]) -> Vec<Expected> {
        names
            .iter()
            .map(|n| Expected {
                name: n.to_string(),
                kind: Kind::Rest,
            })
            .collect()
    }

    fn table(body: &str) -> Vec<Row> {
        parse_table(&format!("{HEADER}{body}")).expect("table parses")
    }

    #[test]
    fn valid_table_passes() {
        let rows = table(
            "| A | REST | a | `a()` | tests/a.rs::t | done |\n| B | REST | — |  |  | todo |\n| C | REST | — | not a client call | | n/a |\n",
        );
        assert!(validate(&rows, &expected(&["A", "B", "C"])).is_empty());
    }

    #[test]
    fn missing_row_fails() {
        let rows = table("| A | REST | a |  |  | todo |\n");
        let errors = validate(&rows, &expected(&["A", "B"]));
        assert_eq!(errors, vec!["missing row: B".to_string()]);
    }

    #[test]
    fn duplicate_row_fails() {
        let rows = table("| A | REST | a |  |  | todo |\n| A | REST | a |  |  | todo |\n");
        let errors = validate(&rows, &expected(&["A"]));
        assert_eq!(errors, vec!["duplicate row: A".to_string()]);
    }

    #[test]
    fn done_without_test_fails() {
        let rows = table("| A | REST | a | `a()` |  | done |\n");
        let errors = validate(&rows, &expected(&["A"]));
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("`done` needs"));
    }

    #[test]
    fn unknown_row_fails() {
        let rows = table("| A | REST | a |  |  | todo |\n| Gone | REST | a |  |  | todo |\n");
        let errors = validate(&rows, &expected(&["A"]));
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("unknown row") && errors[0].contains("Gone"));
    }

    #[test]
    fn invalid_status_and_empty_na_reason_fail() {
        let rows = table("| A | REST | a |  |  | wip |\n| B | REST | a |  |  | n/a |\n");
        assert_eq!(validate(&rows, &expected(&["A", "B"])).len(), 2);
    }

    #[test]
    fn extra_bindings_are_not_rows() {
        let swagger = json!({"paths": {
            "/v2/rpc/{id}": {"get": {"operationId": "Nakama_RpcFunc2"}, "post": {"operationId": "Nakama_RpcFunc"}},
            "/v2/storage": {"get": {"operationId": "Nakama_ListStorageObjects"}},
            "/v2/storage/{c}": {"get": {"operationId": "Nakama_ListStorageObjects2"}},
            "/v2/tournament/{id}": {"put": {"operationId": "Nakama_WriteTournamentRecord2"}, "post": {"operationId": "Nakama_WriteTournamentRecord"}},
            "/v2/lone": {"get": {"operationId": "Nakama_Lone2"}}
        }});
        assert_eq!(
            rest_names(&swagger),
            vec![
                "ListStorageObjects",
                "Lone2",
                "RpcFunc",
                "WriteTournamentRecord"
            ]
        );
    }

    #[test]
    fn missing_rows_are_rendered_as_todo() {
        let rows = table("| A | REST | a |  |  | todo |\n");
        assert_eq!(
            missing_rows(&rows, &expected(&["A", "B"])),
            "| B | REST |  |  |  | todo |\n"
        );
    }

    #[test]
    fn wrong_column_count_is_an_error() {
        assert!(parse_table("| A | REST |\n").is_err());
    }
}
