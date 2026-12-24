//! The line at the bottom of every screen. Opened, it goes to any note or place, and does what
//! the app can do.

use crate::list::{Written, marks, place_name};
use crate::state::{Filter, Screen, State};
use crate::theme::{self, Theme, style};
use crate::today;
use jiff::ZonedDateTime;
use penguin_core::find;
use penguin_core::library::folder_name;
use rune::{Align, Cursor, El, Icon, Key, KeyEvent, ScrollSpec, Side, TextEdit, TextStyle, Tx, col, el, icon, row, text, text_input};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The height of the field the line is drawn as, and of the room for it at the bottom of the window.
const HIGH: f32 = 46.0;
pub const LINE: f32 = 6.0 + HIGH + LOW;
/// Its corners, the same open and closed.
const CORNER: f32 = 16.0;
/// The width of what is written in it, as wide as a note.
pub const WIDTH: f32 = 640.0;
const FIELD: &str = "go";
/// Between the card and what is in it, and between a row's ends and its words.
const EDGE: (f32, f32) = (6.0, 12.0);
const ROW: f32 = 38.0;
/// How far above the window's edge the field ends, open or closed.
const LOW: f32 = 12.0;
/// The narrowest field with buttons beside its words.
const BUTTONS: f32 = 560.0;
const HINT: &str = "Search notes or do anything";
const MOVE_HINT: &str = "Move to which folder? A new name makes one";
/// The most notes offered at once.
const NOTES: usize = 6;
/// The most offered before anything is typed.
const RECENT: usize = 4;
/// The most of them offered for letters in the middle of their names, when others hold the words.
const WEAK: usize = 3;

#[derive(Clone, PartialEq, Debug)]
pub enum Go {
    Note(PathBuf),
    /// A note, at the words looked for in it.
    Found(PathBuf, String),
    /// Every note holding these words.
    Search(String),
    /// Writes a new note that starts with these words.
    New(String),
    Today,
    Browse(Filter),
    Settings,
    /// Dark, or light.
    Look(bool),
    /// Looks for words in the open note.
    Find,
    /// The note named after today.
    Day,
    Pin,
    Duplicate,
    ShowInFiles,
    /// Asks for a folder, and moves the open note there.
    Move,
    MoveTo(String),
    NewFolder,
    /// Another workspace, or a folder to choose as one.
    Workspace(PathBuf),
    AddWorkspace,
    History,
    Trash,
}

/// What the offers are listed under, in this order among equals.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Kind {
    Note,
    Place,
    Action,
    /// A new note with the words typed. It is always the last.
    New,
}

impl Go {
    fn kind(&self) -> Kind {
        match self {
            Go::Note(_) | Go::Found(..) | Go::Search(_) => Kind::Note,
            Go::Browse(Filter::Folder(_) | Filter::Tag(_)) | Go::MoveTo(_) => Kind::Place,
            Go::New(words) if !words.is_empty() => Kind::New,
            _ => Kind::Action,
        }
    }

    fn glyph(&self) -> &'static Icon {
        match self {
            Go::Note(_) | Go::Found(..) => &theme::NOTE,
            Go::Search(_) | Go::Find => &theme::SEARCH,
            Go::New(_) => &theme::NEW,
            Go::Today => &theme::HOME,
            Go::Browse(Filter::Folder(_)) | Go::Move | Go::MoveTo(_) => &theme::FOLDER,
            Go::Browse(Filter::Tag(_)) => &theme::HASH,
            Go::Browse(Filter::Tasks) => &theme::TASKS,
            Go::Browse(Filter::Calendar) => &theme::CALENDAR,
            Go::Browse(Filter::Trash) | Go::Trash => &theme::TRASH,
            Go::Browse(Filter::All) => &theme::BULLETS,
            Go::Settings => &theme::GEAR,
            Go::Look(true) => &theme::MOON,
            Go::Look(false) => &theme::SUN,
            Go::Day => &theme::CALENDAR,
            Go::Pin => &theme::PIN,
            Go::Duplicate => &theme::COPY,
            Go::ShowInFiles => &theme::OUT,
            Go::NewFolder => &theme::NEW_FOLDER,
            Go::Workspace(_) => &theme::SHELF,
            Go::AddWorkspace => &theme::PLUS,
            Go::History => &theme::CLOCK,
        }
    }
}

