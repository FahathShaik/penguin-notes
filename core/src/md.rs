//! What a note's Markdown means for drawing it. Nothing here changes the text: every result is a
//! byte range of it, and the few editing rules return a replacement for the caller to apply.

use crate::{due, images};
use rune_markdown::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

pub type Bytes = Range<usize>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Heading(u8),
    Strong,
    Emphasis,
    Strike,
    /// Words marked as with a pen, between "==".
    Mark,
    Code,
    CodeBlock,
    Link,
    Tag,
}

/// Inline syntax (`**`, `` ` ``, a link's address) hidden until the caret enters `whole`.
#[derive(Debug, PartialEq)]
pub struct Inline {
    pub whole: Bytes,
    pub markers: Vec<Bytes>,
}

#[derive(Debug, PartialEq)]
pub struct Task {
    /// Start of the line's text, where its box is drawn.
    pub at: usize,
    /// The character between the brackets.
    pub mark: Bytes,
    pub done: bool,
    pub depth: usize,
    pub label: Bytes,
}

#[derive(Debug)]
pub struct Table {
    pub range: Bytes,
    pub rows: Vec<Vec<Bytes>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Block {
    #[default]
    Text,
    Heading,
    Task(usize),
    Bullet(usize),
    Number(usize),
    Quote,
    Code,
    Rule,
}

#[derive(Debug)]
pub struct Line {
    pub start: usize,
    pub block: Block,
    /// The hidden block marker (`## `, `  - [ ] `, `> `).
    pub marker: Bytes,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub lines: Vec<Line>,
    pub looks: Vec<(Bytes, Look)>,
    pub inlines: Vec<Inline>,
    pub tasks: Vec<Task>,
    pub tables: Vec<Table>,
    pub code: Vec<Bytes>,
    /// Pictures that are files, and their addresses, in order. None are in tables.
    pub images: Vec<(Bytes, String)>,
    /// The words that lead to an address that can be opened, and the address, in order.
    pub links: Vec<(Bytes, String)>,
}

/// A line's block marker: what it is, and how many bytes it takes.
pub fn marker(line: &str) -> (Block, usize) {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line[indent..];
    let columns: usize = line[..indent].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
    let depth = columns / 2;
    let hashes = rest.bytes().take_while(|&b| b == b'#').count();
    if indent < 4 && (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
        return (Block::Heading, indent + hashes + 1);
    }
    let bare: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
    if indent < 4 && bare.len() >= 3 && ['-', '*', '_'].iter().any(|&c| bare.chars().all(|b| b == c)) {
        return (Block::Rule, 0);
    }
    if ["- ", "* ", "+ "].iter().any(|m| rest.starts_with(m)) {
        let b = rest.as_bytes();
        let task = b.len() >= 6 && b[2] == b'[' && matches!(b[3], b' ' | b'x' | b'X') && b[4] == b']' && b[5] == b' ';
        return if task { (Block::Task(depth), indent + 6) } else { (Block::Bullet(depth), indent + 2) };
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits) && (rest[digits..].starts_with(". ") || rest[digits..].starts_with(") ")) {
        return (Block::Number(depth), indent + digits + 2);
    }
    if indent < 4 && rest.starts_with('>') {
        return (Block::Quote, indent + if rest.starts_with("> ") { 2 } else { 1 });
    }
    (Block::Text, 0)
}

fn tag_ranges(text: &str, within: Bytes, mut found: impl FnMut(Bytes)) {
    let slice = &text[within.clone()];
    let word = |c: char| c.is_alphanumeric() || c == '_';
    for (i, _) in slice.match_indices('#') {
        let at = within.start + i;
        if text[..at].chars().next_back().is_some_and(|c| word(c) || c == '/' || c == '#') {
            continue;
        }
        let len: usize = slice[i + 1..].chars().take_while(|&c| word(c) || c == '-').map(char::len_utf8).sum();
        if len > 0 {
            found(at..at + 1 + len);
        }
    }
}

/// Whether `url` is one a browser or a mail program opens.
fn opens(url: &str) -> bool {
    let after = |scheme: &str| url.get(..scheme.len()).filter(|s| s.eq_ignore_ascii_case(scheme)).map(|s| &url[s.len()..]);
    let named = ["https://", "http://", "mailto:"].iter().find_map(|s| after(s));
    named.is_some_and(|rest| rest.starts_with(|c: char| c.is_alphanumeric() || c == '[')) && !url.contains(char::is_whitespace)
}

/// The addresses written as they are in `line`, without the comma or bracket after one, each with
/// what it opens.
pub fn addresses(line: &str) -> Vec<(Bytes, String)> {
    let mut found: Vec<(Bytes, String)> = Vec::new();
    let small = line.to_ascii_lowercase();
    let starts = small.char_indices().filter(|&(at, c)| {
        let rest = &small[at..];
        matches!(c, 'h' | 'w') && (rest.starts_with("https://") || rest.starts_with("http://") || rest.starts_with("www."))
    });
    for (at, _) in starts {
        let within = found.last().is_some_and(|f| at < f.0.end);
        if within || line[..at].chars().next_back().is_some_and(char::is_alphanumeric) {
            continue;
        }
        let rest = &line[at..];
        let mut url = &rest[..rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`' | '|')).unwrap_or(rest.len())];
        while let Some(last) = url.chars().next_back() {
            // A bracket that was opened in it is a part of it.
            let open = |a: char, b: char| last == b && url.matches(b).count() > url.matches(a).count();
            let after = matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_' | '~' | '،' | '؛' | '؟' | '…' | '’' | '”');
            if !after && !open('(', ')') && !open('[', ']') && !open('{', '}') {
                break;
            }
            url = &url[..url.len() - last.len_utf8()];
        }
        let web = small[at..].starts_with("www.");
        let whole = if web { format!("https://{url}") } else { url.to_owned() };
        if opens(&whole) && (!web || url[4.min(url.len())..].contains('.')) {
            found.push((at..at + url.len(), whole));
        }
    }
    found
}

/// Whether an address in a note is of a picture that is a file, not one of the web.
fn is_picture(address: &str) -> bool {
    !address.contains(':') && images::kind(address).is_some()
}

/// `text` in small letters for searching, line by line the same, without the names of its pictures:
/// nobody sees those.
pub fn searched(text: &str) -> String {
    if !text.contains("](") {
        return text.to_lowercase();
    }
    let (mut kept, mut at) = (String::with_capacity(text.len()), 0);
    for (range, _) in parse(text).images {
        kept += &text[at..range.start];
        at = range.end;
    }
    kept += &text[at..];
    kept.to_lowercase()
}

/// The words between two "==" in `line`, without them. As in "a == b", a sign with a space inside it
/// is none.
fn marked(line: &str) -> Vec<Bytes> {
    let (mut found, mut open) = (Vec::new(), None);
    let mut from = 0;
    while let Some(at) = line[from..].find("==").map(|i| from + i) {
        let end = at + line[at..].bytes().take_while(|&b| b == b'=').count();
        from = end;
        if end - at != 2 {
            continue;
        }
        let (before, after) = (line[..at].chars().next_back(), line[end..].chars().next());
        match open {
            Some(start) if before.is_some_and(|c| !c.is_whitespace()) => {
                found.push(start..at);
                open = None;
            }
            _ => open = after.filter(|c| !c.is_whitespace()).map(|_| end),
        }
    }
    found
}

pub fn parse(text: &str) -> Parsed {
    let mut out = Parsed::default();
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    // Open inline elements: what they are, their range, and where their content runs.
    let mut open: Vec<(Look, Bytes, Bytes)> = Vec::new();
    let mut in_code = false;
    let mut address = None;
    // Pictures can be in the words for another one.
    let mut pictures = 0;
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        let content = !matches!(event, Event::Start(_) | Event::End(_));
        if content {
            for (_, _, inner) in &mut open {
                inner.start = inner.start.min(range.start);
                inner.end = inner.end.max(range.end);
            }
        }
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code = true;
                // An indented line inside a note is far more often a list that lost its parent.
                if matches!(kind, CodeBlockKind::Fenced(_)) {
                    let end = range.start + text[range.clone()].trim_end_matches('\n').len();
                    out.code.push(range.start..end);
                }
            }
            Event::End(TagEnd::CodeBlock) => in_code = false,
            Event::Start(Tag::Table(_)) => {
                let end = range.start + text[range.clone()].trim_end_matches('\n').len();
                out.tables.push(Table { range: range.start..end, rows: Vec::new() });
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                if let Some(t) = out.tables.last_mut() {
                    t.rows.push(Vec::new());
                }
            }
            Event::Start(Tag::TableCell) => {
                let cell = &text[range.clone()];
                let start = range.start + cell.len() - cell.trim_start_matches([' ', '|']).len();
                let end = start.max(range.start + cell.trim_end_matches([' ', '|']).len());
                if let Some(row) = out.tables.last_mut().and_then(|t| t.rows.last_mut()) {
                    row.push(start..end);
                }
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                pictures += 1;
                let in_table = out.tables.last().is_some_and(|t| t.range.contains(&range.start));
                if pictures == 1 && !in_table && !range.is_empty() && !text[range.clone()].contains('\n') && is_picture(&dest_url) {
                    out.images.push((range, dest_url.to_string()));
                }
            }
            Event::End(TagEnd::Image) => pictures -= 1,
            Event::Start(tag) => {
                if let Tag::Link { dest_url, .. } = &tag {
                    address = Some(dest_url.to_string());
                }
                let look = match tag {
                    Tag::Strong => Look::Strong,
                    Tag::Emphasis => Look::Emphasis,
                    Tag::Strikethrough => Look::Strike,
                    Tag::Link { .. } => Look::Link,
                    _ => continue,
                };
                open.push((look, range.clone(), range.end..range.start));
            }
            Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link) => {
                let Some((look, whole, inner)) = open.pop() else { continue };
                if inner.start >= inner.end {
                    continue;
                }
                // A nested element's own markers lie inside this one's content.
                for (_, _, outer) in &mut open {
                    outer.start = outer.start.min(whole.start);
                    outer.end = outer.end.max(whole.end);
                }
                if look == Look::Link
                    && let Some(url) = address.take().filter(|url| opens(url))
                {
                    out.links.push((inner.clone(), url));
                }
                out.looks.push((inner.clone(), look));
                let markers = [whole.start..inner.start, inner.end..whole.end];
                out.inlines.push(Inline { whole, markers: markers.into_iter().filter(|r| !r.is_empty()).collect() });
            }
            Event::Code(_) => {
                let source = &text[range.clone()];
                let ticks = source.bytes().take_while(|&b| b == b'`').count();
                if source.len() > ticks * 2 {
                    let inner = range.start + ticks..range.end - ticks;
                    out.looks.push((inner.clone(), Look::Code));
                    out.inlines.push(Inline { markers: vec![range.start..inner.start, inner.end..range.end], whole: range });
                }
            }
            Event::Text(_) if !in_code && pictures == 0 && !open.iter().any(|o| o.0 == Look::Link) => {
                tag_ranges(text, range, |r| out.looks.push((r, Look::Tag)));
            }
            _ => {}
        }
    }

