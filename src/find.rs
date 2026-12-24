//! Finding words in the open note. While it goes on, the line at the bottom is its field.

use crate::palette::{self, font, lead};
use crate::state::State;
use crate::theme::{self, Theme, style};
use crate::{editor, icon_button, table};
use penguin_core::find;
use penguin_core::md::Bytes;
use rune::{El, Key, KeyEvent, TextEdit, TextHighlight, Tx, row, text, text_input};

const FIELD: &str = "find";
const MATCH: &str = "match";
const HINT: &str = "Find in this note";

#[derive(Default)]
pub struct Find {
    query: TextEdit,
    pub matches: Vec<Bytes>,
    at: usize,
    /// Where the caret was: the first match shown is the next one from here.
    from: usize,
}

impl Find {
    /// The match the page is scrolled to.
    pub fn current(&self) -> Option<&Bytes> {
        self.matches.get(self.at)
    }
}

/// Looks again after the note's text or the query changed.
pub fn look(s: &mut State) {
    if let (Some(f), Some(doc)) = (&mut s.find, &s.doc) {
        f.matches = find::all(&doc.edit.text, &f.query.text);
        // Nobody sees the names of pictures.
        let parsed = s.cache.get(&doc.edit.text);
        f.matches.retain(|m| !parsed.images.iter().any(|i| i.0.start < m.end && m.start < i.0.end));
        f.at = f.at.min(f.matches.len().saturating_sub(1));
    }
}

/// Puts the caret behind the current match and brings it on screen.
fn show(s: &mut State, tx: &mut Tx) {
    let Some(found) = s.find.as_ref().and_then(Find::current).cloned() else { return };
    let cell = table::cell_of(s, &found);
    if let Some(doc) = &mut s.doc {
        doc.edit.set_caret(found.end);
        tx.scroll_center_unless_visible_in_instant(editor::VIEWPORT, cell.unwrap_or_else(|| MATCH.into()));
    }
}

fn begin(s: &mut State, words: &str, from: usize) {
    s.slash = None;
    s.find = Some(Find { query: TextEdit::new(words), from, ..Find::default() });
    look(s);
    if let Some(f) = &mut s.find {
        // Past the last one it starts over.
        f.at = f.matches.iter().position(|m| m.start >= from).unwrap_or(0);
    }
}

/// Opens the field, with the selected words in it.
pub fn open(s: &mut State, tx: &mut Tx) {
    let Some(doc) = &s.doc else { return };
    let (a, b) = (doc.edit.anchor.min(doc.edit.focus), doc.edit.anchor.max(doc.edit.focus));
    let chosen = doc.edit.text[a..b].to_owned();
    if !chosen.trim().is_empty() && !chosen.contains('\n') {
        begin(s, &chosen, a);
        show(s, tx);
    } else if s.find.is_none() {
        begin(s, "", a);
    }
    tx.focus(FIELD, false);
    tx.select_all_text(FIELD);
}

/// Goes to the line of the open note that a search in all notes listed. Returns false when the
/// words are only in its name.
pub fn go_to_found(s: &mut State, query: &str, tx: &mut Tx) -> bool {
    let Some(doc) = &s.doc else { return false };
    let source = doc.edit.text.as_str();
    let words = find::words(query);
    let Some(line) = find::line(&penguin_core::md::searched(source), &words) else { return false };
    let from = source.split_inclusive('\n').take(line).map(str::len).sum();
    let here = &source[penguin_core::md::line_at(source, from)];
    // The words as they were typed, or else the first of them that is there.
    let whole = query.trim();
    let one = || words.iter().find(|w| !find::all(here, w).is_empty()).cloned();
    let Some(words) = (!find::all(here, whole).is_empty()).then(|| whole.to_owned()).or_else(one) else { return false };
    begin(s, &words, from);
    show(s, tx);
    true
}

/// To the next match, or the one before.
fn step(s: &mut State, back: bool, tx: &mut Tx) {
    if let Some(f) = s.find.as_mut().filter(|f| !f.matches.is_empty()) {
        let n = f.matches.len();
        f.at = (f.at + if back { n - 1 } else { 1 }) % n;
        f.from = f.matches[f.at].start;
        show(s, tx);
    }
}

/// A press on one of the arrows. The keyboard stays in the field.
fn press(s: &mut State, back: bool, tx: &mut Tx) {
    step(s, back, tx);
    tx.focus(FIELD, false);
}

/// Returns false when nothing was being looked for.
pub fn close(s: &mut State, tx: &mut Tx) -> bool {
    let open = s.find.take().is_some();
    if open {
        tx.focus(editor::FIELD, false);
    }
    open
}

fn typed(s: &mut State, tx: &mut Tx) {
    if let Some((words, from)) = s.find.as_ref().map(|f| (f.query.text.clone(), f.from)) {
        look(s);
        if let Some(f) = s.find.as_mut().filter(|_| !words.is_empty()) {
            f.at = f.matches.iter().position(|m| m.start >= from).unwrap_or(0);
            show(s, tx);
        }
    }
}

fn on_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    match key.key {
        Key::Enter => step(s, key.mods.shift, tx),
        Key::Down => step(s, false, tx),
        Key::Up => step(s, true, tx),
        _ => return false,
    }
    true
}

/// The marks over the matches in `near`, the part of the note around the screen.
pub fn marks(f: &Find, near: &Bytes, t: &Theme) -> Vec<TextHighlight> {
    let mark = |(i, m): (usize, &Bytes)| {
        if i == f.at {
            Some(TextHighlight::new(m.clone(), t.fill).color(t.on_fill).key(MATCH))
        } else {
            (m.start < near.end && near.start < m.end).then(|| TextHighlight::new(m.clone(), t.tint))
        }
    };
    f.matches.iter().enumerate().filter_map(mark).collect()
}

/// The field, in the place of the line.
pub fn view(s: &State, t: &Theme, room: f32, narrow: bool) -> Option<El> {
    let f = s.find.as_ref().filter(|_| s.doc.is_some())?;
    let input = text_input(&f.query, font())
        .key(FIELD)
        .label(HINT)
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(t.ink)
        .caret(t.accent, t.accent.alpha(0.22))
        .placeholder(HINT, t.faint)
        .on_edit(|s: &mut State| &mut s.find.as_mut().expect("the field is drawn only while finding").query)
        .on_input_change(typed)
        .on_input_key(on_key);
    let count = match f.matches.len() {
        _ if f.query.text.is_empty() => String::new(),
        0 => "Not found".into(),
        n => format!("{} of {n}", f.at + 1),
    };
    let button = |key, label, glyph| icon_button(t, key, label, glyph).size(30.0, 30.0);
    let inside = row()
        .key("line")
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .items_center()
        .child(lead(&theme::SEARCH, 2.9).color(t.accent))
        .child(input.pl(6.0))
        .child(text(count).font(style(12.5, 450.0, 18.0)).color(t.faint).px(6.0))
        .child(button("find-back", "Previous (Shift+Enter)", &theme::UP).on_press(|s: &mut State, tx: &mut Tx| press(s, true, tx)))
        .child(button("find-next", "Next (Enter)", &theme::DOWN).on_press(|s: &mut State, tx: &mut Tx| press(s, false, tx)))
        .child(button("find-close", "Close (Esc)", &theme::CLOSE).on_press(|s: &mut State, tx: &mut Tx| _ = close(s, tx)));
    Some(palette::raised(t, room, narrow, palette::way_back(s, t).into_iter().chain([inside]).collect()))
}
