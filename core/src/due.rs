//! The day and time a task is for, read from its words. The words are split into days, times and
//! what joins them first, so that a range is one however it is written.

use crate::dates::{DAYS, MONTHS, next_numbered, written};
use jiff::ZonedDateTime;
use jiff::civil::{Date, Time, Weekday};
use std::borrow::Cow;
use std::ops::Range;

/// What joins two days or times.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Join {
    To,
    Or,
    Sign,
    Comma,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// A whole day that a task can be for, and whether it is written as "2026-12-25".
    Day(Date, bool),
    /// A whole day only a program or a form writes: "2026-11-30T17:00", "30/11/2026".
    Stamp,
    /// "30 Nov", with its day and month.
    Part(i8, i8),
    /// "30/11", or a price or a part.
    Slashed,
    /// "Nov", and with a year.
    Month(bool),
    Year,
    Week(Weekday),
    /// Days from today: "tomorrow".
    Near(i32),
    /// "28" or, as a day of the month, "28th".
    Number(i8, bool),
    Time(Clock),
    Zone,
    At,
    /// "morning".
    Half,
    Join(Join),
    /// The end of a sentence.
    Stop,
    Tag,
    Word,
}

/// A time as it is written.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    time: Time,
    /// With "am" or "pm".
    half: bool,
    /// Nothing else looks like it: "3pm" or "15:30", but not the "3:15" a match was won by.
    clear: bool,
    /// The start of "3pm to 4pm".
    span: bool,
    /// In the time of another place.
    away: bool,
}

#[derive(Clone, Debug)]
struct Token<'a> {
    kind: Kind,
    range: Range<usize>,
    word: &'a str,
    /// The day of the week that goes with a day.
    week: Option<Range<usize>>,
    /// In a link, in code or in quotes, where nothing is to be changed.
    held: bool,
}

const TO: [&str; 8] = ["to", "until", "till", "til", "'til", "through", "thru", "up"];
const OR: [&str; 4] = ["and", "or", "vs", "versus"];
const SIGNS: [&str; 15] = ["---", "--", "->", "=>", "...", "..", "…", "-", "–", "—", "→", "&", "/", "+", "~"];
const PARTS: [&str; 5] = ["morning", "afternoon", "evening", "night", "midnight"];
const ZONES: [&str; 34] = [
    "utc", "gmt", "z", "est", "edt", "et", "cst", "cdt", "ct", "mst", "mdt", "pst", "pdt", "pt", "ist", "bst", "cet", "cest", "eet", "eest", "msk", "gst",
    "pkt", "sgt", "hkt", "jst", "kst", "aest", "aedt", "acst", "awst", "nzst", "nzdt", "sast",
];

fn digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

/// Whether a word that ends before `rest` ends there.
fn ends(rest: &str) -> bool {
    rest.chars().next().is_none_or(|c| !c.is_alphanumeric())
}

/// The letters `text` starts with, in small ones.
fn letters(text: &str) -> String {
    text.chars().take_while(|c| c.is_alphabetic()).collect::<String>().to_lowercase()
}

fn month(word: &str) -> Option<i8> {
    MONTHS.iter().position(|m| word.len() >= 3 && m.starts_with(word)).map(|i| i as i8 + 1)
}

fn weekday(word: &str) -> Option<Weekday> {
    DAYS.iter().find(|d| word.len() >= 3 && d.0.to_lowercase().starts_with(word)).map(|d| d.1)
}

/// The year that starts `text`.
fn year(text: &str) -> Option<i16> {
    let year = text.get(..4).filter(|y| digits(y) == 4 && ends(&text[4..]))?.parse().ok()?;
    (1900..=2999).contains(&year).then_some(year)
}

/// The day of a month that starts `text`, how long it is, and whether it is written as "28th".
fn numbered(text: &str) -> Option<(i8, usize, bool)> {
    let len = digits(text);
    let day = text[..len].parse().ok().filter(|n| (1..=31).contains(n) && len <= 2)?;
    let nth = ["st", "nd", "rd", "th"].iter().any(|e| text[len..].get(..2).is_some_and(|end| end.eq_ignore_ascii_case(e)) && ends(&text[len + 2..]));
    let len = if nth { len + 2 } else { len };
    ends(&text[len..]).then_some((day, len, nth))
}

/// How long the word is that `text` starts with, with the signs in it: "2026-12-25.md", "a/b".
fn run(text: &str) -> usize {
    let whole = text.find(char::is_whitespace).unwrap_or(text.len());
    if text[..whole].contains("://") || text.get(..4).is_some_and(|w| w.eq_ignore_ascii_case("www.")) {
        return whole;
    }
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let joins = "-_./:=&'’+@%".contains(c) && chars.peek().is_some_and(|n| n.1.is_alphanumeric());
        if !c.is_alphanumeric() && !joins {
            return at;
        }
    }
    text.len()
}

/// Whether what is stuck to a day or a time makes it a part of a longer word, as in "2026-12-25.md".
/// Another day or time there does not.
fn is_stuck(rest: &str) -> bool {
    let Some(next) = rest.strip_prefix(['-', '_', '.', '/', ':', '=', '&', '+', '%']) else { return false };
    if !next.starts_with(char::is_alphanumeric) {
        return rest.starts_with('%');
    }
    let days = matches!(lex(next).0, Kind::Day(..) | Kind::Stamp | Kind::Part(..) | Kind::Week(_) | Kind::Time(_) | Kind::Number(..));
    !(days && rest.starts_with(['-', '/', '&']))
}

/// The time that starts `text`, and how long it is.
fn clock(text: &str) -> Option<(Clock, usize)> {
    const HALVES: [&str; 6] = ["am", "pm", "a.m.", "p.m.", "a.m", "p.m"];
    let long = digits(text);
    let hour = text[..long].parse::<i8>().ok().filter(|_| long <= 2)?;
    let minute = text[long..].strip_prefix([':', '.']).filter(|m| digits(m) == 2).map(|m| &m[..2]);
    let len = long + minute.map_or(0, |_| 3);
    let minutes = minute.map_or(Some(0), |m| m.parse().ok())?;
    let rest = &text[len..];
    let word = rest.strip_prefix(' ').unwrap_or(rest);
    let half = HALVES.iter().find(|h| word.get(..h.len()).is_some_and(|w| w.eq_ignore_ascii_case(h)) && ends(&word[h.len()..]));
    let clock = |hour, half, clear| Some(Clock { time: Time::new(hour, minutes, 0, 0).ok()?, half, clear, span: false, away: false });
    if let Some(half) = half {
        let hour = (1..=12).contains(&hour).then_some(hour % 12 + if half.starts_with('p') { 12 } else { 0 })?;
        return Some((clock(hour, true, true)?, text.len() - word.len() + half.len()));
    }
    // A number alone is no time, nor is a part of "1:02:03". "09:00:00.000" is one.
    minute.filter(|_| text[long..].starts_with(':'))?;
    let len = match rest.strip_prefix(':').filter(|r| digits(r) > 0) {
        Some(s) if long == 2 && digits(s) == 2 && s < "60" => {
            let part = s[2..].strip_prefix('.').map_or(0, digits);
            len + 3 + if part > 0 { part + 1 } else { 0 }
        }
        Some(_) => return None,
        None => len,
    };
    // The zone may be stuck to it: "09:00Z".
    (ends(&text[len..]) || text[len..].starts_with('Z') && ends(&text[len + 1..])).then_some((clock(hour, false, long == 2)?, len))
}

