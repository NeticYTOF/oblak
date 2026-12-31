//! Every command the client sends is a command the protocol names.
//!
//! The sidecar keeps the page honest in one direction - its own tests fail when `docs/protocol.md` names an
//! event or a command that nothing implements. Nothing checked the other direction, which is the client: a
//! command could be sent that the page and the sidecar have never agreed on, and the only sign would be a
//! refusal at runtime.
//!
//! The client sends through `App::ask` here rather than through an IPC handle, so both spellings are read:
//! `ask("name", ...)` and `.send("name", ...)`. The three files that carry them are included at compile time,
//! so this cannot drift from the tree it is built in. The comparison is a substring on purpose - the page names
//! a command in a table as `` `name` `` and in the wire list as `name{args}`, and a name that appears in neither
//! is the thing worth failing on.

const APPLY: &str = include_str!("../../oblak-tui/src/apply.rs");
const APP: &str = include_str!("../../oblak-tui/src/app.rs");
const MAIN: &str = include_str!("../src/main.rs");
const PROTOCOL: &str = include_str!("../../../docs/protocol.md");

/// Every command the client sends in one source, in order, without duplicates.
fn commands_in(src: &str, out: &mut Vec<String>) {
    for needle in ["ask(\"", ".send(\""] {
        let mut rest = src;
        while let Some(at) = rest.find(needle) {
            rest = &rest[at + needle.len()..];
            let Some(end) = rest.find('"') else { break };
            let name = &rest[..end];
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                if !out.iter().any(|n| n == name) {
                    out.push(name.to_string());
                }
            }
        }
    }
}

fn sent_commands() -> Vec<String> {
    let mut out = Vec::new();
    for src in [APPLY, APP, MAIN] {
        commands_in(src, &mut out);
    }
    out
}

#[test]
fn every_command_the_client_sends_is_named_by_the_protocol() {
    let sent = sent_commands();
    assert!(
        sent.len() > 10,
        "the client's sends were read: {} commands",
        sent.len()
    );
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
fn the_reader_finds_both_spellings() {
    let mut found = Vec::new();
    commands_in(
        "app.ask(\"history\", args); c.send(\"send\", b); app.ask(\"history\", a);",
        &mut found,
    );
    assert_eq!(found, vec!["history".to_string(), "send".to_string()]);
}
