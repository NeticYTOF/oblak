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
    let cleaned: String = last.chars().filter(|c| !c.is_control()).collect();
    // Windows reserves a handful of names for devices in every directory and with any extension:
    // `CON`, `NUL.txt` and `COM1` name a device rather than a file, and a write to one fails with a
    // sentence about a device that reads as a mystery to whoever hits it. An underscore after the
    // stem keeps the name recognisable and makes it a file.
    let (stem, rest) = match cleaned.split_once('.') {
        Some((stem, rest)) => (stem.trim_end(), format!(".{rest}")),
        None => (cleaned.as_str(), String::new()),
    };
    if is_device(stem) {
        return format!("{stem}_{rest}");
    }
    cleaned
}

/// Whether a name is one of Windows' reserved device names. They are reserved in every directory and
/// with any extension, so `NUL`, `nul.txt` and `C:\x\COM1` are all devices rather than files.
fn is_device(stem: &str) -> bool {
    const DEVICES: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    DEVICES.iter().any(|d| d.eq_ignore_ascii_case(stem))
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

    // A file called `CON` is a device rather than a file, and the write fails with a sentence about a
    // device that reads as a mystery. The name keeps its shape and gains an underscore.
    #[test]
    fn a_device_name_becomes_a_file() {
        assert_eq!(safe_name("CON"), "CON_");
        assert_eq!(safe_name("nul.txt"), "nul_.txt");
        assert_eq!(safe_name("COM1.log"), "COM1_.log");
        assert_eq!(safe_name("../../NUL"), "NUL_");
        assert_eq!(safe_name("conference.pdf"), "conference.pdf");
        assert_eq!(safe_name("console.log"), "console.log");
    }
}