/// A day and month and perhaps a year, as in "25th of Dec 2026" or "Dec 25, 2026".
fn named(text: &str) -> Option<(Kind, usize)> {
    let gap = |text: &str| text.starts_with(' ').then(|| text.len() - text.trim_start_matches(' ').len());
    let (day, month, mut len) = if let Some((day, len, _)) = numbered(text) {
        let len = len + gap(&text[len..])?;
        let of = if text[len..].get(..3).is_some_and(|of| of.eq_ignore_ascii_case("of ")) { 3 } else { 0 };
        let word = letters(&text[len + of..]);
        let end = len + of + text[len + of..].find(|c: char| !c.is_alphabetic()).unwrap_or(text.len() - len - of);
        (day, month(&word).filter(|_| ends(&text[end..]))?, end)
    } else {
        let end = text.find(|c: char| !c.is_alphabetic())?;
        let month = month(&letters(text))?;
        let at = end + gap(&text[end..])?;
        let (day, len, _) = numbered(&text[at..]).filter(|n| !text[at + n.1..].starts_with(':'))?;
        (day, month, at + len)
    };
    // Its year, after a comma only as in "Dec 25, 2026".
    let after = &text[len..];
    let next = after.strip_prefix(',').filter(|_| !text.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(after);
    let at = len + after.len() - next.len();
    if let Some((year, gap)) = gap(next).and_then(|gap| Some((year(&next[gap..])?, gap))) {
        len = at + gap + 4;
        let day = Date::new(year, month, day).ok()?;
        return Some((if is_stuck(&text[len..]) { Kind::Word } else { Kind::Day(day, false) }, len));
    }
    Date::new(2028, month, day).is_ok().then_some((Kind::Part(day, month), len))
}

/// A day in digits, other than "2026-12-25": "30/11/2026", "30.11.2026", "30-Nov-2026", "30/11", "30.11.".
fn stamp(text: &str) -> Option<(Kind, usize)> {
    let len = text.find(|c: char| !c.is_alphanumeric() && !matches!(c, '/' | '.' | '-')).unwrap_or(text.len());
    let word = text[..len].trim_end_matches(['/', '.', '-']);
    let sign = word.chars().find(|c| !c.is_alphanumeric())?;
    let parts: Vec<&str> = word.split(sign).collect();
    let small = |p: &str| p.len() <= 2 && digits(p) == p.len() && p.parse().is_ok_and(|n: i8| (1..=31).contains(&n));
    let end = |p: &str| year(p).is_some() && p.len() == 4 || sign == '/' && p.len() == 2 && digits(p) == 2;
    match parts.as_slice() {
        [a, b, c] if (small(a) || year(a).is_some()) && (small(b) || month(&b.to_lowercase()).is_some()) && (end(c) || year(a).is_some() && small(c)) => {
            Some((Kind::Stamp, word.len()))
        }
        [a, b] if small(a) && small(b) && (sign == '/' || sign == '.' && text[word.len()..].starts_with('.') && ends(&text[word.len() + 1..])) => {
            Some((Kind::Slashed, word.len() + usize::from(sign == '.')))
        }
        _ => None,
    }
}

/// What the word is that starts `text`, and how long it is.
fn lex(text: &str) -> (Kind, usize) {
    let whole = (Kind::Word, run(text));
    let unstuck = |(kind, len): (Kind, usize)| if is_stuck(&text[len..]) { whole } else { (kind, len) };
    if digits(text) > 0 {
        if let Some(day) = text.get(..10).filter(|d| d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-').and_then(|d| d.parse().ok()) {
            let rest = &text[10..];
            if rest.starts_with(['T', 't']) && digits(&rest[1..]) > 0 {
                return (Kind::Stamp, whole.1);
            }
            // "2026-12-24-27" is no day to be changed.
            let more = rest.starts_with(['-', '/']) && matches!(lex(&rest[1..]).0, Kind::Number(..));
            return if ends(rest) && !more { unstuck((Kind::Day(day, true), 10)) } else { whole };
        }
        if let Some(found) = named(text) {
            return unstuck(found);
        }
        if let Some((clock, len)) = clock(text) {
            let found = (Kind::Time(clock), len);
            // "09:00+03:00".
            return if text[len..].starts_with('+') { found } else { unstuck(found) };
        }
        if let Some(found) = stamp(text) {
            return found;
        }
        if let Some((day, len, nth)) = numbered(text) {
            return unstuck((Kind::Number(day, nth), len));
        }
        return if year(text).is_some() { unstuck((Kind::Year, 4)) } else { whole };
    }
    let word = letters(text);
    let len = text.find(|c: char| !c.is_alphabetic()).unwrap_or(text.len());
    if !ends(&text[len..]) {
        return whole;
    }
    if word == "due" && text[len..].starts_with(':') {
        return (Kind::Word, len);
    }
    if let Some(found) = named(text) {
        return unstuck(found);
    }
    let kind = match word.as_str() {
        "at" => Kind::At,
        "today" | "tonight" => Kind::Near(0),
        "tomorrow" | "tmrw" | "tmr" => Kind::Near(1),
        "yesterday" => Kind::Near(-1),
        "noon" => Kind::Time(Clock { time: Time::constant(12, 0, 0, 0), half: true, clear: true, span: false, away: false }),
        "up" => {
            let more = text[len..].trim_start();
            let next = letters(more);
            let up = ["to", "until", "till"].contains(&next.as_str());
            return if up { (Kind::Join(Join::To), text.len() - more.len() + next.len()) } else { whole };
        }
        w if TO.contains(&w) => Kind::Join(Join::To),
        "vs" if text[len..].starts_with('.') => return (Kind::Join(Join::Or), len + 1),
        w if OR.contains(&w) => Kind::Join(Join::Or),
        w if PARTS.contains(&w) => Kind::Half,
        w if weekday(w).is_some() => Kind::Week(weekday(w).unwrap_or(Weekday::Monday)),
        w if month(w).is_some() => {
            let next = text[len..].trim_start_matches(' ');
            if year(next).is_some() && !is_stuck(&next[4..]) {
                return (Kind::Month(true), text.len() - next.len() + 4);
            }
            Kind::Month(false)
        }
        _ => return whole,
    };
    unstuck((kind, len))
}

/// Whether a time in this zone is not the time here.
fn is_away(zone: &str) -> bool {
    let here = ZonedDateTime::now();
    let name: String = zone.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if name.eq_ignore_ascii_case(&here.strftime("%Z").to_string()) && name.len() == zone.len() {
        return false;
    }
    let sign = if zone[name.len()..].starts_with('-') { -1 } else { 1 };
    let from: String = zone.chars().filter(char::is_ascii_digit).collect();
    let (hours, minutes) = if from.len() > 2 { from.split_at(from.len() - 2) } else { (from.as_str(), "0") };
    let count = |s: &str| s.parse::<i32>().unwrap_or(0);
    let zero = ["", "utc", "gmt", "z"].contains(&name.to_lowercase().as_str());
    !(zero && here.offset().seconds() == sign * (count(hours) * 3600 + count(minutes) * 60))
}

/// The words of `text`, with what belongs together in one.
fn read(text: &str) -> Vec<Token<'_>> {
    let mut all: Vec<Token> = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let next = &rest[c.len_utf8()..];
        let timed = matches!(all.last(), Some(Token { kind: Kind::Time(_), .. }));
        let (kind, len) = if c.is_alphanumeric() {
            let word = letters(rest);
            let found = lex(rest);
            let zone = timed && ZONES.contains(&word.as_str()) && !(word.len() <= 2 && rest.starts_with(|c: char| c.is_lowercase()));
            if zone && (found.1 == word.len() || rest[word.len()..].starts_with(['+', '-'])) { (Kind::Zone, run(rest)) } else { found }
        } else if c.is_whitespace() {
            at += c.len_utf8();
            continue;
        } else {
            let sign = SIGNS.iter().find(|s| rest.starts_with(**s));
            match c {
                '#' if next.starts_with(char::is_alphanumeric) => (Kind::Tag, 1 + run(next)),
                '$' | '€' | '£' | '₹' => (Kind::Word, c.len_utf8() + run(next)),
                '@' if next.starts_with(char::is_whitespace) || clock(next).is_some() => (Kind::At, 1),
                '@' => (Kind::Word, 1 + run(next)),
                '+' if timed && digits(next) > 0 => (Kind::Zone, 1 + run(next)),
                ',' | ';' => (Kind::Join(Join::Comma), 1),
                _ if sign.is_some() => (Kind::Join(Join::Sign), sign.map_or(1, |s| s.len())),
                '.' | '!' | '?' => (Kind::Stop, 1),
                _ => {
                    at += c.len_utf8();
                    continue;
                }
            }
        };
        let end = at + len.max(c.len_utf8());
        let held = text[..at].ends_with(['[', '`', '"', '“', '\'', '#']) || text[end..].starts_with([']', '`', '"', '”']);
        all.push(Token { kind, range: at..end, word: &text[at..end], week: None, held });
        at = end;
    }
    join_weeks(&mut all);
    join_times(&mut all);
    all
}

fn is_comma(token: Option<&Token>) -> bool {
    token.is_some_and(|t| t.kind == Kind::Join(Join::Comma))
}

