//! Every command the client sends is a command the sidecar answers.
//!
//! The sidecar's own tests fail when `docs/protocol.md` names an event or a command that nothing
//! implements. Nothing checked the other direction, and the page is not the sidecar either: a name
//! can sit in the page's prose and answer `unknown_cmd` on the wire. So the comparison here is
//! against `sidecar/commands.go` itself - the map of names to handlers - plus the six names
//! `client.run` answers before any workspace is open.
//!
//! The client's sends are read from the source that carries them, in all four spellings:
//! `ask("name", ...)`, `.send("name", ...)`, `asked(title, none, "name", args)` and
//! `Do::Ask("name", ...)`. Reading the tree it is built in is what keeps this from drifting.

const SIDECAR: &str = include_str!("../../../sidecar/commands.go");
const PROTOCOL: &str = include_str!("../../../docs/protocol.md");
const APPLY: &str = include_str!("../../oblak-tui/src/apply.rs");
const APP: &str = include_str!("../../oblak-tui/src/app.rs");
const CARDS: &str = include_str!("../../oblak-tui/src/cards.rs");
const CLOUD: &str = include_str!("../../oblak-tui/src/cloud.rs");
const COMPLETE: &str = include_str!("../../oblak-tui/src/complete.rs");
const MAIN: &str = include_str!("../src/main.rs");

/// A name the wire would accept: lowercase letters, digits and underscores.
fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn push(out: &mut Vec<String>, name: &str) {
    if is_name(name) && !out.iter().any(|had| had == name) {
        out.push(name.to_string());
    }
}

/// Every command the sidecar answers. Each handler in the map is written
/// `"name": (*workspace).method`, and the spacing between the colon and the bracket varies
/// (`"save":      (*workspace).save`), so the name is found by walking back over both.
fn answered() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let marker = "(*workspace).";
    let mut from = 0;
    while let Some(found) = SIDECAR[from..].find(marker) {
        let at = from + found;
        let head = &SIDECAR[..at];
        let bytes = head.as_bytes();
        let mut i = head.len();
        while i > 0 && (bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
            i -= 1;
        }
        if i > 0 && bytes[i - 1] == b':' {
            i -= 1;
            while i > 0 && (bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
                i -= 1;
            }
            if i > 0 && bytes[i - 1] == b'"' {
                let end = i - 1;
                let start = head[..end].rfind('"').map(|j| j + 1).unwrap_or(end);
                push(&mut out, &head[start..end]);
            }
        }
        from = at + marker.len();
    }
    for name in [
        "hello",
        "session",
        "connect",
        "login",
        "login_cancel",
        "logout",
    ] {
        push(&mut out, name);
    }
    out
}

/// The last string literal in `src` before `stop`. `asked` keeps its command third, and its
/// title is sometimes a variable, so counting positions cannot be trusted:
/// `asked(title, "nobody by that name", "person", json!(...))` names the command second.
fn last_literal_before(src: &str, stop: &str) -> Option<String> {
    let end = src.find(stop)?;
    let head = &src[..end];
    let close = head.rfind('"')?;
    let open = head[..close].rfind('"')?;
    Some(head[open + 1..close].to_string())
}

fn commands_in(src: &str, out: &mut Vec<String>) {
    for needle in ["ask(\"", "ask_and(\"", ".send(\""] {
        let mut rest = src;
        while let Some(at) = rest.find(needle) {
            rest = &rest[at + needle.len()..];
            let Some(end) = rest.find('"') else { break };
            push(out, &rest[..end]);
        }
    }
    let mut rest = src;
    while let Some(at) = rest.find("asked(") {
        rest = &rest[at + "asked(".len()..];
        if let Some(name) = last_literal_before(rest, "json!") {
            push(out, &name);
        }
    }
    let mut rest = src;
    while let Some(at) = rest.find("Ask(\"") {
        rest = &rest[at + "Ask(\"".len()..];
        let Some(end) = rest.find('"') else { break };
        push(out, &rest[..end]);
    }
}

fn sent_commands() -> Vec<String> {
    let mut out = Vec::new();
    for src in [APPLY, APP, CARDS, CLOUD, COMPLETE, MAIN] {
        commands_in(src, &mut out);
    }
    out
}

#[test]
fn every_command_the_client_sends_is_one_the_sidecar_answers() {
    let answered = answered();
    assert!(
        answered.len() > 60,
        "the sidecar's commands were read: {} names",
        answered.len()
    );
    let sent = sent_commands();
    assert!(
        sent.len() > 40,
        "the client's sends were read: {} commands",
        sent.len()
    );
    let missing: Vec<&String> = sent
        .iter()
        .filter(|name| !answered.iter().any(|had| had == *name))
        .collect();
    assert!(
        missing.is_empty(),
        "commands the client sends that the sidecar does not answer: {:?}",
        missing
    );
}

#[test]
fn every_command_the_client_sends_is_named_by_the_protocol() {
    let sent = sent_commands();
    let missing: Vec<&String> = sent
        .iter()
        .filter(|name| !PROTOCOL.contains(name.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "commands the client sends that docs/protocol.md never names: {:?}",
        missing
    );
}

#[test]
fn the_reader_finds_every_spelling() {
    let mut found = Vec::new();
    commands_in(
        "app.ask(\"history\", args); c.send(\"send\", b); app.ask(\"history\", a); \
         self.asked(\"Members\", \"nobody\", \"directory\", json!({})); \
         self.ask_and(\"rename\", json!({}), \"renamed\"); \
         Do::Ask(\"save_file\", json!({}), \"saved\")",
        &mut found,
    );
    assert_eq!(
        found,
        vec![
            "history".to_string(),
            "rename".to_string(),
            "send".to_string(),
            "directory".to_string(),
            "save_file".to_string(),
        ]
    );
}
