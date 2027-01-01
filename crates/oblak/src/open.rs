//! Handing a file or a link to the desktop.
//!
//! This used to be `cmd /C start "" <target>`, and that was wrong twice over. cmd
//! re-parses what it is given, so a `&` inside a url - which every url with two query
//! parameters has - or inside a file name someone shared starts a second command. And
//! `start` opens whatever scheme it is handed, including one that runs a program.
//!
//! `explorer` takes the target as one argument and never re-parses it, and only the
//! schemes a chat client has any business opening are allowed through.

use std::io;

/// The schemes a link may use. A message can hold any url it likes; these open a page or
/// a mail composer, which is the whole of what this client needs to do with a link.
const SCHEMES: [&str; 3] = ["http://", "https://", "mailto:"];

/// Whether a link is one this client will hand to Windows.
pub fn link_allowed(link: &str) -> bool {
    let link = link.trim();
    if link.is_empty() || link.chars().any(char::is_control) {
        return false;
    }
    let lower = link.to_ascii_lowercase();
    SCHEMES.iter().any(|scheme| lower.starts_with(*scheme))
}

/// Hand a file or a link to the desktop's own opener. A terminal cannot draw a web page
/// or a picture, so this is the one place it asks the desktop to.
pub fn with_desktop(target: &str) -> io::Result<()> {
    std::process::Command::new("explorer")
        .arg(target)
        .spawn()
        .map(|_| ())
}

/// A shared file's name is not a path.
///
/// The name comes from Slack, which took it from whoever uploaded the file, so it is a
/// suggestion from the other side of the wire. Only the last component is kept: a name
/// of `..\..\Windows\System32\calc.exe` saves `calc.exe` into the save directory instead
/// of writing over something that matters. An empty result means "no usable name", and
/// the caller falls back to the file id.
pub fn safe_name(name: &str) -> String {
    let last = name
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or("")
        .trim();
    if last.is_empty() || last == "." || last == ".." {
        return String::new();
    }
    last.chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // A url with a query string is the ordinary case and it was the dangerous one:
    // `cmd /C start "" https://example.com/?a=1&b=2` runs `b=2` as a command.
    #[test]
    fn a_query_string_is_still_a_link() {
        assert!(link_allowed("https://example.com/?a=1&b=2"));
        assert!(link_allowed("  https://example.com/x  "));
        assert!(link_allowed("HTTP://EXAMPLE.COM"));
        assert!(link_allowed("mailto:someone@example.com"));
    }

    // Anything that is not a page or an address is refused rather than handed over: a
    // `file:` url starts a program, and a scheme the desktop does not know can do worse
    // than fail.
    #[test]
    fn only_pages_and_addresses_get_through() {
        assert!(!link_allowed("javascript:alert(1)"));
        assert!(!link_allowed("file:///C:/Windows/System32/calc.exe"));
        assert!(!link_allowed("cmd:/C calc"));
        assert!(!link_allowed("ms-settings:privacy"));
        assert!(!link_allowed("https://example.com/\ncalc"));
        assert!(!link_allowed(""));
        assert!(!link_allowed("   "));
    }

    // The name of a shared file is a name, not a route out of the save directory.
    #[test]
    fn a_shared_files_name_is_not_a_path() {
        assert_eq!(safe_name("report.pdf"), "report.pdf");
        assert_eq!(safe_name("../../Windows/System32/calc.exe"), "calc.exe");
        assert_eq!(safe_name(r"..\..\boot.ini"), "boot.ini");
        assert_eq!(safe_name("C:/Windows/notepad.exe"), "notepad.exe");
        assert_eq!(safe_name(".."), "");
        assert_eq!(safe_name("."), "");
        assert_eq!(safe_name(""), "");
        assert_eq!(safe_name("a\u{0}b.txt"), "ab.txt");
        assert_eq!(safe_name("  spaced.txt  "), "spaced.txt");
    }
}
