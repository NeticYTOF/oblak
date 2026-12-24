//! Emoji, by the names Slack has for them.
//!
//! The glyphs and most of the names are the `emojis` crate's, which knows them as
//! GitHub does. Slack agrees on the old ones and calls many of the newer ones by
//! what Unicode calls them, so both are looked up, and what differs from both is
//! in `OTHER`. A name nobody knows is somebody's own emoji and stays a name.

use emojis::{Emoji, SkinTone};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Slack's name for an emoji that GitHub and Unicode both call something else.
const OTHER: &[(&str, &str)] = &[
    ("face_with_rolling_eyes", "\u{1f644}"),
    ("robot_face", "\u{1f916}"),
    ("lion_face", "\u{1f981}"),
    ("unicorn_face", "\u{1f984}"),
    ("cheese_wedge", "\u{1f9c0}"),
    ("dromedary_camel", "\u{1f42a}"),
    ("european_post_office", "\u{1f3e4}"),
    ("satellite", "\u{1f6f0}\u{fe0f}"),
    ("satellite_antenna", "\u{1f4e1}"),
    ("umbrella", "\u{2602}\u{fe0f}"),
    ("umbrella_with_rain_drops", "\u{2614}"),
    ("snowman", "\u{2603}\u{fe0f}"),
    ("snowman_without_snow", "\u{26c4}"),
    ("dark_sunglasses", "\u{1f576}\u{fe0f}"),
    ("golf", "\u{26f3}"),
    ("keycap_star", "*\u{fe0f}\u{20e3}"),
    ("simple_smile", "\u{1f642}"),
    ("thinking_face", "\u{1f914}"),
    ("hugging_face", "\u{1f917}"),
    ("the_horns", "\u{1f918}"),
    ("sign_of_the_horns", "\u{1f918}"),
    ("hand_with_index_and_middle_fingers_crossed", "\u{1f91e}"),
    ("crossed_fingers", "\u{1f91e}"),
    ("i_love_you_hand_sign", "\u{1f91f}"),
    ("middle_finger", "\u{1f595}"),
    ("reversed_hand_with_middle_finger_extended", "\u{1f595}"),
    ("spock-hand", "\u{1f596}"),
    ("raised_hand_with_fingers_splayed", "\u{1f590}\u{fe0f}"),
    ("face_with_cowboy_hat", "\u{1f920}"),
    ("smiling_face_with_3_hearts", "\u{1f970}"),
    ("grinning_face_with_star_eyes", "\u{1f929}"),
    ("face_palm", "\u{1f926}"),
    ("facepalm", "\u{1f926}"),
    ("shrug", "\u{1f937}"),
    ("mostly_sunny", "\u{1f324}\u{fe0f}"),
    ("sun_small_cloud", "\u{1f324}\u{fe0f}"),
    ("partly_sunny_rain", "\u{1f326}\u{fe0f}"),
    ("rain_cloud", "\u{1f327}\u{fe0f}"),
    ("snow_cloud", "\u{1f328}\u{fe0f}"),
    ("lightning", "\u{1f329}\u{fe0f}"),
    ("thunder_cloud_and_rain", "\u{26c8}\u{fe0f}"),
    ("knife_fork_plate", "\u{1f37d}\u{fe0f}"),
    ("three_button_mouse", "\u{1f5b1}\u{fe0f}"),
    ("lower_left_ballpoint_pen", "\u{1f58a}\u{fe0f}"),
    ("lower_left_paintbrush", "\u{1f58c}\u{fe0f}"),
    ("lower_left_crayon", "\u{1f58d}\u{fe0f}"),
    ("helmet_with_white_cross", "\u{26d1}\u{fe0f}"),
    ("sports_medal", "\u{1f3c5}"),
    ("medal", "\u{1f396}\u{fe0f}"),
    ("face_with_finger_covering_closed_lips", "\u{1f92b}"),
    ("shocked_face_with_exploding_head", "\u{1f92f}"),
    ("serious_face_with_symbols_covering_mouth", "\u{1f92c}"),
    ("smiling_face_with_smiling_eyes_and_hand_covering_mouth", "\u{1f92d}"),
    ("face_with_one_eyebrow_raised", "\u{1f928}"),
    ("grinning_face_with_one_large_and_one_small_eye", "\u{1f92a}"),
    ("face_with_open_mouth_vomiting", "\u{1f92e}"),
    ("face_with_open_mouth_and_cold_sweat", "\u{1f630}"),
    ("flag-england", "\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}"),
    ("flag-scotland", "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}"),
    ("flag-wales", "\u{1f3f4}\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}"),
];