/// Puts the day of the week with the day beside it: "Fri, 25 Dec 2026", "2026-12-25 (Fri)".
fn join_weeks(all: &mut Vec<Token>) {
    let mut i = 0;
    while i < all.len() {
        let Kind::Week(week) = all[i].kind else {
            i += 1;
            continue;
        };
        let own = |t: &Token| matches!(t.kind, Kind::Day(day, _) if day.weekday() == week);
        let next = if is_comma(all.get(i + 1)) { i + 2 } else { i + 1 };
        let goes = all
            .get(next)
            .is_some_and(|t| own(t) || matches!(t.kind, Kind::Day(_, false) | Kind::Part(..)) || next == i + 1 && matches!(t.kind, Kind::Number(..)));
        let before = if i > 0 && is_comma(all.get(i - 1)) { i.checked_sub(2) } else { i.checked_sub(1) };
        let at = if goes {
            next
        } else if let Some(at) = before.filter(|&b| own(&all[b]) && all[b].week.is_none()) {
            at
        } else {
            i += 1;
            continue;
        };
        let word = all[i].range.clone();
        let range = all[at].range.start.min(word.start)..all[at].range.end.max(word.end);
        all[at].week = Some(word);
        all[at].word = &all[at].word[..0];
        all[at].range = range;
        let gone = if at > i { i..at } else { at + 1..i + 1 };
        i = gone.start + usize::from(at > i);
        all.drain(gone);
    }
}

/// Puts a time with its zone, and the start of "3 to 4pm" with its end.
fn join_times(all: &mut Vec<Token>) {
    let mut i = 0;
    while i < all.len() {
        if let (Kind::Time(clock), Some(Kind::Zone)) = (all[i].kind, all.get(i + 1).map(|t| t.kind)) {
            let end = all[i + 1].range.end;
            all[i].kind = Kind::Time(Clock { away: is_away(all[i + 1].word), ..clock });
            all[i].range.end = end;
            all.remove(i + 1);
        }
        i += 1;
    }
    let mut i = 0;
    while i + 2 < all.len() {
        let (first, last) = (all[i].kind, all[i + 2].kind);
        let Kind::Join(join) = all[i + 1].kind else {
            i += 1;
            continue;
        };
        let between = i > 0 && all[i - 1].word.eq_ignore_ascii_case("between");
        let stuck = all[i].range.end == all[i + 1].range.start && all[i + 1].range.end == all[i + 2].range.start;
        let runs = matches!(join, Join::To | Join::Sign) || join == Join::Or && between;
        let start = match (first, last) {
            (Kind::Number(hour, false), Kind::Time(end)) if runs && hour <= 23 && all[i].week.is_none() => {
                if end.half {
                    from_half(hour, 0, end.time)
                } else {
                    // "Chapter 2 - 15:30" is not from 2 at night.
                    let long = end.time.hour() - hour;
                    let runs = long >= 0 && (join == Join::To || stuck || between || long <= 4);
                    Time::new(hour, 0, 0, 0).ok().filter(|_| runs)
                }
            }
            (Kind::Time(start), Kind::Time(end)) if runs && end.half && !start.half => {
                from_half(start.time.hour(), start.time.minute(), end.time).or(Some(start.time))
            }
            (Kind::Time(start), Kind::Time(_)) if runs || join == Join::Or => Some(start.time),
            (Kind::Time(start), Kind::Number(hour, false)) if matches!(join, Join::To | Join::Sign) && hour <= 24 => Some(start.time),
            _ => None,
        };
        let Some(time) = start else {
            i += 1;
            continue;
        };
        let of = |kind| if let Kind::Time(c) = kind { (c.half, c.away) } else { (false, false) };
        let (half, away) = (of(first).0 || of(last).0, of(first).1 || of(last).1);
        all[i].kind = Kind::Time(Clock { time, half, clear: true, span: true, away });
        all[i].range.end = all[i + 2].range.end;
        all.drain(i + 1..i + 3);
    }
}

/// The start of "3 to 4pm". From 11 to 1pm is from 11 in the morning.
fn from_half(hour: i8, minute: i8, end: Time) -> Option<Time> {
    let (hour, half) = ((1..=12).contains(&hour).then_some(hour % 12)?, end.hour() / 12 * 12);
    let later = if (hour, minute) <= (end.hour() % 12, end.minute()) { half } else { 12 - half };
    Time::new(hour + later, minute, 0, 0).ok()
}

fn is_day(kind: Kind) -> bool {
    use Kind::{Day, Month, Near, Number, Part, Slashed, Stamp, Week, Year};
    matches!(kind, Day(..) | Stamp | Part(..) | Slashed | Month(_) | Year | Week(_) | Near(_) | Number(..))
}

fn is(token: Option<&Token>, words: &[&str]) -> bool {
    token.is_some_and(|t| t.kind == Kind::Word && words.iter().any(|w| t.word.eq_ignore_ascii_case(w)))
}

/// Whether nothing goes on after the word at `i`.
fn is_last(all: &[Token], i: usize) -> bool {
    all.get(i + 1).is_none_or(|t| matches!(t.kind, Kind::Stop | Kind::Tag | Kind::Join(Join::Comma)))
}

/// The days that are the ends of a range or parts of a list.
fn joined(all: &[Token]) -> Vec<bool> {
    let mut pairs: Vec<(usize, usize, Join)> = Vec::new();
    for (i, first) in all.iter().enumerate().filter(|(_, t)| is_day(t.kind)) {
        let (mut join, mut timed, mut signs) = (None, false, 0);
        for (j, next) in all.iter().enumerate().skip(i + 1) {
            match next.kind {
                Kind::Join(Join::Comma) => join = join.or(Some(Join::Comma)),
                Kind::Join(with) => {
                    (join, timed) = (Some(with), false);
                    signs += 1;
                }
                Kind::Time(_) => timed = true,
                Kind::At | Kind::Half => {}
                Kind::Number(..) if all[j - 1].kind == Kind::At => {}
                _ if is(Some(next), &["the", "noon"]) => {}
                kind => {
                    let open = matches!(next.word.to_ascii_lowercase().as_str(), "now") || is(Some(next), &["date", "present"]) && is_last(all, j);
                    if let Some(join) = join.filter(|_| signs < 2 && (is_day(kind) || open))
                        && are_joined(all, (i, j), (first.kind, kind), join, timed, open)
                    {
                        pairs.push((i, j, join));
                    }
                    break;
                }
            }
        }
    }
    // A comma or a dash after a range only sets the day apart: "1 Nov 2026 to 30 Nov 2026, Fri, 25 Dec 2026".
    let strong = |join| match join {
        Join::To => 2,
        Join::Sign => 1,
        Join::Or | Join::Comma => 0,
    };
    let is_weak = |p: &(usize, usize, Join)| {
        let beside = |o: &(usize, usize, Join)| o.1 == p.0 || o.0 == p.1;
        matches!(p.2, Join::Sign | Join::Comma) && pairs.iter().any(|o| beside(o) && strong(o.2) > strong(p.2))
    };
    let mut out = vec![false; all.len()];
    for pair in pairs.iter().filter(|p| !is_weak(p)) {
        (out[pair.0], out[pair.1]) = (true, true);
    }
    out
}

fn are_joined(all: &[Token], (i, j): (usize, usize), kinds: (Kind, Kind), join: Join, timed: bool, open: bool) -> bool {
    use Kind::{At, Day, Month, Near, Number, Part, Slashed, Stamp, Week, Year};
    let (apart, words) = (matches!(join, Join::Sign | Join::Comma), matches!(join, Join::To | Join::Or));
    if apart && about(all, i, &["of", "dated", "ending", "ended"]) {
        return false;
    }
    // One number after a comma can be anything, but not two.
    let listed = |at: Option<usize>| {
        let number = |k: Option<usize>| k.and_then(|k| all.get(k)).is_some_and(|t| matches!(t.kind, Number(..)));
        at.is_some_and(|at| is_comma(all.get(at)) && (number(at.checked_sub(1)) && number(Some(at + 1))))
    };
    let hour = i > 0 && all[i - 1].kind == At;
    match kinds {
        (Day(..) | Stamp, _) if open => matches!(join, Join::To | Join::Sign),
        (Day(..) | Stamp, Day(..) | Stamp) => true,
        (Part(..) | Slashed, Day(..) | Stamp | Part(..)) => true,
        (Day(..) | Stamp, Part(..) | Slashed) => join != Join::Comma,
        (Number(n, _), Day(day, false)) => {
            !hour && !timed && n < day.day() && (all[j].week.is_none() || all[i].week.is_some()) && (join != Join::Comma || listed(i.checked_sub(1)))
        }
        (Number(n, _), Part(day, _)) => !hour && !timed && n < day && (join != Join::Comma || listed(i.checked_sub(1))),
        (Number(a, _), Number(b, _)) => !hour && a < b && all.get(j + 1).is_some_and(|t| matches!(t.kind, Kind::Join(_))),
        (Day(day, _), Number(n, _)) => !timed && n > day.day() && if join == Join::Comma { listed(Some(j + 1)) } else { is_last(all, j) },
        (Week(_), Week(_)) => true,
        (Week(week), Day(day, _)) => words || join == Join::Sign && (all[j].week.is_some() || day.weekday() != week),
        (Week(_), Part(..)) | (Part(..) | Day(..), Week(_)) => words,
        (Month(_) | Year, Day(..) | Part(..)) => words,
        (Day(..) | Part(..), Month(true)) => join != Join::Comma,
        (Day(..), Month(false) | Year) => join == Join::To,
        (Day(..), Near(days)) => days < 1 && matches!(join, Join::To | Join::Sign),
        (Near(_), Day(..) | Part(..) | Week(_)) | (Part(..) | Week(_), Near(_)) => join == Join::To,
        (Near(_), Near(_)) => true,
        _ => false,
    }
}