pub struct Item {
    pub go: Go,
    label: String,
    /// What a found note says where the words are.
    line: String,
    pub hint: String,
}

#[derive(Default)]
pub struct Palette {
    query: TextEdit,
    at: usize,
    pub items: Vec<Item>,
    /// It asks for a folder to move the open note to.
    moving: bool,
}

impl Palette {
    /// Where the actions start that are buttons in a row, before anything is typed.
    fn buttons(&self) -> usize {
        let none = self.moving || !self.query.text.is_empty();
        self.items.iter().position(|i| !none && i.go.kind() == Kind::Action).unwrap_or(self.items.len())
    }

    #[cfg(test)]
    pub fn at(&self) -> usize {
        self.at
    }
}

/// How well `query` names `text`: lower is better, and `None` when it does not. The words of the
/// query may come in any order.
pub fn rank(text: &str, query: &str) -> Option<u8> {
    let (text, query) = (text.to_lowercase(), query.trim().to_lowercase());
    let begins = |word: &str| text.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(word));
    if text.starts_with(&query) {
        Some(0)
    } else if query.split_whitespace().all(begins) {
        Some(1)
    } else {
        query.split_whitespace().all(|w| text.contains(w)).then_some(2)
    }
}

/// How well `query` names a note, by its title or by what it is called now.
pub fn named(title: &str, query: &str) -> Option<u8> {
    let now = today::name_now(title);
    rank(title, query).into_iter().chain((now != title).then(|| rank(&now, query)).flatten()).min()
}