    let (mut start, mut code, mut table) = (0, 0, 0);
    let mut bare: Vec<(Bytes, String)> = Vec::new();
    for raw in text.split('\n') {
        let line = start..start + raw.len();
        while out.code.get(code).is_some_and(|r| r.end < line.start) {
            code += 1;
        }
        while out.tables.get(table).is_some_and(|t| t.range.end < line.start) {
            table += 1;
        }
        let within = |r: &Bytes| r.start <= line.end && line.start <= r.end;
        let (block, len) = if out.code.get(code).is_some_and(within) {
            out.looks.push((line.clone(), Look::CodeBlock));
            (Block::Code, 0)
        } else if out.tables.get(table).is_some_and(|t| within(&t.range)) {
            (Block::Text, 0)
        } else {
            marker(raw)
        };
        let marker = start..start + len;
        if block != Block::Code && (raw.contains("://") || raw.contains("www.") || raw.contains("WWW.")) {
            for (r, url) in addresses(raw) {
                let r = start + r.start..start + r.end;
                // One in code is code, and one in a link is that link's.
                let taken = |i: &Inline| i.whole.start < r.end && r.start < i.whole.end && text[i.whole.clone()].starts_with(['`', '[', '<']);
                if !out.inlines.iter().any(taken) {
                    bare.push((r, url));
                }
            }
        }
        if block != Block::Code && raw.contains("==") && !out.tables.get(table).is_some_and(|t| within(&t.range)) {
            for inner in marked(raw) {
                let inner = start + inner.start..start + inner.end;
                let whole = inner.start - 2..inner.end + 2;
                // Neither in code or an address, nor half in something else.
                let crossed = out.inlines.iter().any(|i| {
                    let apart = i.whole.end <= whole.start || whole.end <= i.whole.start;
                    let holds = inner.start <= i.whole.start && i.whole.end <= inner.end;
                    let held = i.markers.first().is_some_and(|m| m.end <= whole.start) && i.markers.last().is_some_and(|m| whole.end <= m.start);
                    !(apart || holds || held && !text[i.whole.clone()].starts_with('`'))
                });
                if !crossed {
                    out.looks.push((inner.clone(), Look::Mark));
                    out.inlines.push(Inline { markers: vec![whole.start..inner.start, inner.end..whole.end], whole });
                }
            }
        }
        match block {
            Block::Heading => {
                let level = raw.trim_start().bytes().take_while(|&b| b == b'#').count() as u8;
                out.looks.push((marker.end..line.end, Look::Heading(level)));
            }
            Block::Task(depth) => out.tasks.push(Task {
                at: line.start,
                mark: marker.end - 3..marker.end - 2,
                done: text.as_bytes()[marker.end - 3] != b' ',
                depth,
                label: marker.end..marker.end + text[marker.end..line.end].trim_end().len(),
            }),
            _ => {}
        }
        out.lines.push(Line { start, block, marker });
        start = line.end + 1;
    }
    if !bare.is_empty() {
        // The end of an address after "#" is no tag.
        let within = |tag: &Bytes| {
            let next = bare.partition_point(|b| b.0.end <= tag.start);
            bare.get(next).is_some_and(|b| b.0.start < tag.end)
        };
        out.looks.retain(|(r, look)| *look != Look::Tag || !within(r));
        out.looks.extend(bare.iter().map(|b| (b.0.clone(), Look::Link)));
        out.links.extend(bare);
        out.links.sort_by_key(|l| l.0.start);
    }
    out
}

