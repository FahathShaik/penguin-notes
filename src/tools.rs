//! What the page offers when it is wanted: a bar over selected words, and the menu that "/" or "@"
//! opens.

use crate::editor::{FIELD, apply, toggle_look};
use crate::palette::{LINE, rank};
use crate::state::State;
use crate::table;
use crate::theme::{self, Theme, style};
use jiff::ZonedDateTime;
use penguin_core::dates;
use penguin_core::md::{self, Bytes, Change, Look};
use rune::{Align, Color, Cursor, Cx, El, Icon, Key, KeyEvent, Side, Span, TextEdit, Tx, col, icon, row, text};

/// A choice of the "/" menu: its name, other words that find it, and what it writes. "¦" is where
/// the caret goes.
pub struct Block {
    pub name: &'static str,
    pub glyph: &'static Icon,
    more: &'static str,
    write: &'static str,
}

/// How many of the blocks are a marker before a line's words. The others are written on lines of
/// their own.
pub const MARKS: usize = 6;

pub const BLOCKS: [Block; 9] = [
    Block { name: "Task", glyph: &theme::CHECKBOX, more: "todo checkbox checklist", write: "- [ ] ¦" },
    Block { name: "Bulleted list", glyph: &theme::BULLETS, more: "points", write: "- ¦" },
    Block { name: "Numbered list", glyph: &theme::NUMBERS, more: "ordered", write: "1. ¦" },
    Block { name: "Heading", glyph: &theme::HEADING, more: "title section", write: "## ¦" },
    Block { name: "Subheading", glyph: &theme::SUBHEADING, more: "small", write: "### ¦" },
    Block { name: "Quote", glyph: &theme::QUOTE, more: "citation", write: "> ¦" },
    Block { name: "Table", glyph: &theme::TABLE, more: "grid columns", write: "| ¦ |  |\n| --- | --- |\n|  |  |\n" },
    Block { name: "Code", glyph: &theme::CODE, more: "block snippet", write: "```\n¦\n```\n" },
    Block { name: "Divider", glyph: &theme::RULE, more: "line rule", write: "---\n¦" },
];

impl Block {
    /// The marker of the line, for the first `MARKS` blocks.
    fn mark(&self) -> &'static str {
        self.write.trim_end_matches('¦')
    }

    /// Whether the caret's line is one.
    pub fn is_at(&self, edit: &TextEdit) -> bool {
        let line = &edit.text[md::line_at(&edit.text, edit.focus)];
        let (kind, len) = md::marker(line);
        match kind {
            md::Block::Task(_) => self.name == "Task",
            md::Block::Number(_) => self.name == "Numbered list",
            _ => len > 0 && line[..len].trim_start() == self.mark(),
        }
    }
}