/// What is offered for `query`, the best first.
fn items(s: &State, query: &str) -> Vec<Item> {
    let query = query.trim();
    let open = s.doc.as_ref().map(|d| d.file.path.as_path());
    let live = || s.library.notes.iter().filter(|n| !n.deleted);
    let note = |n: &penguin_core::library::Note| Item {
        go: Go::Note(n.path.clone()),
        label: today::name_now(&n.title),
        line: String::new(),
        hint: if open == Some(&n.path) { "open now".into() } else { n.folder.replace('/', " / ") },
    };
    let mut actions = Vec::new();
    // A label, more words that find it, and its keys.
    let mut action =
        |go, label: &str, more: &'static str, keys: &str| actions.push((Item { go, label: label.into(), line: String::new(), hint: crate::keyed(keys) }, more));
    if s.screen() != Screen::Today {
        action(Go::Today, "Today", "home start", "");
    }
    let page = s.screen() == Screen::Page;
    if page {
        action(Go::Find, "Find in this note", "search words text", "Ctrl F");
    }
    action(Go::Browse(Filter::All), "All notes", "list browse library search", if page { "Ctrl Shift F" } else { "Ctrl F" });
    action(Go::New(String::new()), "New note", "create add write", "Ctrl N");
    action(Go::Day, "Today's note", "daily journal diary date", "Ctrl D");
    if let Some(doc) = s.doc.as_ref().filter(|d| !d.deleted) {
        action(Go::Pin, if s.library.is_pinned(&doc.file.path) { "Unpin" } else { "Pin to the top" }, "favourite star keep", "");
        action(Go::Move, "Move to a folder", "organise put", "");
        action(Go::Duplicate, "Duplicate", "copy", "");
        action(Go::ShowInFiles, crate::SHOW, "reveal open folder path", "");
        action(Go::History, "Version history", "earlier versions restore undo", "");
        action(Go::Trash, "Delete note", "remove trash bin", "");
    }
    action(Go::Settings, "Settings", "preferences options text size colour accent backup folder", "Ctrl ,");
    if query.is_empty() {
        // What each screen is most often left for. All the rest is found by typing.
        let likely = match s.screen() {
            Screen::Today => [Go::New(String::new()), Go::Day, Go::Browse(Filter::All), Go::Settings],
            Screen::Browse => [Go::Today, Go::New(String::new()), Go::Day, Go::Settings],
            Screen::Page => [Go::Find, Go::New(String::new()), Go::Day, Go::Browse(Filter::All)],
        };
        let mut offered: Vec<Item> = live().filter(|n| open != Some(&n.path)).take(RECENT).map(note).collect();
        offered.extend(likely.iter().filter_map(|go| actions.iter().position(|a| a.0.go == *go).map(|i| actions.swap_remove(i).0)));
        day_once(s, &mut offered);
        tell_apart(s, &mut offered);
        return offered;
    }
    action(Go::Browse(Filter::Tasks), "Tasks", "to do todo open checklist", "");
    action(Go::Browse(Filter::Calendar), "Calendar", "month week date day schedule due reminders", "");
    action(Go::Browse(Filter::Trash), "Trash", "bin recently deleted restore", "");
    action(Go::NewFolder, "New folder", "create add subfolder", "");
    let root = &s.library.root;
    for path in s.config.recent().into_iter().filter(|p| p != root) {
        let label = format!("Open the workspace {}", workspace(&path));
        action(Go::Workspace(path), &label, "switch library", "");
    }
    action(Go::AddWorkspace, "Add a workspace", "switch library folder open", "");
    action(Go::Look(true), "Dark theme", "look night", "");
    action(Go::Look(false), "Light theme", "look day", "");

    let mut found: Vec<(u8, Item)> = live().filter_map(|n| Some((named(&n.title, query)?, note(n)))).collect();
    // The order they had, newest first, among equals.
    found.sort_by_key(|f| f.0);
    found.truncate(NOTES);
    let places = s.library.folders.iter().cloned().map(Filter::Folder).chain(s.library.tags().into_iter().map(Filter::Tag));
    let places = places.filter_map(|p| {
        let label = place_name(&p);
        let hint = match &p {
            Filter::Folder(f) => f.rsplit_once('/').map_or("folder".into(), |(above, _)| format!("folder in {}", above.replace('/', " / "))),
            _ => "tag".into(),
        };
        Some((rank(label.trim_start_matches('#'), query.trim_start_matches('#'))?, Item { go: Go::Browse(p), label, line: String::new(), hint }))
    });
    let actions = actions.into_iter().filter_map(|(item, more)| {
        // By its other words only from the third letter: one letter would bring everything.
        let other = || more.split(' ').any(|w| query.len() > 2 && w.starts_with(&query.to_lowercase())).then_some(1);
        Some((rank(&item.label, query).filter(|&r| r < 2).or_else(other)?, item))
    });
    found.extend(places.take(4));
    found.extend(actions);
    found.sort_by_key(|f| f.0);
    // Then notes that only hold the words, first those where words start with them.
    let holding: Vec<_> = s.library.search(query).into_iter().filter(|f| !f.note.deleted).collect();
    // With those only called so, which the list of all notes has too.
    let called = live().filter(|n| named(&n.title, query).is_some_and(|r| r < 2) && !holding.iter().any(|f| f.note.path == n.path));
    let all = holding.len() + called.count();
    let mut inside: Vec<_> = holding.into_iter().filter(|f| named(&f.note.title, query).is_none()).collect();
    inside.sort_by_key(|f| rank(&f.line, query).is_none_or(|r| r > 1));
    if !inside.is_empty() {
        let mut weak = 0;
        found.retain(|(r, item)| {
            weak += usize::from(*r > 1 && matches!(item.go, Go::Note(_)));
            *r < 2 || weak <= WEAK || !matches!(item.go, Go::Note(_))
        });
    }
    let named = found.iter().filter(|f| matches!(f.1.go, Go::Note(_))).count();
    let inside: Vec<_> =
        inside.into_iter().take(NOTES).map(|f| (3, Item { go: Go::Found(f.note.path.clone(), query.to_owned()), line: f.line, ..note(f.note) })).collect();
    let more = all > named + inside.len();
    found.extend(inside);
    if more {
        found.push((3, Item { go: Go::Search(query.to_owned()), label: format!("All {all} notes with “{query}”"), line: String::new(), hint: String::new() }));
    }
    let mut found = by_kind(found);
    day_once(s, &mut found);
    tell_apart(s, &mut found);
    found.push(Item { go: Go::New(query.to_owned()), label: format!("New note “{query}”"), line: String::new(), hint: String::new() });
    found
}

/// Puts offers of a kind together, first the kind that has the best one.
fn by_kind(mut found: Vec<(u8, Item)>) -> Vec<Item> {
    let mut best: HashMap<Kind, u8> = HashMap::new();
    for (rank, item) in &found {
        let b = best.entry(item.go.kind()).or_insert(*rank);
        *b = (*b).min(*rank);
    }
    found.sort_by_key(|(_, item)| (best[&item.go.kind()], item.go.kind()));
    found.into_iter().map(|f| f.1).collect()
}

