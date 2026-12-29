//! The date and time: as the system tells them without a time zone, and as people here read them.

use crate::app_settings::{Set, on, pick};
use chrono::{Datelike, Timelike};
use std::time::SystemTime;

/// Year, month, day, hour, minute and second, in UTC.
pub fn utc() -> [i64; 6] {
    let since = SystemTime::UNIX_EPOCH.elapsed();
    parts(since.map_or(0, |since| since.as_secs()))
}

/// The date and the time here and now, written as the settings say.
pub fn stamp() -> String {
    tr!("clock.stamp", date = date(), time = time())
}

/// The date here and now.
pub fn date() -> String {
    let now = chrono::Local::now();
    let date = [now.year().unsigned_abs(), now.month(), now.day()];
    day(date, pick(Set::DateStyle))
}

/// The time here and now.
pub fn time() -> String {
    let now = chrono::Local::now();
    hour([now.hour(), now.minute()], on(Set::HourStyle))
}

/// A date in the style at `style` in the choices of its setting. The first is in the words of the
/// app's language.
fn day([year, month, day]: [u32; 3], style: usize) -> String {
    match style {
        1 => format!("{day:02}/{month:02}/{year}"),
        2 => format!("{month:02}/{day:02}/{year}"),
        3 => format!("{year}-{month:02}-{day:02}"),
        _ => {
            let months = tr!("clock.months");
            let month = months.split('|').nth(month as usize - 1);
            tr!("clock.date", day = day, month = month.unwrap_or_default(), year = year)
        }
    }
}

/// A time of the day, in two halves of 12 hours or as one.
fn hour([hour, minute]: [u32; 2], halves: bool) -> String {
    if halves {
        let half = if hour < 12 { "AM" } else { "PM" };
        format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
    } else {
        format!("{hour:02}:{minute:02}")
    }
}

fn parts(secs: u64) -> [i64; 6] {
    let (days, rest) = ((secs / 86_400) as i64, (secs % 86_400) as i64);
    // Days counted in years that start in March, so that a leap day comes last.
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    [year, month, date, rest / 3600, rest / 60 % 60, rest % 60]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_is_in_the_language_of_the_app() {
        for i in 0..crate::interface::i18n::NAMES.len() {
            crate::interface::i18n::select(i);
            assert_eq!(tr!("clock.months").split('|').count(), 12);
            let words = stamp();
            assert!(words.contains(&date()) && words.contains(&time()), "{words}");
            assert!(day([2026, 3, 9], 0).contains("2026"));
        }
        crate::interface::i18n::select(0);
    }

    #[test]
    fn dates_and_times_are_written_as_the_settings_say() {
        let styles = [0, 1, 2, 3].map(|style| day([2026, 12, 7], style));
        assert_eq!(styles, ["7 December 2026", "07/12/2026", "12/07/2026", "2026-12-07"]);
        assert_eq!(hour([14, 5], false), "14:05");
        let halves = [[0, 5], [11, 59], [12, 0], [23, 7]].map(|time| hour(time, true));
        assert_eq!(halves, ["12:05 AM", "11:59 AM", "12:00 PM", "11:07 PM"]);
    }

    #[test]
    fn seconds_become_a_date() {
        assert_eq!(parts(0), [1970, 1, 1, 0, 0, 0]);
        assert_eq!(parts(951_782_400), [2000, 2, 29, 0, 0, 0]);
        assert_eq!(parts(1_735_689_599), [2024, 12, 31, 23, 59, 59]);
    }
}