/// The text's line holding `at`.
pub fn line_at(text: &str, at: usize) -> Bytes {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    start..text[at..].find('\n').map_or(text.len(), |i| at + i)
}

/// A replacement to make instead of a key's usual effect.
#[derive(Debug, PartialEq)]
pub struct Change {
    pub range: Bytes,
    pub text: String,
}

/// Return in a list or quote: carry the marker on, or leave the list from an empty item.
pub fn on_return(text: &str, caret: usize) -> Option<Change> {
    let line = line_at(text, caret);
    let source = &text[line.clone()];
    let (block, len) = marker(source);
    if caret < line.start + len {
        return None;
    }
    let mark = &source[..len];
    let next = match block {
        Block::Bullet(_) | Block::Quote => mark.to_owned(),
        Block::Task(_) => format!("{}[ ] ", &mark[..len - 4]),
        Block::Number(_) => {
            let indent = mark.len() - mark.trim_start().len();
            let digits = mark[indent..].bytes().take_while(u8::is_ascii_digit).count();
            let n: u64 = mark[indent..indent + digits].parse().ok()?;
            format!("{}{}{}", &mark[..indent], n + 1, &mark[indent + digits..])
        }
        _ => return None,
    };
    if source[len..].trim().is_empty() {
        return Some(Change { range: line, text: String::new() });
    }
    Some(Change { range: caret..caret, text: format!("\n{next}") })
}

/// Backspace at the start of a line's visible text removes its hidden marker.
pub fn on_backspace(text: &str, caret: usize) -> Option<Change> {
    let line = line_at(text, caret);
    let (_, len) = marker(&text[line.clone()]);
    (len > 0 && caret == line.start + len).then(|| Change { range: line.start..caret, text: String::new() })
}

/// Tab and Shift+Tab move list items and selected lines by two spaces, and elsewhere Tab writes
/// them. Headings stay as they are. `None` when nothing changes.
pub fn on_tab(text: &str, within: Bytes, back: bool) -> Option<Change> {
    let lines = line_at(text, within.start).start..line_at(text, within.end).end;
    let source = &text[lines.clone()];
    let (block, sign) = marker(source);
    let list = matches!(block, Block::Task(_) | Block::Bullet(_) | Block::Number(_));
    let heading = |line: &str| marker(line).0 == Block::Heading;
    if !back && within.is_empty() && (heading(source) || !list && within.start < lines.start + sign) {
        return None;
    }
    if !back && within.is_empty() {
        let at = if list { lines.start } else { within.start };
        return Some(Change { range: at..at, text: "  ".into() });
    }
    let spaces = |line: &str| if line.starts_with('\t') { 1 } else { line.bytes().take(2).take_while(|&b| b == b' ').count() };
    if within.is_empty() {
        let n = spaces(source);
        return (n > 0).then(|| Change { range: lines.start..lines.start + n, text: String::new() });
    }
    let moved = |line: &str| match (back, line.trim().is_empty() || heading(line)) {
        (true, _) => line[spaces(line)..].to_owned(),
        (false, true) => line.to_owned(),
        (false, false) => format!("  {line}"),
    };
    let text = source.split('\n').map(moved).collect::<Vec<_>>().join("\n");
    (text != source).then_some(Change { range: lines, text })
}