/// What the menu offers.
enum Offer {
    Block(&'static Block),
    Date(dates::Named),
}

impl Offer {
    fn name(&self) -> &str {
        match self {
            Offer::Block(b) => b.name,
            Offer::Date(d) => &d.name,
        }
    }
}

/// The line's start and the word after its "/", when the caret is right behind that word and
/// nothing else is on the line but a list's marker.
fn typed(edit: &TextEdit) -> Option<(usize, &str)> {
    let line = md::line_at(&edit.text, edit.focus);
    let start = line.start + md::marker(&edit.text[line.clone()]).1;
    let word = edit.text.get(start..edit.focus)?.strip_prefix('/')?;
    let alone = edit.anchor == edit.focus && edit.focus == line.end && word.chars().all(char::is_alphanumeric);
    alone.then_some((line.start, word))
}

fn choices(word: &str) -> Vec<&'static Block> {
    let mut found: Vec<_> = BLOCKS
        .iter()
        .filter_map(|b| {
            let other = || b.more.split(' ').any(|w| w.starts_with(&word.to_lowercase())).then_some(1);
            Some((rank(b.name, word).filter(|&r| r < 2).or_else(other)?, b))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

/// The start of the "@" name being typed at the caret, and the name.
fn typed_date(edit: &TextEdit) -> Option<(usize, &str)> {
    dates::typed(&edit.text, edit.focus).filter(|_| edit.anchor == edit.focus)
}

/// What the menu offers now, when it is open.
fn offered(s: &State) -> Vec<Offer> {
    let Some(doc) = s.doc.as_ref().filter(|_| s.slash.is_some()) else { return Vec::new() };
    if let Some((_, word)) = typed_date(&doc.edit) {
        return dates::named(word, ZonedDateTime::now().datetime()).into_iter().map(Offer::Date).collect();
    }
    typed(&doc.edit).map_or(Vec::new(), |(_, word)| choices(word).into_iter().map(Offer::Block).collect())
}

/// Writes the date for a name written in full, when a space was typed after it.
fn space_after_date(s: &mut State) -> bool {
    let Some(doc) = s.doc.as_mut().filter(|d| d.edit.anchor == d.edit.focus && d.edit.text[..d.edit.focus].ends_with(' ')) else { return false };
    let end = doc.edit.focus - 1;
    let said = dates::typed(&doc.edit.text, end).and_then(|(at, word)| Some((at, dates::exact(word, ZonedDateTime::now().datetime())?)));
    let Some((at, text)) = said else { return false };
    apply(&mut doc.edit, Change { range: at..end, text });
    true
}

/// Opens the menu when a "/" or "@" was just typed, and closes it when the words after it name
/// nothing.
pub fn text_changed(s: &mut State) {
    if s.slash.is_some() && space_after_date(s) {
        s.slash = None;
        return;
    }
    let Some(doc) = &s.doc else { return };
    let just = typed(&doc.edit).or_else(|| typed_date(&doc.edit)).is_some_and(|(at, word)| {
        let in_code = || s.cache.get(&doc.edit.text).code.iter().any(|c| c.contains(&at));
        word.is_empty() && !in_code()
    });
    if just || s.slash.is_some() {
        s.slash = Some(0);
        if offered(s).is_empty() {
            s.slash = None;
        }
    }
}

fn choose(s: &mut State, offer: &Offer, tx: &mut Tx) {
    s.slash = None;
    let Some(doc) = &mut s.doc else { return };
    match offer {
        Offer::Block(block) => {
            let Some((start, _)) = typed(&doc.edit) else { return };
            let end = doc.edit.focus;
            write(&mut doc.edit, start..end, block);
            s.edited(tx);
            tx.focus(FIELD, false);
            table::enter(s, None, tx);
            return;
        }
        Offer::Date(date) => {
            let Some((start, _)) = typed_date(&doc.edit) else { return };
            let end = doc.edit.focus;
            apply(&mut doc.edit, Change { range: start..end, text: date.text.clone() });
        }
    }
    s.edited(tx);
    tx.focus(FIELD, false);
}

/// Makes the selected lines the block, or writes it under the line of the caret.
pub fn add(s: &mut State, block: &Block, tx: &mut Tx) {
    table::close(s, tx);
    if BLOCKS[..MARKS].iter().any(|b| b.name == block.name) {
        mark_lines(s, block.mark(), tx);
        return;
    }
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) else { return };
    let line = md::line_at(&doc.edit.text, doc.edit.focus);
    let empty = doc.edit.text[line.clone()].trim().is_empty();
    write(&mut doc.edit, if empty { line } else { line.end..line.end }, block);
    s.edited(tx);
    tx.focus(FIELD, false);
    table::enter(s, None, tx);
}

/// Writes "@", which asks for a date.
pub fn ask_date(s: &mut State, tx: &mut Tx) {
    table::close(s, tx);
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) else { return };
    let at = doc.edit.anchor.max(doc.edit.focus);
    doc.edit.set_caret(at);
    let apart = doc.edit.text[..at].chars().next_back().is_none_or(char::is_whitespace);
    let followed = doc.edit.text[at..].chars().next().is_some_and(char::is_alphanumeric);
    doc.edit.insert(if apart { "@" } else { " @" });
    if followed {
        let at = doc.edit.focus;
        doc.edit.insert(" ");
        doc.edit.set_caret(at);
    }
    text_changed(s);
    s.edited(tx);
    tx.focus(FIELD, false);
}

/// Writes a block in place of `range`, which starts a line or ends one.
fn write(edit: &mut TextEdit, range: Bytes, block: &Block) {
    let start = range.start;
    // A table or a line under words would be read as part of them.
    let apart = !block.write.ends_with('¦') || block.name == "Divider";
    let before = &edit.text[..start];
    let gap = match before {
        "" => "",
        b if !b.ends_with('\n') => {
            if apart {
                "\n\n"
            } else {
                "\n"
            }
        }
        b if apart && !b.ends_with("\n\n") => "\n",
        _ => "",
    };
    let text = format!("{gap}{}", block.write);
    let caret = start + text.find('¦').unwrap_or(text.len());
    apply(edit, Change { range, text: text.replacen('¦', "", 1) });
    edit.set_caret(caret);
}

/// Keys while the "/" menu is open. Returns whether the key was used.
pub fn on_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    let offered = offered(s);
    let Some(at) = s.slash.filter(|_| !offered.is_empty()) else { return false };
    let n = offered.len();
    match key.key {
        Key::Down => s.slash = Some((at + 1) % n),
        Key::Up => s.slash = Some((at + n - 1) % n),
        Key::Enter | Key::Tab => choose(s, &offered[at.min(n - 1)], tx),
        _ => return false,
    }
    true
}