/// Today's note is offered once: as the note when it is listed, with the keys of the action.
fn day_once(s: &State, items: &mut Vec<Item>) {
    let day = Go::Note(s.library.root.join(format!("{}.md", today::day())));
    let Some(note) = items.iter().position(|i| i.go == day) else { return };
    if let Some(action) = items.iter().position(|i| i.go == Go::Day) {
        items[note].hint = std::mem::take(&mut items[action].hint);
        items.remove(action);
    }
}

/// Notes of the same name also say how they go on, and when they were written.
fn tell_apart(s: &State, items: &mut [Item]) {
    let mut named: HashMap<String, usize> = HashMap::new();
    items.iter().for_each(|i| *named.entry(i.label.clone()).or_default() += 1);
    for item in items.iter_mut().filter(|i| named[&i.label] > 1) {
        if let Some(n) = if let Go::Note(path) | Go::Found(path, _) = &item.go { s.library.find(path) } else { None } {
            if item.line.is_empty() {
                item.line = n.preview.clone();
            }
            let when = Written::new(n.modified, &ZonedDateTime::now()).map_or(String::new(), |w| w.full());
            item.hint = if item.hint.is_empty() { when } else { format!("{}, {when}", item.hint) };
        }
    }
}

/// What a workspace is called: the name of its folder.
pub fn workspace(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// The folders the note can be moved to.
fn folders(s: &State, query: &str) -> Vec<Item> {
    let path = s.doc.as_ref().map(|d| &d.file.path).or(s.on.as_ref());
    let here = path.and_then(|p| s.library.find(p)).map_or("", |n| n.folder.as_str());
    let item = |folder: &str, label: String| Item { go: Go::MoveTo(folder.to_owned()), label, line: String::new(), hint: String::new() };
    let others = s.library.folders.iter().filter(|f| *f != here).filter_map(|f| Some((rank(f, query)?, item(f, f.replace('/', " / ")))));
    let mut found: Vec<(u8, Item)> = others.collect();
    found.sort_by_key(|f| f.0);
    let mut found: Vec<Item> = found.into_iter().map(|f| f.1).collect();
    if query.trim().is_empty() {
        if !here.is_empty() {
            found.insert(0, item("", "Out of its folder".into()));
        }
    } else if let Some(name) =
        folder_name(query).map(|name| s.library.spelled(&name)).filter(|name| !s.library.folders.iter().any(|f| f.to_lowercase() == name.to_lowercase()))
    {
        found.push(item(&name, format!("New folder “{name}”")));
    }
    found
}

/// Asks for the folder to move the open note to.
pub fn ask_folder(s: &mut State) {
    s.menu = None;
    s.palette = Some(Palette { items: folders(s, ""), moving: true, ..Palette::default() });
}

pub fn toggle(s: &mut State) {
    if s.palette.is_none() && s.doc.is_some() && !s.save() {
        // What was typed is only in the editor, and the reason is shown there.
        return;
    }
    s.palette = if s.palette.is_some() { None } else { Some(Palette { items: items(s, ""), ..Palette::default() }) };
    s.menu = None;
    s.slash = None;
}

fn searched(s: &mut State) {
    let Some((query, moving)) = s.palette.as_ref().map(|p| (p.query.text.clone(), p.moving)) else { return };
    let items = if moving { folders(s, &query) } else { items(s, &query) };
    if let Some(p) = &mut s.palette {
        (p.items, p.at) = (items, 0);
    }
}

fn run(s: &mut State, at: usize, tx: &mut Tx) {
    if let Some(go) = s.palette.take().and_then(|mut p| (at < p.items.len()).then(|| p.items.swap_remove(at).go)) {
        carry_out(s, go, tx);
    }
}

/// Changes to the dark or the light theme, all at once.
pub fn look(s: &mut State, dark: bool, tx: &mut Tx) {
    tx.instant();
    s.config.set_dark(Some(dark));
    s.keep_settings();
}

fn carry_out(s: &mut State, go: Go, tx: &mut Tx) {
    match go {
        Go::Note(path) => s.open_to_write(&path, tx),
        Go::Found(path, words) => s.open_found(&path, &words, tx),
        Go::Search(words) => s.go_search(&words, tx),
        Go::New(words) => s.create_with(&words, tx),
        Go::Today => s.go_today(tx),
        Go::Browse(filter) => s.go_browse(filter, tx),
        Go::Settings => s.show_settings(),
        Go::Look(dark) => look(s, dark, tx),
        Go::Find => crate::find::open(s, tx),
        Go::Day => s.open_day(tx),
        Go::Pin => s.toggle_pin(),
        Go::Duplicate => s.duplicate(tx),
        Go::ShowInFiles => s.show_in_files(tx),
        Go::Move => ask_folder(s),
        Go::MoveTo(folder) => s.move_to(&folder, tx),
        Go::NewFolder => s.ask_folder_name("", None),
        Go::Workspace(path) => s.switch_to(&path, tx),
        Go::AddWorkspace => s.choose_library(tx),
        Go::History => s.show_history(),
        Go::Trash => {
            s.trash();
            s.place(tx);
        }
    }
}

fn on_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(p) = &mut s.palette else { return false };
    let n = p.items.len().max(1);
    let first = p.buttons();
    let inside = p.at >= first && p.at < n;
    match key.key {
        // The buttons are beside each other, and one step from the notes over them.
        Key::Left if inside => p.at = p.at.saturating_sub(1).max(first),
        Key::Right if inside => p.at = (p.at + 1).min(n - 1),
        Key::Down if inside => p.at = 0,
        Key::Up if inside => p.at = first.saturating_sub(1),
        Key::Up if p.at == 0 && first < n => p.at = first,
        Key::Tab if key.mods.shift => p.at = (p.at + n - 1) % n,
        Key::Down | Key::Tab => p.at = (p.at + 1) % n,
        Key::Up => p.at = (p.at + n - 1) % n,
        Key::Enter => {
            let at = p.at;
            run(s, at, tx);
            return true;
        }
        _ => return false,
    }
    if p.at == 0 {
        // With the heading above it.
        tx.scroll_to_instant("go-list", 0.0, 0.0);
    }
    tx.scroll_into_view(format!("go-{}", p.at));
    true
}