/// Gives every line touched by `within` the block marker `want`, or takes it away when all of them
/// have it. Among several lines, empty ones are left alone.
pub fn set_marker(text: &str, within: Bytes, want: &str) -> Change {
    let range = line_at(text, within.start).start..line_at(text, within.end).end;
    let one = !text[range.clone()].contains('\n');
    let has = |line: &str| {
        let (block, len) = marker(line);
        match block {
            Block::Task(_) => want == "- [ ] ",
            Block::Number(_) => want == "1. ",
            _ => line[..len].trim_start() == want,
        }
    };
    let counts = |line: &&str| one || !line.trim().is_empty();
    let remove = text[range.clone()].split('\n').filter(counts).all(has);
    let mark = if remove { "" } else { want };
    if one {
        let len = marker(&text[range.clone()]).1;
        return Change { range: range.start..range.start + len, text: mark.to_owned() };
    }
    let mut number = 0;
    let changed = |line: &str| {
        if !counts(&line) {
            return line.to_owned();
        }
        number += 1;
        let words = &line[marker(line).1..];
        if mark == "1. " {
            format!("{number}. {words}")
        } else if !remove && has(line) {
            // It keeps its marker, and with it whether a task is done.
            line.to_owned()
        } else {
            format!("{mark}{words}")
        }
    };
    Change { text: text[range.clone()].split('\n').map(changed).collect::<Vec<_>>().join("\n"), range }
}

/// What stands before and after words that look like `look`.
fn signs_of(look: Look) -> (&'static str, &'static str) {
    match look {
        Look::Strong => ("**", "**"),
        Look::Emphasis => ("*", "*"),
        Look::Strike => ("~~", "~~"),
        Look::Mark => ("==", "=="),
        Look::Code => ("`", "`"),
        Look::Link => ("[", "]()"),
        _ => ("", ""),
    }
}

/// The inline that gives `look` to all of `range`.
fn styled<'a>(parsed: &'a Parsed, range: &Bytes, look: Look) -> Option<&'a Inline> {
    let mut looks = parsed.looks.iter().filter(|(r, l)| *l == look && r.start <= range.start && range.end <= r.end);
    looks.find_map(|(r, _)| parsed.inlines.iter().find(|i| i.markers.len() == 2 && i.markers[0].end == r.start && i.markers[1].start == r.end))
}

/// Whether all of `range` looks like `look`.
pub fn is_styled(parsed: &Parsed, range: &Bytes, look: Look) -> bool {
    styled(parsed, range, look).is_some()
}

/// Gives the words in `range` a look, or takes it away when they have it: on each line apart, as a
/// look ends with its line. With nothing selected it is for the word at the caret, and without a word
/// for one to be typed. Returns the change, and what to select after it.
pub fn style(text: &str, range: Bytes, look: Look) -> (Change, Bytes) {
    let parsed = parse(text);
    let (open, close) = signs_of(look);
    let caret = range.is_empty();
    if caret {
        if let Some(i) = styled(&parsed, &range, look) {
            if range.start == i.markers[1].start {
                // Behind its last letter, the next ones are plain again.
                return (Change { range: i.whole.end..i.whole.end, text: String::new() }, i.whole.end..i.whole.end);
            }
            let inner = i.markers[0].end..i.markers[1].start;
            let at = range.start - i.markers[0].len();
            return (Change { range: i.whole.clone(), text: text[inner].to_owned() }, at..at);
        }
        let letters = |c: &char| c.is_alphanumeric() || *c == '_' || *c == '\'';
        let before: usize = text[..range.start].chars().rev().take_while(letters).map(char::len_utf8).sum();
        let after: usize = text[range.start..].chars().take_while(letters).map(char::len_utf8).sum();
        let word = range.start - before..range.start + after;
        if word.is_empty() {
            let (from, words) = (range.start + open.len(), "text");
            return (Change { range, text: format!("{open}{words}{close}") }, from..from + words.len());
        }
        let after = if look == Look::Link { word.end + "[](".len() } else { range.start + open.len() };
        return (Change { range: word.clone(), text: format!("{open}{}{close}", &text[word]) }, after..after);
    }

    // The words on each line, without its marker and the spaces around them.
    let mut pieces: Vec<Bytes> = Vec::new();
    let mut start = line_at(text, range.start).start;
    for line in text[start..line_at(text, range.end).end].split('\n') {
        let (a, b) = ((start + marker(line).1).max(range.start), (start + line.len()).min(range.end));
        start += line.len() + 1;
        if a < b {
            let words = &text[a..b];
            let a = a + words.len() - words.trim_start().len();
            pieces.push(a..a.max(a + words.trim().len()));
        }
    }
    // A selection takes in hidden signs: those of words that have the look are not part of the words.
    for p in &mut pieces {
        let within = |i: &&Inline| i.markers.len() == 2 && i.whole.start <= p.start && p.end <= i.whole.end;
        for i in parsed.inlines.iter().filter(within).filter(|i| styled(&parsed, &(i.markers[0].end..i.markers[1].start), look) == Some(*i)).collect::<Vec<_>>()
        {
            *p = p.start.max(i.markers[0].end)..p.end.min(i.markers[1].start);
        }
    }
    pieces.retain(|p| !p.is_empty());
    let Some(whole) = pieces.first().zip(pieces.last()).map(|(a, b)| a.start..b.end) else {
        return (Change { range: range.start..range.start, text: String::new() }, range);
    };
    let remove = pieces.iter().all(|p| is_styled(&parsed, p, look));
    // What is cut out, and what is put in: at a byte, that many are replaced.
    let mut edits: Vec<(Bytes, &str)> = Vec::new();
    for mut p in pieces {
        if remove {
            let i = styled(&parsed, &p, look).expect("every piece was found to have the look");
            edits.extend(i.markers.iter().map(|m| (m.clone(), "")));
            continue;
        }
        // Half of something else would leave its signs apart.
        for _ in 0..3 {
            for i in &parsed.inlines {
                let cut = |at: usize| i.whole.start < at && at < i.whole.end;
                let holds = i.markers.len() == 2 && i.markers[0].end <= p.start && p.end <= i.markers[1].start;
                if (cut(p.start) || cut(p.end)) && !holds {
                    p = p.start.min(i.whole.start)..p.end.max(i.whole.end);
                }
            }
        }
        let same = |i: &&Inline| {
            p.start <= i.whole.start
                && i.whole.end <= p.end
                && i.markers.len() == 2
                && styled(&parsed, &(i.markers[0].end..i.markers[1].start), look) == Some(*i)
        };
        edits.push((p.start..p.start, open));
        edits.extend(parsed.inlines.iter().filter(same).flat_map(|i| i.markers.iter().map(|m| (m.clone(), ""))));
        edits.push((p.end..p.end, close));
    }
    edits.sort_by_key(|e| (e.0.start, e.0.end));
    edits.dedup();
    let span = edits.first().map_or(whole.start, |e| e.0.start).min(whole.start)..edits.iter().map(|e| e.0.end).max().unwrap_or(whole.end).max(whole.end);
    let (mut out, mut at) = (String::new(), span.start);
    for (cut, put) in &edits {
        out.push_str(&text[at..cut.start]);
        out.push_str(put);
        at = cut.end;
    }
    out.push_str(&text[at..span.end]);
    let end = span.start + out.len();
    let select = if remove {
        span.start..end
    } else if look == Look::Link {
        end - 1..end - 1
    } else {
        span.start + open.len()..end - close.len()
    };
    (Change { range: span, text: out }, select)
}

