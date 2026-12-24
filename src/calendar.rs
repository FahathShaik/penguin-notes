//! The calendar: a month with what is on each day, and beside it the day that is chosen.

use crate::state::State;
use crate::theme::{self, Theme, style};
use crate::today::{self, Listed, Shown};
use crate::{FADE, icon_button, palette};
use jiff::civil::Date;
use jiff::{ToSpan, ZonedDateTime};
use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, text};
use std::collections::{HashMap, HashSet};

/// What gets the keyboard when the calendar opens: the day that is chosen.
pub const DAY: &str = "chosen-day";
/// The space between the month and the day.
const GAP: f32 = 28.0;
/// The names of the days, over the month. It has six weeks always: nothing moves from one to the next.
const NAMES: f32 = 24.0;
const WEEKS: f32 = 6.0;
/// The line under the month that says what the dots are.
const LEGEND: f32 = 24.0;
/// The most tasks listed for a day. The list of tasks has all.
const MOST: usize = 100;

#[derive(Clone, Copy, Default)]
pub struct Calendar {
    /// The day that is chosen. It is in the month that is shown.
    pub day: Date,
}

impl Calendar {
    pub fn today() -> Calendar {
        Calendar { day: ZonedDateTime::now().date() }
    }

    /// Goes some months on, or back: to today if it is there, or else to the first day.
    fn turn(&mut self, months: i32, today: Date) {
        let month = self.day.first_of_month().saturating_add(months.months());
        self.day = if month == today.first_of_month() { today } else { month };
    }
}

pub fn key(day: Date) -> String {
    format!("cal-{day}")
}

/// What is on a day.
#[derive(Clone, Copy, Default)]
struct Marks {
    tasks: usize,
    late: bool,
    note: bool,
}

/// Whether a task is listed under `day`: on its own, and on today also when it was chosen for that.
fn is_on(item: &Listed, day: Date, today: Date) -> bool {
    item.due.as_ref().is_some_and(|d| d.day == day) || day == today && item.today && !item.is_late(today)
}

/// The tasks of a day by their time, those without one last.
pub fn of_day(s: &State, day: Date) -> Vec<usize> {
    let todo = &s.today.todo;
    let mut found: Vec<usize> = (0..todo.len()).filter(|&i| is_on(&todo[i], day, s.today.on)).collect();
    let time = |i: usize| todo[i].due.as_ref().filter(|d| d.day == day).and_then(|d| d.time);
    found.sort_by_key(|&i| (time(i).is_none(), time(i)));
    found
}

/// What is on the days of the six weeks from `first`.
fn marks(s: &State, first: Date) -> HashMap<Date, Marks> {
    let mut marks: HashMap<Date, Marks> = HashMap::new();
    let (last, today) = (first.saturating_add(41.days()), s.today.on);
    for item in s.today.todo.iter().filter(|t| !t.done) {
        let own = item.due.as_ref().map(|d| d.day);
        let chosen = (own != Some(today) && is_on(item, today, today)).then_some(today);
        for day in own.into_iter().chain(chosen).filter(|d| (first..=last).contains(d)) {
            let on = marks.entry(day).or_default();
            on.tasks += 1;
            on.late |= item.is_late(today);
        }
    }
    for day in written(s) {
        marks.entry(day).or_default().note = true;
    }
    marks
}

/// The days with a note of their own.
fn written(s: &State) -> HashSet<Date> {
    let days = s.library.notes.iter().filter(|n| !n.deleted && n.folder.is_empty());
    days.filter_map(|n| n.path.file_stem()?.to_str().filter(|name| name.len() == 10)?.parse().ok()).collect()
}

struct Sizes {
    grid: f32,
    panel: f32,
    /// The height of a week.
    week: f32,
    beside: bool,
}

impl Sizes {
    /// In a part of the window `room` wide, in a window `high`.
    fn of(room: f32, high: f32) -> Sizes {
        let room = room - 48.0;
        if room < 560.0 {
            let grid = room.min(520.0);
            return Sizes { grid, panel: grid, week: 48.0, beside: false };
        }
        // What is over and under the month.
        let week = (high - 48.0 - 66.0 - NAMES - LEGEND - 24.0 - palette::LINE) / WEEKS;
        let panel = (room.min(880.0) * 0.42).clamp(250.0, 360.0);
        let grid = (room.min(880.0) - GAP - panel).min(490.0).floor();
        Sizes { grid, panel, week: week.clamp(41.0, 76.0).floor(), beside: true }
    }

