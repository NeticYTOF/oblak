//! The fixed startup sequence. docs/memory.md rule 4: startup loads four things
//! and nothing else. This list is that rule in code; `test_boot_commands` fails
//! if someone adds a fifth without changing the document.

pub const BOOT: &[&str] = &[
    "hello",           // protocol version and sidecar version
    "session",         // stored sessions and their state
    "sidebar",         // sections, channels and counts from the sidecar's cache
    "history",         // the open channel's first page, if there is one
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_boot_commands() {
        assert_eq!(BOOT.len(), 4);
        assert_eq!(BOOT[0], "hello");
    }
}
