//! Every note: where the user is, the search box, and the notes there grouped by day.

use crate::palette::WIDTH;
use crate::state::{Dialog, Filter, Menu, State};
use crate::theme::{self, Theme, style};
use crate::{FADE, SEARCH, calendar, from_left, icon_button, notice, side, tasks, today, update, window_buttons, word_button};
use jiff::ZonedDateTime;
use penguin_core::find;
use penguin_core::library::Note;
use rune::{Cursor, El, GrowthSpec, Key, KeyEvent, PointerPress, ScrollPos, ScrollSpec, TextHighlight, Tx, col, el, icon, row, text, text_input};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

pub const HEAD: f32 = 36.0;
const NOTE: f32 = 58.0;
const GAP: f32 = 2.0;

/// When a note was written, by the calendar rather than by hours passed.
pub struct Written {
    then: ZonedDateTime,
    days: i64,
    this_year: bool,
}

impl Written {
    pub fn new(time: SystemTime, now: &ZonedDateTime) -> Option<Written> {
        let then = ZonedDateTime::try_from(time).ok()?.with_time_zone(now.time_zone().clone());
        let days = now.date().duration_since(then.date()).as_hours() / 24;
        let this_year = then.date().year() == now.date().year();
        Some(Written { then, days, this_year })
    }

    /// The heading a note is listed under.
    pub fn group(&self) -> String {
        match self.days {
            ..=0 => "Today".into(),
            1 => "Yesterday".into(),
            2..=6 => "Last 7 days".into(),
            _ => self.then.strftime(if self.this_year { "%B" } else { "%Y" }).to_string(),
        }
    }

    /// What the heading leaves unsaid.
    pub fn short(&self) -> String {
        let form = match self.days {
            ..=1 => "%-I:%M %p",
            2..=6 => "%A",
            _ => "%-d %b",
        };
        self.then.strftime(form).to_string()
    }

    pub fn full(&self) -> String {
        let form = match self.days {
            ..=0 => "Today %-I:%M %p",
            1 => "Yesterday %-I:%M %p",
            2..=6 => "%A %-I:%M %p",
            _ if self.this_year => "%-d %B, %-I:%M %p",
            _ => "%-d %B %Y, %-I:%M %p",
        };
        self.then.strftime(form).to_string()
    }
}

enum Item {
    Head(String),
    /// Its place in the library, its file, and when it was written.
    Note(usize, PathBuf, String),
}

pub fn place_name(filter: &Filter) -> String {
    match filter {
        Filter::All => "All notes".into(),
        Filter::Tasks => "Tasks".into(),
        Filter::Calendar => "Calendar".into(),
        Filter::Trash => "Trash".into(),
        Filter::Folder(f) => f.rsplit('/').next().unwrap_or(f).into(),
        Filter::Tag(tag) => format!("#{tag}"),
    }
}

/// Marks over the words looked for in `text`, which is drawn after `before` more bytes.
pub fn marks(t: &Theme, text: &str, words: &[String], before: usize) -> Vec<TextHighlight> {
    find::any(text, words).into_iter().map(|r| TextHighlight::new(r.start + before..r.end + before, t.tint)).collect()
}

fn note_key(path: &Path) -> String {
    format!("note:{}", path.display())
}

