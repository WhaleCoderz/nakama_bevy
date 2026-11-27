//! Generates the REST route table from the Nakama swagger document.

use std::error::Error;
use std::fmt::Write;

use serde_json::Value;

const HTTP_METHODS: [(&str, &str); 4] = [
    ("get", "Get"),
    ("post", "Post"),
    ("put", "Put"),
    ("delete", "Delete"),
];

struct Op {
    name: String,
    method: &'static str,
    path: String,
    auth: &'static str,
}

/// `AuthenticateGameCenter` -> `AUTHENTICATE_GAME_CENTER`, `RpcFunc2` -> `RPC_FUNC2`.
pub fn to_screaming_snake(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_lower) {
                out.push('_');
            }
        }
        out.extend(c.to_uppercase());
    }
    out
}

fn auth_of(name: &str, security: Option<&Value>) -> &'static str {
    // Healthcheck has no security of its own in the swagger, so it inherits the
    // global Bearer requirement. The server exempts it, so it is sent without auth.
    if name == "Healthcheck" {
        return "None";
    }
    let basic: Value = serde_json::json!([{ "BasicAuth": [] }]);
    if security == Some(&basic) {
        "Basic"
    } else {
        "Bearer"
    }
}

fn collect(swagger: &Value) -> Result<Vec<Op>, Box<dyn Error>> {
    let paths = swagger["paths"]
        .as_object()
        .ok_or("swagger has no `paths`")?;
    let mut ops = Vec::new();
    for (path, item) in paths {
        for (key, method) in HTTP_METHODS {
            let Some(op) = item.get(key) else { continue };
            let id = op["operationId"]
                .as_str()
                .ok_or("operation without operationId")?;
            let name = id.strip_prefix("Nakama_").unwrap_or(id).to_string();
            let auth = auth_of(&name, op.get("security"));
            ops.push(Op {
                name,
                method,
                path: path.clone(),
                auth,
            });
        }
    }
    ops.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(ops)
}

/// Renders the Rust source of the route table.
pub fn generate(swagger: &Value) -> Result<String, Box<dyn Error>> {
    let ops = collect(swagger)?;
    let mut out = String::new();
    for op in &ops {
        writeln!(
            out,
            "pub(crate) const {}: Route = Route {{ name: {:?}, method: HttpMethod::{}, path: {:?}, auth: RouteAuth::{} }};",
            to_screaming_snake(&op.name),
            op.name,
            op.method,
            op.path,
            op.auth
        )?;
    }
    out.push_str("\npub(crate) const ALL: &[Route] = &[\n");
    for op in &ops {
        writeln!(out, "    {},", to_screaming_snake(&op.name))?;
    }
    out.push_str("];\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screaming_snake_handles_words_and_digits() {
        assert_eq!(
            to_screaming_snake("AuthenticateGameCenter"),
            "AUTHENTICATE_GAME_CENTER"
        );
        assert_eq!(to_screaming_snake("RpcFunc2"), "RPC_FUNC2");
    }

    #[test]
    fn healthcheck_has_no_auth_and_basic_is_detected() {
        assert_eq!(auth_of("Healthcheck", None), "None");
        let basic = serde_json::json!([{ "BasicAuth": [] }]);
        assert_eq!(auth_of("AuthenticateDevice", Some(&basic)), "Basic");
        assert_eq!(auth_of("GetAccount", None), "Bearer");
    }
}
