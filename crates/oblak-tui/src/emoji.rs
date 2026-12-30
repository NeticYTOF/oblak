//! Emoji by the names Slack has for them.
//!
//! The glyphs and most of the names are the `emojis` crate's, which knows them as GitHub does.
//! Slack agrees on the old ones and calls many of the newer ones by what Unicode calls them, so both
//! are looked up, and what differs from both is in `OTHER`. A name nobody knows is a workspace's own
//! emoji and stays a name (review-log 689).

use emojis::{Emoji, SkinTone};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Slack's name for an emoji that GitHub and Unicode both call something else. Where one glyph has
/// two rows, the first is the name that is sent.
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
    ("crossed_fingers", "\u{1f91e}"),
    ("hand_with_index_and_middle_fingers_crossed", "\u{1f91e}"),
    ("i_love_you_hand_sign", "\u{1f91f}"),
    ("middle_finger", "\u{1f595}"),
    ("reversed_hand_with_middle_finger_extended", "\u{1f595}"),
    ("spock-hand", "\u{1f596}"),
    ("raised_hand_with_fingers_splayed", "\u{1f590}\u{fe0f}"),
    ("face_with_cowboy_hat", "\u{1f920}"),
    ("smiling_face_with_3_hearts", "\u{1f970}"),
    ("grinning_face_with_star_eyes", "\u{1f929}"),
    ("face_palm", "\u{1f926}"),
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

/// Two names for one emoji, where the name the picker sends and the one Slack answers with can differ.
/// Only what this repository already records is here, and that Slack answers with the other name was
/// never seen on the wire. A pair that is missing is still one emoji where both names draw one glyph
/// (review-log 727, 728).
const SAME: &[(&str, &str)] = &[
    // the picker's first page (`EMOJI`, app.rs) sends the first, and the test below of the names slack
    // sends has both.
    ("thumbsup", "+1"),
    // the four glyphs that have two rows in `OTHER`: both names are down as slack's there, and the
    // picker's search offers both.
    ("the_horns", "sign_of_the_horns"),
    ("crossed_fingers", "hand_with_index_and_middle_fingers_crossed"),
    ("middle_finger", "reversed_hand_with_middle_finger_extended"),
    ("mostly_sunny", "sun_small_cloud"),
];

/// Whether two names are the same emoji: the same name, a pair in `SAME`, or two names that draw the
/// same glyph. Every match of a reaction by its name asks here. A tone has to be the same as well,
/// because it is part of the name Slack has for the reaction, and each tone is drawn as its own
/// (review-log 727, 728).
pub fn same_emoji(a: &str, b: &str) -> bool {
    let (a, tone_a) = a.split_once("::skin-tone-").unwrap_or((a, ""));
    let (b, tone_b) = b.split_once("::skin-tone-").unwrap_or((b, ""));
    tone_a == tone_b
        && (a == b
            || SAME
                .iter()
                .any(|&(x, y)| (a == x && b == y) || (a == y && b == x))
            // a name with no glyph is a workspace's own, and two of those are not each other.
            || glyph(a).is_some_and(|drawn| glyph(b) == Some(drawn)))
}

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

/// The letter a regional indicator stands for.
fn letter(c: char) -> Option<char> {
    let at = (c as u32).checked_sub(0x1f1e6).filter(|at| *at < 26)?;
    Some((b'a' + at as u8) as char)
}

/// Whether GitHub's names for one are Slack's too: they are for what was there before the two went
/// their own ways, unless `OTHER` says different.
fn agreed(emoji: &Emoji) -> bool {
    emoji.emoji_version() <= emojis::EmojiVersion::new(1, 0)
        && !OTHER.iter().any(|(_, glyph)| *glyph == emoji.as_str())
}

/// Slack's own name for one, as near as can be told.
fn slack(emoji: &'static Emoji) -> String {
    if let Some((name, _)) = OTHER.iter().find(|(_, glyph)| *glyph == emoji.as_str()) {
        return (*name).to_string();
    }
    let by_name = plain(emoji.name());
    if let Some(land) = by_name.strip_prefix("flag_") {
        let letters: String = emoji.as_str().chars().filter_map(letter).collect();
        return format!("flag-{}", if letters.is_empty() { land } else { letters.as_str() });
    }
    match emoji.shortcode() {
        Some(code) if agreed(emoji) => code.to_string(),
        _ if !by_name.is_empty() => by_name,
        code => code.unwrap_or_default().to_string(),
    }
}