/// Gives every selected line the block marker `mark`, or takes it away.
pub fn mark_lines(s: &mut State, mark: &str, tx: &mut Tx) {
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) else { return };
    let edit = &mut doc.edit;
    let (a, b) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
    let change = md::set_marker(&edit.text, a..b, mark);
    let Bytes { start, end } = change.range;
    let new = start + change.text.len();
    let many = edit.text[start..end].contains('\n');
    let moved = |at: usize| if at <= end { new } else { at - end + new };
    apply(edit, change);
    if many {
        edit.set_selection(start, new);
    } else if a != b {
        edit.set_selection(moved(a), moved(b));
    }
    s.edited(tx);
    tx.focus(FIELD, false);
}

/// A button for each look words can have. Those the words at the caret have are filled with `on`.
/// `then` runs before the look changes.
pub fn looks(s: &State, ink: Color, hover: Color, on: Color, then: fn(&mut State)) -> Vec<El> {
    let Some(doc) = &s.doc else { return Vec::new() };
    let parsed = s.cache.get(&doc.edit.text);
    let at = doc.edit.anchor.min(doc.edit.focus)..doc.edit.anchor.max(doc.edit.focus);
    let words = |words: &'static str, size: f32, weight: f32| text(words).font(style(size, weight, 18.0)).color(ink);
    let all = [
        ("bold", "Bold (Ctrl+B)", Look::Strong, words("B", 15.0, 800.0)),
        ("italic", "Italic (Ctrl+I)", Look::Emphasis, words("I", 15.0, 550.0).spans([Span::new(0, 1).italic()])),
        ("strike", "Strikethrough (Ctrl+Shift+X)", Look::Strike, words("S", 15.0, 550.0).strike(0, 1, None)),
        ("mark", "Highlight (Ctrl+Shift+H)", Look::Mark, icon(&theme::PEN, 17.0).color(ink)),
        ("code", "Code (Ctrl+E)", Look::Code, words("<>", 13.0, 600.0)),
        ("link", "Link (Ctrl+Shift+K)", Look::Link, icon(&theme::LINK, 17.0).color(ink)),
    ];
    let button = |(key, label, look, drawn): (&'static str, &'static str, Look, El)| {
        let has = md::is_styled(&parsed, &at, look);
        let button = row()
            .key(key)
            .role("button")
            .label(crate::keyed(label))
            .help(crate::keyed(label))
            .checked(has)
            .focusable(true)
            .size(34.0, 32.0)
            .center()
            .radius(8.0)
            .cursor(Cursor::Pointer);
        let button = if has { button.fill(on) } else { button.hover(hover) };
        button.child(drawn).on_press(move |s: &mut State, tx: &mut Tx| {
            then(s);
            toggle_look(s, look, tx);
        })
    };
    all.into_iter().map(button).collect()
}