/// A task as it is listed away from its note.
#[derive(Clone, Debug, PartialEq)]
pub struct Todo {
    /// The start of its line.
    pub at: usize,
    pub label: String,
}

/// Every hidden inline sign of a text, in order. They never overlap.
fn signs(parsed: &Parsed) -> Vec<Bytes> {
    let mut signs: Vec<Bytes> = parsed.inlines.iter().flat_map(|i| i.markers.iter().cloned()).chain(parsed.images.iter().map(|i| i.0.clone())).collect();
    signs.sort_unstable_by_key(|m| m.start);
    signs
}

/// What the text says in `range` without its Markdown signs.
fn words(text: &str, signs: &[Bytes], range: Bytes) -> String {
    // Looked up by place: this runs for every task, and a long note has thousands of both.
    let first = signs.partition_point(|m| m.end <= range.start);
    let (mut kept, mut at) = (String::new(), range.start);
    for sign in signs[first..].iter().take_while(|m| m.start < range.end) {
        kept += &text[at..sign.start.max(at)];
        at = sign.end.clamp(at, range.end);
    }
    kept += &text[at..range.end];
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What one line says without its Markdown signs.
pub fn plain(line: &str) -> String {
    words(line, &signs(&parse(line)), marker(line).1..line.len())
}

/// The change that ticks or unticks `task`. The note may have been edited since it was listed, so
/// the task is looked for where it was and then by its words. `None` when it is gone.
pub fn tick(text: &str, task: &Todo, done: bool) -> Option<Change> {
    let found = listed(text, task, !done)?;
    Some(Change { range: found.mark, text: if done { "x" } else { " " }.to_owned() })
}

/// The change that writes `day` where the open `task` has its day.
pub fn redate(text: &str, task: &Todo, day: &str) -> Option<Change> {
    let label = listed(text, task, false)?.label;
    // A link's address can have a date too.
    let mut shown = text[label.clone()].to_owned().into_bytes();
    for sign in signs(&parse(text)).iter().filter(|m| label.start <= m.start && m.end <= label.end) {
        shown[sign.start - label.start..sign.end - label.start].fill(b' ');
    }
    let shown = String::from_utf8(shown).ok()?;
    let (here, said) = (due::due(&shown)?, due::due(&task.label)?);
    let range = label.start + here.range.start..label.start + here.range.end;
    // Signs in the middle of a date can hide a part of it.
    let same = (here.day, here.time) == (said.day, said.time) && shown[here.range.clone()] == text[range.clone()];
    same.then(|| Change { range, text: day.to_owned() })
}

fn listed(text: &str, task: &Todo, done: bool) -> Option<Task> {
    let mut parsed = parse(text);
    let signs = signs(&parsed);
    parsed.tasks.retain(|t| t.done == done && words(text, &signs, t.label.clone()) == task.label);
    let at = parsed.tasks.iter().position(|t| t.at == task.at).unwrap_or(0);
    (at < parsed.tasks.len()).then(|| parsed.tasks.swap_remove(at))
}

/// What goes between the end of `text` and more of it: a paragraph, or an item that goes on with
/// the list the text ends in.
pub fn gap(text: &str, item: bool) -> &'static str {
    let last = text.trim_end().rsplit('\n').next().unwrap_or_default();
    let list = item && matches!(marker(last).0, Block::Task(_) | Block::Bullet(_) | Block::Number(_));
    match text {
        _ if last.is_empty() || text.ends_with("\n\n") => "",
        _ if text.ends_with('\n') => {
            if list {
                ""
            } else {
                "\n"
            }
        }
        _ => {
            if list {
                "\n"
            } else {
                "\n\n"
            }
        }
    }
}

/// The last lines of a note that say something, at most `most` of them. A line alone is cut to its
/// end, where writing goes on.
pub fn ending(text: &str, most: usize) -> Vec<String> {
    let parsed = parse(text);
    let signs = signs(&parsed);
    let says = |l: &&Line| !matches!(l.block, Block::Rule | Block::Code) && !parsed.tables.iter().any(|t| t.range.contains(&l.start));
    let lines = parsed.lines.iter().skip(1).rev().filter(says).map(|l| words(text, &signs, l.marker.end..line_at(text, l.start).end));
    let mut lines: Vec<String> = lines.filter(|l| !l.is_empty()).take(most).collect();
    lines.reverse();
    if let [line] = lines.as_mut_slice()
        && let Some((cut, _)) = line.char_indices().rev().nth(ENDING)
    {
        let from = line[cut..].find(' ').map_or(cut, |i| cut + i + 1);
        *line = format!("…{}", &line[from..]);
    }
    lines
}

/// The most letters of a last line that is shown alone.
const ENDING: usize = 200;

pub struct Summary {
    pub title: String,
    pub preview: String,
    pub tags: Vec<String>,
    /// The tasks not done yet.
    pub todo: Vec<Todo>,
}

/// The most letters of a preview, and the most lines looked at for one.
const PREVIEW: (usize, usize) = (140, 60);