/// Every name to its emoji. Built the first time a name is looked up and kept, because a frame looks
/// one up for every reaction it draws.
static INDEX: LazyLock<HashMap<String, &'static Emoji>> = LazyLock::new(|| {
    let mut index = HashMap::with_capacity(6000);
    for emoji in emojis::iter() {
        for code in emoji.shortcodes() {
            index.insert(code.to_string(), emoji);
        }
    }
    for emoji in emojis::iter() {
        for name in std::iter::once(emoji.name()).chain(emoji.shortcodes()) {
            // `+1` is `1` once it is plain, and a time in a message, `10:1:30`, would grow a thumb
            let name = plain(name);
            if name.chars().any(char::is_alphabetic) {
                index.entry(name).or_insert(emoji);
            }
        }
    }
    for (name, glyph) in OTHER {
        if let Some(emoji) = emojis::get(glyph) {
            index.insert((*name).to_string(), emoji);
        }
    }
    index
});

/// The names a search looks through: for each emoji, the ones Slack takes. A name that is somebody
/// else's by the time it comes back is left out, so what is picked is what is sent.
static OFFERED: LazyLock<Vec<(Vec<String>, &'static Emoji)>> = LazyLock::new(|| {
    emojis::iter()
        .map(|emoji| {
            let mut names = vec![slack(emoji)];
            for (name, glyph) in OTHER {
                if *glyph == emoji.as_str() {
                    names.push((*name).to_string());
                }
            }
            if agreed(emoji) {
                names.extend(emoji.shortcodes().map(str::to_string));
            }
            names.retain(|name| glyph(name) == Some(emoji.as_str()));
            (names, emoji)
        })
        .collect()
});

fn find(name: &str) -> Option<&'static Emoji> {
    // Slack's names are lower case and one word. A message is searched for them between any two
    // colons, so `note: x: y` and `A:B:C` have to be nobody's name.
    let fits = |c: char| (c.is_alphanumeric() && !c.is_uppercase()) || matches!(c, '_' | '-' | '+');
    if !name.chars().all(fits) {
        return None;
    }
    if let Some(emoji) = INDEX.get(name) {
        return Some(*emoji);
    }
    if let Some(land) = name.strip_prefix("flag-") {
        let both: String = land
            .bytes()
            .filter(|b| b.is_ascii_lowercase())
            .filter_map(|b| char::from_u32(0x1f1e6 + u32::from(b - b'a')))
            .collect();
        return emojis::get(&both);
    }
    let name = match name.split_once("ale-") {
        // male-technologist, female-technologist
        Some(("m", what)) => plain(&format!("man_{what}")),
        Some(("fem", what)) => plain(&format!("woman_{what}")),
        _ => plain(name),
    };
    INDEX
        .get(&name)
        .or_else(|| INDEX.get(name.strip_prefix("large_")?))
        .copied()
}

/// Slack's number for a tone. `1` is no tone, which is how the picker's keys count too.
fn tone_of(number: u8) -> Option<SkinTone> {
    match number {
        2 => Some(SkinTone::Light),
        3 => Some(SkinTone::MediumLight),
        4 => Some(SkinTone::Medium),
        5 => Some(SkinTone::MediumDark),
        6 => Some(SkinTone::Dark),
        _ => None,
    }
}

/// The glyph for a name, with the tone it asks for if it is one that takes a tone.
pub fn glyph(name: &str) -> Option<&'static str> {
    let name = name.trim_matches(':');
    let (name, tone) = name.split_once("::skin-tone-").unwrap_or((name, ""));
    let toned = tone.parse().ok().and_then(|number| toned(name, number));
    toned.or_else(|| find(name).map(|emoji| emoji.as_str()))
}

/// The glyph for a name in one of Slack's tones, or nothing when the emoji takes none.
pub fn toned(name: &str, number: u8) -> Option<&'static str> {
    let tone = tone_of(number)?;
    find(name)?.with_skin_tone(tone).map(|emoji| emoji.as_str())
}

/// Slack's name for a glyph.
pub fn name(glyph: &str) -> Option<String> {
    emojis::get(glyph).map(slack)
}

/// How well a name fits what was typed, least first: it is the name, it begins it, it begins a word
/// in it, it is somewhere in it.
pub fn rank(query: &str, name: &str) -> Option<u8> {
    match name.find(query)? {
        0 if name.len() == query.len() => Some(0),
        0 => Some(1),
        at if name[..at].ends_with(['_', '-']) => Some(2),
        _ => Some(3),
    }
}

