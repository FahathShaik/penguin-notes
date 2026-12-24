//! Every open task: the late ones first, then those for today, those to come by their day, and
//! those without one.

use crate::list::{nothing, scroller};
use crate::state::State;
use crate::theme::{Theme, style};
use crate::today::{self, Listed, Shown};
use jiff::civil::Date;
use penguin_core::find;
use rune::{El, GrowthSpec, col, el, row, text};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

const HEAD: f32 = 46.0;
/// About how high a task is before it is drawn, and its day under it.
const TASK: f32 = 33.0;
const DAY: f32 = 18.0;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Group {
    Late,
    Today,
    Coming,
    Undated,
}

impl Group {
    fn of(s: &State, item: &Listed) -> Group {
        match item {
            _ if item.is_late(s.today.on) => Group::Late,
            _ if item.today => Group::Today,
            _ if item.due.is_some() => Group::Coming,
            _ => Group::Undated,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Group::Late => "Late",
            Group::Today => "Today",
            Group::Coming => "Coming up",
            Group::Undated => "No date",
        }
    }
}

/// A row of the list. Tasks have their place in `Today::todo`.
#[derive(Clone, Copy)]
enum Line {
    Head(Group),
    Task(usize),
}

impl Line {
    fn key(self, s: &State) -> String {
        match self {
            Line::Head(group) => format!("group-{}", group.name()),
            Line::Task(i) => format!("todo-{}", s.today.todo[i].id),
        }
    }
}

/// What is said of a day, in small letters: as it is under a task, and in full.
fn said(group: Group, day: Date, on: Date) -> String {
    let head = if matches!(group, Group::Late | Group::Today) { group.name() } else { "" };
    format!("{head} {} {}", today::when(day, on), day.strftime("%A %-d %B %Y")).to_lowercase()
}

/// The tasks to list, each with its group: those that have every word looked for, in their own
/// words, in what is said of their day or in the name of their note.
fn sorted(s: &State) -> Vec<(Group, usize)> {
    let (words, all) = (find::words(&s.query.text), &s.today.todo);
    let mut order = Vec::new();
    // By their files, looked up once: a library can have thousands.
    let titles: HashMap<&Path, &str> =
        if words.is_empty() { HashMap::new() } else { s.library.notes.iter().map(|n| (n.path.as_path(), n.title.as_str())).collect() };
    let mut named = String::new();
    // Many tasks have the same day. Those chosen for today are said to be for today as well.
    let mut days: HashMap<(Group, Date), String> = HashMap::new();
    for (i, item) in all.iter().enumerate() {
        if !words.is_empty() {
            if i == 0 || all[i - 1].path != item.path {
                named = titles.get(item.path.as_path()).map(|title| today::name(title, s.today.on).to_lowercase()).unwrap_or_default();
            }
            let label = item.todo.label.to_lowercase();
            let own = |w: &String| label.contains(w) || named.contains(w);
            if !words.iter().all(own) {
                let group = Group::of(s, item);
                let day = item.due.as_ref().map(|d| d.day).or((group == Group::Today).then_some(s.today.on));
                let Some(day) = day else { continue };
                let said = days.entry((group, day)).or_insert_with(|| said(group, day, s.today.on));
                if !words.iter().all(|w| own(w) || said.split(' ').any(|s| s.starts_with(w.as_str()))) {
                    continue;
                }
            }
        }
        order.push((Group::of(s, item), i));
    }
    // The rest stay in the order of their notes.
    let day = |group, i: usize| all[i].due.as_ref().filter(|_| matches!(group, Group::Late | Group::Coming)).map(|d| (d.day, d.time.is_none(), d.time));
    order.sort_by_key(|&(group, i)| (group, day(group, i)));
    order
}

fn lines(s: &State) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut last = None;
    for (group, i) in sorted(s) {
        if last != Some(group) {
            lines.push(Line::Head(group));
        }
        lines.push(Line::Task(i));
        last = Some(group);
    }
    lines
}

/// Whether the task at `at` is listed.
pub fn lists(s: &State, at: usize) -> bool {
    sorted(s).iter().any(|&(_, i)| i == at)
}

/// The first task, for the keyboard.
pub fn first(s: &State) -> Option<String> {
    sorted(s).first().map(|&(_, i)| Line::Task(i).key(s))
}

/// The list, `width` wide, under a place to add a task.
pub fn view(s: &State, t: &'static Theme, width: f32) -> El {
    let add = today::add(s, t, "Add a task, such as “call Bo @friday”", false).w(width);
    let lines: Rc<[Line]> = lines(s).into();
    let list = if lines.is_empty() {
        nothing(t, if s.query.text.trim().is_empty() { "Nothing left to do" } else { "No tasks match" })
    } else {
        rows(s, t, lines, width)
    };
    col().w_full().grow(1.0).min_h(0.0).items_center().child(add).child(list)
}

fn rows(s: &State, t: &'static Theme, lines: Rc<[Line]>, width: f32) -> El {
    let (keys, heights) = (lines.iter().map(|l| l.key(s)).collect::<Vec<_>>(), lines.clone());
    let sought: Rc<[String]> = find::words(&s.query.text).into();
    // What the tasks are for stays in view while the list scrolls.
    let heads: Vec<usize> = (0..lines.len()).filter(|&at| matches!(lines[at], Line::Head(_))).collect();
    let rows = col()
        .key("rows")
        .role("list")
        // One stop for Tab; the arrows go through the tasks.
        .focus_group()
        .focus_group_memory(true)
        .w(width)
        .growth(GrowthSpec::default())
        .virtual_rows(
            lines.len(),
            TASK,
            move |_: &State, i| keys[i].clone().into(),
            move |s: &State, i| match lines[i] {
                Line::Head(group) => {
                    let name = text(group.name()).font(style(16.0, 650.0, 22.0).tracking(-0.1)).color(t.ink);
                    row().w_full().h(HEAD).px(10.0).pb(6.0).items_end().fill(t.paper).child(name)
                }
                Line::Task(i) => s.today.todo.get(i).map_or(el(), |item| {
                    let note = s.library.find(&item.path).map(|n| today::name(&n.title, s.today.on));
                    today::task(t, item, Shown { width, on: s.today.on, day: None, sought: &sought, note, bells: s.reminds_after() })
                }),
            },
        )
        .virtual_row_heights(move |s: &State, i| match heights[i] {
            Line::Head(_) => HEAD,
            Line::Task(i) => TASK + if s.today.todo.get(i).is_some_and(|item| item.due.is_some()) { DAY } else { 0.0 },
        })
        .virtual_sticky_headers(heads);
    // What the arrows bring into view is clear of the heading.
    scroller(rows).scroll_margin(HEAD)
}
