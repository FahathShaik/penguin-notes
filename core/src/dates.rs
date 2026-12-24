//! Dates written by name: what "@tomorrow" or "@fri" stands for. What a note keeps is the date
//! itself, as anyone would write it.

use jiff::civil::{Date, DateTime, Weekday};
use jiff::{Span, ToSpan};

/// What a name offers: how it is called, and what is written.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub name: String,
    pub text: String,
}

pub(crate) const DAYS: [(&str, Weekday); 7] = [
    ("Monday", Weekday::Monday),
    ("Tuesday", Weekday::Tuesday),
    ("Wednesday", Weekday::Wednesday),
    ("Thursday", Weekday::Thursday),
    ("Friday", Weekday::Friday),
    ("Saturday", Weekday::Saturday),
    ("Sunday", Weekday::Sunday),
];

pub(crate) const MONTHS: [&str; 12] =
    ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// The time of day, as "8:07 AM".
pub const TIME: &str = "%-I:%M %p";

pub(crate) fn written(day: Date) -> String {
    day.strftime("%a, %-d %b %Y").to_string()
}

/// The next day with this number, today included.
pub(crate) fn next_numbered(today: Date, number: i8) -> Option<Date> {
    let first = today.first_of_month();
    let days = (0..12).filter_map(|n| first.checked_add(n.months()).ok()).filter(|m| number <= m.days_in_month());
    days.filter_map(|m| m.with().day(number).build().ok()).find(|d| *d >= today)
}

/// What can be written for `word`, the most likely first. An empty word offers the usual ones.
pub fn named(word: &str, now: DateTime) -> Vec<Named> {
    let (word, today) = (word.to_lowercase(), now.date());
    let named = |name: String, text: String| Named { name, text };
    let after = |name: &str, span: Span| today.checked_add(span).ok().map(|d| named(name.into(), written(d)));
    if let Ok(n) = word.parse::<i64>() {
        let many = |unit: &str| format!("In {n} {unit}{}", if n == 1 { "" } else { "s" });
        let day = i8::try_from(n).ok().filter(|n| (1..=31).contains(n)).and_then(|n| next_numbered(today, n));
        let day = day.map(|d| named(d.strftime("%-d %B").to_string(), written(d)));
        let later = (1..=999).contains(&n).then(|| [after(&many("day"), n.days()), after(&many("week"), n.weeks())]);
        return day.into_iter().chain(later.into_iter().flatten().flatten()).collect();
    }
    let mut all: Vec<Named> = [after("Today", 0.days()), after("Tomorrow", 1.days()), after("Yesterday", (-1).days())].into_iter().flatten().collect();
    let time = now.strftime(TIME).to_string();
    all.push(named("Now".into(), format!("{}, {time}", written(today))));
    all.push(named("Time".into(), time));
    all.extend([after("Next week", 1.weeks()), after("Next month", 1.months())].into_iter().flatten());
    if !word.is_empty() {
        // The next one: on a Friday, "Friday" is in a week.
        let days = DAYS.iter().filter_map(|(name, day)| Some(named((*name).into(), written(today.nth_weekday(1, *day).ok()?))));
        all.extend(days);
        all.retain(|n| n.name.to_lowercase().starts_with(&word));
    }
    all
}

/// The start of the "@" name that ends at `at`, and the name, when it could be one: an address
/// like a@b is not.
pub fn typed(text: &str, at: usize) -> Option<(usize, &str)> {
    let before = text.get(..at)?;
    let start = before.rfind(|c: char| !c.is_alphanumeric())?;
    let word = before[start..].strip_prefix('@')?;
    let apart = before[..start].chars().next_back().is_none_or(|c| c.is_whitespace() || c == '(');
    let ends = text[at..].chars().next().is_none_or(|c| !c.is_alphanumeric());
    (apart && ends).then_some((start, word))
}

/// What a name written in full stands for.
pub fn exact(word: &str, now: DateTime) -> Option<String> {
    let found = || named(word, now).into_iter().find(|n| n.name.eq_ignore_ascii_case(word));
    (!word.is_empty()).then(found).flatten().map(|n| n.text)
}

/// `text` with every name written in full replaced by what it stands for.
pub fn expand(text: &str, now: DateTime) -> String {
    let mut out = text.to_owned();
    for (at, _) in text.match_indices('@').collect::<Vec<_>>().into_iter().rev() {
        let end = at + 1 + text[at + 1..].find(|c: char| !c.is_alphanumeric()).unwrap_or(text.len() - at - 1);
        if let Some(said) = typed(text, end).and_then(|(_, word)| exact(word, now)) {
            out.replace_range(at..end, &said);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    /// A Wednesday.
    fn now() -> DateTime {
        date(2026, 12, 23).at(8, 7, 0, 0)
    }

    fn first(word: &str) -> String {
        let n = named(word, now()).swap_remove(0);
        format!("{}: {}", n.name, n.text)
    }

    #[test]
    fn names_stand_for_the_right_days() {
        assert_eq!(first("tod"), "Today: Wed, 23 Dec 2026");
        assert_eq!(first("TOM"), "Tomorrow: Thu, 24 Dec 2026");
        assert_eq!(first("y"), "Yesterday: Tue, 22 Dec 2026");
        assert_eq!(first("now"), "Now: Wed, 23 Dec 2026, 8:07 AM");
        assert_eq!(first("ti"), "Time: 8:07 AM");
        assert_eq!(first("fri"), "Friday: Fri, 25 Dec 2026");
        assert_eq!(first("wed"), "Wednesday: Wed, 30 Dec 2026", "the next one, not today");
        assert_eq!(first("next"), "Next week: Wed, 30 Dec 2026");
        assert!(named("john", now()).is_empty());
    }

    #[test]
    fn a_number_is_a_day_to_come_or_a_count() {
        let names = |w: &str| named(w, now()).into_iter().map(|n| n.text).collect::<Vec<_>>();
        assert_eq!(names("3"), ["Sun, 3 Jan 2027", "Sat, 26 Dec 2026", "Wed, 13 Jan 2027"]);
        assert_eq!(names("23")[0], "Wed, 23 Dec 2026", "today is still to come");
        assert_eq!(names("45").len(), 2);
        assert!(names("0").is_empty() && names("99999999999").is_empty());
        let end = named("31", date(2026, 2, 5).at(0, 0, 0, 0));
        assert_eq!(end[0].text, "Tue, 31 Mar 2026", "February has none");
    }

    #[test]
    fn only_a_name_by_itself_is_replaced() {
        let said = expand("call @Tomorrow, mail me@today.com and @todays (@fri)", now());
        assert_eq!(said, "call @Tomorrow, mail me@today.com and @todays (@fri)".replace("@Tomorrow", "Thu, 24 Dec 2026"));
        assert_eq!(expand("é@today @today", now()), "é@today Wed, 23 Dec 2026");
        assert_eq!(expand("(@friday) @", now()), "(Fri, 25 Dec 2026) @");
    }
}
