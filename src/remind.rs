//! Reminders: while the app is open, a task that has a time is said on the desktop when it comes.

use crate::state::{State, shortened};
use crate::{APP_ID, today};
use jiff::ZonedDateTime;
use jiff::civil::DateTime;
use penguin_core::dates::TIME;
use penguin_core::due;
use penguin_core::library::Library;
use penguin_core::md::Todo;
use rune::{AppHandle, Tx};
use rune_notify::{Identity, Notification};
use std::path::PathBuf;
use std::time::Duration;

/// More at one moment, as after the computer slept, are said together.
const APART: usize = 3;
/// The longest wait before the clock is read again. It goes on while a computer sleeps, and a
/// wait does not.
const LOOK_EVERY: Duration = Duration::from_secs(60);
const DONE: &str = "done";

/// A task whose time has come.
#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    pub at: DateTime,
    pub path: PathBuf,
    pub todo: Todo,
}

/// The tasks due after `from` and up to `now`, the first ones first, and when the next one is.
pub fn between(library: &Library, from: DateTime, now: DateTime) -> (Vec<Reminder>, Option<DateTime>) {
    let (mut due, mut next) = (Vec::new(), None::<DateTime>);
    for note in library.notes.iter().filter(|n| !n.deleted) {
        for &(at, i) in &note.times {
            if at > now {
                next = Some(next.map_or(at, |next| next.min(at)));
            } else if at > from
                && let Some(todo) = note.todo.get(i)
            {
                due.push(Reminder { at, path: note.path.clone(), todo: todo.clone() });
            }
        }
    }
    due.sort_by_key(|r| r.at);
    (due, next)
}

/// Says who the notifications are from, and does what is pressed on them.
pub fn listen(app: AppHandle<State>) {
    // Without a name for the app, Windows shows none: the reminder is then said in the window.
    let _ = rune_notify::register(&Identity::new(APP_ID, "Penguin Notes").icon_name(APP_ID));
    rune_notify::prepare();
    rune_notify::on_click(move |click| {
        let done = click.action() == Some(DONE);
        if !done {
            match click.activation_token() {
                Some(token) => app.activate(token),
                None => app.open(),
            }
        }
        let task = click.get("note").zip(click.get("task")).map(|(note, task)| (PathBuf::from(note), task.to_owned()));
        app.update(move |s: &mut State, tx: &mut Tx| match task {
            Some((path, task)) if done => s.tick_reminded(&path, &task),
            Some((path, _)) => s.open_reminded(&path, tx),
            None => s.go_today(tx),
        });
    });
}

fn post(s: &State, r: &Reminder) -> bool {
    let words = due::due(&r.todo.label).map_or(r.todo.label.clone(), |due| due.apart(&r.todo.label).into_owned());
    let note = s.library.find(&r.path).map(|n| today::name(&n.title, r.at.date())).unwrap_or_default();
    let path = r.path.to_string_lossy().into_owned();
    let said = Notification::new(format!("{}-{path}-{}", r.at, r.todo.label), words)
        .body(format!("{}  ·  {note}", r.at.strftime(TIME)))
        .info("note", path)
        .info("task", r.todo.label.as_str())
        .action(DONE, "Mark as done")
        .sound(true);
    rune_notify::post(&said)
}

/// Says what became due since the last look, and asks to be called for the next one. Returns
/// whether the window has something to show.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let now = ZonedDateTime::now().datetime();
    let from = s.reminded.replace(now).unwrap_or(now);
    if !s.config.reminders() || !s.has_library() {
        return false;
    }
    let (due, next) = between(&s.library, from, now);
    if let Some(next) = next {
        let left = Duration::try_from(next.duration_since(now)).unwrap_or_default();
        tx.wake_after(left.min(LOOK_EVERY));
    }
    if due.is_empty() {
        return false;
    }
    // Tests and pictures say nothing on the desktop.
    let said = !rune_notify::is_headless()
        && if due.len() > APART {
            let words = format!("{} tasks are due", due.len());
            rune_notify::post(&Notification::new("many", words).body("Open Penguin Notes to see them").sound(true))
        } else {
            // Each is tried, whatever became of the others.
            due.iter().filter(|r| !post(s, r)).count() == 0
        };
    if !said {
        s.notice = Some(match due.as_slice() {
            [one] => format!("Due now: {}", shortened(&one.todo.label)),
            many => format!("{} tasks are due", many.len()),
        });
    }
    !said
}