/// What the picker opens on, before anything is typed.
pub const USUAL: &[&str] = &[
    "+1", "white_check_mark", "eyes", "joy", "heart", "tada", "raised_hands", "pray", "fire", "rocket", "100", "wave",
    "clap", "thinking_face", "sob", "sweat_smile", "slightly_smiling_face", "heart_eyes", "sparkles", "bow", "saluting_face",
    "skull", "warning", "x", "-1", "coffee", "bug", "ok_hand", "muscle", "see_no_evil",
];

/// Lower case, with one kind of join between the words.
fn plain(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.truncate(out.trim_end_matches('_').len());
    out
}

/// Slack's own name for one, as near as can be told.
fn slack(emoji: &'static Emoji) -> String {
    if let Some((name, _)) = OTHER.iter().find(|(_, glyph)| *glyph == emoji.as_str()) {
        return (*name).to_owned();
    }
    let by_name = plain(emoji.name());
    if let Some(land) = by_name.strip_prefix("flag_") {
        let letters: String = emoji.as_str().chars().filter_map(letter).collect();
        return format!("flag-{}", if letters.is_empty() { land } else { letters.as_str() });
    }
    match emoji.shortcode() {
        // what was there before the names went their own ways
        Some(code) if emoji.emoji_version() <= emojis::EmojiVersion::new(1, 0) => code.to_owned(),
        _ if !by_name.is_empty() => by_name,
        code => code.unwrap_or_default().to_owned(),
    }
}

/// The letter a regional indicator stands for.
fn letter(c: char) -> Option<char> {
    let at = (c as u32).checked_sub(0x1f1e6).filter(|at| *at < 26)?;
    Some((b'a' + at as u8) as char)
}

static INDEX: LazyLock<HashMap<String, &'static Emoji>> = LazyLock::new(|| {
    let mut index = HashMap::with_capacity(6000);
    for emoji in emojis::iter() {
        for code in emoji.shortcodes() {
            index.insert(code.to_owned(), emoji);
        }
    }
    for emoji in emojis::iter() {
        index.entry(plain(emoji.name())).or_insert(emoji);
        for code in emoji.shortcodes() {
            index.entry(plain(code)).or_insert(emoji);
        }
    }
    for (name, glyph) in OTHER {
        if let Some(emoji) = emojis::get(glyph) {
            index.insert((*name).to_owned(), emoji);
        }
    }
    index
});

fn find(name: &str) -> Option<&'static Emoji> {
    if let Some(emoji) = INDEX.get(name) {
        return Some(emoji);
    }
    if let Some(land) = name.strip_prefix("flag-") {
        let both: String = land
            .bytes()
            .filter_map(|b| b.is_ascii_lowercase().then(|| char::from_u32(0x1f1e6 + u32::from(b - b'a'))).flatten())
            .collect();
        return emojis::get(&both);
    }
    let name = name.to_lowercase();
    let name = match name.split_once("ale-") {
        // male-technologist, female-technologist
        Some(("m", what)) => format!("man_{what}"),
        Some(("fem", what)) => format!("woman_{what}"),
        _ => name,
    };
    let name = plain(&name);
    INDEX.get(&name).or_else(|| INDEX.get(name.strip_prefix("large_")?)).copied()
}

/// The glyph for a name, with the skin tone it asks for.
pub fn glyph(name: &str) -> Option<&'static str> {
    let name = name.trim_matches(':');
    let (name, tone) = match name.split_once("::skin-tone-") {
        Some((name, tone)) => (name, tone),
        None => (name, ""),
    };
    let emoji = find(name)?;
    let tone = match tone {
        "2" => SkinTone::Light,
        "3" => SkinTone::MediumLight,
        "4" => SkinTone::Medium,
        "5" => SkinTone::MediumDark,
        "6" => SkinTone::Dark,
        _ => return Some(emoji.as_str()),
    };
    Some(emoji.with_skin_tone(tone).unwrap_or(emoji).as_str())
}

/// What else Slack might call it, for when it does not know the first name.
pub fn others(name: &str) -> Vec<String> {
    let Some(emoji) = find(name) else { return Vec::new() };
    let mut out = vec![slack(emoji), plain(emoji.name())];
    out.extend(emoji.shortcodes().map(str::to_owned));
    let mut seen = vec![name.to_owned()];
    out.retain(|other| {
        let new = !other.is_empty() && !seen.contains(other);
        seen.push(other.clone());
        new
    });
    out
}