fn note_row(s: &State, t: &Theme, n: &Note, stamp: &str) -> El {
    let line = s.found.as_ref().and_then(|f| f.get(&n.path)).filter(|line| !line.is_empty());
    let preview = line.map_or(n.preview.as_str(), String::as_str);
    let preview = if preview.is_empty() { "No more text" } else { preview };
    let words = if s.found.is_some() { find::words(&s.query.text) } else { Vec::new() };
    let lead = format!("{stamp}\u{2002}");
    let found = marks(t, preview, &words, lead.len());
    let title = today::name_now(&n.title);
    let (path, here, gone, bin) = (n.path.clone(), n.path.clone(), n.path.clone(), n.path.clone());
    let delete = |s: &mut State, path: &Path, tx: &mut Tx| {
        s.on = Some(path.to_owned());
        s.trash();
        s.place(tx);
    };
    let item = row()
        .key(note_key(&n.path))
        .role("button")
        .label(title.clone())
        .focusable(true)
        .w_full()
        .h(NOTE)
        // Rune draws none in a list by itself.
        .focus_ring(2.0, -2.0, t.edge)
        .pl(12.0)
        .pr(8.0)
        .gap(8.0)
        .items_center()
        .radius(10.0)
        .hover_group()
        .cursor(Cursor::Pointer)
        .hover(t.hover);
    // Which of two versions with one name this is.
    let copy = s.library.is_local_copy(&n.path).then(|| {
        let words = text("Local copy").font(style(11.5, 600.0, 16.0)).color(t.accent);
        let badge = row().key("copy").h(18.0).px(6.0).items_center().radius(6.0).fill(t.tint).child(words);
        badge.help("What you wrote here while this note was changed elsewhere. The other version has the same name")
    });
    let named = from_left(text(title.as_str()).font(style(15.0, 600.0, 21.0)).color(t.ink).text_highlights(marks(t, &title, &words, 0)));
    let said = col().grow(1.0).min_w(0.0).gap(1.0);
    let said = said
        .child(row().w_full().gap(8.0).items_center().child(named).children(copy))
        .child(text(lead + preview).font(style(13.0, 400.0, 18.0)).color(t.soft).truncate().text_highlights(found));
    let small = |key: &'static str, label: &'static str, glyph: &'static rune::Icon, ink: rune::Color| {
        let button = row().key(key).role("button").label(label).help(label).size(30.0, 30.0).center().radius(8.0).cursor(Cursor::Pointer);
        button.child(icon(glyph, 18.0).color(ink))
    };
    let buttons = if n.deleted {
        // Always seen: to bring a note back is what the Trash is for.
        let purge = bin.clone();
        let back = small("put-back", "Restore", &theme::RESTORE, t.soft).hover(t.track).on_press(move |s: &mut State| {
            s.on = Some(bin.clone());
            s.put_back();
        });
        let purge = small("purge-row", "Delete for good", &theme::TRASH, t.soft).hover(t.danger.alpha(0.12)).on_press(move |s: &mut State| {
            s.on = Some(purge.clone());
            s.ask_purge();
        });
        vec![back, purge]
    } else {
        let button = small("bin", "Delete note", &theme::TRASH, t.danger).hover(t.danger.alpha(0.12)).group_opacity(0.0, 1.0);
        vec![button.on_press(move |s: &mut State, tx: &mut Tx| delete(s, &bin, tx))]
    };
    let deleted = n.deleted;
    // The row a menu is open for.
    let item = if s.menu == Some(Menu::Row) && s.on.as_ref() == Some(&n.path) { item.fill(t.hover) } else { item };
    item.child(said)
        .child(row().gap(2.0).children(buttons))
        .on_key(move |s: &mut State, key: &KeyEvent, tx: &mut Tx| {
            let ours = key.key == Key::Delete;
            if ours && deleted {
                s.on = Some(gone.clone());
                s.ask_purge();
            } else if ours {
                delete(s, &gone, tx);
            }
            ours
        })
        .on_secondary_press(move |s: &mut State, at: PointerPress, _: &mut Tx| {
            s.on = Some(here.clone());
            s.menu_here(Menu::Row, (at.x, at.y));
        })
        .on_press(move |s: &mut State, tx: &mut Tx| {
            if s.found.is_some() {
                let query = s.query.text.clone();
                s.open_found(&path, &query, tx);
            } else {
                s.open_to_write(&path, tx);
            }
        })
}

/// The first row that is listed.
pub fn first(s: &State) -> Option<String> {
    if s.filter == Filter::Tasks { tasks::first(s) } else { s.shown().next().map(|(_, n)| note_key(&n.path)) }
}

fn search(s: &State, t: &Theme) -> El {
    let (label, hint) = if s.filter == Filter::Tasks { ("Search tasks", "Search tasks") } else { ("Search notes", "Search names and text") };
    let input = text_input(&s.query, style(14.0, 400.0, 20.0))
        .key(SEARCH)
        .label(label)
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(t.ink)
        .caret(t.accent, t.accent.alpha(0.22))
        .placeholder(hint, t.faint)
        .on_edit(|s: &mut State| &mut s.query)
        .on_input_change(|s: &mut State, tx: &mut Tx| {
            s.search();
            tx.scroll_to_instant("notes", 0.0, 0.0);
        })
        .on_input_key(|s: &mut State, key: &KeyEvent, tx: &mut Tx| {
            let first = if key.key == Key::Down { first(s) } else { None };
            let down = first.is_some();
            first.into_iter().for_each(|key| tx.focus(key, true));
            down
        });
    let mut field = row()
        .w_full()
        .h(34.0)
        .pl(10.0)
        .pr(4.0)
        .gap(8.0)
        .items_center()
        .radius(10.0)
        .fill(t.hover)
        .child(icon(&theme::SEARCH, 17.0).color(t.faint))
        .child(input);
    if !s.query.text.is_empty() {
        let clear = icon_button(t, "clear", "Clear search (Esc)", &theme::CLOSE).size(26.0, 26.0).radius(7.0);
        field = field.child(clear.on_press(|s: &mut State, tx: &mut Tx| {
            s.clear_search();
            tx.focus(SEARCH, false);
        }));
    }
    field
}

