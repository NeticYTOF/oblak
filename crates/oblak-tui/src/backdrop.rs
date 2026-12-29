//! The paper: the colour behind everything, asked of the terminal rather than painted.
//!
//! A cell with a background of its own is solid in every terminal there is, whatever the
//! window's opacity. The terminal's own background is the one thing that can be seen through,
//! so a look changes that instead (OSC 11) and leaves the cells alone. It is this tab's
//! background and nobody else's, and it is given back when oblak leaves.

use std::io::Write;
use std::sync::Mutex;

use ratatui::style::Color;

use crate::theme::{Theme, Token};

/// ask for this theme's ink, paper and cursor
pub fn wear(theme: &Theme) -> String {
    let ask = |what: u8, color: Color| match color {
        Color::Rgb(r, g, b) => format!("\x1b]{what};rgb:{r:02x}/{g:02x}/{b:02x}\x1b\\"),
        _ => String::new(),
    };
    [ask(10, theme.color(Token::Text)), ask(11, theme.paper()), ask(12, theme.color(Token::Accent))].concat()
}

/// ask for whatever the terminal had before
pub const GIVE_BACK: &str = "\x1b]110\x1b\\\x1b]111\x1b\\\x1b]112\x1b\\";

/// whether the terminal is one known not to change its background when it is asked. there
/// the paper is painted, because dark ink on somebody's black window cannot be read
///
/// on windows everything a program says goes through the system's console first, which
/// keeps the question to itself unless the terminal brought a newer one of its own
pub fn deaf(windows: bool, listens: bool, program: Option<&str>, term: Option<&str>) -> bool {
    matches!(program, Some("Apple_Terminal" | "claude-desktop")) || matches!(term, Some("linux" | "dumb")) || windows && !listens
}

/// whether a terminal is a page in an app, which draws each frame several times slower
/// than a terminal does. given more than it can show, it shows less
pub fn page(program: &str) -> bool {
    matches!(program, "claude-desktop" | "vscode" | "Hyper" | "Tabby")
}

/// the name a terminal goes by. Windows Terminal gives none, and one that was started from
/// another terminal still carries that one's name, which is not its own
pub fn named(windows_terminal: bool, program: Option<String>) -> Option<String> {
    program.filter(|_| !windows_terminal)
}

fn named_here() -> Option<String> {
    named(std::env::var_os("WT_SESSION").is_some(), std::env::var("TERM_PROGRAM").ok())
}

/// the same, for the terminal oblak is in
pub fn page_here() -> bool {
    page(&named_here().unwrap_or_default())
}

/// the same, for the terminal oblak is in
pub fn deaf_here() -> bool {
    let program = named_here();
    let listens = std::env::var_os("WT_SESSION").is_some() || matches!(program.as_deref(), Some("WezTerm" | "ghostty"));
    deaf(cfg!(windows), listens, program.as_deref(), std::env::var("TERM").ok().as_deref())
}

/// write one of the above to the terminal, or to whatever stands in for one
pub fn send(out: &mut impl Write, said: &str) {
    let _ = out.write_all(said.as_bytes());
    let _ = out.flush();
}

/// what a terminal was last asked for, which is nothing while it has its own colours
#[derive(Debug, Default)]
pub struct Worn(String);

impl Worn {
    /// ask for this, if it is not what was asked for last. asking for nothing gives the
    /// terminal back, and one that was never asked is not told anything
    pub fn change(&mut self, out: &mut impl Write, asked: String) {
        if asked == self.0 {
            return;
        }
        send(out, if asked.is_empty() { GIVE_BACK } else { asked.as_str() });
        self.0 = asked;
    }
}

/// kept here and not in the event loop, because the panic hook has to give the terminal back
/// too, and a hook can reach nothing of the loop's
static WORN: Mutex<Worn> = Mutex::new(Worn(String::new()));

/// the same, for the terminal oblak is in
pub fn change(asked: String) {
    // a panic hook must never wait here, since its own thread may be what holds the lock
    if let Ok(mut worn) = WORN.try_lock() {
        worn.change(&mut std::io::stdout(), asked);
    }
}