/// Whether the day at `i` comes after one of `words`, as in "the report of 2026-11-30".
fn about(all: &[Token], i: usize, words: &[&str]) -> bool {
    let back = |i: usize| all[..i].iter().rposition(|t| !is(Some(t), &["the"]));
    let Some(mut at) = back(i) else { return false };
    let mut from = true;
    if matches!(all[at].kind, Kind::Time(_)) {
        // "From 8pm" is said of the time.
        from = false;
        let Some(before) = back(at).and_then(|b| if all[b].kind == Kind::At { back(b) } else { Some(b) }) else { return false };
        at = before;
    }
    let word = |back: usize| at.checked_sub(back).map_or(String::new(), |k| all[k].word.to_lowercase());
    match word(0).as_str() {
        "from" => from && words.contains(&"from"),
        "at" => word(1) == "as" && words.contains(&"of"),
        "than" => words.contains(&"than") && !(word(1) == "later" && ["no", "not"].contains(&word(2).as_str())),
        "of" => words.contains(&"of") && !PARTS.contains(&word(1).as_str()) && !["end", "instead"].contains(&word(1).as_str()),
        word => words.contains(&word),
    }
}

/// Whether the time at `i` belongs to a day beside it other than `day`, as in "30 Nov at 17:00".
fn is_taken(all: &[Token], i: usize, day: Option<usize>) -> bool {
    let is_other = |k: Option<usize>| {
        let k = k.filter(|k| Some(*k) != day);
        k.and_then(|k| all.get(k)).is_some_and(|t| is_day(t.kind) && !matches!(t.kind, Kind::Number(_, false) | Kind::Month(false) | Kind::Year))
    };
    let before = all[..i].iter().rposition(|t| !matches!(t.kind, Kind::At | Kind::Half));
    let after = all.iter().enumerate().skip(i + 1).find(|(_, t)| !is(Some(t), &["on", "this", "the"])).map(|t| t.0);
    is_other(before) || is_other(after)
}

/// The first time of the words that is said, not only named as in "the 3pm meeting".
fn time_in(all: &[Token], day: Option<usize>) -> Option<usize> {
    const NAMING: [&str; 7] = ["the", "a", "an", "my", "our", "for", "of"];
    const GOES_ON: [&str; 13] = ["with", "from", "in", "for", "on", "by", "sharp", "onwards", "today", "daily", "then", "arrives", "instead"];
    let ends = |i: usize| {
        let mut rest =
            all[i + 1..].iter().enumerate().skip_while(|(_, t)| matches!(t.kind, Kind::Stop | Kind::Tag | Kind::Join(_)) || is(Some(t), &["on", "by", "due"]));
        rest.next().is_none_or(|(k, _)| Some(i + 1 + k) == day)
    };
    let starts = |i: usize| i == 0 || day == i.checked_sub(1) || i > 1 && is_comma(all.get(i - 1)) && day == i.checked_sub(2);
    (0..all.len()).find(|&i| {
        let Kind::Time(clock) = all[i].kind else { return false };
        let at = i > 0 && (all[i - 1].kind == Kind::At || clock.clear && is(all.get(i - 1), &["by"]));
        let named = i > 0 && is(all.get(i - 1), &NAMING);
        let goes_on = all.get(i + 1).is_some_and(|t| t.kind == Kind::At || t.kind == Kind::Join(Join::Comma)) || is(all.get(i + 1), &GOES_ON);
        let fits = at || clock.span && !named || clock.clear && (starts(i) || ends(i)) || clock.clear && goes_on && !named;
        fits && !is_taken(all, i, day)
    })
}

/// The day a task is for: the last one written in it that is not a part of what it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Due {
    pub day: Date,
    /// The time beside it, such as "8:07 AM", "3pm" or "15:30", or else one said in the words.
    pub time: Option<Time>,
    /// Where the day is written.
    pub range: Range<usize>,
    /// It as it is written, whether in digits only, and where its day of the week is in it.
    text: String,
    digits: bool,
    week: Option<Range<usize>>,
    /// Where the words end that say something else, and where they go on.
    words: usize,
    rest: usize,
}

/// The day `text` is for. One in a range, or after a word as in "the report of 2026-11-30", says
/// what the text is about: to put that off would change its meaning.
pub fn due(text: &str) -> Option<Due> {
    // Most have none, and many are read at once.
    let mut from = 0;
    let has_year = std::iter::from_fn(|| {
        let at = from + text.as_bytes().get(from..)?.iter().position(u8::is_ascii_digit)?;
        let long = digits(&text[at..]);
        from = at + long;
        Some(long)
    });
    if !has_year.into_iter().any(|long| long >= 4) {
        return None;
    }
    let all = read(text);
    find(text, &all)
}

fn find(text: &str, all: &[Token]) -> Option<Due> {
    const ABOUT: [&str; 10] = ["from", "since", "of", "than", "dated", "between", "ending", "ended", "beginning", "commencing"];
    const PAPERS: [&str; 14] =
        ["report", "reports", "statement", "invoice", "invoices", "minutes", "letter", "log", "logs", "bill", "backup", "edition", "version", "onwards"];
    let joined = joined(all);
    let i = (0..all.len()).rev().find(|&i| {
        let is_about = || about(all, i, &ABOUT) || is(all.get(i + 1), &PAPERS);
        matches!(all[i].kind, Kind::Day(..)) && !joined[i] && !is_about()
    })?;
    let Kind::Day(day, digits) = all[i].kind else { return None };
    let clock = |k: usize| all.get(k).and_then(|t| if let Kind::Time(clock) = t.kind { Some(clock) } else { None });

    // After it: ", at 3pm".
    let mut after = if is_comma(all.get(i + 1)) { i + 2 } else { i + 1 };
    after += usize::from(all.get(after).is_some_and(|t| t.kind == Kind::At));
    // Before it: "at 3pm on".
    let skipped = |t: &Token| matches!(t.kind, Kind::Join(Join::Comma | Join::Sign)) || is(Some(t), &["on", "by", "due", "the"]);
    let before = all[..i].iter().rposition(|t| !skipped(t));
    let at = |k: usize| k > 0 && all[k - 1].kind == Kind::At;
    let before = before.filter(|&k| clock(k).is_some_and(|c| c.clear || at(k)) && !is_taken(all, k, Some(i)));
    // It could be for another day that is said there.
    let named = day_words(all, &joined, day);
    let said = match named.as_slice() {
        [] => time_in(all, Some(i)).or(before),
        named if named.iter().any(|n| n.1.is_none() || n.2) => None,
        _ => before,
    };

    let range = all[i].range.clone();
    let (mut words, mut rest) = (range.start, range.end);
    let time = clock(after).or(said.and_then(clock)).filter(|c| !c.away).map(|c| c.time);
    if let Some(clock) = clock(after) {
        // The end of "3pm to 4pm" is said nowhere else.
        rest = if clock.span { rest } else { all[after].range.end };
    } else if let Some(k) = said.filter(|k| Some(*k) == before && clock(*k).is_some_and(|c| (c.half || at(*k)) && !c.span)) {
        words = all[k - usize::from(at(k))].range.start;
    }
    let week = all[i].week.clone().map(|w| w.start - range.start..w.end - range.start);
    Some(Due { day, time, text: text[range.clone()].to_owned(), range, digits, week, words, rest })
}

fn is_tag(word: &str) -> bool {
    word.len() > 1 && word.starts_with('#')
}