fn keys(t: &Theme, words: &'static str) -> El {
    row().h(22.0).px(7.0).center().radius(6.0).border(1.0, t.line).child(text(crate::keyed(words)).font(style(11.5, 500.0, 16.0)).color(t.faint))
}

/// What is written in the line, open or closed.
pub fn font() -> TextStyle {
    style(14.5, 450.0, 22.0)
}

/// The icon before it. Its drawing, `inset` from the icon's own edge, starts where a note's words do.
pub fn lead(glyph: &'static Icon, inset: f32) -> El {
    icon(glyph, 17.0).ml(-inset).mr(inset - 4.0)
}

/// How wide the field is, open or closed, in a part of the window `room` wide. What is written in
/// it starts where a note's words do.
fn across(room: f32, narrow: bool) -> f32 {
    (room - if narrow { 48.0 } else { 88.0 }).min(WIDTH) + 2.0 * (EDGE.0 + EDGE.1)
}

/// The raised field at the bottom of the window, with what is in it.
pub fn raised(t: &Theme, room: f32, narrow: bool, inside: Vec<El>) -> El {
    let field = row()
        .key("field")
        .w(across(room, narrow))
        .h(HIGH)
        .pl(EDGE.0 + EDGE.1)
        .pr(EDGE.1)
        .gap(6.0)
        .items_center()
        .radius(CORNER)
        .fill(t.pop)
        .border(1.0, t.rim)
        .shadow(3.0, 14.0, t.shade)
        .children(inside);
    row().w_full().h(LINE).pt(LINE - HIGH - LOW).justify_center().items_start().child(field)
}

/// A small button in the field or over it.
fn small(t: &Theme, key: String, name: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .h(30.0)
        .pl(8.0)
        .pr(10.0)
        .gap(6.0)
        .items_center()
        .radius(8.0)
        .fill(t.hover)
        .cursor(Cursor::Pointer)
        .hover(t.track)
}

/// One whose icon says enough.
fn sign(t: &Theme, key: &'static str, name: &str, glyph: &'static Icon) -> El {
    small(t, key.into(), name).w(34.0).px(0.0).center().child(icon(glyph, 18.0).color(t.soft))
}