/// One that was found, by the name to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    /// None is one of the workspace's own, which a terminal has no glyph for.
    pub glyph: Option<&'static str>,
}

/// The ones that fit what was typed: names that are it, names that begin with it,
/// names that have it. `own` are the workspace's.
pub fn search(query: &str, own: &[String], limit: usize) -> Vec<Found> {
    let query = plain(query.trim_matches(':'));
    let raw = query.as_str();
    if raw.is_empty() {
        let usual = USUAL.iter().map(|name| Found { name: (*name).to_owned(), glyph: glyph(name) });
        return usual.chain(own.iter().map(|name| Found { name: name.clone(), glyph: None })).take(limit).collect();
    }
    let rank = |name: &str| match name.find(raw) {
        Some(0) if name.len() == raw.len() => Some(0),
        Some(0) => Some(1),
        Some(at) if name[..at].ends_with(['_', '-']) => Some(2),
        Some(_) => Some(3),
        None => None,
    };
    let mut found: Vec<(u8, usize, Found)> = Vec::new();
    for emoji in emojis::iter() {
        let best = emoji.shortcodes().filter_map(rank).chain(rank(&plain(emoji.name()))).min();
        if let Some(best) = best {
            let name = slack(emoji);
            found.push((best, name.len(), Found { name, glyph: Some(emoji.as_str()) }));
        }
    }
    for name in own {
        if let Some(best) = rank(&plain(name)) {
            found.push((best, name.len(), Found { name: name.clone(), glyph: None }));
        }
    }
    found.sort_by_key(|(rank, len, _)| (*rank, *len));
    found.into_iter().take(limit).map(|(_, _, found)| found).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_slack_sends_become_what_they_are() {
        for (name, want) in [
            ("+1", "👍"), ("-1", "👎"), ("joy", "😂"), ("smile", "😄"), ("laughing", "😆"), ("sob", "😭"),
            ("thinking_face", "🤔"), ("white_check_mark", "✅"), ("heavy_check_mark", "✔️"), ("heart", "❤️"),
            ("rolling_on_the_floor_laughing", "🤣"), ("face_with_rolling_eyes", "🙄"), ("hugging_face", "🤗"),
            ("saluting_face", "🫡"), ("melting_face", "🫠"), ("flag-gb", "🇬🇧"), ("flag-pt", "🇵🇹"),
            ("+1::skin-tone-4", "👍🏽"), ("wave::skin-tone-6", "👋🏿"), ("tada::skin-tone-2", "🎉"),
            ("large_green_circle", "🟢"), ("male-technologist", "👨‍💻"), ("man-shrugging", "🤷‍♂️"),
            ("100", "💯"), ("eyes", "👀"), ("warning", "⚠️"), ("x", "❌"), (":fire:", "🔥"), ("hot_face", "🥵"),
        ] {
            assert_eq!(glyph(name), Some(want), "{name}");
        }
        for name in ["party-parrot", "", "::", "flag-", "flag-é", "::skin-tone-9"] {
            assert_eq!(glyph(name), None, "{name}");
        }
    }

    #[test]
    fn what_the_picker_sends_is_a_name_that_comes_back_as_the_same_glyph() {
        let mut wrong = Vec::new();
        for emoji in emojis::iter() {
            let name = slack(emoji);
            if glyph(&name) != Some(emoji.as_str()) {
                wrong.push(format!("{} is {name:?} and comes back as {:?}", emoji.as_str(), glyph(&name)));
            }
        }
        assert!(wrong.is_empty(), "{} of them:\n{}", wrong.len(), wrong.join("\n"));
        assert!(USUAL.iter().all(|name| glyph(name).is_some()));
    }

    #[test]
    fn searching_puts_the_closest_name_first() {
        let own = vec!["party-parrot".to_owned(), "fire-drill".to_owned()];
        assert_eq!(search("fire", &own, 9)[0].name, "fire");
        assert_eq!(search(":thinking", &own, 9)[0].name, "thinking_face");
        assert!(search("parrot", &own, 9).iter().any(|found| found.name == "party-parrot" && found.glyph.is_none()));
        assert_eq!(search("", &own, 5).len(), 5);
        assert!(search("zzzzz", &own, 5).is_empty());
        assert!(others("thinking").contains(&"thinking_face".to_owned()));
    }
}
