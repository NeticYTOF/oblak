//! The fixed startup sequence. docs/memory.md rule 4: startup loads four things
//! and nothing else. This list is that rule in code; `test_boot_commands` fails
//! if someone adds a fifth without changing the document.

// Only the two that take no arguments. `sidebar` and `history` both need a team id,
// which arrives on the session line, so they are asked for from the loop the moment
// that id is known - sending them here with `{}` was asking with no workspace, and
// the sidecar answered `no_such_workspace` to a question the UI had not meant to ask.
pub const BOOT: &[&str] = &[
    "hello",   // protocol version and sidecar version
    "session", // stored sessions and their state
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_boot_commands() {
        assert_eq!(BOOT.len(), 2);
        assert_eq!(BOOT[0], "hello");
        assert_eq!(BOOT[1], "session");
    }
}
