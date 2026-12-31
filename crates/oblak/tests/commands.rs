//! Every command the client sends is a command the protocol names.
//!
//! The sidecar keeps the page honest in one direction - `docevents_test.go` and `doccommands_test.go` fail when
//! `docs/protocol.md` names an event or a command that nothing implements. Nothing checked the other direction,
//! which is the client: a command added to the loop could be a name the page and the sidecar have never agreed
//! on, and the only sign would be a refusal at runtime (review-log 821).
//!
//! Both files are read at compile time, so this cannot drift from the tree it is built in. The comparison is a
//! substring, which is coarse on purpose: `protocol.md` names a command in a table as `` `name` `` and in the
//! wire list as `name{args}`, and a name that appears in neither is the thing worth failing on.

const MAIN: &str = include_str!("../src/main.rs");
const PROTOCOL: &str = include_str!("../../../docs/protocol.md");

/// Every `send("name"` in the client, in the order it appears, without duplicates.
fn sent_commands(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = src;
    while let Some(at) = rest.find(".send(\"") {
        rest = &rest[at + 7..];
        let Some(end) = rest.find('"') else { break };
        let name = &rest[..end];
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            if !out.iter().any(|n| n == name) {
                out.push(name.to_string());
            }
        }
    }
    out
}

#[test]
fn every_command_the_client_sends_is_named_by_the_protocol() {
    let sent = sent_commands(MAIN);
    assert!(
        sent.len() > 40,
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
fn the_reader_finds_the_sends_it_is_given() {
    let found = sent_commands("let x = c.send(\"history\", args); let y = c.send(\"history\", a); c.send(\"send\", b);");
    assert_eq!(found, vec!["history".to_string(), "send".to_string()]);
}
