//! Epoch seconds to the words on screen, always in this machine's timezone.
//! See ui-spec 4.5.

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveTime, TimeZone};

pub fn local(seconds: i64) -> DateTime<Local> {
    Local.timestamp_opt(seconds, 0).earliest().unwrap_or_else(Local::now)
}

/// The clock time beside a name. The day is on the divider above it.
pub fn clock(seconds: i64) -> String {
    local(seconds).format("%H:%M").to_string()
}

/// What a day divider says.
pub fn day(day: NaiveDate, today: NaiveDate) -> String {
    match (today - day).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ if day.year() == today.year() => day.format("%A, %-d %B").to_string(),
        _ => day.format("%A, %-d %B %Y").to_string(),
    }
}

/// How long ago something was, short enough for the end of a line.
pub fn ago(seconds: i64) -> String {
    if seconds <= 0 {
        return String::new();
    }
    let (then, now) = (local(seconds), Local::now());
    let minutes = (now - then).num_minutes();
    match (now.date_naive() - then.date_naive()).num_days() {
        _ if minutes < 1 => "now".into(),
        _ if minutes < 60 => format!("{minutes}m"),
        0 => format!("{}h", minutes / 60),
        1 => "yesterday".into(),
        _ if then.year() == now.year() => then.format("%-d %b").to_string(),
        _ => then.format("%-d %b %Y").to_string(),
    }
}

/// When something is going to be, as the end of a sentence.
pub fn soon(seconds: i64) -> String {
    soon_from(local(seconds), Local::now())
}

fn soon_from(then: DateTime<Local>, now: DateTime<Local>) -> String {
    let clock = then.format("%H:%M");
    match (then.date_naive() - now.date_naive()).num_days() {
        0 => format!("at {clock}"),
        1 => format!("tomorrow at {clock}"),
        2..=6 => format!("{} at {clock}", then.format("%A")),
        _ if then.year() == now.year() => format!("{} at {clock}", then.format("%-d %B")),
        _ => format!("{} at {clock}", then.format("%-d %B %Y")),
    }
}

/// How many seconds a length of time is: `2h`, `1h30m`, `20 minutes`, `an hour`.
pub fn length(words: &str) -> Option<i64> {
    let mut rest = words.trim();
    if let Some(one) = rest.strip_prefix("an ").or_else(|| rest.strip_prefix("a ")) {
        return unit(one.trim());
    }
    let mut total = 0i64;
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit()).filter(|at| *at > 0)?;
        let many: i64 = rest[..digits].parse().ok().filter(|many| *many < 100_000)?;
        rest = rest[digits..].trim_start();
        let end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        total += many * unit(&rest[..end])?;
        rest = rest[end..].trim_start();
    }
    Some(total).filter(|total| *total > 0)
}

fn unit(word: &str) -> Option<i64> {
    Some(match word {
        "m" | "min" | "mins" | "minute" | "minutes" => 60,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
        "d" | "day" | "days" => 86400,
        "w" | "week" | "weeks" => 604_800,
        _ => return None,
    })
}

/// A time of day: `17:00`, `5pm`, `9:30 am`, and a bare `9` after `at`.
fn time_of_day(words: &str, bare: bool) -> Option<NaiveTime> {
    let words = words.trim();
    let half = [("am", 0), ("pm", 12)].into_iter().find_map(|(mark, more)| Some((words.strip_suffix(mark)?.trim_end(), more)));
    let (clock, half) = half.map_or((words, None), |(clock, more)| (clock, Some(more)));
    let (hour, minute) = match clock.split_once(':') {
        Some((hour, minute)) if minute.len() == 2 => (hour, minute),
        Some(_) => return None,
        None if bare || half.is_some() => (clock, "0"),
        None => return None,
    };
    let number = |word: &str| word.bytes().all(|b| b.is_ascii_digit()).then(|| word.parse::<u32>().ok()).flatten();
    let hour = match (number(hour)?, half) {
        (hour, None) => hour,
        (hour @ 1..=12, Some(more)) => hour % 12 + more,
        _ => return None,
    };
    NaiveTime::from_hms_opt(hour, number(minute)?, 0)
}

/// The time some words mean, when they mean one: `in 2h`, `at 17:00`, `tomorrow
/// 9am`, `monday at 10:30`, `2027-01-04 9:00`. A day with no time is at nine.
pub fn parse(words: &str, now: DateTime<Local>) -> Option<i64> {
    let words = words.trim().to_lowercase();
    let words = words.as_str();
    if let Some(wait) = length(words.strip_prefix("in ").unwrap_or(words)) {
        return Some(now.timestamp() + wait);
    }
    let clock = |words: &str| {
        let words = words.trim();
        words.strip_prefix("at ").map_or_else(|| time_of_day(words, false), |time| time_of_day(time, true))
    };
    let on = |day: NaiveDate, time: NaiveTime| Local.from_local_datetime(&day.and_time(time)).earliest().map(|at| at.timestamp());
    let today = now.date_naive();
    if let Some(time) = clock(words) {
        let at = on(today, time)?;
        return if at > now.timestamp() { Some(at) } else { on(today + Days::new(1), time) };
    }
    let words = words.strip_prefix("on ").unwrap_or(words);
    let (first, rest) = words.split_once(' ').unwrap_or((words, ""));
    let (first, rest) = if first == "next" { rest.split_once(' ').unwrap_or((rest, "")) } else { (first, rest) };
    let day = match first {
        "today" => today,
        "tomorrow" => today + Days::new(1),
        _ => match first.parse::<chrono::Weekday>() {
            Ok(day) => {
                let ahead = (day.num_days_from_monday() + 7 - today.weekday().num_days_from_monday()) % 7;
                today + Days::new(if ahead == 0 { 7 } else { u64::from(ahead) })
            }
            Err(_) => NaiveDate::parse_from_str(first, "%Y-%m-%d").ok()?,
        },
    };
    let time = if rest.trim().is_empty() { NaiveTime::from_hms_opt(9, 0, 0)? } else { clock(rest).or_else(|| time_of_day(rest, true))? };
    on(day, time).filter(|at| *at > now.timestamp())
}