/// In a note, the way back at the start of the field, near the words.
pub fn way_back(s: &State, t: &Theme) -> Option<El> {
    s.doc.as_ref()?;
    let to = s.behind();
    let way = sign(t, "back", &format!("Back to {to}"), &theme::BACK).help(format!("Back to {to} (Esc)")).ml(-8.0).mr(5.0);
    Some(way.on_press(|s: &mut State, tx: &mut Tx| {
        s.palette = None;
        s.back(tx);
    }))
}

/// What the closed line offers beside its words on this screen, each with what it says when pointed
/// at. In a note it offers nothing: that screen is for writing.
fn quick(s: &State) -> Vec<(&'static str, &'static str, &'static str, Go)> {
    match s.screen() {
        Screen::Today => vec![("quick-new", "New note", "New note (Ctrl+N)", Go::New(String::new()))],
        // A new note is offered over the list.
        Screen::Browse => vec![("quick-day", "Today's note", "Today's note (Ctrl+D)", Go::Day)],
        Screen::Page => Vec::new(),
    }
}

/// The closed line.
pub fn line(s: &State, t: &Theme, room: f32, narrow: bool) -> El {
    let ask = row()
        .key("line")
        .role("button")
        .label(HINT)
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h(32.0)
        .gap(10.0)
        .items_center()
        .cursor(Cursor::Pointer)
        .focus_ring(2.0, 3.0, t.edge)
        .focus_ring_radius(9.0)
        .child(lead(&theme::SEARCH, 2.9).color(t.accent))
        .child(text(HINT).font(font()).color(t.soft).truncate().grow(1.0))
        .on_press(toggle);
    let offered = if across(room, narrow) < BUTTONS { Vec::new() } else { quick(s) };
    let buttons = offered.into_iter().map(|(key, name, help, go)| {
        // Every app has this one; a day's note needs its name.
        let button = if matches!(go, Go::New(_)) {
            sign(t, key, name, go.glyph())
        } else {
            let words = text(name).font(style(13.0, 550.0, 18.0)).color(t.soft);
            small(t, key.into(), name).child(icon(go.glyph(), 16.0).color(t.soft)).child(words)
        };
        button.help(crate::keyed(help)).on_press(move |s: &mut State, tx: &mut Tx| carry_out(s, go.clone(), tx))
    });
    let open = row().pl(4.0).h(32.0).items_center().cursor(Cursor::Pointer).child(keys(t, "Ctrl K")).on_press(toggle);
    raised(t, room, narrow, way_back(s, t).into_iter().chain([ask]).chain(buttons).chain([open]).collect())
}