/// The most folders shown above the notes. The menu has all.
const FOLDERS: usize = 7;

/// The folders in the place that is listed, and a way to make one, in a window without the sidebar.
fn folders(s: &State, t: &Theme) -> Option<El> {
    let within = match &s.filter {
        Filter::All => "",
        Filter::Folder(f) => f.as_str(),
        _ => return None,
    };
    let inside = |f: &str| {
        let rest = if within.is_empty() { Some(f) } else { f.strip_prefix(within).and_then(|r| r.strip_prefix('/')) };
        rest.is_some_and(|r| !r.contains('/'))
    };
    let all: Vec<&String> = s.library.folders.iter().filter(|f| inside(f)).collect();
    let chip = |key: String, label: String, glyph: &'static rune::Icon, folder: bool| {
        row()
            .key(key)
            .role("button")
            .label(label.clone())
            .focusable(true)
            .h(32.0)
            .pl(9.0)
            .pr(12.0)
            .gap(7.0)
            .items_center()
            .radius(9.0)
            .border(1.0, t.line)
            .cursor(Cursor::Pointer)
            .hover(t.hover)
            .child(icon(glyph, 17.0).color(if folder { t.accent } else { t.soft }))
            .child(text(label).font(style(13.5, 500.0, 18.0)).color(if folder { t.ink } else { t.soft }).truncate().max_w(180.0))
    };
    let chips = all.iter().take(FOLDERS).map(|&f| {
        let to = f.clone();
        chip(format!("chip:{f}"), place_name(&Filter::Folder(f.clone())), &theme::FOLDER, true)
            .on_press(move |s: &mut State, tx: &mut Tx| s.go_browse(Filter::Folder(to.clone()), tx))
    });
    let more = (all.len() > FOLDERS).then(|| {
        let label = format!("{} more", all.len() - FOLDERS);
        chip("chip-more".into(), label, &theme::DOWN, false).on_press(|s: &mut State| s.toggle_menu(Menu::Places))
    });
    let within = within.to_owned();
    let new = icon_button(t, "chip-new", "New folder", &theme::NEW_FOLDER);
    let new = new.on_press(move |s: &mut State, _: &mut Tx| s.ask_folder_name(&within, None));
    Some(row().w_full().pt(12.0).gap(8.0).flex_wrap().children(chips).children(more).child(new))
}

/// The notes shown now, each after the heading of its day.
fn items(s: &State) -> Vec<Item> {
    let now = ZonedDateTime::now();
    let mut items = Vec::new();
    let mut under = String::new();
    for (at, note) in s.shown() {
        let written = Written::new(note.modified, &now);
        let (group, stamp) = match written {
            // Under one heading whatever the day, so the day is said beside each.
            Some(w) if s.on_top(note) => ("Pinned".into(), w.full()),
            Some(w) => (w.group(), w.short()),
            None => Default::default(),
        };
        if group != under {
            items.push(Item::Head(group.clone()));
            under = group;
        }
        items.push(Item::Note(at, note.path.clone(), stamp));
    }
    items
}

fn scrolled(s: &mut State, pos: ScrollPos, tx: &mut Tx) {
    s.list_scroll = pos.offset[1];
    tx.live_only();
}

pub fn heading(t: &Theme, name: &str) -> El {
    row().w_full().h(HEAD).px(12.0).pb(6.0).items_end().child(text(name.to_owned()).font(style(12.0, 600.0, 16.0)).color(t.faint))
}

pub fn nothing(t: &Theme, words: &'static str) -> El {
    let words = text(words).font(style(13.0, 400.0, 19.0)).color(t.faint);
    col().w_full().grow(1.0).items_center().pt(48.0).child(words)
}

fn notes(s: &State, t: &'static Theme, width: f32) -> El {
    let items: Rc<[Item]> = items(s).into();
    if items.is_empty() {
        let words = match s.filter {
            _ if s.found.is_some() => "No notes match",
            Filter::Trash => "The Trash is empty",
            _ => "No notes here yet",
        };
        return nothing(t, words);
    }
    let (keys, heights) = (items.clone(), items.clone());
    let rows = col()
        .key("rows")
        .role("list")
        // One stop for Tab; the arrows go through the notes.
        .focus_group()
        .focus_group_memory(true)
        .w(width)
        .growth(GrowthSpec::default())
        .virtual_rows(
            items.len(),
            NOTE + GAP,
            move |_: &State, i| match &keys[i] {
                Item::Head(name) => format!("head:{name}").into(),
                Item::Note(_, path, _) => format!("row:{}", path.display()).into(),
            },
            move |s: &State, i| match &items[i] {
                Item::Head(name) => heading(t, name),
                Item::Note(at, path, stamp) => {
                    let Some(n) = s.library.notes.get(*at).filter(|n| n.path == *path) else { return el() };
                    el().w_full().h(NOTE + GAP).child(note_row(s, t, n, stamp))
                }
            },
        )
        .virtual_row_heights(move |_: &State, i| match &heights[i] {
            Item::Head(_) => HEAD,
            Item::Note(..) => NOTE + GAP,
        });
    scroller(rows)
}