/// The bar over the selected words.
fn bar(s: &State, t: &Theme, cx: &mut Cx<State>, window: (f32, f32)) -> Option<El> {
    let doc = s.doc.as_ref().filter(|d| !d.deleted && s.menu.is_none() && s.dialog.is_none() && s.palette.is_none())?;
    let (a, b) = (doc.edit.anchor.min(doc.edit.focus), doc.edit.anchor.max(doc.edit.focus));
    if doc.edit.text[a..b].trim().is_empty() {
        return None;
    }
    // Asked only with a selection: whoever asks is drawn again each time the caret moves.
    let [x, y, w, h] = cx.field_selection_bounds(FIELD)?;
    if y + h < 48.0 || y > window.1 - LINE {
        return None;
    }
    let button = |key: &'static str, label: &'static str, words: El| {
        let button = row()
            .key(key)
            .role("button")
            .label(crate::keyed(label))
            .help(crate::keyed(label))
            .focusable(true)
            .h(32.0)
            .min_w(34.0)
            .px(10.0)
            .center()
            .radius(8.0);
        button.cursor(Cursor::Pointer).hover(t.hover).child(words.color(t.ink))
    };
    let block = |key, label, name: &'static str, mark: &'static str| {
        button(key, label, text(name).font(style(13.5, 550.0, 18.0))).on_press(move |s: &mut State, tx: &mut Tx| mark_lines(s, mark, tx))
    };
    let bar = row()
        .key("tools")
        .role("toolbar")
        .label("Format")
        .padding(4.0)
        .gap(1.0)
        .items_center()
        .radius(12.0)
        .fill(t.pop)
        .border(1.0, t.line)
        .shadow(8.0, 26.0, t.shade.alpha((t.shade.a * 2.0).min(0.6)))
        .keeps_text_selection()
        .instant_changes()
        .anchored_rect([x, y.max(56.0), w, h], Side::Top, Align::Center, 8.0);
    let looks = looks(s, t.ink, t.hover, t.tint, |_| ());
    let bar = bar.children(looks).child(row().w(1.0).h(18.0).mx(4.0).fill(t.track));
    Some(bar.child(block("heading", "Heading", "Heading", "## ")).child(block("bullets", "Bulleted list", "List", "- ")).child(block(
        "task",
        "Task (Ctrl+L)",
        "Task",
        "- [ ] ",
    )))
}

/// The menu at the caret.
fn slash(s: &State, t: &Theme, cx: &mut Cx<State>) -> Option<El> {
    let at = s.slash?;
    let offered = offered(s);
    let caret = cx.caret(FIELD).filter(|_| !offered.is_empty())?;
    let n = offered.len();
    let wide = if matches!(offered[0], Offer::Date(_)) { 310.0 } else { 220.0 };
    let rows = offered.into_iter().enumerate().map(|(i, offer)| {
        let on = i == at.min(n - 1);
        let line =
            row().key(format!("block-{}", offer.name())).role("option").label(offer.name().to_owned()).w_full().h(32.0).px(10.0).items_center().radius(8.0);
        let line = if on { line.fill(t.tint) } else { line };
        let glyph = match &offer {
            Offer::Block(b) => b.glyph,
            Offer::Date(_) => &theme::CALENDAR,
        };
        line.gap(10.0)
            .cursor(Cursor::Pointer)
            // One row is marked, by the keys or by the pointer.
            .on_pointer_move(move |s: &mut State, _| {
                if s.slash.is_some_and(|at| at != i) {
                    s.slash = Some(i);
                }
            })
            .child(icon(glyph, 18.0).color(t.soft))
            .child(text(offer.name().to_owned()).font(style(14.0, 500.0, 20.0)).color(t.ink).grow(1.0))
            .children(if let Offer::Date(d) = &offer { Some(text(d.text.clone()).font(style(12.5, 400.0, 18.0)).color(t.faint)) } else { None })
            .on_press(move |s: &mut State, tx: &mut Tx| choose(s, &offer, tx))
    });
    let menu = col()
        .key("slash")
        .role("listbox")
        .label("Add")
        .w(wide)
        .padding(6.0)
        .radius(14.0)
        .fill(t.pop)
        .border(1.0, t.line)
        .shadow(12.0, 36.0, t.shade.alpha((t.shade.a * 2.0).min(0.6)))
        .keeps_text_selection()
        .instant_changes()
        .anchored_rect(caret, Side::Bottom, Align::Start, 6.0);
    Some(menu.children(rows))
}

pub fn view(s: &State, t: &Theme, cx: &mut Cx<State>, window: (f32, f32)) -> Vec<El> {
    slash(s, t, cx).or_else(|| table::bar(s, t)).or_else(|| bar(s, t, cx, window)).into_iter().collect()
}

/// Closes the "/" menu. Returns false when none was open.
pub fn close(s: &mut State) -> bool {
    let open = !offered(s).is_empty();
    s.slash = None;
    open
}

/// Collapses a selection. Returns false when there is none.
pub fn deselect(s: &mut State) -> bool {
    let Some(doc) = s.doc.as_mut().filter(|d| d.edit.anchor != d.edit.focus && d.edit.focused) else { return false };
    doc.edit.set_caret(doc.edit.focus);
    true
}
