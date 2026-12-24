//! The first screen: what to do today and later, the note to go on with, and a place to write in
//! today's.

use crate::list::{Written, marks};
use crate::state::{Filter, Screen, State};
use crate::theme::{self, Theme, style};
use crate::{FADE, all_notes, editor, icon_button, keyed, notice, palette, picture, update, window_buttons};
use jiff::civil::{Date, DateTime};
use jiff::{Span, ZonedDateTime};
use penguin_core::dates;
use penguin_core::due::{self, Due};
use penguin_core::library::Note;
use penguin_core::md::{self, Todo};
use rune::{ClipboardContent, Cursor, El, Icon, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, icon, row, text, text_input};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

/// The field that goes on with today's note.
pub const WRITE: &str = "write";
/// The field a task is added in.
pub const ADD: &str = "add-task";
/// The most tasks listed under Later. The rest are one press away.
const MOST: usize = 60;
const GAP: f32 = 12.0;
/// The height of a note's name over its tasks.
const NAME: f32 = 27.0;
/// The height of the line that says what a tile is for.
const TITLE: f32 = 22.0;
/// The largest size of the tiles together, and the height below which the screen scrolls.
const TILES: (f32, f32) = (1120.0, 620.0);
const LOW: f32 = 370.0;

/// An open task and the note it is written in.
pub struct Listed {
    /// Stays the same while the list is shown, also when its note changes elsewhere.
    pub id: usize,
    pub path: PathBuf,
    pub todo: Todo,
    pub due: Option<Due>,
    /// Chosen for today, or its day is today or past. The others are for later.
    pub today: bool,
    /// Ticked here. It stays in the list, so a slip can be undone where it happened.
    pub done: bool,
}

impl Listed {
    fn new(path: PathBuf, todo: Todo, chosen: bool, on: Date) -> Listed {
        let due = due::due(&todo.label);
        let today = chosen || due.as_ref().is_some_and(|d| d.day <= on);
        Listed { id: 0, path, todo, due, today, done: false }
    }

    /// What there is to do, without the day when that is said apart.
    pub fn words(&self) -> Cow<'_, str> {
        let label = self.todo.label.as_str();
        self.due.as_ref().map_or(label.into(), |due| due.apart(label))
    }

    /// Whether its day is today or past.
    pub fn is_due(&self, on: Date) -> bool {
        self.due.as_ref().is_some_and(|d| d.day <= on)
    }

    pub fn is_late(&self, on: Date) -> bool {
        self.due.as_ref().is_some_and(|d| d.day < on)
    }
}

/// The day a task is due.
pub fn when(day: Date, on: Date) -> String {
    let days = day.duration_since(on).as_hours() / 24;
    let named = match days {
        0 => "today".into(),
        -1 => "yesterday".into(),
        1 => "tomorrow".into(),
        -6..=6 => day.strftime("%A").to_string(),
        _ => day.strftime(if day.year() == on.year() { "%-d %B" } else { "%-d %B %Y" }).to_string(),
    };
    format!("{} {named}", if days < 0 { "Was due" } else { "Due" })
}

/// The day a task is due, with its time.
pub fn when_at(due: &Due, on: Date) -> String {
    with_time(when(due.day, on), due)
}

fn with_time(said: String, due: &Due) -> String {
    due.time.map(|time| format!("{said}, {}", time.strftime(dates::TIME))).unwrap_or(said)
}

/// What is said of a task's day and time, under its words. In the calendar `day` is said already.
fn said(due: &Due, on: Date, day: Option<Date>) -> Option<String> {
    let time = due.time.map(|time| time.strftime(dates::TIME).to_string());
    match due.day {
        its if day == Some(its) && its >= on => time,
        its if day == Some(its) => Some(with_time("Late".into(), due)),
        its if its == on => time.map(|time| format!("Due at {time}")),
        _ => Some(when_at(due, on)),
    }
}

/// The sign of a task that is said when its time comes: a time after `from`.
fn bell(t: &Theme, due: &Due, from: Option<DateTime>) -> Option<El> {
    let rings = from.zip(due.time).is_some_and(|(from, time)| due.day.to_datetime(time) > from);
    rings.then(|| icon(&theme::BELL, 13.0).color(t.soft))
}