pub fn scroller(rows: El) -> El {
    col()
        .key("notes")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_edge_fade(FADE)
        .on_scroll_offset_state(scrolled)
        .child(row().w_full().justify_center().child(rows))
}

/// The list, in a part of the window `room` wide.
pub fn view(s: &State, t: &'static Theme, maximized: bool, (room, high): (f32, f32), narrow: bool) -> El {
    let dates = s.filter == Filter::Calendar;
    // In a narrow window the title is the way to other places, and the month is beside its arrows.
    let name =
        text(if dates && !narrow { calendar::title(s) } else { place_name(&s.filter) }).font(style(26.0, 700.0, 34.0).tracking(-0.5)).color(t.ink).truncate();
    let place = row().h(42.0).min_w(0.0).pl(10.0).pr(6.0).gap(4.0).items_center().radius(9.0).child(name);
    // Without the sidebar the other places are in a menu under the title.
    let place = if narrow {
        let place = place.key("places").role("button").label("Folders and tags").focusable(true).cursor(Cursor::Pointer).hover(t.hover);
        let place = place.child(icon(&theme::DOWN, 17.0).color(t.soft)).on_press(|s: &mut State| s.toggle_menu(Menu::Places));
        if s.menu == Some(Menu::Places) { place.fill(t.hover) } else { place }
    } else {
        place
    };
    // The folder this one is in is one press away.
    let above = if let Filter::Folder(f) = &s.filter { f.rsplit_once('/').map(|(above, _)| above.to_owned()) } else { None };
    let above = above.map(|above| {
        let name = format!("{} /", place_name(&Filter::Folder(above.clone())));
        let to = Filter::Folder(above);
        let up = row()
            .key("above")
            .role("button")
            .label(name.clone())
            .focusable(true)
            .h(42.0)
            .px(8.0)
            .mr(-6.0)
            .items_center()
            .radius(9.0)
            .cursor(Cursor::Pointer)
            .hover(t.hover);
        up.child(text(name).font(style(20.0, 500.0, 34.0)).color(t.faint).truncate().max_w(200.0))
            .on_press(move |s: &mut State, tx: &mut Tx| s.go_browse(to.clone(), tx))
    });
    let bar = row().key("bar").w_full().h(48.0).px(8.0).gap(2.0).items_center().window_drag();
    let bar = bar.children(narrow.then(|| side::back(s, t))).child(notice(s, t).pl(8.0).grow(1.0)).children(update::offer(s, t));
    let act = if s.filter == Filter::Trash {
        let any = s.library.notes.iter().any(|n| n.deleted);
        any.then(|| word_button(t, "empty", "Empty the Trash").on_press(|s: &mut State| s.dialog = Some(Dialog::Empty)))
    } else if dates {
        Some(calendar::controls(s, t, narrow))
    } else {
        Some(icon_button(t, "new", "New note (Ctrl+N)", &theme::NEW).on_press(|s: &mut State, tx: &mut Tx| s.create(tx)))
    };
    let more = matches!(s.filter, Filter::Folder(_)).then(|| {
        let more = icon_button(t, "folder-more", "Folder actions", &theme::MORE);
        let more = if s.menu == Some(Menu::Folder) { more.fill(t.hover) } else { more };
        more.on_press(|s: &mut State| s.toggle_menu(Menu::Folder))
    });
    let title = row().grow(1.0).min_w(0.0).items_center().children(above).child(place);
    let top = row().w_full().pl(2.0).pb(10.0).items_center().child(title).children(more).children(act);
    // As wide as a note, its words in line with a note's.
    let wide = if dates { calendar::width(room) + 24.0 } else { (room - 24.0).min(WIDTH + 24.0) };
    let folders = if narrow { folders(s, t) } else { None };
    let head = col().w(wide).pt(8.0).pb(6.0).child(top).children((!dates).then(|| search(s, t))).children(folders);
    let listed = match s.filter {
        Filter::Tasks => tasks::view(s, t, wide),
        Filter::Calendar => calendar::view(s, t, room, high),
        _ => notes(s, t, wide),
    };
    let list = col().key("browse").w_full().grow(1.0).min_h(0.0).fill(t.paper).items_center();
    list.child(window_buttons(t, bar, maximized)).child(head).child(listed)
}
