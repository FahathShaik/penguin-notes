//! The first screen: what to do today and later, the note to go on with, and a place to write in
//! today's.

use crate::list::Written;
use crate::state::{Filter, State};
use crate::theme::{self, Theme, style};
use crate::{editor, icon_button, notice, palette, update, window_buttons};
use jiff::ZonedDateTime;
use jiff::civil::Date;
use penguin_core::library::Note;
use penguin_core::md::{self, Todo};
use rune::{Cursor, El, Icon, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, icon, row, text, text_input};
use std::path::PathBuf;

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
    pub path: PathBuf,
    pub todo: Todo,
    /// Chosen for today. The others are for later.
    pub today: bool,
    /// Ticked here. It stays in the list, so a slip can be undone where it happened.
    pub done: bool,
}

/// What the screen lists. Gathered when it opens, so nothing moves while the user ticks.
#[derive(Default)]
pub struct Today {
    /// What is being typed in the place to go on with today's note.
    pub draft: TextEdit,
    /// The task being typed.
    pub adding: TextEdit,
    /// The tasks of one note are together.
    pub todo: Vec<Listed>,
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
        for n in &notes {
            let key = s.library.key(&n.path);
            for task in &n.todo {
                // Each choice is for one task, though another may have the same words.
                let chosen = plan.iter().position(|t| t.0 == key && t.1 == task.label).map(|i| plan.swap_remove(i));
                later += usize::from(chosen.is_none());
                if chosen.is_some() || later <= MOST {
                    todo.push(Listed { path: n.path.clone(), todo: task.clone(), today: chosen.is_some(), done: false });
                }
            }
        }
        let last = s.config.last_note().and_then(|key| notes.iter().find(|n| s.library.key(&n.path) == key));
        // Today's note has a tile of its own.
        let day = s.library.root.join(format!("{}.md", day()));
        let others = || notes.iter().filter(|n| n.path != day);
        let keep = last.filter(|n| n.path != day).or(others().next()).map(|n| n.path.clone());
        let ending = keep.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).map(|text| md::ending(&text, 3));
        let lately = others().filter(|n| Some(&n.path) != keep.as_ref()).take(4).map(|n| n.path.clone());
        let lone = keep.is_none() && !notes.is_empty();
        Today { todo, more: later.saturating_sub(MOST), lately: lately.collect(), ending: ending.unwrap_or_default(), lone, keep, ..Today::default() }
    }

    /// Lists a task just written at the end of a note, for today.
    /// Returns its place.
    pub fn add(&mut self, path: PathBuf, todo: Todo) -> usize {
        let at = self.todo.iter().rposition(|t| t.path == path).map_or(self.todo.len(), |i| i + 1);
        self.todo.insert(at, Listed { path, todo, today: true, done: false });
        at
    }

    /// The task listed under the one at `at`, or over it: those for today are above the others.
    fn beside(&self, at: usize, under: bool) -> Option<usize> {
        let listed = |today| self.todo.iter().enumerate().filter(move |(_, t)| t.today == today).map(|(i, _)| i);
        let order: Vec<usize> = listed(true).chain(listed(false)).collect();
        let place = order.iter().position(|&i| i == at)?;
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

/// A task in a list `w` wide.
fn task(t: &Theme, i: usize, item: &Listed, w: f32) -> El {
    let room = w - BESIDE;
    let label = item.todo.label.as_str();
    let font = style(15.0, 400.0, 23.0);
    let words = text(label).font(font).wrap().max_lines(LINES).help_when_truncated(label).grow(1.0).min_w(0.0);
    let words = if item.done { words.color(t.faint).strikes(editor::struck(label, font, room, t)) } else { words.color(t.ink) };
    // The icon of where it goes, seen when the task is pointed at or has the keyboard.
    let (to, glyph) = if item.today { ("Do it later (T)", &theme::MOON) } else { ("Do it today (T)", &theme::SUN) };
    let choose = icon_button(t, "choose", to, glyph).key(format!("choose-{i}")).size(MOVE.0, MOVE.1).radius(7.0).group_opacity(0.0, 1.0).tab_index(-1);
    // A done task has none, and keeps its place: its words must not wrap anew.
    let choose = if item.done { el().size(MOVE.0, MOVE.1) } else { choose.on_press(move |s: &mut State| s.choose(i)) };
    editor::sided(row(), label)
        .key(format!("todo-{i}"))
        .role("checkbox")
        .label(label)
        .checked(item.done)
        .focusable(true)
        .hover_group()
        .w_full()
        .pl(10.0)
        .pr(4.0)
        .py(5.0)
        .gap(11.0)
        .items_start()
        .radius(10.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        .child(el().pt(2.0).child(editor::tile(t, item.done)))
        .child(words)
        .child(choose)
        .on_press(move |s: &mut State| s.tick(i))
        .on_key(move |s: &mut State, key: &KeyEvent, tx: &mut Tx| {
            if matches!(key.key, Key::Up | Key::Down) {
                if let Some(next) = s.today.beside(i, key.key == Key::Down) {
                    tx.focus(format!("todo-{next}"), true);
                }
                return true;
            }
            let ours = matches!(&key.key, Key::Text(c) if c.eq_ignore_ascii_case("t"));
            if ours {
                s.choose(i);
            }
            ours
        })
}

/// The tasks for today or those for later, each note's under its name. The name stays in view
/// while its tasks scroll.
fn section(s: &State, t: &Theme, today: bool, w: f32) -> Vec<El> {
    let now = ZonedDateTime::now().date();
    let items: Vec<(usize, &Listed)> = s.today.todo.iter().enumerate().filter(|(_, item)| item.today == today).collect();
    let group = |tasks: &[(usize, &Listed)]| {
        let (first, path) = (tasks[0].0, tasks[0].1.path.clone());
        let title = s.library.find(&path).map(|n| name(&n.title, now)).unwrap_or_default();
        let said = title.clone();
        let words = text(title.clone()).font(style(12.5, 550.0, 18.0)).color(t.faint).truncate();
        let head = link(format!("from-{first}"), title).w_full().h(NAME).px(10.0).pt(3.0).items_center().fill(t.paper).sticky_top(0.0).child(words);
        let head = editor::sided(head, &said);
        col().w_full().child(open(head, path)).children(tasks.iter().map(|&(i, item)| task(t, i, item, w)))
    };
    items.chunk_by(|a, b| a.1.path == b.1.path).map(group).collect()
}

/// The place to add a task, at the foot of the list.
fn add(s: &State, t: &Theme) -> El {
    let input = text_input(&s.today.adding, style(15.0, 400.0, 22.0))
        .key(ADD)
        .label("Add a task for today")
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(t.ink)
        .caret(t.accent, t.accent.alpha(0.22))
        .placeholder("Add a task for today", t.faint)
        .on_edit(|s: &mut State| &mut s.today.adding)
        .on_submit(|s: &mut State, tx: &mut Tx| {
            if let Some(at) = s.add_task() {
                tx.scroll_into_view(format!("todo-{at}"));
            }
            tx.focus(ADD, false);
        });
    row()
        .w_full()
        .h(48.0)
        .px(22.0)
        .gap(11.0)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.line)
        .cursor(Cursor::Text)
        .child(row().size(19.0, 19.0).center().child(icon(&theme::PLUS, 19.0).color(t.faint)))
        .child(input)
        .on_press(|_: &mut State, tx: &mut Tx| tx.focus(ADD, false))
}

fn todo(s: &State, t: &Theme, w: f32, h: Option<f32>) -> El {
    let today = &s.today;
    let tile = tile(t, "todo", w, h).pt(20.0);
    let hint = |words: &'static str| text(words).font(style(14.0, 400.0, 21.0)).color(t.faint).wrap().px(10.0).pt(4.0);
    // The headings start in one column with the words of the tasks.
    let mut list = col().key("todo-list").w_full().px(12.0).pb(12.0).child(title(t, &theme::SUN, "Today").gap(12.0).px(10.0));
    let (now, later) = (section(s, t, true, w - 24.0), section(s, t, false, w - 24.0));
    if now.is_empty() {
        list = list.child(hint(if later.is_empty() {
            "Nothing yet. Tasks you write in any note gather here too."
        } else {
            "Point at a task below and press the sun to do it today."
        }));
    }
    list = list.children(now);
    if !later.is_empty() {
        list = list.child(title(t, &theme::MOON, "Later").gap(12.0).px(10.0).pt(22.0)).children(later);
    }
    if today.more > 0 {
        let words = format!("{} more", today.more);
        let more = link("more-tasks".into(), words.clone()).px(10.0).pt(12.0);
        let more = more.child(text(words).font(style(14.0, 550.0, 20.0)).color(t.accent));
        list = list.child(more.on_press(|s: &mut State, tx: &mut Tx| s.go_browse(Filter::Tasks, tx)));
    }
    // What Tab brings into view is clear of the name that stays at the top.
    let list = if h.is_some() { list.grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).scroll_margin(NAME) } else { list };
    tile.child(list).child(add(s, t))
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
    let fit = h.map_or(4, |h| ((h - 20.0 - TITLE - 8.0 - 46.0) / 32.0).max(1.0) as usize);
    let rows = s.today.lately.iter().take(fit).enumerate().filter_map(|(i, path)| {
        let n = s.library.find(path)?;
        let title = name(&n.title, ZonedDateTime::now().date());
        let words = text(title.clone()).font(style(15.0, 600.0, 22.0)).color(t.ink).truncate();
        let item = link(format!("lately-{i}"), title).w_full().h(32.0).px(10.0).gap(9.0).items_center().radius(9.0).hover(t.hover);
        let item = item.child(icon(&theme::NOTE, 17.0).color(t.soft));
        Some(open(item.child(words), path.clone()))
    });
    let all = match s.library.notes.iter().filter(|n| !n.deleted).count() {
        1 => "1 note".to_owned(),
        n => format!("All {n} notes"),
    };
    let more = link("all-notes".into(), all.clone()).w_full().h(32.0).px(10.0).gap(9.0).items_center().radius(9.0).hover(t.hover);
    let more = more.child(icon(&theme::BULLETS, 17.0).color(t.soft)).child(text(all).font(style(15.0, 450.0, 22.0)).color(t.soft));
    tile(t, "lately", w, h)
        .px(12.0)
        .pt(20.0)
        .pb(14.0)
        .child(title(t, &theme::CLOCK, "Lately").px(10.0).pb(8.0))
        .children(rows)
        .child(more.on_press(|s: &mut State, tx: &mut Tx| s.go_browse(Filter::All, tx)))
}

