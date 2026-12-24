//! The note editor: one text field over the note's own Markdown. Syntax is hidden, not removed,
//! so what is saved is what was typed.

use crate::state::{Menu, State};
use crate::theme::{self, Theme, style};
use crate::{find, page, picture, table, tools};
use penguin_core::md::{self, Block, Bytes, Change, Look, Parsed};
use rune::text::{measure, measure_line_metrics};
use rune::{
    ClipboardContent, Color, Cursor, Direction, El, InputPress, Key, KeyEvent, LineFill, LineLayout, Link, PointerPress, ScrollPos, Span, TextEdit, TextStyle,
    Tx, col, el, icon, row, text_input,
};
use std::cell::RefCell;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::rc::Rc;

pub const FIELD: &str = "editor";
pub const VIEWPORT: &str = "viewport";
const STEP: f32 = 24.0;
/// The space before the words of a quote, where its bar is.
const QUOTE: f32 = 18.0;
pub const BOX: f32 = 19.0;
/// The width of a checkbox with what is around it, that a press may hit.
const TARGET: f32 = BOX + 12.0;
const LABEL: f32 = 30.0;
/// A bullet, with the space before its words.
const DOT: &str = "•\u{2003}";
/// The size and weight of a title.
const TITLE: (f32, f32) = (38.0, 720.0);
/// A longer first line is a paragraph, not a title.
const TITLE_LENGTH: usize = 80;
/// The height of the line that says when the note was written.
const ABOUT: f32 = 32.0;
/// The height of a widget that only hangs over its line: as near to none as is allowed.
const THIN: f32 = 0.0005;
/// The button beside the caret's line.
const HERE: (f32, f32) = (24.0, 26.0);

/// The parse of the text last drawn.
#[derive(Default)]
pub struct Cache(RefCell<Option<(u64, Rc<Parsed>)>>);

impl Cache {
    pub fn get(&self, text: &str) -> Rc<Parsed> {
        let key = BuildHasherDefault::<DefaultHasher>::default().hash_one(text);
        let mut slot = self.0.borrow_mut();
        match &*slot {
            Some((k, parsed)) if *k == key => parsed.clone(),
            _ => {
                let parsed = Rc::new(md::parse(text));
                *slot = Some((key, parsed.clone()));
                parsed
            }
        }
    }
}

/// How far past the window's edges checkboxes are drawn, in points.
const AHEAD: f32 = 1200.0;

/// The part of the note near the screen, and where the page was when it was found. Only its
/// checkboxes are drawn: a long note has thousands, and each costs time on every key.
pub struct Near {
    range: Bytes,
    /// How long the note was then.
    len: usize,
    seen: Option<(f32, f32)>,
}

impl Default for Near {
    fn default() -> Near {
        Near { range: 0..usize::MAX, len: 0, seen: None }
    }
}

impl Near {
    /// The part to draw first in a note just opened, before it is known what is on screen: all of
    /// it, or in a long note what is about `scroll` points down.
    pub fn around(text: &str, scroll: f32) -> Near {
        const FIRST: usize = 8000;
        /// The letters in a line as wide as the page, more or less.
        const ACROSS: usize = 84;
        if text.len() <= 2 * FIRST {
            return Near::default();
        }
        let (mut at, mut down) = (0, 0.0);
        for line in text.split_inclusive('\n') {
            if down >= scroll {
                break;
            }
            down += line.chars().count().div_ceil(ACROSS) as f32 * theme::BODY_LINE;
            at += line.len();
        }
        Near { range: at.saturating_sub(FIRST)..at + FIRST, len: text.len(), seen: None }
    }

    /// The part in the note now `len` long. What was written since moved its end on, and a new line
    /// has its checkbox at once: the page need not scroll for it.
    fn now(&self, len: usize) -> Bytes {
        self.range.start..self.range.end.saturating_add(len.saturating_sub(self.len))
    }
}