/// The names that have what was typed in them, closest first, each with its glyph.
pub fn search(query: &str, limit: usize) -> Vec<(String, &'static str)> {
    let mut found: Vec<(u8, usize, &str, &'static str)> = OFFERED
        .iter()
        .filter_map(|(names, emoji)| {
            let (rank, len, name) = names
                .iter()
                .filter_map(|name| Some((rank(query, name)?, name.len(), name.as_str())))
                .min()?;
            Some((rank, len, name, emoji.as_str()))
        })
        .collect();
    found.sort_by_key(|(rank, len, _, _)| (*rank, *len));
    found
        .into_iter()
        .take(limit)
        .map(|(_, _, name, glyph)| (name.to_string(), glyph))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_slack_sends_become_what_they_are() {
        for (name, want) in [
            ("+1", "👍"),
            ("thumbsup", "👍"),
            ("-1", "👎"),
            ("joy", "😂"),
            ("smile", "😄"),
            ("thinking_face", "🤔"),
            ("white_check_mark", "✅"),
            ("heart", "❤️"),
            ("rolling_on_the_floor_laughing", "🤣"),
            ("face_with_rolling_eyes", "🙄"),
            ("saluting_face", "🫡"),
            ("flag-gb", "🇬🇧"),
            ("+1::skin-tone-4", "👍🏽"),
            ("wave::skin-tone-6", "👋🏿"),
            // one that takes no tone keeps its glyph
            ("tada::skin-tone-2", "🎉"),
            ("large_green_circle", "🟢"),
            ("male-technologist", "👨‍💻"),
            ("man-shrugging", "🤷‍♂️"),
            ("100", "💯"),
            (":fire:", "🔥"),
        ] {
            assert_eq!(glyph(name), Some(want), "{name}");
        }
        for name in ["party-parrot", "", "::", "flag-", "flag-é", "::skin-tone-9"] {
            assert_eq!(glyph(name), None, "{name}");
        }
    }

    // A message is looked through between any two colons, so words and times that are not a
    // shortcode have to stay words and times.
    #[test]
    fn what_only_sits_between_two_colons_is_not_an_emoji() {
        for name in [" x", "x ", "A", "Fire", "1", "30", "(b)"] {
            assert_eq!(glyph(name), None, "{name:?}");
        }
    }

    #[test]
    fn a_name_that_is_sent_comes_back_as_the_same_glyph() {
        let mut wrong = Vec::new();
        for emoji in emojis::iter() {
            let sent = name(emoji.as_str()).unwrap_or_default();
            if glyph(&sent) != Some(emoji.as_str()) {
                wrong.push(format!("{} is {sent:?}, back as {:?}", emoji.as_str(), glyph(&sent)));
            }
        }
        assert!(wrong.is_empty(), "{} of them:\n{}", wrong.len(), wrong.join("\n"));
    }

    // every name is written out here, so a pair that is changed or lost in the table is seen
    // (review-log 727).
    #[test]
    fn two_names_for_one_emoji_are_the_same_emoji() {
        for (a, b, want) in [
            ("tada", "tada", true),
            ("thumbsup", "+1", true),
            ("the_horns", "sign_of_the_horns", true),
            ("crossed_fingers", "hand_with_index_and_middle_fingers_crossed", true),
            ("middle_finger", "reversed_hand_with_middle_finger_extended", true),
            ("mostly_sunny", "sun_small_cloud", true),
            ("thumbsup::skin-tone-3", "+1::skin-tone-3", true),
            // a tone is part of which reaction it is.
            ("thumbsup::skin-tone-3", "+1::skin-tone-4", false),
            ("thumbsup::skin-tone-3", "+1", false),
            ("tada", "heart", false),
            ("+1", "-1", false),
            ("thumbsup", "-1", false),
            ("party-parrot", "party-parrot", true),
            // two of a workspace's own are not each other because neither has a glyph.
            ("party-parrot", "shipit-parrot", false),
        ] {
            assert_eq!(same_emoji(a, b), want, "{a} {b}");
            assert_eq!(same_emoji(b, a), want, "{b} {a}");
        }
        // a pair that is drawn as two different glyphs would be a mistake in the table.
        for (a, b) in SAME {
            assert!(glyph(a).is_some(), "{a}");
            assert_eq!(glyph(a), glyph(b), "{a} {b}");
        }
    }

    // this pair is in no table here: only the glyph says that it is one (review-log 728).
    #[test]
    fn two_names_that_draw_one_glyph_are_the_same_emoji() {
        assert!(same_emoji("thumbsdown", "-1"));
        assert!(same_emoji("-1", "thumbsdown"));
    }

    // both have a glyph, so it is the glyphs that differ (review-log 728).
    #[test]
    fn two_names_that_draw_two_glyphs_are_not_the_same_emoji() {
        assert!(!same_emoji("joy", "smile"));
        assert!(!same_emoji("smile", "joy"));
    }

    #[test]
    fn a_search_puts_the_closest_name_first() {
        assert_eq!(search("fire", 9)[0].0, "fire");
        assert_eq!(search("thinking", 9)[0].0, "thinking_face");
        assert_eq!(search("a", 5).len(), 5, "and stops at the limit");
        assert!(search("heart", 99).iter().all(|(name, _)| name.contains("heart")));
        assert!(search("zzzzz", 5).is_empty());
    }
}