/// The open line, with what it offers above it, in the part of the window the closed one is in.
pub fn view(s: &State, t: &Theme, room: (f32, f32), narrow: bool) -> Option<El> {
    let p = s.palette.as_ref()?;
    let words = find::words(&p.query.text);
    let ask = if p.moving { MOVE_HINT } else { HINT };
    let head = |i: usize| {
        let kind = p.items[i].go.kind();
        if p.moving || i > 0 && p.items[i - 1].go.kind() == kind {
            return None;
        }
        let name = match kind {
            Kind::Note if p.query.text.trim().is_empty() => "Recent notes",
            Kind::Note => "Notes",
            Kind::Place => "Folders and tags",
            Kind::Action => "Actions",
            Kind::New if i == 0 => return None,
            Kind::New => return Some(el().w_full().px(EDGE.1).py(5.0).child(el().w_full().h(1.0).fill(t.line))),
        };
        let name = text(name).font(style(12.0, 600.0, 16.0)).color(t.faint);
        Some(row().w_full().h(if i == 0 { 26.0 } else { 34.0 }).px(EDGE.1).pb(4.0).items_end().child(name))
    };
    let first = p.buttons();
    let rows = p.items.iter().enumerate().take(first).flat_map(|(i, item)| {
        let on = i == p.at;
        let label = text(item.label.clone()).font(style(14.5, 550.0, 20.0)).color(t.ink);
        let label = if item.line.is_empty() { crate::from_left(label).grow(1.0) } else { label.truncate().max_w(WIDTH * 0.4) };
        let said = (!item.line.is_empty()).then(|| {
            let said = text(item.line.clone()).font(style(13.0, 400.0, 18.0)).color(t.soft).truncate().grow(1.0).min_w(0.0);
            said.text_highlights(marks(t, &item.line, &words, 0))
        });
        let hint = if on && item.hint.is_empty() { "Enter".into() } else { item.hint.clone() };
        let line = row()
            .key(format!("go-{i}"))
            .role("option")
            .label(item.label.clone())
            .w_full()
            .h(ROW)
            .px(EDGE.1)
            .gap(12.0)
            .items_center()
            .radius(10.0)
            .cursor(Cursor::Pointer);
        let line = if on { line.fill(t.tint) } else { line };
        // One row is marked, by the keys or by the pointer.
        let line = line.on_pointer_move(move |s: &mut State, _| {
            if let Some(p) = &mut s.palette {
                p.at = i;
            }
        });
        let lead = icon(item.go.glyph(), 18.0).color(if item.go.kind() == Kind::Place { t.accent } else { t.soft });
        let hint = text(hint).font(style(12.5, 400.0, 18.0)).color(t.faint).truncate();
        // There is room for "Enter" in every row, so choosing one moves nothing in it.
        let line = line.child(lead).child(label).children(said).child(row().min_w(36.0).justify_end().child(hint));
        head(i).into_iter().chain([line.on_press(move |s: &mut State, tx: &mut Tx| run(s, i, tx))])
    });
    let buttons = p.items.iter().enumerate().skip(first).map(|(i, item)| {
        let on = i == p.at;
        let ink = if on { t.ink } else { t.soft };
        let button = small(t, format!("go-{i}"), &item.label).h(32.0).radius(9.0);
        let button = if on { button.fill(t.tint).hover(t.tint) } else { button };
        let keys = (!item.hint.is_empty()).then(|| crate::keyed(&format!("{} ({})", item.label, item.hint.replace(' ', "+"))));
        let button = if let Some(keys) = keys { button.help(keys) } else { button };
        let button = button.on_pointer_move(move |s: &mut State, _| {
            if let Some(p) = &mut s.palette {
                p.at = i;
            }
        });
        let words = text(item.label.clone()).font(style(13.0, 550.0, 18.0)).color(ink);
        button.child(icon(item.go.glyph(), 16.0).color(ink)).child(words).on_press(move |s: &mut State, tx: &mut Tx| run(s, i, tx))
    });
    let buttons = (first < p.items.len()).then(|| row().key("go-buttons").w_full().px(EDGE.1).pt(4.0).pb(6.0).gap(6.0).flex_wrap().children(buttons));
    let input = text_input(&p.query, font())
        .key(FIELD)
        .label(ask)
        .single_line()
        .autofocus()
        .grow(1.0)
        .min_w(0.0)
        .color(t.ink)
        .caret(t.accent, t.accent.alpha(0.22))
        .placeholder(ask, t.faint)
        .on_edit(|s: &mut State| &mut s.palette.as_mut().expect("the field is drawn only while the line is open").query)
        .on_input_change(|s: &mut State, _: &mut Tx| searched(s))
        .on_input_key(on_key);
    let ask_row = row().grow(1.0).min_w(0.0).gap(10.0).items_center().child(lead(&theme::SEARCH, 2.9).color(t.accent)).child(input);
    let field = row().w_full().h(HIGH).px(EDGE.1).gap(6.0).items_center().children(way_back(s, t)).child(ask_row).child(keys(t, "Esc"));
    let list = col().key("go-list").role("listbox").w_full().max_h((room.1 - 150.0).min(ROW * 11.5)).scroll(ScrollSpec { stick_bottom: false }).children(rows);
    let card = col()
        .key("palette")
        .role("dialog")
        .label(ask)
        .w(across(room.0, narrow))
        .px(EDGE.0)
        .pt(EDGE.0)
        .gap(6.0)
        .radius(CORNER)
        .fill(t.pop)
        .border(1.0, t.rim)
        .shadow(16.0, 56.0, t.shade.alpha((t.shade.a * 2.0).min(0.6)))
        .instant_changes()
        // Its field is where the closed line was.
        .anchored("field", Side::Top, Align::Center, -HIGH)
        .anchored_margin(4.0)
        .modal(true, |s: &mut State| s.palette = None)
        .child(list)
        .children(buttons)
        .child(el().w_full().h(1.0).fill(t.line))
        .child(field);
    Some(card)
}