pub fn on_scroll(s: &mut State, pos: ScrollPos, tx: &mut Tx) {
    s.scroll = pos.offset[1];
    let now = (pos.offset[1], pos.max[1]);
    let far = |a: f32, b: f32| (a - b).abs() > AHEAD / 2.0;
    if s.near.seen.is_some_and(|seen| !far(seen.0, now.0) && !far(seen.1, now.1)) {
        tx.live_only();
        return;
    }
    s.near.seen = Some(now);
    tx.text_offset_at(FIELD, 0.0, -AHEAD, |s: &mut State, at, _| {
        // From the start of that line: a caret offset lies after a hidden marker.
        let text = s.doc.as_ref().map_or("", |d| d.edit.text.as_str());
        s.near.range.start = at.filter(|&at| text.is_char_boundary(at)).map_or(0, |at| md::line_at(text, at).start);
    });
    tx.text_offset_at(FIELD, 10_000.0, pos.viewport[1] + AHEAD, |s: &mut State, at, _| {
        s.near.range.end = at.unwrap_or(usize::MAX);
        s.near.len = s.doc.as_ref().map_or(0, |d| d.edit.text.len());
    });
}

/// Applies `change` as one undo step and leaves the caret where it was in the text.
pub fn apply(edit: &mut TextEdit, change: Change) {
    let caret = edit.focus;
    let caret = if caret < change.range.start {
        caret
    } else if caret <= change.range.end {
        change.range.start + change.text.len()
    } else {
        caret - change.range.len() + change.text.len()
    };
    edit.set_selection(change.range.start, change.range.end);
    edit.insert(&change.text);
    edit.set_caret(caret);
}

/// Goes on writing at `at`, which a press on the empty page is nearest to.
pub fn write_at(s: &mut State, at: Option<usize>, tx: &mut Tx) {
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) else { return };
    let end = doc.edit.text.len();
    let at = at.filter(|&at| doc.edit.text.is_char_boundary(at)).unwrap_or(end);
    doc.edit.set_caret(at);
    s.cell = None;
    tx.focus(FIELD, false);
    if at < end || !table::under_last(s, tx) {
        s.moved = Some(None);
        tx.request_poll();
    }
}

/// Gives the selection, or the word at the caret, a look, or takes it away.
pub fn toggle_look(s: &mut State, look: Look, tx: &mut Tx) {
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) else { return };
    if style_words(&mut doc.edit, look) {
        s.edited(tx);
    }
    tx.focus(FIELD, false);
}

/// Returns whether the text changed.
pub fn style_words(edit: &mut TextEdit, look: Look) -> bool {
    let (change, select) = md::style(&edit.text, edit.anchor.min(edit.focus)..edit.anchor.max(edit.focus), look);
    let changes = edit.text[change.range.clone()] != change.text;
    if changes {
        edit.set_selection(change.range.start, change.range.end);
        edit.insert(&change.text);
    }
    edit.set_selection(select.start, select.end);
    changes
}

/// The look a key gives words.
pub fn look_of(key: &KeyEvent) -> Option<Look> {
    let looks: &[(char, Look)] = if key.mods.shift {
        &[('x', Look::Strike), ('h', Look::Mark), ('k', Look::Link)]
    } else {
        &[('b', Look::Strong), ('i', Look::Emphasis), ('e', Look::Code)]
    };
    looks.iter().find(|l| key.is_command(l.0)).map(|l| l.1)
}

pub fn toggle_task(s: &mut State, at: usize, tx: &mut Tx) {
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) else { return };
    let parsed = s.cache.get(&doc.edit.text);
    let Some(task) = parsed.tasks.iter().find(|t| t.at == at) else { return };
    let (anchor, focus) = (doc.edit.anchor, doc.edit.focus);
    doc.edit.set_selection(task.mark.start, task.mark.end);
    doc.edit.insert(if task.done { " " } else { "x" });
    doc.edit.set_selection(anchor, focus);
    s.edited(tx);
}

