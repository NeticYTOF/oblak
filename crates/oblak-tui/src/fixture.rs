//! Sample data so the frame can be worked on before the sidecar exists.
//!
//! It is the same file of protocol lines `--fake` reads, so the fixture cannot
//! show anything a real session could not send.

use crate::app::App;

const LINES: &str = include_str!("../../../fixtures/boot.jsonl");

pub fn app() -> App {
    let mut app = App::new("oblak");
    for line in LINES.lines().filter(|line| !line.trim().is_empty()) {
        let line = serde_json::from_str(line).expect("the fixture is made of good lines");
        crate::apply_line(&mut app, &line);
    }
    app
}
