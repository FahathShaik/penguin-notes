//! Every note: where the user is, the search box, and the notes there grouped by day.

use crate::palette::WIDTH;
use crate::state::{Dialog, Filter, Menu, State};
use crate::theme::{self, Theme, style};
use crate::{SEARCH, from_left, icon_button, notice, today, update, window_buttons, word_button};
use jiff::ZonedDateTime;
use penguin_core::find;
use penguin_core::library::Note;
use rune::{Cursor, El, GrowthSpec, Key, KeyEvent, PointerPress, ScrollPos, ScrollSpec, TextHighlight, Tx, col, el, icon, row, text, text_input};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

const HEAD: f32 = 36.0;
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
        Filter::All => "All Notes".into(),
        Filter::Tasks => "Tasks".into(),
        Filter::Trash => "Recently Deleted".into(),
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
    let said = col().grow(1.0).min_w(0.0).gap(1.0);
    let said = said
        .child(from_left(text(title.as_str()).font(style(15.0, 600.0, 21.0)).color(t.ink).text_highlights(marks(t, &title, &words, 0))).w_full())
        .child(text(lead + preview).font(style(13.0, 400.0, 18.0)).color(t.soft).truncate().text_highlights(found));
    let bin = (!n.deleted).then(|| {
        let button = row().key("bin").role("button").label("Delete note").help("Delete note").size(30.0, 30.0).center().radius(8.0).cursor(Cursor::Pointer);
        let button = button.hover(t.danger.alpha(0.12)).group_opacity(0.0, 1.0).child(icon(&theme::TRASH, 18.0).color(t.danger));
        button.on_press(move |s: &mut State, tx: &mut Tx| delete(s, &bin, tx))
    });
    let deleted = n.deleted;
    // The row a menu is open for.
    let item = if s.menu == Some(Menu::Row) && s.on.as_ref() == Some(&n.path) { item.fill(t.hover) } else { item };
    item.child(said)
        .children(bin)
        .on_key(move |s: &mut State, key: &KeyEvent, tx: &mut Tx| {
            let ours = key.key == Key::Delete && !deleted;
            if ours {
                delete(s, &gone, tx);
            }
            ours
        })
        .on_secondary_press(move |s: &mut State, at: PointerPress, _: &mut Tx| {
            if !deleted {
                s.on = Some(here.clone());
                s.menu_here(Menu::Row, (at.x, at.y));
            }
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

fn search(s: &State, t: &Theme) -> El {
    let input = text_input(&s.query, style(14.0, 400.0, 20.0))
        .key(SEARCH)
        .label("Search notes")
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(t.ink)
        .caret(t.accent, t.accent.alpha(0.22))
        .placeholder("Search names and text", t.faint)
        .on_edit(|s: &mut State| &mut s.query)
        .on_input_change(|s: &mut State, tx: &mut Tx| {
            s.search();
            tx.scroll_to_instant("notes", 0.0, 0.0);
        })
        .on_input_key(|s: &mut State, key: &KeyEvent, tx: &mut Tx| {
            let first = s.shown().next().filter(|_| key.key == Key::Down).map(|(_, n)| note_key(&n.path));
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

/// The folders in the place that is listed, and a way to make one.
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
    let new = chip("chip-new".into(), "New folder".into(), &theme::PLUS, false).on_press(move |s: &mut State, _: &mut Tx| s.ask_folder_name(&within, None));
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

fn notes(s: &State, t: &'static Theme, width: f32) -> El {
    let items: Rc<[Item]> = items(s).into();
    if items.is_empty() {
        let words = match s.filter {
            _ if s.found.is_some() => "No notes match",
            Filter::Tasks => "Nothing left to do",
            _ => "No notes here yet",
        };
        let words = text(words).font(style(13.0, 400.0, 19.0)).color(t.faint);
        return col().w_full().grow(1.0).items_center().pt(48.0).child(words);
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
                Item::Head(name) => row().w_full().h(HEAD).px(12.0).pb(6.0).items_end().child(text(name.clone()).font(style(12.0, 600.0, 16.0)).color(t.faint)),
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
    col()
        .key("notes")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .on_scroll_offset_state(scrolled)
        .child(row().w_full().justify_center().child(rows))
}

pub fn view(s: &State, t: &'static Theme, maximized: bool, window: (f32, f32)) -> El {
    let place = row()
        .key("places")
        .role("button")
        .label("Folders and tags")
        .focusable(true)
        .h(42.0)
        .min_w(0.0)
        .pl(10.0)
        .pr(6.0)
        .gap(4.0)
        .items_center()
        .radius(9.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        .child(text(place_name(&s.filter)).font(style(26.0, 700.0, 34.0).tracking(-0.5)).color(t.ink).truncate())
        .child(icon(&theme::DOWN, 17.0).color(t.soft))
        .on_press(|s: &mut State| s.toggle_menu(Menu::Places));
    let place = if s.menu == Some(Menu::Places) { place.fill(t.hover) } else { place };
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
    let back = icon_button(t, "home", "Today (Esc)", &theme::BACK).on_press(|s: &mut State, tx: &mut Tx| s.back(tx));
    let bar = row().key("bar").w_full().h(48.0).px(8.0).gap(2.0).items_center().window_drag();
    let bar = bar.child(back).child(notice(s, t).pl(8.0).grow(1.0)).children(update::offer(s, t));
    let act = if s.filter == Filter::Trash {
        word_button(t, "empty", "Empty").on_press(|s: &mut State| s.dialog = Some(Dialog::Empty))
    } else {
        icon_button(t, "new", "New note (Ctrl+N)", &theme::NEW).on_press(|s: &mut State, tx: &mut Tx| s.create(tx))
    };
    let more = matches!(s.filter, Filter::Folder(_)).then(|| {
        let more = icon_button(t, "folder-more", "Folder actions", &theme::MORE);
        let more = if s.menu == Some(Menu::Folder) { more.fill(t.hover) } else { more };
        more.on_press(|s: &mut State| s.toggle_menu(Menu::Folder))
    });
    let title = row().grow(1.0).min_w(0.0).items_center().children(above).child(place);
    let top = row().w_full().pl(2.0).pb(10.0).items_center().child(title).children(more).child(act);
    // As wide as a note, its words in line with a note's.
    let head = col().w((window.0 - 24.0).min(WIDTH + 24.0)).pt(8.0).pb(6.0).child(top).child(search(s, t)).children(folders(s, t));
    col().key("browse").w_full().grow(1.0).min_h(0.0).fill(t.paper).items_center().child(window_buttons(t, bar, maximized)).child(head).child(notes(
        s,
        t,
        (window.0 - 24.0).min(WIDTH + 24.0),
    ))
}