/// The height of the bar with the name and the window's buttons, and of all above the tiles.
const BAR: f32 = 52.0;
const HEAD: f32 = BAR + 12.0 + 80.0;

fn head(s: &State, t: &Theme, maximized: bool, pad: f32) -> El {
    let now = ZonedDateTime::now();
    let day = text(now.strftime("%A").to_string()).font(style(48.0, 740.0, 52.0).tracking(-1.7)).color(t.ink);
    // With more than one workspace, which one this is.
    let which = if s.config.recent().len() > 1 { format!("  ·  {}", palette::workspace(&s.library.root)) } else { String::new() };
    let date = text(format!("{}{which}", now.strftime("%-d %B %Y"))).font(style(16.0, 400.0, 24.0)).color(t.soft).truncate();
    let brand = row()
        .gap(9.0)
        .items_center()
        .child(icon(&theme::PENGUIN, 26.0).ml(-1.0))
        .child(text("Penguin Notes").font(style(14.5, 650.0, 20.0).tracking(-0.1)).color(t.ink));
    // What is left between the name and the buttons is the notice's.
    let bar = row()
        .w_full()
        .h(BAR)
        .pr(8.0)
        .gap(2.0)
        .items_center()
        .child(brand)
        .child(row().w(0.0).grow(1.0).px(12.0).justify_end().child(notice(s, t)))
        .children(update::offer(s, t));
    col()
        .key("bar")
        .w_full()
        .h(HEAD)
        .pl(pad)
        .window_drag()
        .child(window_buttons(t, bar, maximized))
        .child(col().w_full().pt(12.0).pr(pad).gap(4.0).items_start().child(day).child(date))
}

pub fn view(s: &State, t: &'static Theme, maximized: bool, window: (f32, f32), narrow: bool) -> El {
    let pad = if narrow { 24.0 } else { 34.0 };
    let wide = (window.0 - 2.0 * pad).min(TILES.0);
    let edge = (window.0 - wide) / 2.0;
    let tiles = if narrow {
        let half = (wide - GAP) / 2.0;
        col()
            .gap(GAP)
            .child(row().gap(GAP).child(keep(s, t, half, Some(248.0))).child(write(s, t, half, Some(248.0))))
            .child(todo(s, t, wide, None))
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
        .child(head(s, t, maximized, edge).keeps_text_selection())
        .child(body)
}