/// What Today and the list of tasks show. Gathered when they open, so nothing moves while the user
/// ticks.
#[derive(Default)]
pub struct Today {
    /// What is being typed in the place to go on with today's note.
    pub draft: TextEdit,
    /// The task being typed.
    pub adding: TextEdit,
    /// The tasks of one note are together.
    pub todo: Vec<Listed>,
    /// The day they were gathered.
    pub on: Date,
    more: usize,
    keep: Option<PathBuf>,
    /// The last lines of the note to go on with.
    ending: Vec<String>,
    lately: Vec<PathBuf>,
    /// Today's note is the only one.
    lone: bool,
}

/// The name of today's note.
pub fn day() -> String {
    ZonedDateTime::now().date().to_string()
}

/// The days of the week `now` is in, from Monday.
pub fn week(now: Date) -> impl Iterator<Item = Date> {
    let monday = now.saturating_sub(Span::new().days(now.weekday().to_monday_zero_offset()));
    (0..7).map(move |i| monday.saturating_add(Span::new().days(i)))
}

/// What to call a note. One named after a day is called what that day is now.
pub fn name(title: &str, now: Date) -> String {
    let Some(day) = Some(title).filter(|t| t.len() == 10).and_then(|t| t.parse::<Date>().ok()) else { return title.to_owned() };
    let form = match now.duration_since(day).as_hours() / 24 {
        0 => return "Today's note".into(),
        1 => return "Yesterday".into(),
        2..=6 => "%A",
        _ if day.year() == now.year() => "%-d %B",
        _ => "%-d %B %Y",
    };
    day.strftime(form).to_string()
}

/// What the note with this title is called now.
pub fn name_now(title: &str) -> String {
    name(title, ZonedDateTime::now().date())
}

impl Today {
    pub fn of(s: &State) -> Today {
        let notes: Vec<&Note> = s.library.notes.iter().filter(|n| !n.deleted).collect();
        let mut plan = s.library.plan().to_vec();
        let (mut todo, mut later) = (Vec::new(), 0);
        let on = ZonedDateTime::now().date();
        // The list of tasks has them all.
        let most = if s.screen() == Screen::Today { MOST } else { usize::MAX };
        for n in &notes {
            let key = s.library.key(&n.path);
            for task in &n.todo {
                // Each choice is for one task, though another may have the same words.
                let chosen = plan.iter().position(|t| t.0 == key && t.1 == task.label).map(|i| plan.swap_remove(i));
                let item = Listed::new(n.path.clone(), task.clone(), chosen.is_some(), on);
                later += usize::from(!item.today);
                if item.today || later <= most {
                    todo.push(item);
                }
            }
        }
        // The notes with a late task are first.
        let late: HashSet<PathBuf> = todo.iter().filter(|t| t.is_late(on)).map(|t| t.path.clone()).collect();
        todo.sort_by_key(|t| !late.contains(&t.path));
        todo.iter_mut().enumerate().for_each(|(i, t)| t.id = i);
        let last = s.config.last_note().and_then(|key| notes.iter().find(|n| s.library.key(&n.path) == key));
        // Today's note has a tile of its own.
        let day = s.library.root.join(format!("{on}.md"));
        let others = || notes.iter().filter(|n| n.path != day);
        let keep = last.filter(|n| n.path != day).or(others().next()).map(|n| n.path.clone());
        // Its open tasks are in the list beside it, and are not said again.
        let open: Vec<&str> = todo.iter().filter(|t| Some(&t.path) == keep.as_ref()).map(|t| t.todo.label.as_str()).collect();
        let ending = keep.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).map(|text| {
            let mut lines = md::ending(&text, 3 + open.len());
            lines.retain(|l| !open.contains(&l.as_str()));
            lines.drain(..lines.len().saturating_sub(3));
            match open.len() {
                1 if lines.is_empty() => vec!["1 open task".into()],
                n if n > 1 && lines.is_empty() => vec![format!("{n} open tasks")],
                _ => lines,
            }
        });
        let lately = others().filter(|n| Some(&n.path) != keep.as_ref()).take(6).map(|n| n.path.clone());
        let lone = keep.is_none() && !notes.is_empty();
        Today { todo, on, more: later.saturating_sub(most), lately: lately.collect(), ending: ending.unwrap_or_default(), lone, keep, ..Today::default() }
    }

    fn next_id(&self) -> usize {
        self.todo.iter().map(|t| t.id + 1).max().unwrap_or(0)
    }

    /// Gives the tasks that were in the `old` list the ids they had there.
    pub fn know(&mut self, old: &[Listed]) {
        let mut known: HashMap<(&Path, &str), VecDeque<usize>> = HashMap::new();
        for item in old.iter().filter(|t| !t.done) {
            known.entry((&item.path, &item.todo.label)).or_default().push_back(item.id);
        }
        let mut next = old.iter().map(|t| t.id + 1).max().unwrap_or(0);
        for item in &mut self.todo {
            item.id = known.get_mut(&(item.path.as_path(), item.todo.label.as_str())).and_then(VecDeque::pop_front).unwrap_or_else(|| {
                next += 1;
                next - 1
            });
        }
    }

    /// Lists a task just written at the end of a note, for its day or else for today if `chosen`.
    /// Returns its place.
    pub fn add(&mut self, path: PathBuf, todo: Todo, chosen: bool) -> usize {
        let mut item = Listed::new(path, todo, false, self.on);
        item.id = self.next_id();
        item.today |= chosen && item.due.is_none();
        let path = &item.path;
        let at = self.todo.iter().rposition(|t| t.path == *path).map_or(self.todo.len(), |i| i + 1);
        self.todo.insert(at, item);
        at
    }

    /// The task listed under the one with this id, or over it: those for today are above the others.
    fn beside(&self, id: usize, under: bool) -> Option<usize> {
        let listed = |today| self.todo.iter().filter(move |t| t.today == today).map(|t| t.id);
        let order: Vec<usize> = listed(true).chain(listed(false)).collect();
        let place = order.iter().position(|&i| i == id)?;
        order.get(if under { place + 1 } else { place.checked_sub(1)? }).copied()
    }
}