    fn width(&self) -> f32 {
        if self.beside { self.grid + GAP + self.panel } else { self.grid }
    }
}

/// How wide it all is.
pub fn width(room: f32) -> f32 {
    Sizes::of(room, 0.0).width()
}

pub fn title(s: &State) -> String {
    s.calendar.day.strftime("%B %Y").to_string()
}

/// The ways to other months. The month is said beside them when the title does not.
pub fn controls(s: &State, t: &Theme, said: bool) -> El {
    let turn = |months: i32| move |s: &mut State| s.calendar.turn(months, s.today.on);
    // As wide for every month, so the arrows stay under the pointer.
    let month = said.then(|| row().w(128.0).justify_end().pr(6.0).child(text(title(s)).font(style(14.0, 600.0, 20.0)).color(t.ink)));
    row()
        .gap(2.0)
        .items_center()
        .children(month)
        .child(icon_button(t, "cal-back", "Previous month (Page Up)", &theme::BACK).on_press(turn(-1)))
        .child(icon_button(t, "cal-next", "Next month (Page Down)", &theme::FORWARD).on_press(turn(1)))
}

fn on_key(s: &mut State, pressed: &KeyEvent, tx: &mut Tx) -> bool {
    let by = match pressed.key {
        _ if pressed.mods.cmd || pressed.mods.alt => return false,
        Key::Left => (-1).days(),
        Key::Right => 1.days(),
        Key::Up => (-7).days(),
        Key::Down => 7.days(),
        Key::PageUp => (-1).months(),
        Key::PageDown => 1.months(),
        Key::Home => s.today.on - s.calendar.day,
        _ => return false,
    };
    s.calendar.day = s.calendar.day.saturating_add(by);
    tx.focus(key(s.calendar.day), true);
    true
}

fn cell(s: &State, t: &Theme, day: Date, size: (f32, f32), on: Marks) -> El {
    let (chosen, today) = (day == s.calendar.day, day == s.today.on);
    let outside = day.month() != s.calendar.day.month();
    let mut said = day.strftime("%A, %-d %B").to_string();
    if on.tasks > 0 {
        said += &format!(", {} {}", on.tasks, if on.tasks == 1 { "task" } else { "tasks" });
    }
    if on.note {
        said += ", with a note";
    }
    let ink = match () {
        () if today => t.on_fill,
        () if outside => t.faint,
        () => t.ink,
    };
    let number = text(day.day().to_string()).font(style(14.5, if today || chosen { 680.0 } else { 500.0 }, 20.0)).color(ink);
    let number = row().size(28.0, 28.0).center().radius(14.0).child(number);
    let number = if today { number.fill(t.fill) } else { number };
    let tasks = (0..on.tasks.min(3)).map(|_| dot(t, on.late));
    let note = on.note.then(|| ring(t));
    let cell = col()
        .key(key(day))
        .role("button")
        .label(said)
        .focusable(true)
        .press_on_return()
        // One stop for Tab; the arrows go through the days.
        .tab_index(if chosen { 0 } else { -1 })
        .size(size.0, size.1)
        .pt(((size.1 - 40.0) / 2.0).max(1.0))
        .gap(4.0)
        .items_center()
        .radius(12.0)
        .cursor(Cursor::Pointer)
        .child(number)
        .child(row().h(6.0).gap(3.0).items_center().children(tasks).children(note));
    let cell = if chosen { cell.fill(t.pick) } else { cell.hover(t.hover) };
    cell.on_key(on_key).on_press(move |s: &mut State, tx: &mut Tx| {
        s.calendar.day = day;
        // The arrows go on from here.
        tx.focus(key(day), false);
    })
}

/// A task on its day. A late one is longer: some accents are as red as it is.
fn dot(t: &Theme, late: bool) -> El {
    let (wide, ink) = if late { (10.0, t.danger) } else { (5.0, t.accent) };
    el().size(wide, 5.0).radius(2.5).fill(ink)
}

fn ring(t: &Theme) -> El {
    el().size(6.0, 6.0).radius(3.0).border(1.5, t.soft)
}

fn legend(t: &Theme) -> El {
    let said = [(dot(t, false), "Task"), (dot(t, true), "Late"), (ring(t), "Day's note")];
    let said = said.map(|(mark, words)| row().gap(6.0).items_center().child(mark).child(text(words).font(style(12.0, 500.0, 16.0)).color(t.faint)));
    row().w_full().h(LEGEND).gap(18.0).items_end().justify_center().children(said)
}