/// The start of a day that has been: `yesterday`, `monday`, `3 weeks ago`,
/// `1 december`, `2026-12-01`.
pub fn past(words: &str, now: DateTime<Local>) -> Option<i64> {
    let words = words.trim().to_lowercase();
    let words = words.strip_prefix("on ").unwrap_or(&words);
    let words = words.strip_prefix("last ").unwrap_or(words);
    let today = now.date_naive();
    let back = |days: i64| today.checked_sub_days(Days::new(u64::try_from(days).ok()?));
    let day = match words {
        "today" => today,
        "yesterday" => back(1)?,
        "week" => back(7)?,
        "month" => back(30)?,
        _ => {
            let ago = words.strip_suffix(" ago").unwrap_or(words);
            let dated = || {
                let whole = ["%Y-%m-%d", "%d %B %Y", "%B %d %Y"].into_iter().find_map(|form| NaiveDate::parse_from_str(words, form).ok());
                // a day with no year is the last one there was
                whole.or_else(|| {
                    (0..2).find_map(|years| {
                        let dated = format!("{words} {}", today.year() - years);
                        let day = ["%d %B %Y", "%B %d %Y"].into_iter().find_map(|form| NaiveDate::parse_from_str(&dated, form).ok());
                        day.filter(|day| *day <= today)
                    })
                })
            };
            if let Some(length) = length(ago) {
                back(length / 86400)?
            } else if let Ok(day) = words.parse::<chrono::Weekday>() {
                let gone = (today.weekday().num_days_from_monday() + 7 - day.num_days_from_monday()) % 7;
                back(if gone == 0 { 7 } else { i64::from(gone) })?
            } else {
                dated()?
            }
        }
    };
    if day > today {
        return None;
    }
    Local.from_local_datetime(&day.and_time(NaiveTime::MIN)).earliest().map(|at| at.timestamp()).filter(|at| *at > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_for_a_time_are_that_time_and_other_words_are_not() {
        // a thursday
        let now = Local.with_ymd_and_hms(2026, 12, 24, 14, 30, 0).unwrap();
        for (words, day, hour, minute) in [
            ("in 20 minutes", 24, 14, 50), ("in 2h", 24, 16, 30), ("1h30m", 24, 16, 0), ("in an hour", 24, 15, 30),
            ("at 17:00", 24, 17, 0), ("5pm", 24, 17, 0), ("9:15 am", 25, 9, 15), ("at 9", 25, 9, 0), ("12am", 25, 0, 0),
            ("tomorrow", 25, 9, 0), ("Tomorrow at 9", 25, 9, 0), ("tomorrow 10:30", 25, 10, 30), ("monday", 28, 9, 0),
            ("on monday at 5pm", 28, 17, 0), ("next thursday 8", 31, 8, 0), ("2026-12-30 23:59", 30, 23, 59),
            ("today at 23:00", 24, 23, 0),
        ] {
            let want = Local.with_ymd_and_hms(2026, 12, day, hour, minute, 0).unwrap();
            assert_eq!(parse(words, now).map(local), Some(want), "{words}");
        }
        for words in ["", "in 3", "9", "soon", "25:00", "13pm", "0am", "today at 9", "2020-01-01", "in", "at", "2x", "10:3", "é", "+5pm"] {
            assert_eq!(parse(words, now), None, "{words}");
        }
        assert_eq!(soon_from(local(parse("monday", now).unwrap()), now), "Monday at 09:00");
        assert_eq!(soon_from(local(parse("in 1h", now).unwrap()), now), "at 15:30");
    }

    #[test]
    fn a_day_that_has_been_is_found_by_what_it_is_called() {
        // a thursday
        let now = Local.with_ymd_and_hms(2026, 12, 24, 14, 30, 0).unwrap();
        for (words, year, month, day) in [
            ("today", 2026, 12, 24), ("Yesterday", 2026, 12, 23), ("monday", 2026, 12, 21), ("last friday", 2026, 12, 18),
            ("thursday", 2026, 12, 17), ("3 weeks ago", 2026, 12, 3), ("2 days", 2026, 12, 22), ("2025-12-31", 2025, 12, 31),
            ("1 december", 2026, 12, 1), ("dec 1", 2026, 12, 1), ("30 dec", 2025, 12, 30), ("on 4 march 2024", 2024, 3, 4),
        ] {
            let want = Local.with_ymd_and_hms(year, month, day, 0, 0, 0).unwrap();
            assert_eq!(past(words, now).map(local), Some(want), "{words}");
        }
        for words in ["", "2027-01-01", "tomorrow", "soon", "31 february", "99999 weeks", "é"] {
            assert_eq!(past(words, now), None, "{words}");
        }
    }

    #[test]
    fn a_day_is_named_the_way_slack_names_it() {
        let on = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let today = on(2026, 12, 24);
        assert_eq!(day(today, today), "Today");
        assert_eq!(day(on(2026, 12, 23), today), "Yesterday");
        assert_eq!(day(on(2026, 12, 8), today), "Tuesday, 8 December");
        assert_eq!(day(on(2025, 12, 17), today), "Wednesday, 17 December 2025");
    }
}