/// What a tile or a part of it is for, with its icon.
fn title(t: &Theme, glyph: &'static Icon, words: &'static str) -> El {
    let words = text(words).font(style(16.0, 650.0, TITLE).tracking(-0.1)).color(t.ink);
    row().gap(8.0).items_center().child(icon(glyph, 18.0).color(t.accent)).child(words)
}

fn tile(t: &Theme, key: &'static str, w: f32, h: Option<f32>) -> El {
    let tile = col().key(key).w(w).radius(22.0).fill(t.paper);
    if let Some(h) = h { tile.h(h) } else { tile }
}

/// Something in a tile that goes somewhere when pressed.
fn link(key: String, name: String) -> El {
    row().key(key).role("button").label(name).focusable(true).press_on_return().focus_ring_radius(8.0).max_w(10_000.0).min_w(0.0).cursor(Cursor::Pointer)
}

fn open(item: El, path: PathBuf) -> El {
    item.on_press(move |s: &mut State, tx: &mut Tx| s.open_to_write(&path, tx))
}

/// What of a task's row its words do not have: its edges, box, button and the gaps between them.
const BESIDE: f32 = 10.0 + editor::BOX + 11.0 + 11.0 + MOVE.0 + 4.0;
const MOVE: (f32, f32) = (26.0, 23.0);
/// The most lines of a task: only one as long as a paragraph is cut.
const LINES: usize = 6;

/// How a list shows its tasks.
pub struct Shown<'a> {
    pub width: f32,
    /// Today.
    pub on: Date,
    /// The day of the calendar they are listed under.
    pub day: Option<Date>,
    /// Marked in their words.
    pub sought: &'a [String],
    /// The name of a task's note: at its end, or in the calendar under it.
    pub note: Option<String>,
    /// Those with a time after this have a bell.
    pub bells: Option<DateTime>,
}