fn month(s: &State, t: &Theme, sizes: &Sizes) -> El {
    let first = today::week(s.calendar.day.first_of_month()).next().unwrap_or_default();
    let marks = marks(s, first);
    let wide = sizes.grid / 7.0;
    let names = today::week(first).map(|day| {
        let name = text(day.strftime("%a").to_string()).font(style(12.0, 500.0, 16.0)).color(t.faint);
        row().size(wide, NAMES).justify_center().child(name)
    });
    let weeks = (0..6i64).map(|week| {
        row().children((0..7i64).map(|day| {
            let day = first.saturating_add((week * 7 + day).days());
            cell(s, t, day, (wide, sizes.week), marks.get(&day).copied().unwrap_or_default())
        }))
    });
    col().key("month").role("group").label(title(s)).w(sizes.grid).child(row().children(names)).children(weeks).child(legend(t))
}

/// The note of the day that is chosen, or a way to write one.
fn note(s: &State, t: &Theme, day: Date) -> El {
    let note = s.library.find(&s.library.root.join(format!("{day}.md"))).filter(|n| !n.deleted);
    let (said, words, ink) = match note {
        Some(n) if n.preview.is_empty() => ("Open this day's note", "Open this day's note", t.ink),
        Some(n) => ("Open this day's note", n.preview.as_str(), t.ink),
        None => ("Write a note for this day", "Write a note for this day", t.faint),
    };
    let glyph = if note.is_some() { &theme::NOTE } else { &theme::RENAME };
    row()
        .key("cal-note")
        .role("button")
        .label(said)
        .focusable(true)
        .press_on_return()
        .w_full()
        .h(40.0)
        .px(10.0)
        .gap(11.0)
        .items_center()
        .radius(10.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        .child(icon(glyph, 19.0).color(t.soft))
        .child(text(words.to_owned()).font(style(14.5, 400.0, 21.0)).color(ink).truncate())
        .on_press(move |s: &mut State, tx: &mut Tx| s.open_date(day, tx))
}

fn chosen(s: &State, t: &Theme, sizes: &Sizes) -> El {
    let (day, on) = (s.calendar.day, s.today.on);
    let name = if day == on { day.strftime("Today, %-d %B") } else { day.strftime("%A, %-d %B") }.to_string();
    let name = text(name).font(style(16.0, 650.0, 22.0).tracking(-0.1)).color(t.ink).truncate();
    let tasks = of_day(s, day);
    let (wide, bells) = (sizes.panel - 24.0, s.reminds_after());
    let rows = tasks.iter().take(MOST).map(|&i| {
        let item = &s.today.todo[i];
        let note = s.library.find(&item.path).map(|n| today::name(&n.title, on));
        today::task(t, item, Shown { width: wide, on, day: Some(day), sought: &[], note, bells })
    });
    let more = tasks.len().saturating_sub(MOST);
    let more = (more > 0).then(|| text(format!("{more} more in Tasks")).font(style(13.0, 500.0, 20.0)).color(t.faint).px(10.0).pt(6.0));
    let none = tasks.is_empty().then(|| text("No tasks").font(style(14.0, 400.0, 21.0)).color(t.faint).px(10.0).pt(4.0));
    let list = col().key("cal-tasks").w_full().px(12.0).pb(8.0).children(rows).children(more).children(none);
    let list = if sizes.beside { list.grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(FADE) } else { list.min_h(76.0) };
    let foot = col().w_full().px(12.0).pt(4.0).child(note(s, t, day)).child(today::add(s, t, "Add a task for this day", true));
    let panel = col().key("cal-day").w(sizes.panel).radius(18.0).fill(t.canvas).child(row().w_full().px(22.0).pt(16.0).pb(6.0).child(name));
    let panel = panel.child(list).child(foot);
    if sizes.beside { panel.h(NAMES + WEEKS * sizes.week + LEGEND) } else { panel }
}

/// All under the title, in a part of the window `room` wide, in a window `high`.
pub fn view(s: &State, t: &Theme, room: f32, high: f32) -> El {
    let sizes = Sizes::of(room, high);
    let (month, day) = (month(s, t, &sizes), chosen(s, t, &sizes));
    let both = if sizes.beside { row().gap(GAP).items_start() } else { col().gap(16.0) };
    col()
        .key("calendar")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_edge_fade(FADE)
        .child(row().w_full().justify_center().pt(4.0).pb(20.0).child(both.child(month).child(day)))
}