impl Due {
    /// What `text`, which it was found in, says without it. A day in the middle of a sentence stays;
    /// one with only tags after it does not.
    pub fn apart<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let tags = text[self.rest..].trim();
        if !tags.split_whitespace().all(is_tag) {
            return text.into();
        }
        let cut = |t: &'a str| t.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | '-' | '–' | '—'));
        let words = cut(&text[..self.words]);
        let last = words.rsplit(char::is_whitespace).next().unwrap_or_default().to_lowercase();
        let words = match last.as_str() {
            "on" | "by" | "due" => cut(&words[..words.len() - last.len()]),
            // The words mean something else without it.
            "to" | "from" | "for" | "of" | "until" | "till" | "before" | "after" | "since" | "at" | "than" | "the" | "and" | "or" => return text.into(),
            _ => words,
        };
        match (words, tags) {
            ("", _) => text.into(),
            (_, "") => words.into(),
            _ => format!("{words} {tags}").into(),
        }
    }

    /// What is written instead for another day. A day of the week that is written goes with it.
    pub fn moved(&self, to: Date) -> String {
        let Some(week) = self.week.clone() else { return if self.digits { to.to_string() } else { written(to) } };
        if !self.digits && week.start == 0 {
            return written(to);
        }
        let name = to.strftime(if week.len() > 4 { "%A" } else { "%a" }).to_string();
        let day = if self.digits { to.to_string() } else { to.strftime("%-d %b %Y").to_string() };
        let long = if self.digits { 10 } else { 0 };
        if week.start == 0 {
            let gap = &self.text[week.end..self.text.len() - long];
            format!("{name}{gap}{day}")
        } else {
            // Between them are only a space, a comma or a bracket.
            let from = self.text[..week.start].trim_end_matches(|c: char| !c.is_alphanumeric()).len();
            format!("{day}{}{name}", &self.text[from..week.start])
        }
    }
}

/// A day named in the words: where, which one if that is clear, and whether a time is beside it.
type Said = (Range<usize>, Option<Date>, bool);

fn starts_small(word: &str) -> bool {
    word.starts_with(char::is_lowercase)
}

/// The days the words name besides whole ones, as in "call Bo tomorrow". `now` is today.
fn day_words(all: &[Token], joined: &[bool], now: Date) -> Vec<Said> {
    const OF_DAYS: [&str; 14] =
        ["day", "days", "week", "weeks", "weekday", "weekdays", "weekend", "weekends", "month", "months", "year", "years", "fortnight", "quarter"];
    const AGAIN: [&str; 3] = ["daily", "weekly", "monthly"];
    // "Black Friday" is not the next one.
    const OWN: [&str; 7] = ["black", "good", "cyber", "easter", "ash", "palm", "ruby"];
    let small = all.iter().any(|t| starts_small(t.word));
    let is_time = |k: Option<usize>| k.and_then(|k| all.get(k)).is_some_and(|t| matches!(t.kind, Kind::Time(_)));
    let beside = |i: usize| {
        let leads = |t: &Token| {
            matches!(t.kind, Kind::At | Kind::Half | Kind::Join(Join::Comma | Join::Sign | Join::To))
                || is(Some(t), &["by", "before", "after", "around", "from"])
        };
        let follows = |t: &Token| is_comma(Some(t)) || is(Some(t), &["on", "this", "the", "every", "each", "next", "for", "in"]);
        let after = (i + 1..all.len()).find(|&k| !leads(&all[k]));
        let before = (0..i).rev().find(|&k| !follows(&all[k]));
        is_time(after) || is_time(before)
    };
    let word = |k: Option<usize>| k.and_then(|k| all.get(k)).map(|t| t.word.to_lowercase()).unwrap_or_default();
    let mut found: Vec<Said> = Vec::new();
    for (i, t) in all.iter().enumerate() {
        let (before, earlier) = (word(i.checked_sub(1)), word(i.checked_sub(2)));
        let near = beside(i);
        let comes = ["every", "each", "next", "last", "week"].contains(&before.as_str());
        let naming = ["the", "a", "an", "my", "our", "about", "of"].contains(&before.as_str());
        let long = t.range.len();
        let part = all.get(i + 1).filter(|n| n.kind == Kind::Half && !joined[i]);
        let mut range = t.range.start..part.map_or(t.range.end, |n| n.range.end);
        let day = match t.kind {
            _ if t.held => continue,
            Kind::Word if OF_DAYS.contains(&t.word.to_lowercase().as_str()) => {
                let counted = matches!(i.checked_sub(1).map(|k| all[k].kind), Some(Kind::Number(..)));
                let said = comes || before == "this" || before == "in" || counted && (earlier == "in" || earlier == "after" || word(Some(i + 1)) == "from");
                let first = i == 1 || i == 2 && counted;
                let after = word(Some(i + 1)) == "after" && matches!(all.get(i + 2).map(|t| t.kind), Some(Kind::Near(_)));
                if !(said && (first || near || is_last(all, i)) || after || counted && word(Some(i + 1)) == "from") {
                    continue;
                }
                None
            }
            Kind::Word if AGAIN.contains(&t.word.to_lowercase().as_str()) && (near || is_last(all, i)) => None,
            // "Fridays".
            Kind::Word if t.word.strip_suffix('s').is_some_and(|w| w.len() > 5 && weekday(&w.to_lowercase()).is_some()) => None,
            Kind::Half if before == "this" => {
                range.start = all[i - 1].range.start;
                Some(now)
            }
            Kind::Near(-1) if !near => continue,
            Kind::Near(-1) => None,
            // The name of a paper, say.
            Kind::Near(0) if i > 0 && small && !starts_small(t.word) => continue,
            Kind::Near(_) if naming && !near => continue,
            Kind::Near(_) if comes || naming || ["after", "before"].contains(&before.as_str()) || before == "from" && OF_DAYS.contains(&earlier.as_str()) => {
                None
            }
            Kind::Near(_) if before == "for" && !near => None,
            Kind::Near(days) => now.checked_add(jiff::Span::new().days(days)).ok(),
            Kind::Week(_) if naming && !near => continue,
            // "SAT prep", "sun cream".
            Kind::Week(_) if !near && long == 3 && (small && !starts_small(t.word) && t.word.chars().all(char::is_uppercase)) => continue,
            Kind::Week(_)
                if !near
                    && i > 0
                    && ["sat", "sun", "mon", "wed"].contains(&t.word.to_lowercase().as_str())
                    && !["on", "this", "by"].contains(&before.as_str()) =>
            {
                continue;
            }
            Kind::Week(Weekday::Sunday) if long == 3 && ["cream", "hat", "block", "lotion"].contains(&word(Some(i + 1)).as_str()) => continue,
            Kind::Week(_) if comes || naming || before == "for" && !near || OWN.contains(&before.as_str()) => None,
            Kind::Week(week) => now.nth_weekday(1, week).ok(),
            Kind::Part(..) if naming && !near => continue,
            Kind::Part(day, month) => (0..=4).filter_map(|n| Date::new(now.year() + n, month, day).ok()).find(|d| *d >= now),
            Kind::Number(day, true) if near => {
                next_numbered(now, day).filter(|d| t.week.as_ref().is_none_or(|w| weekday(&word_at(all, i, w)).is_none_or(|w| d.weekday() == w)))
            }
            Kind::Slashed | Kind::Stamp if near => None,
            _ => continue,
        };
        // "This Friday" and "the 28th" are replaced whole.
        if before == "this" && t.kind != Kind::Half || before == "the" && matches!(t.kind, Kind::Number(..) | Kind::Part(..)) {
            range.start = all[i - 1].range.start;
        }
        // Side by side, as in "mon wed fri", they are a list too.
        let listed = [i.checked_sub(1), Some(i + 1)]
            .into_iter()
            .flatten()
            .any(|k| all.get(k).is_some_and(|o| matches!(o.kind, Kind::Week(_) | Kind::Near(_) | Kind::Part(..))));
        found.push((range, day.filter(|_| !joined[i] && !listed), near));
    }
    // The one beside the time, if only one is.
    if found.iter().filter(|f| f.2).count() == 1 {
        found.retain(|f| f.2);
    }
    found
}

/// The day of the week that was put with the word at `i`.
fn word_at(all: &[Token], i: usize, week: &Range<usize>) -> String {
    let start = all[i].range.start;
    all[i].word.get(week.start - start..week.end - start).unwrap_or_default().to_lowercase()
}

/// Whether a time is written in `text`, whatever it is for.
pub fn has_time(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit()) && read(text).iter().any(|t| matches!(t.kind, Kind::Time(_)))
}

