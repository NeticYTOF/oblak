//! A stand-in sidecar for the transport test: it reads the same lines the real one reads,
//! answers a few commands with canned replies, and refuses anything else with the code the
//! real one would use. It exists so a test can put a real process on the other end of the
//! pipe - the reader thread, the write path and the framing all run as they do in life.

use std::io::{BufRead, Write};

fn main() {
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let v: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let id = v.get("id").and_then(|i| i.as_u64()).unwrap_or(0);
        let cmd = v.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
        let reply = match cmd {
            "session" => serde_json::json!({"kind":"reply","id":id,"ok":true,"data":{
                "sessions":[{"team_id":"T1","team_name":"hackclub","user_id":"U1"}]
            }}),
            "channels" => serde_json::json!({"kind":"reply","id":id,"ok":true,"data":{
                "sections":[{"name":"Priority","channel_ids":["C1"]}],
                "channels":[{"id":"C1","name":"general","kind":"channel"}]
            }}),
            "history" => serde_json::json!({"kind":"reply","id":id,"ok":true,"data":{
                "channel":{"id":"C1","name":"general","kind":"channel"},
                "messages":[{"ts":"100.0","user_id":"U1","text":"first thing"}],
                "reached_start":true
            }}),
            other => serde_json::json!({"kind":"reply","id":id,"ok":false,"error":{
                "code":"unknown_cmd",
                "message":format!("no such command: {}", other)
            }}),
        };
        let _ = writeln!(out, "{}", reply);
        let _ = out.flush();
    }
}