/// Keys with a meaning of their own in Markdown. Returns whether the key was used.
fn on_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    if tools::on_key(s, key, tx) || picture::on_key(s, key, tx) {
        return true;
    }
    if let Some(look) = look_of(key) {
        toggle_look(s, look, tx);
        return true;
    }
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) else { return false };
    let edit = &mut doc.edit;
    if key.key == Key::Tab && !key.mods.cmd && !key.mods.alt {
        // Shift+Tab with nothing to take away goes to the buttons above the note. Tab stays here.
        let within = edit.anchor.min(edit.focus)..edit.anchor.max(edit.focus);
        let Some(change) = md::on_tab(&edit.text, within.clone(), key.mods.shift) else { return !key.mods.shift || !within.is_empty() };
        let lines = change.range.start..change.range.start + change.text.len();
        apply(edit, change);
        if !within.is_empty() {
            edit.set_selection(lines.start, lines.end);
        }
        s.edited(tx);
        return true;
    }
    let arrow = matches!(key.key, Key::Up | Key::Down | Key::Left | Key::Right);
    if !key.mods.shift && (arrow || matches!(key.key, Key::Home | Key::End)) || key.is_command('z') || key.is_command('y') {
        // A caret that lands in a table goes on in its cell.
        s.moved = Some((arrow && !key.mods.cmd && !key.mods.alt && edit.anchor == edit.focus).then_some(edit.focus));
        tx.request_poll();
        return false;
    }
    if joins_table(&s.cache, edit, &key.key) {
        s.moved = Some(None);
        if key.key == Key::Backspace {
            edit.set_caret(edit.focus - 1);
        }
        tx.request_poll();
        return true;
    }
    if edit.anchor != edit.focus || key.mods.cmd || key.mods.alt {
        return false;
    }
    let change = match key.key {
        Key::Enter if !key.mods.shift => md::on_return(&edit.text, edit.focus),
        Key::Backspace => md::on_backspace(&edit.text, edit.focus),
        _ => None,
    };
    let Some(change) = change else { return false };
    apply(edit, change);
    s.edited(tx);
    true
}

/// Whether Backspace or Delete at the caret would join a line of words to a table, which breaks it.
fn joins_table(cache: &Cache, edit: &TextEdit, key: &Key) -> bool {
    let (text, at) = (edit.text.as_str(), edit.focus);
    if edit.anchor != at || !matches!(key, Key::Backspace | Key::Delete) {
        return false;
    }
    let parsed = cache.get(text);
    parsed.tables.iter().any(|g| match key {
        Key::Backspace => at == g.range.end + 1,
        _ => at + 1 == g.range.start && !md::line_at(text, at).is_empty(),
    })
}

/// What a link of the page is called: where it starts.
const LINK: &str = "link-";

/// Opens the address or the tag that starts at `at`.
fn follow(s: &mut State, at: usize, tx: &mut Tx) {
    let Some(doc) = &s.doc else { return };
    let source = doc.edit.text.as_str();
    let parsed = s.cache.get(source);
    if let Some((_, url)) = parsed.links.iter().find(|l| l.0.start == at) {
        if tx.open_url(url).is_err() {
            s.notice = Some("Could not open the link".into());
        }
    } else if let Some((tag, _)) = parsed.looks.iter().find(|l| l.0.start == at && l.1 == Look::Tag) {
        let tag = source[tag.start + 1..tag.end].to_lowercase();
        s.go_tag(tag, tx);
    }
}

/// A press beside a link places the caret. On a table's place it goes on in the table.
fn on_press(s: &mut State, press: &InputPress, tx: &mut Tx) -> bool {
    if !press.mods().cmd {
        s.moved = Some(None);
        tx.request_poll();
    }
    false
}

/// The tile that shows whether a task is done.
pub fn tile(t: &Theme, done: bool) -> El {
    let mark = row().center().size(BOX, BOX).radius(5.5);
    // Its edge is there from the first frame, while the rest comes in.
    if done { mark.fill(t.edge).border(1.6, t.edge).child(icon(&theme::CHECK, 14.5).color(t.check)) } else { mark.border(1.6, t.faint) }
}

/// A task's box. It hangs above its zero-height row, over the task's own line, and its target is
/// larger than what is drawn.
fn checkbox(t: &Theme, at: usize, done: bool, left: f32) -> El {
    let target = row()
        .key(format!("task-{at}"))
        .role("checkbox")
        .label("Done")
        .checked(done)
        .center()
        .size(TARGET, theme::BODY_LINE)
        .absolute(left, -theme::BODY_LINE)
        .cursor(Cursor::Pointer)
        .child(tile(t, done))
        .on_press(move |s: &mut State, tx: &mut Tx| toggle_task(s, at, tx));
    el().w_full().h(0.0).child(target)
}