/// A task in a list.
pub fn task(t: &Theme, item: &Listed, shown: Shown) -> El {
    let i = item.id;
    let Shown { width: w, on, day, sought, note, bells } = shown;
    let (under, note) = if day.is_some() { (note, None) } else { (None, note) };
    // A third of a narrow list at most.
    let named = if note.is_some() { (w * 0.26).clamp(72.0, 170.0) } else { 0.0 };
    // With a name at its end, a row has the same margin on both sides.
    let (edge, room) = if note.is_some() { (10.0, w - BESIDE - 6.0 - named - 11.0) } else { (4.0, w - BESIDE) };
    let label = item.words();
    let label = label.as_ref();
    let font = style(15.0, 400.0, 23.0);
    let words = text(label).font(font).wrap().max_lines(LINES).help_when_truncated(label).text_highlights(marks(t, label, sought, 0));
    let words = if item.done { words.color(t.faint).strikes(editor::struck(label, font, room, t)) } else { words.color(t.ink) };
    let when = item.due.as_ref().and_then(|due| said(due, on, day));
    let full = when.as_ref().map_or(label.to_owned(), |when| format!("{label}. {when}"));
    let ink = if item.is_late(on) && !item.done { t.danger } else { t.faint };
    let when = when.map(|when| text(when.clone()).font(style(12.5, 500.0, 18.0)).color(ink).text_highlights(marks(t, &when, sought, 0)));
    let of = |name: String| {
        let words = text(name.clone()).font(style(12.5, 500.0, 18.0)).color(t.faint).truncate();
        let name = row().key(format!("of-{i}")).role("button").label(name).help(keyed("Open its note (O)")).min_w(0.0).radius(6.0).child(words);
        open(name.cursor(Cursor::Pointer), item.path.clone())
    };
    let bell = item.due.as_ref().filter(|_| !item.done).and_then(|due| bell(t, due, bells)).map(|bell| bell.key(format!("bell-{i}")));
    let when = when.map(|when| row().gap(4.0).items_center().children(bell).child(when));
    let when = if let Some(name) = under { Some(row().w_full().gap(8.0).children(when).child(of(name))) } else { when };
    let words = col().grow(1.0).min_w(0.0).child(words).children(when);
    // The icon of where it goes, seen when the task is pointed at or has the keyboard.
    let (to, glyph) = match item.today {
        true if item.is_due(on) => ("Do it tomorrow (T)", &theme::HOURGLASS),
        true => ("Do it later (T)", &theme::HOURGLASS),
        false => ("Do it today (T)", &theme::STAR),
    };
    let choose = icon_button(t, "choose", to, glyph).key(format!("choose-{i}")).size(MOVE.0, MOVE.1).radius(7.0).group_opacity(0.0, 1.0).tab_index(-1);
    // A done task has none, and keeps its place: its words must not wrap anew.
    let choose = if item.done { el().size(MOVE.0, MOVE.1) } else { choose.on_press(move |s: &mut State| s.choose(i)) };
    // The last of the row, so the words of every task end in one line.
    let note = note.map(|name| row().w(named).h(23.0).items_center().justify_end().child(of(name)));
    let path = item.path.clone();
    editor::sided(row(), label)
        .key(format!("todo-{i}"))
        .role("checkbox")
        .label(full)
        .checked(item.done)
        .focusable(true)
        .hover_group()
        .w_full()
        .pl(10.0)
        .pr(edge)
        .py(5.0)
        .gap(11.0)
        .items_start()
        .radius(10.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        .child(el().pt(2.0).child(editor::tile(t, item.done)))
        .child(words)
        .child(choose)
        .children(note)
        .on_press(move |s: &mut State| s.tick(i))
        .on_key(move |s: &mut State, key: &KeyEvent, tx: &mut Tx| {
            // The list of tasks goes from one to the next by itself.
            if matches!(key.key, Key::Up | Key::Down) && s.screen() == Screen::Today {
                if let Some(next) = s.today.beside(i, key.key == Key::Down) {
                    tx.focus(format!("todo-{next}"), true);
                }
                return true;
            }
            let typed = |letter: &str| matches!(&key.key, Key::Text(c) if c.eq_ignore_ascii_case(letter));
            let (move_it, open_it) = (typed("t"), typed("o"));
            if move_it {
                s.choose(i);
            } else if open_it {
                s.open_to_write(&path, tx);
            }
            move_it || open_it
        })
}

/// The name of the note some tasks are in, over the first of them.
fn from(s: &State, t: &Theme, first: usize, path: &Path) -> El {
    let title = s.library.find(path).map(|n| name(&n.title, s.today.on)).unwrap_or_default();
    let said = title.clone();
    let words = text(title.clone()).font(style(12.5, 550.0, 18.0)).color(t.faint).truncate();
    let head = link(format!("from-{first}"), title).w_full().h(NAME).px(10.0).pt(3.0).items_center().fill(t.paper).child(words);
    open(editor::sided(head, &said), path.to_owned())
}

/// The tasks for today or those for later, each note's under its name. The name stays in view
/// while its tasks scroll.
fn section(s: &State, t: &Theme, today: bool, w: f32) -> Vec<El> {
    let items: Vec<&Listed> = s.today.todo.iter().filter(|item| item.today == today).collect();
    let bells = s.reminds_after();
    let group = |tasks: &[&Listed]| {
        let (first, path) = (tasks[0].id, tasks[0].path.clone());
        let head = from(s, t, first, &path).sticky_top(0.0);
        col()
            .key(format!("in-{today}-{}", path.display()))
            .w_full()
            .child(head)
            .children(tasks.iter().map(|item| task(t, item, Shown { width: w, on: s.today.on, day: None, sought: &[], note: None, bells })))
    };
    items.chunk_by(|a, b| a.path == b.path).map(group).collect()
}

/// The place to add a task, which says `hint`. How the task is read is said beside it, or in a
/// `narrow` place under it, where there is always room for it.
pub fn add(s: &State, t: &Theme, hint: &'static str, narrow: bool) -> El {
    let input = text_input(&s.today.adding, style(15.0, 400.0, 22.0))
        .key(ADD)
        .label(hint)
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(t.ink)
        .caret(t.accent, t.accent.alpha(0.22))
        .placeholder(hint, t.faint)
        .on_edit(|s: &mut State| &mut s.today.adding)
        .on_submit(|s: &mut State, tx: &mut Tx| {
            if let Some(id) = s.add_task() {
                tx.scroll_into_view(format!("todo-{id}"));
            }
            tx.focus(ADD, false);
        });
    // How its day and time are read, before it is added.
    let due = s.adding().and_then(|words| due::due(&words));
    // A time that is not clearly one to do it at.
    let unread = s.reminds_after().is_some() && due.as_ref().is_none_or(|d| d.time.is_none()) && due::has_time(&s.today.adding.text);
    let quiet = |said: String| row().key("add-read").child(text(said).font(style(12.5, 500.0, 18.0)).color(t.soft).truncate());
    let read = if unread {
        let day = due.as_ref().map(|due| due.day).filter(|day| s.shown_day() != Some(*day));
        Some(quiet(day.map_or("No reminder".into(), |day| format!("{}, no reminder", when(day, s.today.on)))))
    } else {
        due.as_ref().and_then(|due| {
            let passed = due.time.filter(|&time| due.day.to_datetime(time) <= ZonedDateTime::now().datetime());
            let said = match passed {
                Some(time) => format!("{} has passed", time.strftime(dates::TIME)),
                // The calendar says its own day over the tasks.
                None => said(due, s.today.on, s.shown_day()).or_else(|| s.shown_day().is_none().then(|| when(due.day, s.today.on)))?,
            };
            let ink = if passed.is_some() { t.danger } else { t.soft };
            let said = text(said).font(style(12.5, 500.0, 18.0)).color(ink).truncate();
            Some(row().key("add-read").gap(4.0).items_center().children(bell(t, due, s.reminds_after()).map(|bell| bell.key("add-bell"))).child(said))
        })
    };
    let place = row().w_full().px(10.0).gap(11.0).cursor(Cursor::Text);
    let plus = row().size(19.0, 22.0).center().child(icon(&theme::PLUS, 19.0).color(t.faint));
    let place = if narrow {
        let words = col().grow(1.0).min_w(0.0).child(row().w_full().child(input)).children(read);
        place.h(60.0).pt(11.0).items_start().child(plus).child(words)
    } else {
        place.h(48.0).items_center().child(plus).child(input).children(read)
    };
    place.on_press(|_: &mut State, tx: &mut Tx| tx.focus(ADD, false))
}

/// The tasks for later in a tile of their own, for a small window.
fn later(s: &State, t: &Theme, w: f32) -> Option<El> {
    let tasks = section(s, t, false, w - 24.0);
    let any = !tasks.is_empty();
    let name = title(t, &theme::HOURGLASS, "Later").gap(12.0).px(10.0);
    any.then(|| tile(t, "later", w, None).pt(20.0).px(12.0).pb(12.0).child(name).children(tasks).children(more(s, t)))
}

/// The way to the tasks that are not listed here.
fn more(s: &State, t: &Theme) -> Option<El> {
    (s.today.more > 0).then(|| {
        let words = format!("{} more", s.today.more);
        let more = link("more-tasks".into(), words.clone()).px(10.0).pt(12.0);
        let more = more.child(text(words).font(style(14.0, 550.0, 20.0)).color(t.accent));
        more.on_press(|s: &mut State, tx: &mut Tx| s.go_browse(Filter::Tasks, tx))
    })
}

/// The tasks for today and those for later. Without a height the window is small: a task is then
/// added at the top, and those for later are not here.
fn todo(s: &State, t: &Theme, w: f32, h: Option<f32>) -> El {
    let tile = tile(t, "todo", w, h).pt(20.0);
    let hint = |words: &'static str| text(words).font(style(14.0, 400.0, 21.0)).color(t.faint).wrap().px(10.0).pt(4.0);
    // The headings start in one column with the words of the tasks.
    let mut list = col().key("todo-list").w_full().px(12.0).pb(12.0).child(title(t, &theme::STAR, "Today").gap(12.0).px(10.0));
    if h.is_none() {
        list = list.child(add(s, t, "Add a task for today", false));
    }
    let (now, later) = (section(s, t, true, w - 24.0), section(s, t, false, w - 24.0));
    if now.is_empty() {
        list = list.child(hint(if later.is_empty() {
            "Nothing yet. Tasks you write in any note gather here too."
        } else {
            "Point at a task below and press the star to do it today."
        }));
    }
    list = list.children(now);
    if h.is_none() {
        return tile.child(list);
    }
    if !later.is_empty() {
        list = list.child(title(t, &theme::HOURGLASS, "Later").gap(12.0).px(10.0).pt(22.0)).children(later);
    }
    // What Tab brings into view is clear of the name that stays at the top.
    let list = list.children(more(s, t)).grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(FADE).scroll_margin(NAME);
    tile.child(list).child(add(s, t, "Add a task for today", true).px(22.0).border_sides([1.0, 0.0, 0.0, 0.0], t.line))
}

fn keep(s: &State, t: &Theme, w: f32, h: Option<f32>) -> El {
    let tile = tile(t, "keep", w, h).px(22.0).py(20.0).gap(8.0).child(title(t, &theme::RENAME, "Keep writing"));
    let Some(n) = s.today.keep.as_ref().and_then(|p| s.library.find(p)) else {
        let words = if s.today.lone { "Your other notes will be here." } else { "Your notes will be here." };
        return tile.child(text(words).font(style(15.0, 400.0, 23.0)).color(t.faint));
    };
    let when = Written::new(n.modified, &ZonedDateTime::now()).map_or(String::new(), |w| w.full());
    let place = if n.folder.is_empty() { when } else { format!("{when}  ·  {}", n.folder.replace('/', " / ")) };
    let title = name(&n.title, ZonedDateTime::now().date());
    let font = style(15.5, 400.0, 24.0);
    // As many lines as fit whole, under a name of one line or two.
    let fit = |named: f32| h.map_or(3, |h| ((h - 90.0 - TITLE - 34.0 * named) / 24.0).max(1.0) as usize).min(3);
    let (named, most) = if fit(2.0) == 3 { (2, 3) } else { (1, fit(1.0)) };
    let said: Vec<El> = match s.today.ending.as_slice() {
        [line] => vec![text(line.clone()).font(font).color(t.soft).w_full().wrap().max_lines(most)],
        lines => lines.iter().skip(lines.len().saturating_sub(most)).map(|l| text(l.clone()).font(font).color(t.soft).w_full().truncate()).collect(),
    };
    let tile = tile
        .role("button")
        .label(title.clone())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .child(text(title).font(style(27.0, 690.0, 34.0).tracking(-0.5)).color(t.ink).w_full().wrap().max_lines(named))
        .child(col().w_full().children(said))
        .child(el().grow(1.0))
        .child(text(place).font(style(13.0, 400.0, 18.0)).color(t.faint).truncate());
    open(tile, n.path.clone())
}

fn write(s: &State, t: &Theme, w: f32, h: Option<f32>) -> El {
    let input = text_input(&s.today.draft, style(14.5, 450.0, 21.0))
        .key(WRITE)
        .label("Write in today's note")
        .single_line()
        .w_full()
        .color(t.on_fill)
        .caret(t.on_fill, t.on_fill.alpha(0.2))
        .placeholder("Just start typing", t.on_fill.alpha(0.78))
        .on_edit(|s: &mut State| &mut s.today.draft)
        .on_input_change(|s: &mut State, tx: &mut Tx| s.start_writing(tx))
        .on_input_paste(|s: &mut State, held: &ClipboardContent, tx: &mut Tx| {
            let picture = picture::is_held(held);
            if picture {
                s.go_to_end_of_day(tx);
                picture::paste(s, held, tx);
            }
            picture
        })
        .on_submit(|s: &mut State, tx: &mut Tx| s.open_day(tx));
    tile(t, "write-tile", w, h)
        .fill(t.fill)
        .px(22.0)
        .py(20.0)
        .gap(3.0)
        .cursor(Cursor::Text)
        .child(icon(&theme::FEATHER, 30.0).color(t.on_fill).absolute(19.8, 17.0))
        .child(el().grow(1.0).min_h(36.0))
        .child(text("Today's note").font(style(21.0, 680.0, 27.0).tracking(-0.3)).color(t.on_fill).truncate())
        .child(input)
        // The note itself, once there is one.
        .on_press(|s: &mut State, tx: &mut Tx| if s.library.root.join(format!("{}.md", day())).is_file() { s.open_day(tx) } else { tx.focus(WRITE, false) })
}

fn lately(s: &State, t: &Theme, w: f32, h: Option<f32>) -> El {
    // As many as fit whole.
    let fit = h.map_or(6, |h| ((h - 20.0 - TITLE - 8.0 - 14.0) / 32.0).max(1.0) as usize);
    let rows = s.today.lately.iter().take(fit).enumerate().filter_map(|(i, path)| {
        let n = s.library.find(path)?;
        let title = name(&n.title, ZonedDateTime::now().date());
        let words = text(title.clone()).font(style(15.0, 600.0, 22.0)).color(t.ink).truncate();
        let item = link(format!("lately-{i}"), title).w_full().h(32.0).px(10.0).gap(9.0).items_center().radius(9.0).hover(t.hover);
        let item = item.child(icon(&theme::NOTE, 17.0).color(t.soft));
        Some(open(item.child(words), path.clone()))
    });
    let none = s.today.lately.is_empty().then(|| text("Other notes you write are listed here.").font(style(14.0, 400.0, 21.0)).color(t.faint).wrap().px(10.0));
    tile(t, "lately", w, h).px(12.0).pt(20.0).pb(14.0).child(title(t, &theme::CLOCK, "Lately").px(10.0).pb(8.0)).children(rows).children(none)
}

/// The height of the bar with the name and the window's buttons, and of all above the tiles.
const BAR: f32 = 52.0;
const HEAD: f32 = BAR + 6.0 + DAY.1;
/// The size of a day of the week at the top right.
const DAY: (f32, f32) = (42.0, 54.0);

/// The days of this week. Those with a note have a dot, and a press opens the note of a day.
fn strip(s: &State, t: &Theme, now: Date) -> El {
    let days = week(now).map(|day| {
        let on = day == now;
        let written = s.library.find(&s.library.root.join(format!("{day}.md"))).is_some();
        let (ink, soft) = if on { (t.on_fill, t.on_fill) } else { (t.ink, t.soft) };
        let dot = el().size(4.0, 4.0).radius(2.0);
        let said = format!("{}: {}", day.strftime("%A, %-d %B"), if written { "open its note" } else { "write a note" });
        let cell = col()
            .key(format!("day-{day}"))
            .role("button")
            .label(said.clone())
            .help(said)
            .focusable(true)
            .press_on_return()
            .size(DAY.0, DAY.1)
            .pt(5.0)
            .items_center()
            .radius(12.0)
            .cursor(Cursor::Pointer)
            .child(text(day.strftime("%a").to_string()).font(style(11.5, 500.0, 16.0)).color(soft))
            .child(text(day.day().to_string()).font(style(16.0, 640.0, 21.0)).color(ink))
            .child(if written { dot.fill(if on { t.on_fill } else { t.accent }) } else { dot });
        let cell = if on { cell.fill(t.fill) } else { cell.hover(t.hover) };
        cell.on_press(move |s: &mut State, tx: &mut Tx| s.open_date(day, tx))
    });
    row().key("week").role("group").label("This week").focus_group().gap(2.0).children(days)
}

fn head(s: &State, t: &Theme, dark: bool, maximized: bool, pad: f32, wide: f32) -> El {
    let now = ZonedDateTime::now();
    let day = text(now.strftime("%A").to_string()).font(style(28.0, 700.0, 33.0).tracking(-0.6)).color(t.ink);
    // With more than one workspace, which one this is.
    let which = if s.config.recent().len() > 1 { format!("  ·  {}", palette::workspace(&s.library.root)) } else { String::new() };
    let date = text(format!("{}{which}", now.strftime("%-d %B %Y"))).font(style(14.5, 400.0, 21.0)).color(t.soft).truncate();
    let named = col().grow(1.0).min_w(0.0).items_start().child(day).child(date);
    // Large text in a small window leaves no room for the week.
    let days = (wide > 500.0).then(|| strip(s, t, now.date()));
    let name = (wide > 500.0).then(|| text("Penguin Notes").font(style(14.5, 650.0, 20.0).tracking(-0.1)).color(t.ink));
    let brand = row().gap(9.0).items_center().child(icon(&theme::PENGUIN, 26.0).ml(-1.0)).children(name);
    let look = if dark { icon_button(t, "dark", "Light theme", &theme::SUN) } else { icon_button(t, "dark", "Dark theme", &theme::MOON) };
    // What is left between the name and the buttons is the notice's.
    let bar = row()
        .w_full()
        .h(BAR)
        .pr(8.0)
        .gap(2.0)
        .items_center()
        .child(brand)
        .child(all_notes(t, "Notes, folders, tasks and calendar (Ctrl+F)").ml(14.0))
        .child(row().w(0.0).grow(1.0).px(12.0).justify_end().child(notice(s, t)))
        .children(update::offer(s, t))
        .child(look.on_press(move |s: &mut State, tx: &mut Tx| palette::look(s, !dark, tx)))
        .child(icon_button(t, "settings", "Settings (Ctrl+,)", &theme::GEAR).on_press(|s: &mut State| s.show_settings()));
    col()
        .key("bar")
        .w_full()
        .h(HEAD)
        .pl(pad)
        .window_drag()
        .child(window_buttons(t, bar, maximized))
        .child(row().w_full().pt(6.0).pr(pad).gap(16.0).items_center().child(named).children(days))
}

pub fn view(s: &State, t: &'static Theme, dark: bool, maximized: bool, window: (f32, f32), narrow: bool) -> El {
    let pad = if narrow { 24.0 } else { 34.0 };
    let wide = (window.0 - 2.0 * pad).min(TILES.0);
    let edge = (window.0 - wide) / 2.0;
    let tiles = if narrow {
        let half = (wide - GAP) / 2.0;
        col()
            .gap(GAP)
            .child(todo(s, t, wide, None))
            .child(row().gap(GAP).child(keep(s, t, half, Some(210.0))).child(write(s, t, half, Some(210.0))))
            .children(later(s, t, wide))
            .child(lately(s, t, wide, None))
    } else {
        // What the heading and the line at the bottom leave.
        let high = (window.1 - HEAD - 22.0 - 20.0 - crate::palette::LINE).clamp(LOW, TILES.1);
        let left = ((wide - 2.0 * GAP) * 0.385).round();
        let right = wide - GAP - left;
        let half = (right - GAP) / 2.0;
        let top = ((high - GAP) * 0.54).round();
        let low = high - GAP - top;
        let below = row().gap(GAP).child(write(s, t, half, Some(low))).child(lately(s, t, half, Some(low)));
        row().gap(GAP).child(todo(s, t, left, Some(high))).child(col().gap(GAP).child(keep(s, t, right, Some(top))).child(below))
    };
    let body = col()
        .key("today-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_edge_fade(FADE)
        .scroll_margin(NAME)
        .child(row().w_full().justify_center().pt(22.0).pb(20.0).child(tiles));
    // A press on nothing still lets the user just start typing.
    col()
        .key("today")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(t.canvas)
        .on_press(|_: &mut State, tx: &mut Tx| tx.focus(WRITE, false))
        .child(head(s, t, dark, maximized, edge, wide).keeps_text_selection())
        .child(body)
}