/// `words` with a day in them, unless they have one: the day they name, if they have a time, or
/// the `chosen` one, or today if they have a time and name no other day. It goes before the tags
/// at their end. Nothing else in them changes.
pub fn on_day(words: &str, now: Date, chosen: Option<Date>) -> String {
    let whole = words.trim_end();
    if due(whole).is_some() {
        return whole.to_owned();
    }
    let mut words = whole;
    loop {
        let words_end = words.trim_end();
        let last = words_end.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(at, c)| at + c.len_utf8());
        let rest = words_end[..last].trim_end();
        if rest.is_empty() || !is_tag(&words_end[last..]) {
            break;
        }
        words = rest;
    }
    let tags = &whole[words.len()..];
    let all = read(words);
    let named = day_words(&all, &joined(&all), now);
    if all.iter().any(|t| matches!(t.kind, Kind::Time(_)))
        && let [(range, Some(day), _)] = named.as_slice()
    {
        let mut dated = words.to_owned();
        dated.replace_range(range.clone(), &written(*day));
        if due(&dated).is_some_and(|due| due.day == *day && due.time.is_some()) {
            return dated + tags;
        }
    }
    // A time alone is said when it comes only if there is more to say.
    let timed = named.is_empty() && all.len() > 1 && time_in(&all, None).is_some_and(|i| i > usize::from(all[0].kind == Kind::At) || i + 1 < all.len());
    let Some(day) = chosen.or(timed.then_some(now)) else { return whole.to_owned() };
    let on = |text: &str| due(text).is_some_and(|due| due.day == day);
    let said = format!("{words} {}{tags}", written(day));
    // After "made of" it would be a part of the words.
    if on(&said) { said } else { format!("{words} - {}{tags}", written(day)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::expand;
    use jiff::civil::{DateTime, date};

    /// A Wednesday.
    fn now() -> DateTime {
        date(2026, 12, 23).at(8, 7, 0, 0)
    }

    #[test]
    fn the_day_of_a_task_is_the_last_one_written_in_it() {
        let day = |text: &str| due(text).map(|d| (d.day.to_string(), text[d.range.clone()].to_owned()));
        for (text, on, at) in [
            ("pay Fri, 25 Dec 2026", "2026-12-25", "Fri, 25 Dec 2026"),
            ("Fri, 25 Dec 2026, 8:07 AM", "2026-12-25", "Fri, 25 Dec 2026"),
            ("move it to Tue, 5 Jan 2027 (all day)", "2027-01-05", "Tue, 5 Jan 2027"),
            ("pay 3 march 2027, or else", "2027-03-03", "3 march 2027"),
            ("pay by 2026-12-25.", "2026-12-25", "2026-12-25"),
            ("📅2026-12-25", "2026-12-25", "2026-12-25"),
            ("ask Bo, 5 Jan 2027", "2027-01-05", "5 Jan 2027"),
            ("Fri, 25 Dec 2026, 8:7", "2026-12-25", "Fri, 25 Dec 2026"),
            ("دفع Fri, 25 Dec 2026", "2026-12-25", "Fri, 25 Dec 2026"),
        ] {
            assert_eq!(day(text), Some((on.to_owned(), at.to_owned())), "{text}");
        }
        for text in
            ["", "call Bo", "30 Feb 2026", "2026-12-25.md", "log-2026-12-25", "25 Dec", "5 ma 2026", "2026-13-01", "1.25 Dec 2026", "25 Dec 20261", "٢٥ é 2 é"]
        {
            assert_eq!(day(text), None, "{text}");
        }
    }

    #[test]
    fn a_day_the_words_are_about_is_not_the_one_a_task_is_for() {
        for text in [
            "Review transactions from 2026-11-01 to 2026-11-30",
            "Review 2026-11-01 - 2026-11-30",
            "Review 2026-11-01–2026-11-30",
            "Review 2026-11-01..2026-11-30",
            "Review 2026-11-01/2026-11-30",
            "Review 1 Nov 2026-30 Nov 2026",
            "Review 1 to 30 Nov 2026",
            "Review 1 Nov – 30 Nov 2026",
            "between 1 Nov 2026 and 30 Nov 2026 again",
            "away from Mon, 4 Jan 2027 to Tue, 5 Jan 2027 (all day)",
            "from Mon, 4 Jan 2027, 3:00 PM to Tue, 5 Jan 2027, 4:00 PM",
            "send the report of 2026-11-30",
            "check all since 2026-11-01",
        ] {
            assert_eq!(due(text), None, "{text}");
        }
        for (text, on) in [
            ("Review 2026-11-01 to 2026-11-30 by 2026-12-05", "2026-12-05"),
            ("by 2026-12-05 review 2026-11-01 to 2026-11-30", "2026-12-05"),
            ("pay by 2026-12-25 the invoice of 2026-11-30", "2026-12-25"),
            ("pay invoice 12 - Fri, 25 Dec 2026", "2026-12-25"),
            ("ask Bo and Al - 2026-12-25", "2026-12-25"),
        ] {
            assert_eq!(due(text).map(|d| d.day.to_string()).as_deref(), Some(on), "{text}");
        }
    }

    #[test]
    fn a_time_after_the_day_is_read_as_people_write_it() {
        let at = |text: &str| due(text).unwrap().time.map(|t| t.strftime("%H:%M").to_string());
        for (text, time) in [
            ("pay Fri, 25 Dec 2026, 8:07 AM", "08:07"),
            ("pay 2026-12-25 3pm now", "15:00"),
            ("pay 2026-12-25 at 12 am", "00:00"),
            ("pay 2026-12-25, at 12:30PM.", "12:30"),
            ("pay 2026-12-25 15:30", "15:30"),
        ] {
            assert_eq!(at(text).as_deref(), Some(time), "{text}");
        }
        for text in ["pay 2026-12-25 5 amounts", "2026-12-25 7", "2026-12-25 1:02:03", "2026-12-25 25:00", "2026-12-25 13 pm", "2026-12-25, 8:7 é"] {
            assert_eq!(at(text), None, "{text}");
        }
    }

    fn is_due(text: &str) -> Option<String> {
        due(text).map(|d| d.day.to_string() + &d.time.map_or(String::new(), |t| t.strftime(" %H:%M").to_string()))
    }

    #[test]
    fn a_range_is_one_however_it_is_joined() {
        let joins =
            ["to", "til", "'til", "until", "up to", "up until", "through", "--", "---", "...", "…", "->", "vs", "vs.", "and", "or", "&", ";", "till", "-", "–"];
        for join in joins {
            for (a, b) in [
                ("2026-12-19", "2026-12-23"),
                ("19 Dec 2026", "23 Dec 2026"),
                ("Sat, 19 Dec 2026", "Wed, 23 Dec 2026"),
                ("Sat 2026-12-19", "Wed 2026-12-23"),
                ("2026-12-19 Sat", "2026-12-23 Wed"),
                ("2026-12-19 09:00Z", "2026-12-23 17:00Z"),
                ("2026-12-19 09:00:00.000", "2026-12-23 17:00:00.000"),
                ("2026-12-19 09:00+03:00", "2026-12-23 17:00+03:00"),
                ("2026-12-19 09:00 GMT+3", "2026-12-23 17:00 GMT+3"),
                ("2026-12-19 09:00 (UTC)", "2026-12-23 17:00 (UTC)"),
                ("2026-12-19 09:00 utc", "2026-12-23 17:00 utc"),
                ("2026-12-19 at 9", "2026-12-23 at 5"),
                ("2026-12-19 evening", "2026-12-23 morning"),
                ("2026-12-19 noon", "2026-12-23 noon"),
                ("2026-12-19 (9am)", "2026-12-23 (5pm)"),
            ] {
                let text = format!("Review logs {a} {join} {b}");
                assert_eq!(is_due(&text), None, "{text}");
            }
        }
        for text in ["Camping Sat 2 - Sun 3 Jan 2027", "Compare 2026-11-01..2026-11-30", "Leave 2026-12-24 - 27", "Trip 24-27 Dec 2026"] {
            assert_eq!(is_due(text), None, "{text}");
        }
    }

    #[test]
    fn a_range_that_goes_on_until_now_is_not_when_a_task_is_due() {
        for end in ["to today", "to now", "- now", "to date", "- present", "until yesterday", "onwards"] {
            let text = format!("Check expenses 2026-12-19 {end}");
            assert_eq!(is_due(&text), None, "{text}");
        }
    }

    #[test]
    fn a_list_of_days_is_not_when_a_task_is_due() {
        for text in [
            "Interviews 1 Nov, 8 Nov, 15 Nov 2026",
            "Interviews 1, 8, 15 Nov 2026",
            "Interviews 1, 8 and 15 Nov 2026",
            "Pick 2026-11-01, or 2026-11-02",
            "Leave 2026-12-24, 25, 26",
            "Go 2026-12-01; 2026-12-08",
        ] {
            assert_eq!(is_due(text), None, "{text}");
        }
    }

    #[test]
    fn a_day_in_the_name_of_a_thing_is_not_when_a_task_is_due() {
        for text in [
            "Send the 2026-12-23 report",
            "Send Statement 30 Nov 2026.pdf to Bo",
            "Send Statement-2026-11-30.pdf",
            "Prepare the week commencing 30 Nov 2026",
            "Prepare the week beginning Mon, 30 Nov 2026",
            "Balances as at 2026-11-30",
            "Check https://shop.example/report?from=2026-12-19&to=2026-12-23",
            "See www.example.com/2026-12-23",
        ] {
            assert_eq!(is_due(text), None, "{text}");
        }
        assert_eq!(is_due("Pay 2026-12-25 https://x.example/a?d=2026-11-30").as_deref(), Some("2026-12-25"));
    }

    #[test]
    fn a_number_or_a_range_before_the_day_does_not_hide_it() {
        for text in [
            "Release 1.2.3 - 2026-12-25",
            "Ship 2.0.0 - Fri, 25 Dec 2026",
            "2026-12-25, 1.2.3 release",
            "Call 555.123.4567 - 2026-12-25",
            "Finish chapter 3, 25 Dec 2026",
            "Fix bug #12 - 25 Dec 2026",
            "Pay invoice 28 - 25 Dec 2026",
            "Pay $30 - 25 Dec 2026",
            "Team lunch Friday - 25 Dec 2026",
            "Lunch on Friday - 2026-12-25",
            "VAT return Nov 2026 - Fri, 25 Dec 2026",
            "Close Nov 2026, 2026-12-25",
            "Pay invoice of 30 Nov 2026 - Fri, 25 Dec 2026",
            "Review 2026-11-01 to 2026-11-30, Fri, 25 Dec 2026",
            "Submit the form no later than 2026-12-25",
            "Pack on the evening of 25 Dec 2026",
            "Call Bo on the morning of 2026-12-25",
            "Pay all by the end of 2026-12-25",
            "Pay rent due:2026-12-25",
            "Pay Al and Bo 2026-12-25",
            "Book for 2 to 4 people 2026-12-25",
            "Plan 2027 - Fri, 25 Dec 2026",
        ] {
            assert_eq!(is_due(text).as_deref(), Some("2026-12-25"), "{text}");
        }
    }

    #[test]
    fn hours_from_one_to_another_are_no_days() {
        for (text, time) in [
            ("Meeting 3 to 4pm 25 Dec 2026", "15:00"),
            ("Meeting 10 to 11:30 25 Dec 2026", "10:00"),
            ("Meeting 10 - 11:30 2026-12-25", "10:00"),
            ("Meeting 2 - 3pm Fri, 25 Dec 2026", "14:00"),
            ("Fri, 25 Dec 2026, 2 to 3pm", "14:00"),
            ("Party from 8pm 2026-12-25", "20:00"),
            ("Shift Fri, 25 Dec 2026, 9am to 5", "09:00"),
            ("Shift 2026-12-25 9:00 to 17", "09:00"),
            ("Workshop 2026-12-25, 2pm to 4", "14:00"),
            ("Meeting 2026-12-25 from 9:30 to 10:30", "09:30"),
            ("Lunch at 1pm instead of 12pm 2026-12-25", "13:00"),
            ("Dentist 3pm on 25 Dec 2026", "15:00"),
            ("Dentist 15:30 on Fri, 25 Dec 2026", "15:30"),
            ("Reply no later than 5pm on 2026-12-25", "17:00"),
            ("Reply no later than Fri, 25 Dec 2026, 5 PM", "17:00"),
            ("Submit by 5pm 2026-12-25", "17:00"),
        ] {
            assert_eq!(is_due(text), Some(format!("2026-12-25 {time}").trim_end().to_owned()), "{text}");
        }
    }

    #[test]
    fn a_day_moves_with_its_day_of_the_week() {
        let to = date(2026, 12, 27);
        for (from, moved) in [
            ("2026-12-25 (Fri)", "2026-12-27 (Sun)"),
            ("Fri 2026-12-25", "Sun 2026-12-27"),
            ("Friday, 2026-12-25", "Sunday, 2026-12-27"),
            ("2026-12-25 Fri", "2026-12-27 Sun"),
            ("25 Dec 2026 (Friday)", "27 Dec 2026 (Sunday)"),
            ("Friday 25 December 2026", "Sun, 27 Dec 2026"),
        ] {
            let text = format!("call Bo {from} now");
            let due = due(&text).unwrap();
            let mut said = text.clone();
            said.replace_range(due.range.clone(), &due.moved(to));
            assert_eq!(said, format!("call Bo {moved} now"));
        }
    }

    /// The day and time a task is for, once added on Wednesday 23 December, in the calendar on
    /// Monday 28 December if `chosen`.
    fn added(text: &str, chosen: bool) -> (String, Option<String>) {
        let on = on_day(&expand(text, now()), now().date(), chosen.then_some(date(2026, 12, 28)));
        let due = due(&on).map(|d| d.day.strftime("%-d %b").to_string() + &d.time.map_or(String::new(), |t| t.strftime(" %H:%M").to_string()));
        (on, due)
    }

    #[test]
    fn a_range_of_days_with_times_is_not_when_a_task_is_due() {
        for text in [
            "Review logs from 2026-11-01 09:00 to 2026-11-30 17:00",
            "Review logs 2026-11-01 9am to 2026-11-30 5 PM",
            "Review 2026-11-01 09:00:00 to 2026-11-30 17:00:00",
            "Review 2026-11-01 09:00 UTC to 2026-11-30 17:00 UTC",
            "Review 2026-11-01 09:00 +05:30 - 2026-11-30 17:00 +05:30",
            "Review 2026-11-01T09:00 to 2026-11-30",
            "Review 2026-11-01 at 09:00 until 2026-11-30 at 17:00",
            "Review from 9am 2026-11-01 to 5pm 2026-11-30",
            "Review Sun, 1 Nov 2026, 09:00 – Mon, 30 Nov 2026, 17:00",
            "Review 2026-11-01 (Sunday) to 2026-11-30 (Monday)",
        ] {
            assert_eq!(due(text), None, "{text}");
        }
    }

    #[test]
    fn a_range_with_a_day_written_in_part_is_not_when_a_task_is_due() {
        for text in [
            "Review 2026-11-01 to 30 Nov",
            "Review 2026-11-01 to 30",
            "Review 2026-11-01 -> 2026-11-30",
            "Review from 1st to 30 Nov 2026",
            "Review Nov 1 to 30 Nov 2026",
            "Review 01/11/2026 to 2026-11-30",
            "Review 2026-11-01, 2026-11-02 and 2026-11-03",
            "Reconcile the month ending 2026-11-30",
        ] {
            assert_eq!(due(text), None, "{text}");
        }
    }

    #[test]
    fn a_time_in_the_words_goes_with_the_day() {
        for (text, time) in [
            ("call Bo at 3pm Fri, 25 Dec 2026", "15:00"),
            ("call Bo at 3 p.m. 2026-12-25", "15:00"),
            ("15:30 call Alex 2026-12-25", "15:30"),
            ("call Bo at 3pm about rent 2026-12-25", "15:00"),
            ("2026-12-25 call Bo at 3.30pm", "15:30"),
            ("meet 3pm to 4pm 2026-12-25", "15:00"),
            ("meet 15:00-16:00 2026-12-25", "15:00"),
            ("meet 11-1pm 2026-12-25", "11:00"),
            ("meet 3-4pm 2026-12-25", "15:00"),
        ] {
            assert_eq!(due(text).unwrap().time.map(|t| t.strftime("%H:%M").to_string()).as_deref(), Some(time), "{text}");
        }
        for text in
            ["won 3:15 2026-12-25", "watch the 12:30 clip 2026-12-25", "run every friday at 3pm 2026-12-25", "see why it broke at 3am yesterday 2026-12-25"]
        {
            assert_eq!(due(text).unwrap().time, None, "{text}");
        }
    }

    #[test]
    fn a_task_added_to_a_day_keeps_its_words() {
        for (text, on) in [
            ("call Bo", "call Bo Mon, 28 Dec 2026"),
            ("call Bo #work", "call Bo Mon, 28 Dec 2026 #work"),
            ("Call Alex 15:30", "Call Alex 15:30 Mon, 28 Dec 2026"),
            ("call Bo at 3pm #work #é", "call Bo at 3pm Mon, 28 Dec 2026 #work #é"),
            ("see what it is made of", "see what it is made of - Mon, 28 Dec 2026"),
            ("call Bo 2026-12-25, 3pm", "call Bo 2026-12-25, 3pm"),
        ] {
            assert_eq!(added(text, true).0, on);
        }
        for text in ["call Bo", "won 3:15", "3pm", "buy 3 mm", "#work", "call Bo every friday at 3pm"] {
            assert_eq!(added(text, false).0, text, "without a time to be reminded at");
        }
    }

    #[test]
    fn a_task_added_with_a_time_is_for_that_time() {
        for text in [
            "Call Alex 15:30",
            "15:30 call Alex",
            "call Alex at 3:30 pm.",
            "call Alex @3:30pm",
            "call Alex 3.30pm",
            "call Alex at 15:30 about rent",
            "meet 15:30-16:30",
        ] {
            assert_eq!(added(text, true).1.as_deref(), Some("28 Dec 15:30"), "{text}");
            assert_eq!(added(text, false).1.as_deref(), Some("23 Dec 15:30"), "{text}");
        }
    }

    #[test]
    fn a_day_named_beside_a_time_is_the_day_of_the_task() {
        for (text, on) in [
            ("call Bo tomorrow at 3pm", "24 Dec 15:00"),
            ("call Bo at 3pm tomorrow", "24 Dec 15:00"),
            ("tomorrow call Bo at 3pm", "24 Dec 15:00"),
            ("call Bo tomorrow about rent at 3pm", "24 Dec 15:00"),
            ("call Bo tomorrow morning at 9am", "24 Dec 09:00"),
            ("call Bo on friday 3pm", "25 Dec 15:00"),
            ("call Bo 3 pm friday", "25 Dec 15:00"),
            ("call Bo at 3pm @friday", "25 Dec 15:00"),
            ("call Bo 30 Dec at 15:00", "30 Dec 15:00"),
            ("call Bo Jan 5th at 3pm", "5 Jan 15:00"),
            ("send the friday report at 3pm", "23 Dec 15:00"),
        ] {
            assert_eq!(added(text, false).1.as_deref(), Some(on), "{text}");
        }
        for text in [
            "call Bo every friday at 3pm",
            "call Bo in 2 days at 3pm",
            "call Bo the day after tomorrow at 3pm",
            "see 1 Nov 09:00 to 30 Nov at 17:00",
            "call Bo 30/12 at 3pm",
        ] {
            assert_eq!(added(text, false).1, None, "{text}");
            assert_eq!(added(text, true).1.as_deref(), Some("28 Dec"), "{text}");
        }
    }

    #[test]
    fn a_day_at_the_end_is_told_apart_from_the_words() {
        let apart = |text: &'static str| due(text).unwrap().apart(text);
        assert_eq!(apart("pay rent Fri, 25 Dec 2026"), "pay rent");
        assert_eq!(apart("pay rent by Fri, 25 Dec 2026, 8:07 AM"), "pay rent");
        assert_eq!(apart("pay rent - 2026-12-25"), "pay rent");
        assert_eq!(apart("pay rent 2026-12-25, 3pm #home #é"), "pay rent #home #é");
        assert_eq!(apart("call Bo at 3pm Fri, 25 Dec 2026"), "call Bo");
        assert_eq!(apart("call Bo 3 PM 2026-12-25 #work"), "call Bo #work");
        assert_eq!(apart("read John 15:13 2026-12-25"), "read John 15:13");
        assert_eq!(apart("pay rent 2026-12-25 #home today"), "pay rent 2026-12-25 #home today");
        for whole in ["Fri, 25 Dec 2026", "on 25 Dec 2026", "wait until 25 Dec 2026", "tell Bo on 25 Dec 2026 about it"] {
            assert_eq!(apart(whole), whole);
        }
    }

    #[test]
    fn another_day_is_written_as_the_first_one_was() {
        let moved = |text: &str| {
            let due = due(text).unwrap();
            let mut text = text.to_owned();
            text.replace_range(due.range.clone(), &due.moved(date(2027, 1, 3)));
            text
        };
        assert_eq!(moved("pay Fri, 25 Dec 2026, 8:07 AM now"), "pay Sun, 3 Jan 2027, 8:07 AM now");
        assert_eq!(moved("pay 25 December 2026"), "pay Sun, 3 Jan 2027");
        assert_eq!(moved("pay 2026-12-25"), "pay 2027-01-03");
        assert_eq!(moved("pay 2026-12-25 at 3pm"), "pay 2027-01-03 at 3pm");
        assert_eq!(moved("call Bo at 3pm 2026-12-25"), "call Bo at 3pm 2027-01-03");
    }

    #[test]
    fn the_first_of_many_times_is_the_one_to_be_reminded_at() {
        for (text, time) in [
            ("Take pills 9am, 1pm, 9pm", "09:00"),
            ("Gym 6pm, dinner 8pm", "18:00"),
            ("Flight departs 10:15 arrives 13:40", "10:15"),
            ("Meeting 9:30 - 10:30", "09:30"),
            ("Class from 9:00 to 10:30", "09:00"),
            ("Meeting 2 to 3pm", "14:00"),
            ("Meeting 2:30 to 4pm", "14:30"),
            ("move 3pm call to 4pm", "16:00"),
            ("Lunch 1pm with Sam", "13:00"),
            ("Finish by 3pm the report", "15:00"),
        ] {
            assert_eq!(added(text, true).1, Some(format!("28 Dec {time}")), "{text}");
            assert_eq!(added(text, false).1, Some(format!("23 Dec {time}")), "{text}");
        }
        for text in ["cancel 3pm meeting", "watch the 7pm show", "Dentist 9:30"] {
            assert_eq!(added(text, true).1.as_deref(), Some("28 Dec"), "{text}");
        }
    }

    #[test]
    fn a_day_named_apart_from_the_time_is_still_the_day() {
        for (text, on) in [
            ("submit report friday by 5pm", "25 Dec 17:00"),
            ("Meeting Monday with Sam at 2pm", "28 Dec 14:00"),
            ("Remind me friday to pay rent at 9am", "25 Dec 09:00"),
            ("call Bo friday - 3pm", "25 Dec 15:00"),
            ("Take flight 28 dec from Delhi at 6pm", "28 Dec 18:00"),
            ("Dentist on the 28th at 10:30", "28 Dec 10:30"),
            ("Dentist Mon 28th at 10:30", "28 Dec 10:30"),
            ("submit on the 15th of january at 5pm", "15 Jan 17:00"),
            ("Pay card Jan 15, 2027 at 5pm", "15 Jan 17:00"),
            ("dr khan Dec 30 2026 17:00", "30 Dec 17:00"),
            ("Party from 8pm @friday", "25 Dec 20:00"),
            ("Dentist 3pm on friday", "25 Dec 15:00"),
            ("Dinner tonight 8pm", "23 Dec 20:00"),
            ("movie this evening 7:30pm", "23 Dec 19:30"),
        ] {
            assert_eq!(added(text, true).1.as_deref(), Some(on), "{text}");
            assert_eq!(added(text, false).1.as_deref(), Some(on), "{text}");
        }
    }

    #[test]
    fn a_day_that_is_not_clear_is_never_today() {
        for text in [
            "next friday call Bo at 3pm",
            "every monday team meeting at 10am",
            "in 2 days call Bo at 3pm",
            "day after tomorrow call Bo at 3pm",
            "this weekend clean garage 10am",
            "lunch next week friday 1pm",
            "lunch friday next week at 3pm",
            "dentist 28.12. at 10:30",
            "submit thesis 15-01-2027 12:00",
            "Yoga Monday, Wednesday 6pm",
            "gym mon wed fri 6am",
            "Yoga tue/thu 6pm",
            "Trip 24-26 dec 9am",
            "work monday to friday 9am to 5pm",
            "Black Friday sale at 9am",
        ] {
            assert_eq!(added(text, false).0, text);
            assert_eq!(added(text, true).1.as_deref(), Some("28 Dec"), "{text}");
        }
    }

    #[test]
    fn what_only_looks_like_a_day_is_left_as_it_is() {
        for text in [
            "#today call Bo 3pm",
            "call Bo #friday 3pm",
            "fix `today()` bug 3pm",
            "SAT prep class at 5pm",
            "Buy sun cream at 5pm",
            "Meeting on the 5th floor at 3pm",
            "Daily standup at 3pm",
            "write [today](x.md) 3pm",
            "Plan the weekend at 5pm",
        ] {
            assert_eq!(added(text, true).0, format!("{text} Mon, 28 Dec 2026"));
        }
    }

    #[test]
    fn a_time_in_another_place_is_not_the_time_here() {
        for zone in ["+09:47", "UTC+9:47", "GMT-9:47"] {
            let text = format!("call Bo 2026-12-25 15:00 {zone}");
            assert_eq!(is_due(&text).as_deref(), Some("2026-12-25"), "{text}");
        }
        assert_eq!(is_due("call Bo 2026-12-25 15:00 +é9"), Some("2026-12-25 15:00".into()));
    }
}