/// The button beside the line of the caret, `high` points high, `x` from the page's left: it opens the menu of what can be
/// written there.
fn here(s: &State, t: &Theme, high: f32, x: f32) -> El {
    let on = s.menu == Some(Menu::Format);
    let button = row()
        .key("here")
        .role("button")
        .label("Add or format")
        .help(crate::keyed("Add or format (Ctrl+/)"))
        .size(HERE.0, HERE.1)
        .center()
        .radius(7.0)
        .absolute(x, -(high + HERE.1) / 2.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        .child(icon(&theme::PLUS, 18.0).color(if on { t.ink } else { t.faint }));
    let button = if on { button.fill(t.hover) } else { button };
    el().w_full().h(0.0).child(button.on_press(|s: &mut State| s.toggle_menu(Menu::Format)))
}

/// The lines through a done task's words set `room` wide: one for each line they wrap to, without
/// the space it ends with.
pub fn struck(label: &str, font: TextStyle, room: f32, t: &Theme) -> Vec<(usize, usize, Option<Color>)> {
    let lines = measure_line_metrics(label, font, Some(room.max(1.0)));
    lines.into_iter().map(|l| (l.range.start, l.range.start + label[l.range].trim_end().len(), Some(t.strike))).collect()
}

/// Whether the words of a line run from right to left, as Arabic and Hebrew do.
pub fn rtl(line: &str) -> bool {
    Direction::of(&line[md::marker(line).1..]) == Some(Direction::Rtl)
}

/// Lays `item` out from the side where `words` start.
pub fn sided(item: El, words: &str) -> El {
    if rtl(words) { item.dir(Direction::Rtl) } else { item }
}

/// Whether the first line, though ordinary text, is the note's title. Only its look changes.
fn plain_title(source: &str, parsed: &Parsed) -> bool {
    let line = &source[md::line_at(source, 0)];
    let special = line.trim().is_empty() || line.starts_with(['#', '|', '!', '`']) || line.chars().count() > TITLE_LENGTH;
    !special && parsed.lines.first().is_some_and(|l| l.block == Block::Text) && !parsed.tables.iter().any(|g| g.range.start == 0)
}

/// Where `ranges`, in order, are in the text as it is drawn: without what is `hidden`, and with the
/// other signs that some of it is drawn as. Rune moves the look of words so, but not their links.
fn as_drawn(ranges: &[Bytes], hidden: &[Bytes], signs: &[(Bytes, &str)]) -> Vec<Bytes> {
    if ranges.is_empty() {
        return Vec::new();
    }
    let mut gone: Vec<(Bytes, usize)> = hidden.iter().map(|h| (h.clone(), 0)).collect();
    gone.extend(signs.iter().map(|(r, sign)| (r.clone(), sign.len())));
    gone.sort_unstable_by_key(|g| g.0.start);
    let (mut next, mut past, mut less) = (0, 0, 0isize);
    let mut place = |at: usize| {
        while let Some((r, sign)) = gone.get(next).filter(|g| g.0.end <= at) {
            // They can overlap, as the signs in a table do that is hidden as a whole.
            less += (r.end.max(past) - r.start.max(past)) as isize - *sign as isize;
            past = past.max(r.end);
            next += 1;
        }
        at.saturating_add_signed(-less)
    };
    ranges.iter().map(|r| place(r.start)..place(r.end)).collect()
}

/// The note, `wide` points wide, with `side` points free beside it.
pub fn view(s: &State, t: &Theme, wide: f32, side: f32) -> El {
    let Some(doc) = &s.doc else { return el() };
    let edit = &doc.edit;
    let source = edit.text.as_str();
    let parsed = s.cache.get(source);
    let (a, b) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
    let shown = s.find.as_ref().and_then(find::Find::current);
    // What the caret is in shows its signs, and so does the match being looked at: it may be one.
    let near = |r: &Bytes| (edit.focused && r.start <= b && a <= r.end) || shown.is_some_and(|m| r.start < m.end && m.start < r.end);

    let body = style(theme::BODY_SIZE, 400.0, theme::BODY_LINE);
    let mut hidden: Vec<Bytes> = Vec::new();
    let mut spans: Vec<Span> = Vec::with_capacity(parsed.looks.len());
    let mut strikes = Vec::new();
    let mut fills: Vec<LineFill> = Vec::new();
    let mut bullets: Vec<(Bytes, &str)> = Vec::new();
    let mut widgets: Vec<(usize, f32, El)> = Vec::new();
    let mut tables: Vec<(usize, El)> = Vec::new();
    let mut layouts: Vec<LineLayout> = Vec::with_capacity(parsed.lines.len());

    let (mut quotes, mut quote): (Vec<Bytes>, Option<Bytes>) = Default::default();
    for line in &parsed.lines {
        let indent = |first: f32, wrap: f32| LineLayout { first_line_x: first, wrap_x: wrap, nowrap: false };
        // The words of every kind of list start in one column, and its marker ends there.
        let hanging = |depth: usize, marker: &str| {
            let x = depth as f32 * STEP + LABEL;
            let first = x - measure(marker, &[], body, None).0;
            // A very long number pushes its words on.
            indent(first.max(0.0), x.max(x - first))
        };
        let end = source[line.start..].find('\n').map_or(source.len(), |i| line.start + i);
        if line.block == Block::Quote {
            quote.get_or_insert(line.start..end).end = end;
        } else {
            quotes.extend(quote.take());
        }
        layouts.push(match line.block {
            Block::Text => LineLayout::default(),
            Block::Heading => {
                hidden.push(line.marker.clone());
                LineLayout::default()
            }
            Block::Rule => {
                if !near(&(line.start..end)) {
                    hidden.push(line.start..end);
                    let rule = el().w_full().h(1.0).absolute(0.0, -theme::BODY_LINE / 2.0).fill(t.line);
                    widgets.push((line.start, THIN, el().w_full().h(0.0).child(rule)));
                }
                LineLayout::default()
            }
            Block::Task(depth) => {
                hidden.push(line.marker.clone());
                let x = depth as f32 * STEP + LABEL;
                indent(x, x)
            }
            Block::Bullet(depth) => {
                bullets.push((line.marker.clone(), DOT));
                hanging(depth, DOT)
            }
            Block::Number(depth) => {
                let marker = &source[line.marker.clone()];
                hidden.push(line.start..line.start + marker.len() - marker.trim_start().len());
                hanging(depth, marker.trim_start())
            }
            Block::Quote => {
                hidden.push(line.marker.clone());
                indent(QUOTE, QUOTE)
            }
            Block::Code => indent(14.0, 14.0),
        });
    }
    for q in quotes.into_iter().chain(quote) {
        if !rtl(&source[md::line_at(source, q.start)]) {
            fills.push(LineFill::new(q.start, q.end).left_bar(3.0, t.fill));
            continue;
        }
        // Rune draws the bar only at the left, so this one hangs from the first line.
        let lines = |l: &str| measure_line_metrics(&l[md::marker(l).1..], body, Some((wide - QUOTE).max(1.0))).len().max(1);
        let high = source[q.clone()].split('\n').map(lines).sum::<usize>() as f32 * theme::BODY_LINE - 4.0;
        let bar = el().size(3.0, high).absolute(wide - 3.0, 2.0 - theme::BODY_LINE).radius(1.5).fill(t.fill);
        widgets.push((q.start, THIN, el().w_full().h(0.0).child(bar)));
    }

    let first = md::line_at(source, 0);
    let heading = parsed.lines.first().is_some_and(|l| l.block == Block::Heading);
    let titled = heading || plain_title(source, &parsed);
    if titled && !heading {
        spans.push(Span::new(0, first.end).size(TITLE.0).weight(TITLE.1));
    }
    let about = row().w_full().h(ABOUT).pt(4.0).items_start().child(page::about(s, t, doc));
    let about = sided(about, &source[first.clone()]);
    // Under the title. Without one, or with a table there, above the note.
    // A table being typed as Markdown stays so until the caret leaves it.
    let typing = |r: &Bytes| s.cell.is_none() && edit.focused && a == b && r.start <= a && a <= r.end;
    let table_next = parsed.tables.iter().any(|g| g.range.start == first.end + 1 && !typing(&g.range));
    let above = if (titled || source.is_empty()) && !table_next {
        widgets.push((first.end, ABOUT, about));
        None
    } else {
        Some(about)
    };

    for (range, look) in &parsed.looks {
        let span = Span::new(range.start, range.end);
        spans.push(match look {
            Look::Heading(1) => span.size(TITLE.0).weight(TITLE.1),
            Look::Heading(2) => span.size(21.0).weight(640.0),
            Look::Heading(_) => span.size(17.5).weight(640.0),
            Look::Strong => span.weight(650.0),
            Look::Emphasis => span.italic(),
            Look::Strike => {
                strikes.push((range.start, range.end, Some(t.strike)));
                span.color(t.faint)
            }
            Look::Mark => Span { bg: Some(t.fill.alpha(0.4)), bg_pad: 2.0, ..span },
            Look::Code => Span { bg: Some(t.code), bg_pad: 3.0, ..span.mono().size(14.0) },
            Look::CodeBlock => span.mono().size(14.0),
            Look::Link => {
                let span = span.color(t.accent);
                let leads = parsed.links.binary_search_by_key(&range.start, |l| l.0.start).is_ok();
                let task = parsed.tasks[..parsed.tasks.partition_point(|k| k.at <= range.start)].last();
                let done = task.is_some_and(|k| k.done && k.label.contains(&range.start));
                if leads { span.underline(if done { t.strike } else { t.accent.alpha(0.45) }) } else { span }
            }
            Look::Tag => Span { bg: Some(t.tint), bg_pad: 2.0, ..span.color(t.accent).weight(500.0) },
        });
    }
    // Selecting words across styled ones must not move them, so only what the selection is within shows its signs.
    let within = |r: &Bytes| near(r) && (a == b || (r.start <= a && b <= r.end) || shown.is_some_and(|m| r.start < m.end && m.start < r.end));
    for inline in &parsed.inlines {
        if within(&inline.whole) {
            spans.extend(inline.markers.iter().map(|m| Span::new(m.start, m.end).color(t.faint)));
        } else {
            hidden.extend(inline.markers.iter().cloned());
        }
    }
    let drawn = s.near.now(source.len());
    for task in &parsed.tasks {
        if drawn.contains(&task.at) {
            let left = task.depth as f32 * STEP - (TARGET - BOX) / 2.0;
            let left = if rtl(&source[md::line_at(source, task.at)]) { wide - left - TARGET } else { left };
            widgets.push((task.at, THIN, checkbox(t, task.at, task.done, left)));
        }
        if task.done && !task.label.is_empty() {
            // Signs that are hidden have no width, so only plain words are measured.
            let plain = !parsed.inlines.iter().any(|i| task.label.contains(&i.whole.start));
            if plain && drawn.contains(&task.at) {
                let room = wide - task.depth as f32 * STEP - LABEL;
                let lines = struck(&source[task.label.clone()], body, room, t);
                strikes.extend(lines.into_iter().map(|l| (task.label.start + l.0, task.label.start + l.1, l.2)));
            } else {
                strikes.push((task.label.start, task.label.end, Some(t.strike)));
            }
            spans.push(Span::new(task.label.start, task.label.end).color(t.faint));
        }
    }
    for code in &parsed.code {
        fills.push(LineFill::new(code.start, code.end).bg(t.code).radius(10.0));
        // The fences stay readable but quiet.
        let (open, close) = (md::line_at(source, code.start), md::line_at(source, code.end));
        spans.push(Span::new(open.start, open.end).color(t.faint));
        if close.start != open.start && source[close.clone()].trim_start().starts_with(['`', '~']) {
            spans.push(Span::new(close.start, close.end).color(t.faint));
        }
    }
    // More than one on a line are under each other.
    let mut under: Option<(usize, f32, El)> = None;
    let mut marked = false;
    for picture in &picture::shown(s, &parsed) {
        let line = md::line_at(source, picture.range.start);
        hidden.push(if picture.alone { line.clone() } else { picture.range.clone() });
        let (_, down, pictures) = match under.take() {
            Some(same) if same.0 == line.end => same,
            other => {
                widgets.extend(other);
                (line.end, 0.0, el().w_full().h_full())
            }
        };
        let (down, child) = picture::view(s, t, picture, wide, down);
        marked |= picture.alone && line.start <= edit.focus && edit.focus <= line.end;
        // Under the last of its line's rows, and after a checkbox there.
        under = Some((line.end, down, pictures.child(child)));
    }
    widgets.extend(under);
    for grid in &parsed.tables {
        if typing(&grid.range) {
            spans.push(Span::new(grid.range.start, grid.range.end).mono().size(14.0));
            fills.push(LineFill::new(grid.range.start, grid.range.end).bg(t.code).radius(10.0));
        } else {
            // The line above must end at a place of its own: were the line break before the table hidden,
            // a pointer there would be at the table's end. The one after it goes, so no empty line is
            // left under the grid, except where the note ends.
            let from = grid.range.start.saturating_sub(1);
            let after = usize::from(grid.range.start > 0 && grid.range.end < source.len());
            hidden.push(grid.range.start..grid.range.end + after);
            let chosen = edit.focused && a < grid.range.start && grid.range.end <= b;
            tables.push((from, table::view(s, t, source, grid, shown, chosen)));
        }
    }
    let hidden_there = parsed.tables.iter().any(|g| g.range.start <= edit.focus && edit.focus <= g.range.end);
    if !doc.deleted && s.cell.is_none() && !marked && !(hidden_there && s.find.is_some()) {
        let line = md::line_at(source, edit.focus);
        let level = source[line.clone()].trim_start().bytes().take_while(|&b| b == b'#').count();
        let size = match parsed.lines.get(parsed.lines.partition_point(|l| l.start <= line.start).saturating_sub(1)) {
            _ if source.is_empty() || titled && line.start == 0 => TITLE.0,
            Some(l) if l.block == Block::Heading => [TITLE.0, 21.0, 17.5][level.clamp(1, 3) - 1],
            _ => theme::BODY_SIZE,
        };
        // Before its words.
        let x = if rtl(&source[line.clone()]) { wide + side.min(34.0) - HERE.0 } else { -side.min(34.0) };
        widgets.push((line.start, THIN, here(s, t, size * theme::BODY_LINE / theme::BODY_SIZE, x)));
    }
    widgets.sort_by_key(|w| w.0);

    // An empty note has a title's caret, on a line as high as the title typed there will be.
    let high = TITLE.0 * theme::BODY_LINE / theme::BODY_SIZE;
    let font = if source.is_empty() { style(TITLE.0, TITLE.1, high) } else { body };
    let mut field = text_input(edit, font)
        .key(FIELD)
        .label("Note")
        .read_only(doc.deleted)
        .w_full()
        .color(t.ink)
        // At a picture its frame says where the caret is.
        .caret(if marked { Color::TRANSPARENT } else { t.accent }, t.accent.alpha(0.22))
        .placeholder("Title", t.faint)
        .return_inserts_newline(true);
    // Each widget re-reads the field's styling, so they go on while it has none.
    for (at, height, child) in widgets {
        field = field.line_widget(at, height, child);
    }
    for (at, child) in tables {
        field = field.line_widget_auto(at, child);
    }
    // Only those near the screen: each is something to press.
    let tags = parsed.looks.iter().filter(|l| l.1 == Look::Tag && !doc.deleted).map(|l| &l.0);
    let in_table = |r: &Bytes| parsed.tables.iter().any(|g| g.range.start <= r.start && r.end <= g.range.end && !typing(&g.range));
    let pressed = parsed.links.iter().map(|l| &l.0).chain(tags).filter(|r| drawn.contains(&r.start) && !in_table(r));
    let mut pressed: Vec<Bytes> = pressed.cloned().collect();
    pressed.sort_unstable_by_key(|r| r.start);
    let places = as_drawn(&pressed, &hidden, &bullets);
    let field = field
        .line_layouts(layouts)
        .line_fills(fills)
        .strikes(strikes)
        .conceal(hidden)
        .replace_ranges(bullets)
        .spans(spans)
        .text_highlights(s.find.iter().flat_map(|f| find::marks(f, &drawn, t)))
        .on_edit(|s: &mut State| &mut s.doc.as_mut().expect("the editor is drawn only with a note open").edit)
        .on_input_change(|s: &mut State, tx: &mut Tx| {
            tools::text_changed(s);
            s.edited(tx);
        })
        .on_input_key(on_key)
        .on_input_press(on_press)
        .on_input_paste(|s: &mut State, held: &ClipboardContent, tx: &mut Tx| s.doc.as_ref().is_some_and(|d| !d.deleted) && picture::paste(s, held, tx))
        .on_secondary_press(|s: &mut State, at: PointerPress, _: &mut Tx| {
            if s.doc.as_ref().is_some_and(|d| !d.deleted) {
                s.cell = None;
                s.menu_here(Menu::Format, (at.x, at.y));
            }
        });
    let field = pressed.iter().zip(places).fold(field, |field, (r, place)| field.link(Link::new(place, format!("{LINK}{}", r.start))));
    let field = field.on_link(|s: &mut State, id: &str, tx: &mut Tx| {
        if let Some(at) = id.strip_prefix(LINK).and_then(|at| at.parse().ok()) {
            follow(s, at, tx);
        }
    });
    // Arabic and Hebrew lines start at the right.
    col().w_full().children(above).child(field.wrap_anywhere().dir_by_paragraph())
}