/// The note list's view of a note. Its preview is what the note says; headings and tasks, which
/// mean little out of their place, are only used when there is nothing else.
pub fn summary(text: &str, stem: &str) -> Summary {
    let parsed = parse(text);
    let signs = signs(&parsed);
    let plain = |line: &Line| words(text, &signs, line.marker.end..line_at(text, line.start).end);
    let first = parsed.lines.first().map(plain).unwrap_or_default();
    let first = first.trim_start_matches(['#', ' ']);
    let tables = |at: usize| parsed.tables.iter().any(|t| t.range.contains(&at));
    let preview = |wanted: fn(&Block) -> bool| {
        let mut preview = String::new();
        for line in parsed.lines.iter().take(PREVIEW.1).skip(1).filter(|l| wanted(&l.block) && !tables(l.start)) {
            let body = plain(line);
            let gap = if body.is_empty() || preview.is_empty() { "" } else { " " };
            preview = preview + gap + &body;
            if let Some((cut, _)) = preview.char_indices().nth(PREVIEW.0) {
                // The last word may be cut in two.
                let whole = preview[..cut].rfind(' ').unwrap_or(cut);
                return format!("{}…", preview[..whole].trim_end_matches([',', '.', ' ']));
            }
        }
        preview
    };
    let prose = preview(|b| matches!(b, Block::Text | Block::Bullet(_) | Block::Number(_) | Block::Quote));
    let preview = if prose.is_empty() { preview(|b| matches!(b, Block::Heading | Block::Task(_))) } else { prose };
    let mut tags: Vec<String> = parsed.looks.iter().filter(|l| l.1 == Look::Tag).map(|l| text[l.0.start + 1..l.0.end].to_lowercase()).collect();
    tags.sort();
    tags.dedup();
    Summary {
        title: if first.is_empty() { stem.to_owned() } else { first.to_owned() },
        preview,
        tags,
        todo: {
            let open = parsed.tasks.iter().filter(|t| !t.done && !t.label.is_empty());
            open.map(|t| Todo { at: t.at, label: words(text, &signs, t.label.clone()) }).collect()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks(text: &str) -> Vec<(&str, Look)> {
        parse(text).looks.into_iter().map(|(r, l)| (&text[r], l)).collect()
    }

    fn visible(text: &str) -> String {
        let p = parse(text);
        let hidden: Vec<Bytes> = p.lines.iter().map(|l| l.marker.clone()).chain(p.inlines.into_iter().flat_map(|i| i.markers)).collect();
        text.char_indices().filter(|(i, _)| !hidden.iter().any(|r| r.contains(i))).map(|(_, c)| c).collect()
    }

    fn apply(text: &str, change: Change) -> String {
        format!("{}{}{}", &text[..change.range.start], change.text, &text[change.range.end..])
    }

    /// The text after `look` is put on what is between "<" and ">", with the new selection so marked.
    fn styled_as(marked: &str, look: Look) -> String {
        let (a, b) = (marked.find('<').unwrap(), marked.find('>').unwrap() - 1);
        let mut text = marked.replace(['<', '>'], "");
        let (change, select) = style(&text, a..b, look);
        text.replace_range(change.range, &change.text);
        text.insert(select.end, '>');
        text.insert(select.start, '<');
        text
    }

    #[test]
    fn a_look_is_put_on_words_and_taken_off() {
        for (from, look, to) in [
            ("one <two> three", Look::Strong, "one **<two>** three"),
            ("one **<two>** three", Look::Strong, "one <two> three"),
            ("one **t<w>o** three", Look::Strong, "one <two> three"),
            ("one< two >three", Look::Strike, "one ~~<two>~~ three"),
            ("- [ ] <a\n\nb> c", Look::Mark, "- [ ] ==<a==\n\n==b>== c"),
            ("==<a==\n==b>==", Look::Mark, "<a\nb>"),
            ("<a **b** c>", Look::Strong, "**<a b c>**"),
            ("<a *b> c* d", Look::Strong, "**<a *b c*>** d"),
            ("*<é>*", Look::Strong, "***<é>***"),
            ("see <this>", Look::Link, "see [this](<>)"),
        ] {
            assert_eq!(styled_as(from, look), to, "{from} {look:?}");
        }
    }

    #[test]
    fn without_a_selection_a_look_is_for_the_word_at_the_caret() {
        for (from, look, to) in [
            ("one tw<>o three", Look::Emphasis, "one *tw<>o* three"),
            ("one *tw<>o* three", Look::Emphasis, "one tw<>o three"),
            ("a <> b", Look::Strike, "a ~~<text>~~ b"),
            ("**bold<>** b", Look::Strong, "**bold**<> b"),
            ("wo<>rd", Look::Link, "[word](<>)"),
            ("<>", Look::Code, "`<text>`"),
        ] {
            assert_eq!(styled_as(from, look), to, "{from} {look:?}");
        }
    }

    #[test]
    fn marked_words_are_between_equals_signs_that_touch_them() {
        let marks = |text: &str| parse(text).looks.into_iter().filter(|l| l.1 == Look::Mark).map(|l| text[l.0].to_owned()).collect::<Vec<_>>();
        assert_eq!(marks("a ==b c== d ==é=="), ["b c", "é"]);
        assert_eq!(marks("==a **b** c=="), ["a **b** c"]);
        assert_eq!(marks("**a ==b== c**"), ["b"]);
        for none in ["if a == b or c == d", "`==a==`", "```\n==a==\n```", "===a===", "==", "====", "==a", "| ==a== |\n|---|", "*a ==b* c=="] {
            assert!(marks(none).is_empty(), "{none}");
        }
        assert_eq!(plain("a ==b== c"), "a b c");
    }

    #[test]
    fn many_lines_are_numbered_in_order() {
        let text = "a\n\n- b\n1. c";
        let change = set_marker(text, 0..text.len(), "1. ");
        assert_eq!(change.text, "1. a\n\n2. b\n3. c");
        assert_eq!(set_marker(&change.text, 0..change.text.len(), "1. ").text, "a\n\nb\nc");
    }

    #[test]
    fn syntax_is_hidden_and_the_words_stay() {
        assert_eq!(visible("# Trip\n**bold** and `code` and [site](https://x.y)\n- [x] done\n> said"), "Trip\nbold and code and site\ndone\nsaid");
    }

    #[test]
    fn nested_emphasis_hides_both_sets_of_markers() {
        assert_eq!(visible("**a *b* c** ***d***"), "a b c d");
    }

    #[test]
    fn non_ascii_text_keeps_ranges_on_characters() {
        assert_eq!(visible("# Città 🐧\n**größe** #über"), "Città 🐧\ngröße #über");
        assert!(looks("**größe** #über").contains(&("#über", Look::Tag)));
    }

    #[test]
    fn tags_in_code_links_and_words_are_not_tags() {
        let tags = |t| summary(t, "").tags;
        assert_eq!(tags("#yes a#no `#no` [#no](u) x/#no\n```\n#no\n```\n#Also-yes"), ["also-yes", "yes"]);
    }

    #[test]
    fn list_markers_inside_a_code_block_stay_visible() {
        let p = parse("```\n- [ ] not a task\n# not a heading\n```\n- [ ] task");
        assert_eq!(p.tasks.len(), 1);
        assert!(p.lines[1].marker.is_empty() && p.lines[2].marker.is_empty());
    }

    #[test]
    fn an_empty_new_task_is_already_a_task() {
        assert_eq!(parse("- [ ] ").tasks.len(), 1);
    }

    #[test]
    fn a_task_mark_is_the_character_between_the_brackets() {
        let text = "a\n  - [X] é";
        let task = &parse(text).tasks[0];
        assert_eq!((&text[task.mark.clone()], task.done, task.depth), ("X", true, 1));
    }

    #[test]
    fn table_cells_are_trimmed_source_ranges() {
        let text = "| Item | Cost |\n|---|---|\n| Hôtel | 320 |\n|  | x |\n\nafter";
        let p = parse(text);
        let rows: Vec<Vec<&str>> = p.tables[0].rows.iter().map(|r| r.iter().map(|c| &text[c.clone()]).collect()).collect();
        assert_eq!(rows, [vec!["Item", "Cost"], vec!["Hôtel", "320"], vec!["", "x"]]);
        assert!(text[p.tables[0].range.clone()].ends_with("x |"));
    }

    #[test]
    fn return_continues_a_list_and_unticks_the_new_task() {
        let t = "  - [x] a";
        assert_eq!(apply(t, on_return(t, t.len()).unwrap()), "  - [x] a\n  - [ ] ");
        assert_eq!(apply("9. a", on_return("9. a", 4).unwrap()), "9. a\n10. ");
    }

    #[test]
    fn an_address_ends_where_the_sentence_goes_on() {
        let links = |text: &str| parse(text).links.into_iter().map(|(r, url)| (text[r].to_owned(), url)).collect::<Vec<_>>();
        for (text, address) in [
            ("- Website: https://a.github.io/b/", "https://a.github.io/b/"),
            ("see https://x.y, or", "https://x.y"),
            ("(at http://x.y/a_(b).)", "http://x.y/a_(b)"),
            ("**https://x.y/a?b=1&c=[2]#d-e**", "https://x.y/a?b=1&c=[2]#d-e"),
            ("موقع https://x.y/أ، ثم", "https://x.y/أ"),
            ("<https://x.y>", "https://x.y"),
            ("# Title HTTPS://X.Y!", "HTTPS://X.Y"),
        ] {
            assert_eq!(links(text), [(address.to_owned(), address.to_owned())], "{text}");
            assert!(!parse(text).looks.iter().any(|l| l.1 == Look::Tag), "{text}");
        }
        assert_eq!(links("www.x.y/z."), [("www.x.y/z".to_owned(), "https://www.x.y/z".to_owned())]);
        assert_eq!(
            links("[Bo](mailto:bo@x.y) and [a https://b.c](https://x.y)").iter().map(|l| l.1.as_str()).collect::<Vec<_>>(),
            ["mailto:bo@x.y", "https://x.y"]
        );
        for text in ["https://", "`https://x.y`", "```\nhttps://x.y\n```", "[x](Other.md)", "[x](file:///etc/x)", "xhttps://x.y", "www.", "www.x", "http://."] {
            assert_eq!(links(text), [], "{text}");
        }
        assert_eq!(links("https://a.b\n\n#tag https://c.d #more").len(), 2);
        assert_eq!(parse("https://a.b\n\n#tag https://c.d/?#x #more").looks.iter().filter(|l| l.1 == Look::Tag).count(), 2);
    }

    #[test]
    fn return_on_an_empty_item_leaves_the_list() {
        assert_eq!(apply("- a\n- ", on_return("- a\n- ", 6).unwrap()), "- a\n");
        assert_eq!(on_return("plain", 5), None);
    }

    #[test]
    fn backspace_removes_a_marker_only_at_the_start_of_the_text() {
        assert_eq!(apply("## Hi", on_backspace("## Hi", 3).unwrap()), "Hi");
        assert_eq!(on_backspace("## Hi", 4), None);
        assert_eq!(on_backspace("Hi", 0), None);
    }

    #[test]
    fn tab_nests_and_shift_tab_stops_at_the_margin() {
        assert_eq!(apply("- a", on_tab("- a", 3..3, false).unwrap()), "  - a");
        assert_eq!(apply("  - a", on_tab("  - a", 5..5, true).unwrap()), "- a");
        assert_eq!(on_tab("- a", 3..3, true), None);
        assert_eq!(apply("word", on_tab("word", 2..2, false).unwrap()), "wo  rd");
        assert_eq!(apply("- a\n\nb", on_tab("- a\n\nb", 1..6, false).unwrap()), "  - a\n\n  b");
        assert_eq!((on_tab("# a", 3..3, false), on_tab("> a", 0..0, false)), (None, None));
        assert_eq!(apply("# a\nb", on_tab("# a\nb", 0..5, false).unwrap()), "# a\n  b");
        assert_eq!(apply("  - a\n b", on_tab("  - a\n b", 1..7, true).unwrap()), "- a\nb");
    }

    #[test]
    fn choosing_the_same_style_again_removes_it() {
        assert_eq!(apply("- a", set_marker("- a", 3..3, "- [ ] ")), "- [ ] a");
        assert_eq!(apply("- [x] a", set_marker("- [x] a", 7..7, "- [ ] ")), "a");
        assert_eq!(apply("# a", set_marker("# a", 3..3, "## ")), "## a");
    }

    #[test]
    fn a_preview_is_what_the_note_says_not_its_headings_and_tasks() {
        let s = summary("# Lisbon\n\nFour **days**, one bag.\n- [ ] maps\n- [x] hotel\n---\nEnd", "file");
        assert_eq!((s.title.as_str(), s.preview.as_str(), s.todo.len()), ("Lisbon", "Four days, one bag. End", 1));
        assert_eq!(summary("Packing\n## Bag\n- [ ] boots", "").preview, "Bag boots");
        let long = summary(&format!("T\n{}", "wörd, ".repeat(40)), "").preview;
        assert!(long.ends_with("wörd…") && long.chars().count() <= PREVIEW.0 + 1, "{long}");
        assert_eq!(summary("", "file").title, "file");
    }

    #[test]
    fn emphasis_over_several_lines_is_left_out_of_each() {
        let s = summary("T\n**one *two*\n*three* `four`**\nend", "");
        assert_eq!(s.preview, "one two three four end");
        assert_eq!(plain("- [ ] call **Bo** on [the site](https://x.y)"), "call Bo on the site");
    }

    #[test]
    fn more_text_goes_on_with_a_list_or_starts_a_paragraph() {
        for (text, item, para) in [
            ("", "", ""),
            ("T\n\n", "", ""),
            ("T", "\n\n", "\n\n"),
            ("T\n", "\n", "\n"),
            ("- [ ] a", "\n", "\n\n"),
            ("- [ ] a\n", "", "\n"),
            ("1. a\n\n", "", ""),
        ] {
            assert_eq!((gap(text, true), gap(text, false)), (item, para), "{text:?}");
        }
    }

    #[test]
    fn an_ending_is_the_last_lines_that_say_something() {
        assert_eq!(ending("T\n\none\n- [x] **two**\n\n---\nthree\n\n", 2), ["two", "three"]);
        assert!(ending("only a title", 3).is_empty() && ending("", 3).is_empty());
        let long = ending(&format!("T\n{}end", "wörd ".repeat(90)), 3);
        assert!(long[0].starts_with("…wörd") && long[0].ends_with("end") && long[0].chars().count() <= ENDING + 2, "{long:?}");
    }

    #[test]
    fn hostile_input_never_splits_a_character() {
        for t in ["`", "``", "**", "[", "[](", "- [", "- [ ]", "#", "|", "|\n|-", "```", "> > é", "é#é", "\u{feff}# x", "1.", "***é", "~~é~~~"] {
            for text in [t.to_owned(), format!("é{t}é"), format!("{t}\n{t}\n")] {
                visible(&text);
                summary(&text, "");
                ending(&text, 3);
                plain(&text);
                for i in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
                    for c in [on_return(&text, i), on_backspace(&text, i), on_tab(&text, i..i, true), Some(set_marker(&text, i..i, "# "))].into_iter().flatten()
                    {
                        apply(&text, c);
                    }
                }
            }
        }
    }

    #[test]
    fn a_title_leaves_out_markdown_signs() {
        for (text, title) in [
            ("- [ ] Charger\nx", "Charger"),
            ("## **Big** plan", "Big plan"),
            ("> said", "said"),
            ("Plain - words", "Plain - words"),
            ("#tag", "tag"),
            ("-", "-"),
        ] {
            assert_eq!(summary(text, "stem").title, title);
        }
        assert_eq!(summary("- [ ] ", "stem").title, "stem");
    }

    #[test]
    fn several_lines_become_a_list_and_back() {
        let set = |text: &str, want: &str| {
            let c = set_marker(text, 0..text.len(), want);
            format!("{}{}{}", &text[..c.range.start], c.text, &text[c.range.end..])
        };
        assert_eq!(set("a\n\n## b\n- [x] c", "- [ ] "), "- [ ] a\n\n- [ ] b\n- [x] c");
        assert_eq!(set("- a\n\n- b", "- "), "a\n\nb");
        assert_eq!(set("", "- "), "- ");
    }

    #[test]
    fn a_task_is_found_again_after_its_note_changed() {
        let text = "- [ ] same\n- [ ] call **Bo**\n- [ ] same";
        let todo = summary(text, "").todo;
        assert_eq!((todo[1].label.as_str(), todo.len()), ("call Bo", 3));
        let at = |text: &str, i: usize, done| tick(text, &todo[i], done).map(|c| c.range.start);
        assert_eq!(at(text, 2, true), Some(text.rfind("[ ]").unwrap() + 1), "the one listed, not its twin");
        let later = format!("intro\n{text}");
        assert_eq!(at(&later, 1, true), Some(later.find("[ ] call").unwrap() + 1));
        assert_eq!(at("- [x] call **Bo**", 1, true), None, "already done");
        assert_eq!(at("- [x] call **Bo**", 1, false), Some(3));
        assert_eq!(at("nothing", 1, true), None);
    }

    #[test]
    fn a_day_with_signs_around_it_is_changed_and_nothing_else() {
        for (text, now) in [
            ("- [ ] Call Bo **2026-12-23**, 3:00 PM", "- [ ] Call Bo **2026-12-25**, 3:00 PM"),
            ("- [ ] Call Bo `2026-12-23` 15:30", "- [ ] Call Bo `2026-12-25` 15:30"),
            ("- [ ] See [Bo 2026-12-23](day.md) at 3pm", "- [ ] See [Bo 2026-12-25](day.md) at 3pm"),
            ("- [ ] Book [flight 2026-12-23](https://fly.example/?date=2026-12-23)", "- [ ] Book [flight 2026-12-25](https://fly.example/?date=2026-12-23)"),
        ] {
            let task = summary(text, "").todo.remove(0);
            let change = redate(text, &task, "2026-12-25").unwrap();
            let mut said = text.to_owned();
            said.replace_range(change.range, &change.text);
            assert_eq!(said, now);
        }
    }
}
