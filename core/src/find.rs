//! Finding words in text, ignoring case.

use crate::md::Bytes;

/// The words of a query, in small letters.
pub fn words(query: &str) -> Vec<String> {
    query.to_lowercase().split_whitespace().map(str::to_owned).collect()
}

/// How many bytes of `text` spell out `needle`, whose letters are small, when it starts with it.
fn starts(text: &str, needle: &[char]) -> Option<usize> {
    let mut want = needle.iter();
    for (at, c) in text.char_indices() {
        if want.as_slice().is_empty() {
            return Some(at);
        }
        if !c.to_lowercase().all(|l| want.next() == Some(&l)) {
            return None;
        }
    }
    want.as_slice().is_empty().then_some(text.len())
}

/// What may stand between the digits of one number, and how many of them in a row.
const GAPS: ([char; 7], usize) = ([' ', '\u{a0}', '-', '–', '—', '(', ')'], 3);

/// The digits of a number long enough to be a code or a phone number. It is the same number
/// however it is spaced.
fn number(needle: &str) -> Option<Vec<char>> {
    let digits: Vec<char> = needle.chars().filter(char::is_ascii_digit).collect();
    (digits.len() > 3 && needle.chars().all(|c| c.is_ascii_digit() || GAPS.0.contains(&c))).then_some(digits)
}

/// How many bytes of `text` spell out `digits`, spaced in any way, when it starts with them.
fn starts_number(text: &str, digits: &[char]) -> Option<usize> {
    let (mut got, mut gap) = (0, 0);
    for (at, c) in text.char_indices() {
        if c == digits[got] {
            (got, gap) = (got + 1, 0);
            if got == digits.len() {
                return Some(at + 1);
            }
        } else if got > 0 && gap < GAPS.1 && GAPS.0.contains(&c) {
            gap += 1;
        } else {
            return None;
        }
    }
    None
}

/// Whether a text in small letters holds `word`, also in small letters.
pub fn holds(small: &str, word: &str) -> bool {
    small.contains(word) || (number(word).is_some() && !all(small, word).is_empty())
}

/// Every place `needle` is in `text`, from the first on and without overlaps.
pub fn all(text: &str, needle: &str) -> Vec<Bytes> {
    let number = number(needle);
    let needle = number.clone().unwrap_or_else(|| needle.chars().flat_map(char::to_lowercase).collect());
    let starts = if number.is_some() { starts_number } else { starts };
    let Some(first) = needle.first() else { return Vec::new() };
    let (mut found, mut from) = (Vec::new(), 0);
    for (at, c) in text.char_indices() {
        if at < from || c.to_lowercase().next() != Some(*first) {
            continue;
        }
        if let Some(len) = starts(&text[at..], &needle) {
            from = at + len;
            found.push(at..from);
        }
    }
    found
}

/// Every place one of `words` is in `text`, in order. Where two overlap, they are one.
pub fn any(text: &str, words: &[String]) -> Vec<Bytes> {
    let mut found: Vec<Bytes> = words.iter().flat_map(|w| all(text, w)).collect();
    found.sort_by_key(|r| r.start);
    found.dedup_by(|next, last| {
        let joined = next.start < last.end;
        if joined {
            last.end = last.end.max(next.end);
        }
        joined
    });
    found
}

/// Which line under the title of a text in small letters holds most of `words`.
pub fn line(small: &str, words: &[String]) -> Option<usize> {
    let mut best = (0, 0);
    for (i, line) in small.lines().enumerate().skip(1) {
        let held = words.iter().filter(|w| holds(line, w)).count();
        if held > best.0 {
            best = (held, i);
            if held == words.len() {
                break;
            }
        }
    }
    (best.0 > 0).then_some(best.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(text: &'a str, needle: &str) -> Vec<&'a str> {
        all(text, needle).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn case_is_ignored_and_ranges_are_of_the_text_as_written() {
        assert_eq!(found("Über ÜBER uber", "über"), ["Über", "ÜBER"]);
        assert_eq!(found("aaaa", "aa"), ["aa", "aa"]);
        assert_eq!(found("ملاحظات اليوم", "اليوم"), ["اليوم"]);
        assert!(found("text", "").is_empty() && found("", "x").is_empty() && found("tex", "text").is_empty());
    }

    #[test]
    fn letters_that_change_length_never_split_a_character() {
        // "İ" is two characters in small letters.
        for text in ["İi̇İ", "ẞßẞ", "x🐧İ"] {
            for needle in ["i", "i̇", "ß", "İ", "🐧"] {
                for range in all(text, needle) {
                    assert!(text.get(range).is_some());
                }
            }
        }
        assert_eq!(found("aİb", "İB"), ["İb"]);
    }

    #[test]
    fn a_long_number_is_found_however_it_is_spaced() {
        for query in ["564-90", "56490", "564 - 90", "564 90"] {
            assert_eq!(found("pin 564 - 90, 56490 and 564-90.", query), ["564 - 90", "56490", "564-90"], "{query}");
        }
        assert!(holds("(050) 123-4567", "0501234567") && !holds("5649\n0", "56490") && !holds("564, 90", "56490"));
        assert!(found("1 2 3 and 1-2-3", "123").is_empty(), "short ones are found as written");
        assert_eq!(found("a-5649 5 649", "a-5649"), ["a-5649"]);
        assert_eq!(line("t\nx\npin 564 - 90", &words("564-90")), Some(2));
    }

    #[test]
    fn overlapping_words_are_marked_once() {
        assert_eq!(any("notebook note", &words("Book NOTE tebo")), [0..8, 9..13]);
    }
}