/// a profile for Windows Terminal, which only lets a window be seen through when a profile
/// says so: a program cannot ask for that itself. it is a file of oblak's own that adds one
/// entry to the menu of new tabs, and changes no other profile
pub fn profile(program: &str) -> String {
    let profile = serde_json::json!({
        "profiles": [{
            "name": "oblak",
            "commandline": format!("\"{program}\""),
            "startingDirectory": "%USERPROFILE%",
            "tabTitle": "oblak",
            "opacity": 78,
            "useAcrylic": true,
            "padding": "14, 10, 14, 10",
            "scrollbarState": "hidden"
        }]
    });
    serde_json::to_string_pretty(&profile).unwrap_or_default()
}

/// where that file goes, for this person only
pub fn profile_path() -> Option<std::path::PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let folder = ["Microsoft", "Windows Terminal", "Fragments", "oblak", "oblak.json"];
    Some(folder.iter().fold(std::path::PathBuf::from(local), |path, part| path.join(part)))
}

/// whether a terminal has the octant characters the scenery is drawn in. they are new, and
/// one that does not know them shows an empty box for each
pub fn fine(windows_terminal: bool, program: &str, term: &str) -> bool {
    windows_terminal
        || matches!(program, "WezTerm" | "ghostty")
        || term.contains("kitty")
        || term.contains("ghostty")
}

/// the same, asked of where this is running
pub fn fine_here() -> bool {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    fine(!var("WT_SESSION").is_empty(), &var("TERM_PROGRAM"), &var("TERM"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looks::Look;

    #[test]
    fn a_look_asks_for_its_paper_and_nothing_is_left_changed_after() {
        let asked = wear(&Theme::of(Look::Marble));
        assert!(asked.contains("\x1b]11;rgb:fb/fa/f6\x1b\\"), "{asked:?}");
        for (what, back) in [("10", "110"), ("11", "111"), ("12", "112")] {
            assert!(asked.contains(&format!("\x1b]{what};")));
            assert!(GIVE_BACK.contains(&format!("\x1b]{back}\x1b\\")), "{what} is not given back");
        }
    }

    #[test]
    fn a_terminal_is_asked_once_for_each_look_and_given_back_once() {
        let mut worn = Worn::default();
        let mut said: Vec<u8> = Vec::new();
        // one that was never asked has nothing to be given back
        worn.change(&mut said, String::new());
        assert!(said.is_empty());
        for look in [Look::Marble, Look::Marble, Look::Koi, Look::Koi] {
            worn.change(&mut said, wear(&Theme::of(look)));
        }
        worn.change(&mut said, String::new());
        worn.change(&mut said, String::new());
        let (marble, koi) = (wear(&Theme::of(Look::Marble)), wear(&Theme::of(Look::Koi)));
        // the bytes and not the name: 111 is what brings back the terminal's own background
        let back = "\x1b]110\x1b\\\x1b]111\x1b\\\x1b]112\x1b\\";
        assert_eq!(String::from_utf8(said).unwrap(), format!("{marble}{koi}{back}"));
    }

    #[test]
    fn a_paper_with_no_numbers_is_not_asked_for() {
        let mut theme = Theme::default();
        theme.set(Token::Bg, Color::Reset);
        assert!(!wear(&theme).contains("\x1b]11;"));
    }

    #[test]
    fn the_profile_is_oblaks_own_and_names_the_program() {
        let said = profile("C:\\some where\\oblak.exe");
        let read: serde_json::Value = serde_json::from_str(&said).unwrap();
        assert_eq!(read["profiles"][0]["commandline"], "\"C:\\some where\\oblak.exe\"");
        // one profile and nothing else, so it cannot reach the defaults or anybody's own
        assert_eq!(read.as_object().unwrap().len(), 1);
        assert_eq!(read["profiles"].as_array().unwrap().len(), 1);
        assert!(read["profiles"][0].get("updates").is_none());
    }

    #[test]
    fn a_terminal_that_does_not_listen_is_known() {
        assert!(deaf(false, false, Some("Apple_Terminal"), None));
        assert!(deaf(false, false, None, Some("linux")));
        assert!(!deaf(false, false, None, None));
        assert!(!deaf(false, false, Some("ghostty"), Some("xterm-256color")));
        // windows: only the ones known to pass it on
        assert!(!deaf(true, true, None, None));
        assert!(deaf(true, false, None, None));
        assert!(deaf(true, false, Some("claude-desktop"), Some("xterm-256color")));
        // Windows Terminal, opened from the panel in the claude app
        assert_eq!(named(true, Some("claude-desktop".into())), None);
        assert_eq!(named(false, Some("claude-desktop".into())).as_deref(), Some("claude-desktop"));
        assert!(page("claude-desktop") && !page("WezTerm") && !page(""));
    }
}
