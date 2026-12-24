//! The window driven by real presses and keys, hit-tested where things are drawn, with no display.

use super::*;
use crate::list::Written;
use crate::state::SAVE_AFTER;
use jiff::ZonedDateTime;
use rune::{Env, Ime, Key, KeyEvent, Mods, Runtime};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

struct Window {
    rt: Runtime<State>,
    root: PathBuf,
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        let _ = fs::remove_dir_all(self.root.with_extension("settings"));
    }
}

impl Window {
    /// The window with its one note open.
    fn open(name: &str, text: &str) -> Window {
        let mut w = Window::today(name, text);
        w.press("keep");
        w.settle();
        assert_eq!(w.rt.state.screen(), Screen::Page);
        w
    }

    fn today(name: &str, text: &str) -> Window {
        let mut w = Window::unsettled(name, text);
        w.settle();
        w
    }

    /// Opens the list of all notes, from wherever the window is.
    fn browse(&mut self) {
        while self.rt.state.screen() == Screen::Page {
            self.key(Key::Escape, Mods::NONE);
        }
        if self.rt.state.screen() == Screen::Today {
            self.settle();
            self.press("all-notes");
        }
        self.settle();
    }

    /// Opens another note as the user would.
    fn go(&mut self, name: &str) {
        self.browse();
        self.press(&self.row(name));
    }

    /// Goes to a place in the sidebar, or in the menu of a narrow window.
    fn place(&mut self, key: &str) {
        self.browse();
        if self.rt.presented("side").is_none() {
            self.press("places");
            self.settle();
        }
        self.press(key);
        self.settle();
    }

    fn sized(name: &str, text: &str, size: (f32, f32)) -> Window {
        let mut w = Window::unsettled_at(name, text, size);
        w.settle();
        w
    }

    fn unsettled(name: &str, text: &str) -> Window {
        Window::unsettled_at(name, text, SIZE)
    }

    fn unsettled_at(name: &str, text: &str, size: (f32, f32)) -> Window {
        let root = std::env::temp_dir().join(format!("penguin-ui-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Note.md"), text).unwrap();
        let rt = app(root.with_extension("settings"), Some(root.clone())).headless_runtime(size, Env::new(false, 1.0));
        let mut w = Window { rt, root };
        w.rt.frame(0.0);
        w
    }

    fn settle(&mut self) {
        for _ in 0..90 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn text(&self) -> &str {
        &self.rt.state.doc.as_ref().unwrap().edit.text
    }

    fn file(&self) -> String {
        fs::read_to_string(self.root.join("Note.md")).unwrap()
    }

    fn rect(&self, key: &str) -> [f32; 4] {
        self.rt.presented(key).unwrap_or_else(|| panic!("{key} is not on screen")).0
    }

    /// A press and release at a point, as the pointer sends them.
    fn press_at(&mut self, x: f32, y: f32) {
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.rt.frame(1.0 / 60.0);
    }

    fn press(&mut self, key: &str) {
        let [x, y, w, h] = self.rect(key);
        self.press_at(x + w / 2.0, y + h / 2.0);
    }

    fn caret(&mut self, at: usize) {
        let [x, y, w, _] = self.rect(editor::FIELD);
        self.press_at(x + w - 2.0, y.max(60.0) + 4.0);
        assert!(self.rt.elements().iter().any(|e| e.focused && e.key.as_deref() == Some(editor::FIELD)));
        self.rt.state.doc.as_mut().unwrap().edit.set_caret(at);
        self.settle();
    }

    fn kind(&mut self, text: &str) {
        self.rt.ime(Ime::Commit(text.into()));
        self.rt.frame(1.0 / 60.0);
    }

    fn key(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.rt.frame(1.0 / 60.0);
    }
}

#[test]
fn every_press_on_a_checkbox_flips_it_however_fast() {
    let mut w = Window::open("checkbox", "# T\n\n- [ ] one\n- [x] two\n");
    let second = w.text().find("- [x]").unwrap();
    for i in 1..=5 {
        w.press("task-5");
        assert_eq!(w.text().contains("- [x] one"), i % 2 == 1, "press {i}");
    }
    assert!(w.text().contains("- [x] two"));
    w.press(&format!("task-{second}"));
    assert_eq!(w.text(), "# T\n\n- [x] one\n- [ ] two\n");
}

#[test]
fn a_checkbox_is_drawn_beside_its_own_line() {
    let w = Window::open("beside", "# T\n\n- [ ] one\n- [ ] two\n");
    for at in [5, 15] {
        let [_, y, _, h] = w.rect(&format!("task-{at}"));
        let line = w.rt.text_line(editor::FIELD, at + 6).expect("the task's line").rect;
        assert!((y + h / 2.0 - (line[1] + line[3] / 2.0)).abs() < 3.0, "box centre {} line {line:?}", y + h / 2.0);
    }
}

#[test]
fn ticking_does_not_scroll_or_move_the_caret() {
    let text = format!("# T\n{}- [ ] far\n", "word\n".repeat(200));
    let mut w = Window::open("still", &text);
    w.caret(0);
    w.key(Key::End, CTRL);
    w.settle();
    let task = format!("task-{}", text.find("- [ ]").unwrap());
    let before = w.rect(&task);
    w.press(&task);
    w.settle();
    assert_eq!(w.rect(&task), before);
    assert_eq!(w.rt.state.doc.as_ref().unwrap().edit.focus, text.len());
}

#[test]
fn checkboxes_far_down_a_long_note_appear_and_work() {
    let text = format!("# T\n{}", "- [ ] item\nsome words\n".repeat(1500));
    let mut w = Window::open("far", &text);
    w.caret(0);
    for (key, at) in [(Key::End, text.rfind("- [ ]").unwrap()), (Key::Home, 4)] {
        w.key(key, CTRL);
        w.settle();
        w.press(&format!("task-{at}"));
        assert_eq!(&w.text()[at..at + 5], "- [x]");
    }
    assert_eq!(w.text().matches("- [x]").count(), 2);
    let drawn = w.rt.elements().iter().filter(|e| e.role == "checkbox").count();
    assert!(drawn < 120, "{drawn} checkboxes drawn");
}

#[test]
fn every_task_typed_at_the_end_of_a_note_gets_its_checkbox() {
    let mut w = Window::open("grow", "Test\n- [ ] Apple");
    w.caret(16);
    for word in ["Ball", "Cat", "Dog", "Elephant", "Fish", "Gun", "Hut", "Ice", "Jack"] {
        w.key(Key::Enter, Mods::NONE);
        let at = w.text().rfind("- [ ]").unwrap();
        assert!(w.rt.presented(&format!("task-{at}")).is_some(), "no box beside the line for {word}");
        w.kind(word);
        w.settle();
        assert!(w.rt.presented(&format!("task-{at}")).is_some(), "no box beside {word}");
    }
}

#[test]
fn checkboxes_on_screen_stay_when_the_rest_of_a_long_note_is_deleted() {
    let text = format!("# T\n{}", "- [ ] item\nsome words\n".repeat(1500));
    let mut w = Window::open("cut", &text);
    w.caret(0);
    w.key(Key::Home, CTRL);
    w.settle();
    w.rt.state.doc.as_mut().unwrap().edit.set_selection(4 + 22 * 5, text.len());
    w.key(Key::Backspace, Mods::NONE);
    assert_eq!(w.text().matches("- [ ]").count(), 5);
    for i in 0..5 {
        assert!(w.rt.presented(&format!("task-{}", 4 + 22 * i)).is_some(), "box {i}");
    }
}

#[test]
fn a_note_is_whole_in_the_first_frame_after_switching_to_it() {
    let long = format!("# Long\n\n{}", "- [ ] item\nwords\n".repeat(60));
    let mut w = Window::open("switching", "# T\n\n- [x] one\n  - [x] nested\n- [ ] two");
    fs::write(w.root.join("Long.md"), &long).unwrap();
    w.wait();
    let boxes = |w: &Window| {
        let keys = w.rt.elements().into_iter().filter(|e| e.role == "checkbox").filter_map(|e| e.key);
        keys.filter_map(|k| w.rt.presented(&k).map(|p| (k, p))).collect::<Vec<_>>()
    };
    // Leave the long note scrolled to its end, so it opens there.
    w.go("Long.md");
    w.settle();
    w.caret(0);
    w.key(Key::End, CTRL);
    w.settle();
    assert!(w.rt.state.scroll > 500.0);
    for name in ["Note.md", "Long.md", "Note.md"] {
        w.go(name);
        let first = boxes(&w);
        w.settle();
        let last = boxes(&w);
        let [_, top, _, high] = w.rect(editor::VIEWPORT);
        let seen: Vec<_> = last.iter().filter(|b| b.1.0[1] > top && b.1.0[1] < top + high).collect();
        assert!(!seen.is_empty(), "{name}");
        for b in seen {
            assert!(first.contains(b), "{name}: {b:?} was {:?}", first.iter().find(|f| f.0 == b.0));
        }
    }
}

#[test]
fn typing_goes_where_the_user_pressed() {
    let mut w = Window::open("typing", "# Title\n\nHello **bold** world\n");
    let end = w.text().trim_end().len();
    let line = w.rt.text_line(editor::FIELD, end).unwrap().rect;
    w.press_at(line[0] + line[2] + 200.0, line[1] + line[3] / 2.0);
    w.kind("!");
    assert_eq!(w.text(), "# Title\n\nHello **bold** world!\n");
}

#[test]
fn return_and_backspace_follow_the_list() {
    let mut w = Window::open("list", "- [x] a");
    w.caret(7);
    w.key(Key::Enter, Mods::NONE);
    w.kind("b");
    assert_eq!(w.text(), "- [x] a\n- [ ] b");
    w.key(Key::Enter, Mods::NONE);
    w.key(Key::Enter, Mods::NONE);
    assert_eq!(w.text(), "- [x] a\n- [ ] b\n");
    w.key(Key::Enter, Mods::NONE);
    w.kind("plain");
    assert_eq!(w.text(), "- [x] a\n- [ ] b\n\nplain");
}

#[test]
fn undo_returns_a_tick_and_a_list_change() {
    let mut w = Window::open("undo", "- [ ] a");
    w.press("task-0");
    w.caret(7);
    w.key(Key::Enter, Mods::NONE);
    w.key(Key::Command('z'), CTRL);
    w.key(Key::Command('z'), CTRL);
    assert_eq!(w.text(), "- [ ] a");
}

#[test]
fn edits_save_themselves_and_reading_does_not_write() {
    let raw = "# T\r\n\r\nend\r\n";
    let mut w = Window::open("autosave", raw);
    let before = fs::metadata(w.root.join("Note.md")).unwrap().modified().unwrap();
    w.press_at(700.0, 150.0);
    w.key(Key::Right, Mods::NONE);
    std::thread::sleep(SAVE_AFTER + Duration::from_millis(50));
    w.settle();
    assert_eq!(fs::metadata(w.root.join("Note.md")).unwrap().modified().unwrap(), before);

    w.caret(w.text().len() - 1);
    w.kind("!");
    std::thread::sleep(SAVE_AFTER + Duration::from_millis(50));
    w.settle();
    assert_eq!(w.file(), "# T\r\n\r\nend!\r\n");
}

#[test]
fn switching_notes_saves_the_one_left_behind() {
    let mut w = Window::open("switch", "first");
    w.caret(5);
    w.kind("!");
    w.key(Key::Command('n'), CTRL);
    w.settle();
    assert_eq!(w.file(), "first!");
    assert_eq!(w.text(), "");
    w.kind("second");
    assert_eq!(w.text(), "second");
}

#[test]
fn the_caret_stays_on_screen_while_typing_past_the_bottom() {
    let mut w = Window::open("follow", &"line\n".repeat(100));
    w.caret(500);
    for _ in 0..5 {
        w.key(Key::Enter, Mods::NONE);
    }
    w.settle();
    let info = w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(editor::FIELD)).unwrap();
    let caret = info.caret.expect("a caret");
    let view = w.rect(editor::VIEWPORT);
    assert!(caret[1] >= view[1] && caret[1] + caret[3] <= view[1] + view[3], "caret {caret:?} view {view:?}");
}

impl Window {
    /// Waits for work that is due after a pause, such as an autosave or an outside change.
    fn wait(&mut self) {
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(100));
            self.settle();
        }
    }

    fn restart(&mut self) {
        assert!(self.rt.state.finish());
        self.rt = app(self.root.with_extension("settings"), None).headless_runtime(SIZE, Env::new(false, 1.0));
        self.rt.frame(0.0);
        self.settle();
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.root).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.retain(|n| n != ".penguin");
        names.sort();
        names
    }

    fn notice(&self) -> &str {
        self.rt.state.notice.as_deref().unwrap_or("")
    }

    fn row(&self, name: &str) -> String {
        format!("note:{}", penguin_core::disk::real(&self.root).unwrap().join(name).components().collect::<PathBuf>().display())
    }
}

/// The key of shortcuts: Ctrl, or ⌘ on a Mac.
const CTRL: Mods = Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), ..Mods::NONE };
/// The keys to the ends of a line. A Mac's Home and End go to those of the note.
const LINE_ENDS: [(Key, Mods); 2] =
    if cfg!(target_os = "macos") { [(Key::Left, CTRL), (Key::Right, CTRL)] } else { [(Key::Home, Mods::NONE), (Key::End, Mods::NONE)] };

/// The key that goes back. On a Mac, Option with an arrow moves by words.
const BACK: (Key, Mods) = if cfg!(target_os = "macos") { (Key::Command('['), CTRL) } else { (Key::Left, Mods { alt: true, ..Mods::NONE }) };

#[test]
fn the_first_run_asks_for_a_folder_and_opens_nothing() {
    let settings = std::env::temp_dir().join(format!("penguin-first-{}", std::process::id()));
    let _ = fs::remove_dir_all(&settings);
    let mut rt = app(settings.clone(), None).headless_runtime(SIZE, Env::new(false, 1.0));
    rt.frame(0.0);
    assert!(rt.presented("choose").is_some());
    rt.key(KeyEvent { key: Key::Command('n'), mods: CTRL });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.doc.is_none() && !settings.exists());
}

#[test]
fn a_missing_folder_is_explained_on_the_welcome_page() {
    let mut w = Window::open("missing", "x");
    assert!(w.rt.state.finish());
    fs::rename(&w.root, w.root.with_extension("away")).unwrap();
    w.rt = app(w.root.with_extension("settings"), None).headless_runtime(SIZE, Env::new(false, 1.0));
    w.rt.frame(0.0);
    assert!(w.rt.presented("choose").is_some() && w.notice().starts_with("Could not open"));
    fs::rename(w.root.with_extension("away"), &w.root).unwrap();
}

#[test]
fn a_new_notes_file_follows_its_title_until_the_user_leaves_it() {
    let mut w = Window::open("naming", "old");
    w.key(Key::Command('n'), CTRL);
    w.settle();
    assert_eq!(w.files(), ["Note.md"], "an empty note is not written");
    w.kind("# Gro");
    w.wait();
    assert_eq!(w.files(), ["Gro.md", "Note.md"]);
    w.kind("ceries");
    w.wait();
    assert_eq!(w.files(), ["Groceries.md", "Note.md"]);
    w.go("Note.md");
    w.go("Groceries.md");
    w.settle();
    w.caret(w.text().len());
    w.kind(" and more");
    w.wait();
    assert_eq!(w.files(), ["Groceries.md", "Note.md"]);
    assert_eq!(fs::read_to_string(w.root.join("Groceries.md")).unwrap(), "# Groceries and more");
}

#[test]
fn days_are_counted_by_the_calendar() {
    let now: ZonedDateTime = "2026-12-22T17:00[Asia/Riyadh]".parse().unwrap();
    for (then, group, short, full) in [
        ("2026-12-22T17:05", "Today", "5:05 PM", "Today 5:05 PM"),
        ("2026-12-22T00:05", "Today", "12:05 AM", "Today 12:05 AM"),
        ("2026-12-21T23:59", "Yesterday", "11:59 PM", "Yesterday 11:59 PM"),
        ("2026-12-21T00:01", "Yesterday", "12:01 AM", "Yesterday 12:01 AM"),
        ("2026-12-20T23:00", "Last 7 days", "Sunday", "Sunday 11:00 PM"),
        ("2026-12-15T09:00", "December", "15 Dec", "15 December, 9:00 AM"),
        ("2025-12-22T09:00", "2025", "22 Dec", "22 December 2025, 9:00 AM"),
    ] {
        let then: ZonedDateTime = format!("{then}[Asia/Riyadh]").parse().unwrap();
        let w = Written::new(SystemTime::try_from(&then).unwrap(), &now).unwrap();
        assert_eq!((w.group().as_str(), w.short().as_str(), w.full().as_str()), (group, short, full), "{then}");
    }
}

#[test]
fn a_plain_first_line_looks_like_a_title_and_the_file_is_left_alone() {
    let height = |name: &str, text: &str| {
        let w = Window::open(name, text);
        assert_eq!((w.text(), w.file().as_str()), (text, text));
        w.rt.text_line(editor::FIELD, 1).unwrap().rect[3]
    };
    let title = height("title-heading", "# Trip\n\nwords");
    assert_eq!(height("title-plain", "Trip\n\nwords"), title);
    let body = height("title-long", &format!("{}\n\nwords", "word ".repeat(30)));
    assert!(body < title, "body {body} title {title}");
    assert_eq!(height("title-tag", "#tag\n\nwords"), body);
}

#[test]
fn search_opens_the_first_match_on_enter_and_clears_on_escape() {
    let mut w = Window::open("search", "apples");
    fs::write(w.root.join("Other.md"), "pears").unwrap();
    w.wait();
    let ctrl_f = |w: &mut Window| {
        w.key(Key::Command('f'), Mods { shift: true, ..CTRL });
        w.settle();
    };
    ctrl_f(&mut w);
    w.kind("pear");
    w.settle();
    assert!(w.rt.presented(&w.row("Note.md")).is_none());
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!(w.text(), "pears");
    ctrl_f(&mut w);
    w.kind("pear");
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert!(w.rt.state.query.text.is_empty() && w.rt.presented(&w.row("Note.md")).is_some());
}

#[test]
fn a_folder_chosen_in_the_sidebar_shows_only_its_notes() {
    let mut w = Window::open("places", "home");
    fs::create_dir(w.root.join("Work")).unwrap();
    fs::write(w.root.join("Work/Job.md"), "job #office").unwrap();
    w.wait();
    for (place, home, job) in [("folder:Work", false, true), ("all", true, true), ("tag:#office", false, true)] {
        w.place(place);
        assert!(w.rt.state.menu.is_none());
        assert_eq!(w.rt.presented(&w.row("Note.md")).is_some(), home, "{place}");
        assert_eq!(w.rt.presented(&w.row("Work/Job.md")).is_some(), job, "{place}");
    }
}

#[test]
fn an_unused_new_note_vanishes() {
    let mut w = Window::open("unused", "old");
    w.key(Key::Command('n'), CTRL);
    w.settle();
    assert_eq!(w.rt.state.library.notes.len(), 2);
    w.go("Note.md");
    w.settle();
    assert_eq!((w.rt.state.library.notes.len(), w.files().len(), w.text()), (1, 1, "old"));
}

#[test]
fn a_note_goes_to_the_trash_is_locked_there_and_comes_back() {
    let mut w = Window::open("bin", "- [ ] keep me");
    w.press("more");
    w.settle();
    w.press("item-Delete note");
    w.settle();
    assert!(w.files().is_empty() && w.rt.state.doc.is_none());
    w.place("trash");
    w.press(&w.row(".penguin/trash/Note.md"));
    w.settle();
    w.press("task-0");
    w.caret(3);
    w.kind("x");
    w.key(Key::Enter, Mods::NONE);
    w.key(Key::Backspace, Mods::NONE);
    w.wait();
    assert_eq!(w.text(), "- [ ] keep me");
    w.press("restore");
    w.settle();
    assert_eq!((w.file().as_str(), w.text()), ("- [ ] keep me", "- [ ] keep me"));
    assert!(w.rt.state.library.notes.iter().all(|n| !n.deleted));
}

#[test]
fn nothing_is_deleted_for_good_without_a_yes() {
    let mut w = Window::open("purge", "text");
    w.press("more");
    w.settle();
    w.press("item-Delete note");
    w.settle();
    w.place("trash");
    let gone = w.root.join(".penguin/trash/Note.md");
    w.press("empty");
    w.settle();
    w.press("cancel");
    w.settle();
    assert!(gone.exists() && w.rt.state.dialog.is_none());
    w.press(&w.row(".penguin/trash/Note.md"));
    w.settle();
    w.press("purge");
    w.settle();
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert!(gone.exists() && w.rt.state.dialog.is_none());
    w.press("purge");
    w.settle();
    w.press("confirm");
    w.settle();
    assert!(!gone.exists() && w.rt.state.library.notes.is_empty());
}

impl Window {
    /// Presses a button of a note's row in the list.
    fn press_in(&mut self, name: &str, button: &str) {
        let row = self.row(name);
        let all = self.rt.elements();
        let path = all.iter().find(|e| e.key.as_deref() == Some(&row)).unwrap().path.clone() + "/";
        let [x, y, w, h] = all.iter().find(|e| e.path.starts_with(&path) && e.key.as_deref() == Some(button)).unwrap().rect;
        self.press_at(x + w / 2.0, y + h / 2.0);
        self.settle();
    }
}

#[test]
fn notes_are_restored_and_removed_in_the_trash_one_by_one() {
    let mut w = Window::today("trash-rows", "top");
    fs::create_dir_all(w.root.join(".penguin/trash/Work")).unwrap();
    fs::write(w.root.join(".penguin/trash/Work/Plan.md"), "Plan").unwrap();
    fs::write(w.root.join(".penguin/trash/Old.md"), "Old").unwrap();
    w.wait();
    w.place("trash");
    w.press_in(".penguin/trash/Work/Plan.md", "put-back");
    assert!(w.root.join("Work/Plan.md").is_file());
    assert_eq!((w.notice(), &w.rt.state.filter), ("Restored “Plan” to Work", &Filter::Trash));
    // Removing one asks first.
    let old = w.root.join(".penguin/trash/Old.md");
    for answer in ["cancel", "confirm"] {
        assert!(old.exists());
        w.press_in(".penguin/trash/Old.md", "purge-row");
        w.press(answer);
        w.settle();
    }
    assert!(!old.exists() && w.rt.state.filter == Filter::Trash);
    assert!(texts(&w).contains_key("The Trash is empty") && w.rt.presented("empty").is_none());
}

#[test]
fn the_delete_key_asks_in_the_trash_and_the_menu_there_restores() {
    let mut w = Window::today("trash-menu", "top");
    fs::create_dir_all(w.root.join(".penguin/trash")).unwrap();
    fs::write(w.root.join(".penguin/trash/Old.md"), "Old").unwrap();
    w.wait();
    w.place("trash");
    w.press("search");
    w.key(Key::Down, Mods::NONE);
    w.settle();
    w.key(Key::Delete, Mods::NONE);
    w.settle();
    w.press("cancel");
    w.settle();
    assert!(w.root.join(".penguin/trash/Old.md").exists());
    let [x, y, _, h] = w.rect(&w.row(".penguin/trash/Old.md"));
    w.right_click(x + 60.0, y + h / 2.0);
    w.press("item-Restore");
    w.settle();
    assert!(w.root.join("Old.md").is_file());
}

#[test]
fn choosing_places_in_the_sidebar_moves_nothing_in_it() {
    let mut w = Window::today("side-still", "Top\n\n#tag");
    fs::create_dir_all(w.root.join("Work/Trips")).unwrap();
    fs::write(w.root.join("Work/Trips/A.md"), "a").unwrap();
    w.wait();
    w.browse();
    let at = |w: &Window| {
        ["home", "workspace", "all", "tasks", "folder:Work", "folder:Work/Trips", "tag:#tag", "trash", "settings", "field", "search"].map(|k| w.rect(k))
    };
    let before = at(&w);
    for place in ["tasks", "folder:Work", "folder:Work/Trips", "tag:#tag", "trash", "all"] {
        w.press(place);
        w.settle();
        assert_eq!(at(&w), before, "{place}");
    }
}

#[test]
fn a_long_workspace_name_stays_in_the_sidebar_with_its_arrow() {
    let mut w = Window::today(&"a-workspace-with-a-long-name-".repeat(3), "Top");
    w.browse();
    let ([x, _, wide, _], side) = (w.rect("workspace"), w.rect("side"));
    assert!(x + wide <= side[2], "{x} + {wide}");
    let all = w.rt.elements();
    let path = all.iter().find(|e| e.key.as_deref() == Some("workspace")).unwrap().path.clone() + "/";
    for part in all.iter().filter(|e| e.path.starts_with(&path)) {
        assert!(part.rect[0] + part.rect[2] <= x + wide, "{:?} {:?}", part.text, part.rect);
    }
}

#[test]
fn the_words_of_the_line_are_under_those_of_the_search_box_at_every_width() {
    for width in [680.0, 760.0, 900.0, 1180.0, 1800.0] {
        let mut w = Window::sized("line-width", "Top", (width, 700.0));
        w.rt.state.show_browse(Filter::All);
        w.settle();
        let words = w.rt.elements().into_iter().find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("Search notes or"))).unwrap().rect;
        let search = w.rect("search");
        assert!((search[0] - words[0]).abs() < 1.0, "at {width}: {search:?} {words:?}");
    }
}

#[test]
fn a_right_click_on_a_folder_of_the_sidebar_opens_its_menu() {
    let mut w = Window::today("side-menu", "Top");
    fs::create_dir_all(w.root.join("Work")).unwrap();
    w.wait();
    w.browse();
    let [x, y, wide, high] = w.rect("folder:Work");
    w.right_click(x + wide / 2.0, y + high / 2.0);
    w.press("item-Rename…");
    w.settle();
    w.kind("Job");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert!(w.root.join("Job").is_dir() && !w.root.join("Work").exists());
}

#[test]
fn one_press_goes_to_all_notes_from_today_and_from_a_note() {
    let mut w = Window::open("one-press", "Top\n\nwords");
    w.press("all-notes");
    w.settle();
    assert_eq!((w.rt.state.screen(), &w.rt.state.filter), (Screen::Browse, &Filter::All));
    // A note opened there goes back there by its arrow.
    w.press(&w.row("Note.md"));
    w.settle();
    assert!(w.rt.state.screen() == Screen::Page && w.rt.presented("all-notes").is_none());
    w.press("home");
    w.settle();
    assert_eq!(w.rt.state.screen(), Screen::Browse);
}

#[test]
fn the_buttons_in_the_line_do_what_they_say_and_go_when_there_is_no_room() {
    let mut w = Window::today("quick", "Top");
    w.press("all-notes");
    w.settle();
    assert_eq!(w.rt.state.screen(), Screen::Browse);
    w.press("quick-day");
    w.settle();
    assert!(w.text().starts_with(&today::day()));
    assert!(w.rt.presented("quick-new").is_none(), "none while writing");
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    w.press("quick-new");
    w.settle();
    assert_eq!(w.text(), "");
    let mut w = Window::sized("quick-small", "Top", (770.0, 600.0));
    w.browse();
    assert!(w.rt.presented("quick-new").is_none() && w.rt.presented("line").is_some());
}

#[test]
fn a_change_made_elsewhere_shows_up_by_itself() {
    let mut w = Window::open("outside", "one");
    fs::write(w.root.join("Note.md"), "two").unwrap();
    fs::create_dir(w.root.join("Work")).unwrap();
    fs::write(w.root.join("Work/New.md"), "new").unwrap();
    w.wait();
    assert_eq!(w.text(), "two");
    assert_eq!((w.rt.state.library.notes.len(), w.rt.state.library.folders.len()), (2, 1));
    fs::remove_file(w.root.join("Note.md")).unwrap();
    w.wait();
    assert_eq!(w.rt.state.screen(), Screen::Today);
    assert!(w.notice().contains("outside"));
}

#[test]
fn an_edit_is_kept_beside_a_change_made_elsewhere() {
    let mut w = Window::open("both", "mine");
    w.caret(4);
    w.kind("!");
    fs::write(w.root.join("Note.md"), "theirs").unwrap();
    w.wait();
    assert_eq!(w.files(), ["Note (local copy).md", "Note.md"]);
    assert_eq!((w.file().as_str(), w.text()), ("theirs", "mine!"));
    assert!(w.notice().contains("local copy"));
}

#[test]
fn an_earlier_version_opens_as_a_new_note() {
    let mut w = Window::open("versions", "# Plan\nfirst");
    w.caret(w.text().len());
    w.kind("!");
    w.wait();
    w.press("more");
    w.settle();
    w.press("item-Version history…");
    w.settle();
    w.press("version-0");
    w.settle();
    assert_eq!((w.file().as_str(), w.text()), ("# Plan\nfirst!", "# Plan\nfirst"));
    assert_eq!(w.files(), ["Note.md", "Plan.md"]);
}

#[test]
fn a_restart_returns_to_the_same_place() {
    let mut w = Window::open("restart", &"é line\n".repeat(300));
    fs::write(w.root.join("Other.md"), "newer").unwrap();
    w.wait();
    w.caret(0);
    w.key(Key::End, CTRL);
    (0..50).for_each(|_| w.key(Key::Up, Mods::NONE));
    w.settle();
    w.key(Key::Command(','), CTRL);
    w.settle();
    w.press("theme-dark");
    w.settle();
    let (scroll, dark, caret) = (w.rt.state.scroll, w.rt.state.config.dark(), w.rt.state.doc.as_ref().unwrap().edit.focus);
    assert!(scroll > 1000.0 && dark == Some(true));
    w.restart();
    w.press("keep");
    w.settle();
    assert_eq!((w.rt.state.doc.as_ref().unwrap().edit.focus, caret), (8 * 250, 8 * 250));
    assert!((w.rt.state.scroll - scroll).abs() < 40.0, "{} was {scroll}", w.rt.state.scroll);
    assert_eq!(w.rt.state.config.dark(), dark);
}

#[test]
fn settings_change_the_look_at_once_and_are_remembered() {
    let mut w = Window::open("settings", "# T\n\n- [ ] one");
    let before = w.rt.state.config.text_size();
    w.place("settings");
    for key in ["accent-Mint", "larger", "larger", "smaller", "larger", "theme-light"] {
        w.press(key);
        w.settle();
    }
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert!(w.rt.state.dialog.is_none());
    w.restart();
    let config = &w.rt.state.config;
    assert_eq!((config.accent(), config.text_size(), config.dark()), (Some("Mint"), before + 20, Some(false)));
}

#[test]
fn presses_land_where_things_are_drawn_at_every_text_size() {
    let mut w = Window::open("zoom", "# T\n\n- [ ] one\n- [ ] two");
    for (key, size) in [('=', 110), ('=', 120), ('=', 130), ('0', 100), ('-', 90), ('-', 80)] {
        w.key(Key::Command(key), CTRL);
        w.settle();
        assert_eq!(w.rt.state.config.text_size(), size);
        let done = w.text().contains("- [x] two");
        w.press("task-15");
        assert_ne!(w.text().contains("- [x] two"), done, "at {size} %");
        assert!(w.text().contains("- [ ] one"));
    }
}

#[test]
fn a_backup_is_made_when_a_library_opens() {
    let mut w = Window::open("backup", "x");
    w.wait();
    let folder = w.rt.state.config.backups(&w.rt.state.library.root);
    assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
}

#[test]
fn another_library_opens_from_the_menu_after_the_edit_is_saved() {
    let mut w = Window::open("first", "a");
    let other: &Path = &w.root.with_extension("second");
    fs::create_dir_all(other).unwrap();
    fs::write(other.join("B.md"), "b").unwrap();
    let first = w.rt.state.library.root.clone();
    w.rt.state.open_library(other);
    w.settle();
    w.press("keep");
    w.settle();
    assert_eq!(w.text(), "b");
    w.caret(1);
    w.kind("!");
    w.place("settings");
    w.press(&format!("open:{}", first.display()));
    w.settle();
    w.press("keep");
    w.settle();
    assert_eq!((w.text(), fs::read_to_string(other.join("B.md")).unwrap().as_str()), ("a", "b!"));
    fs::remove_dir_all(other).unwrap();
}

/// Presses the task on Today with these words.
fn todo(w: &mut Window, words: &str) {
    let of = |e: &rune::ElementInfo| e.key.as_deref().is_some_and(|k| k.starts_with("todo-")) && e.label.as_deref() == Some(words);
    let key = w.rt.elements().into_iter().find(of).unwrap_or_else(|| panic!("no task {words}")).key.unwrap();
    w.press(&key);
}

#[test]
fn a_task_ticked_on_today_is_written_to_its_note_and_stays_to_be_unticked() {
    let mut w = Window::today("today-tick", "# T\r\n- [ ] one\r\n- [x] old\r\n- [ ] two\r\n");
    todo(&mut w, "two");
    assert_eq!(w.file(), "# T\r\n- [ ] one\r\n- [x] old\r\n- [x] two\r\n");
    w.wait();
    todo(&mut w, "two");
    todo(&mut w, "one");
    assert_eq!(w.file(), "# T\r\n- [x] one\r\n- [x] old\r\n- [ ] two\r\n");
    assert_eq!(w.rt.state.today.todo.len(), 2);
    // Gone from the list only when the screen is opened again.
    w.press("keep");
    w.settle();
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert_eq!(w.rt.state.today.todo.iter().map(|t| t.todo.label.as_str()).collect::<Vec<_>>(), ["two"]);
}

#[test]
fn a_task_changed_elsewhere_is_not_ticked_by_guess() {
    let mut w = Window::today("today-stale", "- [ ] one\n- [ ] two");
    fs::write(w.root.join("Note.md"), "- [ ] other\n- [ ] two").unwrap();
    todo(&mut w, "one");
    assert_eq!(w.file(), "- [ ] other\n- [ ] two");
    assert!(w.notice().contains("changed"));
}

#[test]
fn typing_on_today_goes_on_with_todays_note_and_loses_no_key() {
    let mut w = Window::today("today-type", "old");
    let day = today::day();
    // Two keys before the page is drawn, as a fast typist sends them.
    w.rt.ime(Ime::Commit("B".into()));
    w.rt.ime(Ime::Commit("r".into()));
    w.rt.frame(1.0 / 60.0);
    w.kind("ead");
    w.key(Key::Enter, Mods::NONE);
    w.kind("flour");
    assert_eq!(w.text(), format!("{day}\n\nBread\nflour"));
    w.wait();
    assert_eq!(w.files(), [format!("{day}.md"), "Note.md".into()]);
    // Again, after pressing where nothing is.
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    for (x, y) in [(500.0, 60.0), (500.0, 116.0), (20.0, 400.0)] {
        w.press_at(x, y);
        w.settle();
        let on = w.rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
        assert_eq!(on.as_deref(), Some(today::WRITE), "after a press at {x}, {y}");
    }
    w.kind("x");
    w.settle();
    assert_eq!(w.text(), format!("{day}\n\nBread\nflour\n\nx"));
    w.wait();
    assert_eq!(w.files().len(), 2, "one note a day");
}

#[test]
fn typing_on_today_shows_the_end_of_a_long_note() {
    let mut w = Window::today("today-long", "old");
    fs::write(w.root.join(format!("{}.md", today::day())), "T\n".to_owned() + &"line\n".repeat(200)).unwrap();
    w.wait();
    w.kind("x");
    w.settle();
    assert!(w.text().ends_with("line\n\nx"));
    assert!(w.sees(w.text().len()), "scrolled to {}", w.rt.state.scroll);
}

/// The day so many days from now, as a note has it.
fn on(days: i32) -> String {
    let day = ZonedDateTime::now().date().checked_add(jiff::Span::new().days(days)).unwrap();
    day.strftime("%a, %-d %b %Y").to_string()
}

/// The words of the tasks under Today, or under Later.
fn chosen(w: &Window, today: bool) -> Vec<&str> {
    w.rt.state.today.todo.iter().filter(|t| t.today == today).map(|t| t.todo.label.as_str()).collect()
}

#[test]
fn tasks_are_added_on_today_one_after_another() {
    let mut w = Window::today("today-add", "- [ ] old");
    w.press(today::ADD);
    for words in ["call Bo", "  ", "pay"] {
        w.kind(words);
        w.key(Key::Enter, Mods::NONE);
        w.settle();
        w.key(Key::Command('a'), CTRL);
    }
    let day = format!("{}.md", today::day());
    assert_eq!(fs::read_to_string(w.root.join(&day)).unwrap(), format!("{}\n\n- [ ] call Bo\n- [ ] pay\n", today::day()));
    assert_eq!((chosen(&w, true), chosen(&w, false)), (vec!["call Bo", "pay"], vec!["old"]));
    // Half a task is not lost when a file changes elsewhere.
    w.kind("half");
    fs::write(w.root.join("Other.md"), "- [ ] new").unwrap();
    w.wait();
    assert_eq!((w.rt.state.today.adding.text.as_str(), chosen(&w, false).len()), ("half", 2));
    todo(&mut w, "call Bo");
    assert!(fs::read_to_string(w.root.join(&day)).unwrap().contains("- [x] call Bo"));
    w.restart();
    assert_eq!(chosen(&w, true), ["pay"]);
}

#[test]
fn a_task_is_chosen_for_today_and_put_off_without_ticking_it() {
    let text = "- [ ] same\n- [ ] two\n- [ ] same";
    let mut w = Window::today("today-choose", text);
    w.press("choose-2");
    w.settle();
    let places = |w: &Window| w.rt.state.today.todo.iter().map(|t| t.today).collect::<Vec<_>>();
    assert_eq!(places(&w), [false, false, true]);
    w.press("choose-1");
    w.settle();
    let y = |w: &Window, i: usize| w.rect(&format!("todo-{i}"))[1];
    assert!(y(&w, 1) < y(&w, 0) && y(&w, 2) < y(&w, 0), "today is above later");
    w.restart();
    assert_eq!(chosen(&w, true).len(), 2, "one of the two with the same words, and the other task");
    // With the keyboard: from a task, T moves it back.
    let on = w.rt.state.today.todo.iter().position(|t| t.today && t.todo.label == "two").unwrap();
    let key = format!("todo-{on}");
    for _ in 0..30 {
        if w.rt.elements().iter().any(|e| e.focused && e.key.as_ref() == Some(&key)) {
            break;
        }
        w.key(Key::Tab, Mods::NONE);
    }
    w.key(Key::Text("t".into()), Mods::NONE);
    w.settle();
    assert_eq!(chosen(&w, true), ["same"]);
    assert_eq!((w.file().as_str(), w.rt.state.screen()), (text, Screen::Today), "no note was changed or opened");
}

/// What the tasks on screen are called, from the top.
fn said(w: &Window) -> Vec<String> {
    let rows = w.rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("todo-") && k != "todo-list"));
    let mut rows: Vec<(f32, String)> = rows.map(|e| (e.rect[1], e.label.unwrap())).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|r| r.1).collect()
}

#[test]
fn a_task_is_under_today_from_its_day_on() {
    let text = format!("Jobs\n\n- [ ] any day\n- [ ] later {}\n- [ ] now {}, 4:30 PM\n- [ ] late {}", on(1), on(0), on(-1));
    let mut w = Window::today("due", &text);
    assert_eq!(said(&w), ["now. Due at 4:30 PM", "late. Was due yesterday", "any day", "later. Due tomorrow"]);
    todo(&mut w, "late. Was due yesterday");
    assert!(w.file().contains("- [x] late"));
    // Its day is in the note, so nothing else has to remember it.
    assert!(w.rt.state.library.plan().is_empty());
}

#[test]
fn putting_off_a_due_task_changes_its_day_until_undone() {
    // The new day can be longer or shorter, and the last task has the words of another.
    let text = format!("T\n- [ ] same\n- [ ] pay {}, 4:30 PM\n- [ ] same\n- [ ] book 1 May 2020\n- [x] old", on(-1));
    let mut w = Window::today("due-off", &text);
    w.press("choose-1");
    w.settle();
    let moved = text.replace(&on(-1), &on(1));
    assert_eq!((w.file(), w.notice().contains("tomorrow")), (moved, true));
    assert_eq!(chosen(&w, false).len(), 3);
    w.press("undo");
    w.settle();
    assert_eq!((w.file(), chosen(&w, true).len()), (text.clone(), 2));
    assert!(w.rt.presented("undo").is_none());
    w.press("choose-3");
    w.settle();
    w.press("undo");
    w.settle();
    assert_eq!(w.file(), text, "written as the user had it");
    w.press("choose-1");
    w.press("todo-2");
    assert!(w.file().contains("- [ ] same\n- [ ] pay") && w.file().contains("4:30 PM\n- [x] same"), "{}", w.file());
}

#[test]
fn putting_off_a_task_about_some_dates_leaves_them_as_they_are() {
    let text = "T\n- [ ] Review transactions from 2026-11-01 to 2026-11-30";
    let mut w = Window::today("due-range", text);
    assert_eq!(said(&w), ["Review transactions from 2026-11-01 to 2026-11-30"]);
    for _ in 0..2 {
        w.press("choose-0");
        w.settle();
    }
    assert_eq!(w.file(), text);
}

#[test]
fn a_task_is_found_by_what_is_said_of_its_day() {
    let text = format!("Jobs\n- [ ] call Bo {}\n- [ ] pay {}\n- [ ] any", on(1), on(-1));
    let mut w = Window::today("due-search", &text);
    w.place("tasks");
    w.press(SEARCH);
    for (looked_for, found) in [("tomorrow", "call Bo. Due tomorrow"), ("late", "pay. Was due yesterday"), ("yesterday pay", "pay. Was due yesterday")] {
        w.rt.state.query.replace_text("");
        w.kind(looked_for);
        w.settle();
        assert_eq!(said(&w), [found], "{looked_for}");
    }
}

#[test]
fn tasks_of_one_day_are_found_by_where_each_is_listed() {
    let mut w = Window::today("day-search", &format!("Jobs\n- [ ] Alex call {}\n- [ ] Maya call {}", on(1), on(1)));
    let found = |w: &mut Window, words: &str| {
        w.rt.state.query.replace_text("");
        w.press(SEARCH);
        w.kind(words);
        w.settle();
        said(w).len()
    };
    w.press("choose-0");
    w.settle();
    w.place("tasks");
    assert_eq!((found(&mut w, "alex today"), found(&mut w, "maya today"), found(&mut w, "call today")), (1, 0, 1));
}

#[test]
fn a_task_added_out_of_sight_is_said_and_shown_on_request() {
    let mut w = Window::today("add-hidden", "Jobs\n- [ ] buy milk");
    w.place("tasks");
    w.press(SEARCH);
    w.kind("milk");
    w.settle();
    w.press("add-task");
    w.kind("call Bo @tomorrow");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!((said(&w), w.notice()), (vec!["buy milk".to_owned()], "Task added. Due tomorrow"));
    w.press("show-added");
    w.settle();
    assert_eq!(said(&w), ["call Bo. Due tomorrow", "buy milk"]);
    assert!(w.rt.elements().iter().any(|e| e.focused && e.label.as_deref() == Some("call Bo. Due tomorrow")));
    // One that is seen says it by itself.
    w.press("add-task");
    w.kind("another");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!((said(&w).len(), w.notice()), (3, ""));
}

#[test]
fn an_added_task_far_down_the_list_is_scrolled_to() {
    let early: String = (0..400).map(|i| format!("- [ ] job {i} {}\n", on(1))).collect();
    let mut w = Window::today("add-far", &format!("Jobs\n{early}"));
    w.place("tasks");
    w.press(SEARCH);
    w.kind("nothing like it");
    w.settle();
    w.press("add-task");
    w.kind("last one");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!(w.notice(), "Task added");
    w.press("show-added");
    w.settle();
    let shown = w.rt.elements().into_iter().find(|e| e.focused && e.label.as_deref() == Some("last one")).expect("it has the keyboard");
    assert!(shown.rect[1] > w.rect("add-task")[1] && shown.rect[1] + shown.rect[3] <= w.rect("line")[1], "{:?}", shown.rect);
}

#[test]
fn a_small_window_has_the_tasks_first() {
    let text = format!("T\n- [ ] now {}\n- [ ] any", on(0));
    let w = Window::sized("small", &text, (690.0, 500.0));
    let bottom = |key: &str| w.rect(key)[1] + w.rect(key)[3];
    assert!(bottom("todo-0") < 420.0 && bottom("add-task") < 420.0, "{} {}", bottom("todo-0"), bottom("add-task"));
    assert!(bottom("todo") < w.rect("keep")[1]);
}

/// A day of the calendar.
fn cal(days: i64) -> String {
    calendar::key(ZonedDateTime::now().date().checked_add(jiff::Span::new().days(days)).unwrap())
}

#[test]
fn the_calendar_lists_the_tasks_of_the_day_that_is_pressed() {
    let text = format!("Jobs\n- [ ] late one {}\n- [ ] later {}, 4:30 PM\n- [ ] first {} 9am\n- [ ] any day", on(-1), on(1), on(1));
    let mut w = Window::today("cal", &text);
    w.place("calendar");
    assert!(said(&w).is_empty());
    // Both are in the six weeks shown, whatever today is, but the day may be of another month.
    w.press(&cal(1));
    w.settle();
    assert_eq!(said(&w), ["first. 9:00 AM", "later. 4:30 PM"]);
    let label = |w: &Window, days| w.rt.elements().into_iter().find(|e| e.key.as_ref() == Some(&cal(days))).unwrap().label.unwrap();
    assert!(label(&w, 1).ends_with(", 2 tasks"), "{}", label(&w, 1));
    todo(&mut w, "first. 9:00 AM");
    assert!(w.file().contains("- [x] first"));
    assert!(label(&w, 1).ends_with(", 1 task"));
    w.press("cal-next");
    w.press("cal-next");
    w.settle();
    w.press("calendar");
    w.settle();
    assert_eq!(w.rt.state.calendar.day, w.rt.state.today.on, "the sidebar goes back to today");
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert_eq!(w.rt.state.screen(), Screen::Today);
}

#[test]
fn a_task_added_in_the_calendar_is_for_the_day_that_is_chosen() {
    let mut w = Window::today("cal-add", "T");
    w.place("calendar");
    w.press(&cal(2));
    w.settle();
    for words in ["call Bo at 3pm", "pay @today"] {
        w.press("add-task");
        w.kind(words);
        w.key(Key::Enter, Mods::NONE);
        w.settle();
    }
    assert_eq!(said(&w), ["call Bo. 3:00 PM"]);
    let note = fs::read_to_string(w.root.join(format!("{}.md", today::day()))).unwrap();
    assert!(note.contains(&format!("- [ ] call Bo at 3pm {}\n- [ ] pay {}", on(2), on(0))), "{note}");
    assert_eq!(w.notice(), "Task added. Due today");
    w.press("show-added");
    w.settle();
    assert_eq!(said(&w), ["pay"]);
}

/// How the task being typed is read, and whether it will be said when its time comes.
fn read(w: &mut Window, words: &str) -> (String, bool) {
    w.press("add-task");
    w.key(Key::Command('a'), CTRL);
    w.kind(words);
    w.settle();
    let within = |at: [f32; 4], [x, y, wide, high]: [f32; 4]| at[0] >= x - 0.5 && at[1] >= y - 0.5 && at[0] <= x + wide && at[1] <= y + high;
    let Some(area) = w.rt.presented("add-read").map(|_| w.rect("add-read")) else { return Default::default() };
    let said = w.rt.elements().into_iter().filter(|e| within(e.rect, area)).filter_map(|e| e.text).collect();
    (said, w.rt.presented("add-bell").is_some())
}

#[test]
fn how_a_task_is_read_is_said_while_it_is_typed() {
    let mut w = Window::today("add-read", "T");
    assert_eq!(read(&mut w, "call Bo"), (String::new(), false));
    assert_eq!(read(&mut w, "call Bo tomorrow at 3pm"), ("Due tomorrow, 3:00 PM".into(), true));
    assert_eq!(read(&mut w, "call Bo @yesterday 15:30"), ("3:30 PM has passed".into(), false));
    w.place("calendar");
    w.press(&cal(2));
    assert_eq!(read(&mut w, "call Alex"), (String::new(), false), "the day is said over the tasks");
    assert_eq!(read(&mut w, "call Alex 15:30"), ("3:30 PM".into(), true));
    w.rt.state.config.set_reminders(false);
    assert_eq!(read(&mut w, "call Alex 15:30"), ("3:30 PM".into(), false));
}

#[test]
fn a_bell_is_shown_only_by_a_task_that_will_be_said() {
    let text = format!("T\n- [ ] a {}, 3pm\n- [ ] b {}\n- [ ] c {}, 3pm\n- [ ] d {}, 3pm", on(1), on(1), on(-1), on(2));
    let mut w = Window::today("bell", &text);
    let bells = |w: &Window| (0..4).filter(|i| w.rt.presented(&format!("bell-{i}")).is_some()).collect::<Vec<_>>();
    assert_eq!(bells(&w), [0, 3]);
    w.press("todo-3");
    w.settle();
    assert_eq!(bells(&w), [0], "a done task is not said");
    w.rt.state.config.set_reminders(false);
    w.press("todo-3");
    w.settle();
    assert_eq!(bells(&w), Vec::<i32>::new(), "reminders are off");
}

#[test]
fn the_keys_go_through_the_days_and_months_of_the_calendar() {
    let mut w = Window::today("cal-keys", "T");
    w.place("calendar");
    w.press(&cal(0));
    let today = ZonedDateTime::now().date();
    let span = jiff::Span::new;
    let mut day = today;
    for (key, by) in [
        (Key::Right, span().days(1)),
        (Key::Down, span().days(7)),
        (Key::PageDown, span().months(1)),
        (Key::Left, span().days(-1)),
        (Key::Up, span().days(-7)),
        (Key::PageUp, span().months(-1)),
    ] {
        w.key(key, Mods::NONE);
        w.settle();
        day = day.checked_add(by).unwrap();
        assert_eq!(w.rt.state.calendar.day, day);
        assert!(w.rt.elements().iter().any(|e| e.focused && e.key.as_ref() == Some(&calendar::key(day))), "{day} has the keyboard");
    }
    w.key(Key::PageDown, Mods::NONE);
    w.key(Key::Home, Mods::NONE);
    assert_eq!(w.rt.state.calendar.day, today);
}

#[test]
fn the_note_of_a_day_opened_from_the_calendar_goes_back_to_it() {
    let mut w = Window::today("cal-note", "T");
    w.place("calendar");
    w.press(&cal(1));
    w.press("cal-note");
    w.settle();
    assert_eq!(w.rt.state.screen(), Screen::Page);
    w.kind("Plans");
    w.settle();
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert!(w.rt.presented("month").is_some() || w.rt.presented(&cal(1)).is_some());
    let label = w.rt.elements().into_iter().find(|e| e.key.as_ref() == Some(&cal(1))).unwrap().label.unwrap();
    assert!(label.ends_with(", with a note"), "{label}");
}

/// The words of what `remind::between` found.
fn due_between(w: &Window, from: jiff::civil::DateTime, now: jiff::civil::DateTime) -> (Vec<String>, Option<jiff::civil::DateTime>) {
    let (due, next) = remind::between(&w.rt.state.library, from, now);
    (due.into_iter().map(|r| r.todo.label.split(' ').next().unwrap().to_owned()).collect(), next)
}

#[test]
fn a_reminder_is_due_once_when_its_time_comes() {
    let text = "T\n- [ ] b 2027-01-04 3pm\n- [ ] a 2027-01-04 14:59\n- [ ] day 2027-01-04\n- [x] done 2027-01-04 3pm\n- [ ] far 2027-01-05 at 9am";
    let w = Window::today("remind", text);
    let at = |day, hour, minute| jiff::civil::date(2027, 1, day).at(hour, minute, 0, 0);
    assert_eq!(due_between(&w, at(4, 9, 0), at(4, 14, 58)), (vec![], Some(at(4, 14, 59))));
    assert_eq!(due_between(&w, at(4, 14, 58), at(4, 15, 0)), (vec!["a".into(), "b".into()], Some(at(5, 9, 0))));
    assert_eq!(due_between(&w, at(4, 15, 0), at(4, 15, 1)), (vec![], Some(at(5, 9, 0))));
    assert_eq!(due_between(&w, at(5, 9, 0), at(5, 9, 1)), (vec![], None));
}

#[test]
fn a_reminder_that_was_ticked_or_turned_off_is_not_said() {
    let now = ZonedDateTime::now().datetime();
    let before = now.checked_sub(jiff::Span::new().minutes(5)).unwrap();
    let at = now.checked_sub(jiff::Span::new().minutes(2)).unwrap();
    let mut w = Window::today("remind-off", &format!("T\n- [ ] call Bo {}", at.strftime("%Y-%m-%d %H:%M")));
    let mut look = |on: bool| {
        w.rt.state.config.set_reminders(on);
        (w.rt.state.reminded, w.rt.state.notice) = (Some(before), None);
        fs::write(w.root.join("Other.md"), if on { "on" } else { "off" }).unwrap();
        w.wait();
        w.notice().to_owned()
    };
    assert_eq!(look(false), "");
    assert!(look(true).starts_with("Due now: call Bo"));
    let path = w.rt.state.library.root.join("Note.md");
    let label = w.rt.state.library.find(&path).unwrap().todo[0].label.clone();
    w.rt.state.tick_reminded(&path, &label);
    assert!(w.file().contains("- [x] call Bo"));
    w.rt.state.tick_reminded(&path, &label);
    assert_eq!(w.notice(), "That task was changed in its note");
}

#[test]
fn the_copy_kept_beside_a_changed_note_is_marked_in_the_list() {
    let mut w = Window::today("copy", "# Same");
    fs::write(w.root.join("Note (local copy).md"), "# Same").unwrap();
    w.wait();
    w.browse();
    assert_eq!(w.rt.elements().iter().filter(|e| e.key.as_deref() == Some("copy")).count(), 1);
}

#[test]
fn a_task_moved_to_another_day_twice_is_still_the_same_task() {
    let mut w = Window::today("due-twice", &format!("T\n- [ ] pay {}", on(-9)));
    w.press("choose-0");
    w.settle();
    // By its star, today without another change to the note.
    w.press("choose-0");
    w.settle();
    assert_eq!((chosen(&w, true).len(), w.file()), (1, format!("T\n- [ ] pay {}", on(1))));
    w.restart();
    assert_eq!(chosen(&w, true).len(), 1);
    w.press("choose-0");
    w.settle();
    assert_eq!((chosen(&w, false).len(), w.file()), (1, format!("T\n- [ ] pay {}", on(1))));
}

#[test]
fn all_tasks_are_in_one_list_by_their_day_and_are_ticked_there() {
    let mut w = Window::today("tasks", &format!("Jobs\n\n- [ ] c {}\n- [ ] b {}\n- [ ] free", on(3), on(0)));
    fs::write(w.root.join("Home.md"), format!("Home\n\n- [ ] a {}\n- [ ] d {}\n- [ ] e {}", on(-3), on(2), on(-1))).unwrap();
    w.wait();
    w.place("tasks");
    let words = |w: &Window| said(w).iter().map(|s| s.split('.').next().unwrap().to_owned()).collect::<Vec<_>>().join(" ");
    assert_eq!(words(&w), "a e b d c free");
    let before = said(&w);
    let c = before[4].clone();
    todo(&mut w, &c);
    assert!(w.file().contains("- [x] c"));
    w.wait();
    assert_eq!(said(&w), before, "a ticked one keeps its place");
    todo(&mut w, &c);
    assert!(w.file().contains("- [ ] c"), "and can be unticked");
    // The words of a task, and the name of its note.
    w.press("search");
    w.kind("home");
    w.settle();
    assert_eq!(words(&w), "a e d");
    w.kind(" e");
    w.settle();
    assert_eq!(words(&w), "a e d", "the name has the letter too");
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    // With the keyboard alone.
    w.key(Key::Down, Mods::NONE);
    w.settle();
    w.key(Key::Down, Mods::NONE);
    w.settle();
    let at = w.focused().unwrap();
    assert!(at.label.unwrap().starts_with("e."), "one row for each arrow");
    w.key(Key::Text(" ".into()), Mods::NONE);
    w.settle();
    assert!(fs::read_to_string(w.root.join("Home.md")).unwrap().contains("- [x] e"));
    w.key(Key::Down, Mods::NONE);
    w.settle();
    w.key(Key::Text("o".into()), Mods::NONE);
    w.settle();
    assert!(w.text().starts_with("Jobs"));
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert_eq!(words(&w), "a b d c free", "what was done is gone when the list opens again");
}

#[test]
fn the_task_the_arrows_reach_is_never_behind_the_heading() {
    let mut w = Window::today("tasks-arrows", &format!("Jobs\n\n{}", "- [ ] a task\n".repeat(60)));
    w.place("tasks");
    w.press("search");
    for (steps, arrow) in [(40, Key::Down), (30, Key::Up)] {
        for _ in 0..steps {
            w.key(arrow.clone(), Mods::NONE);
            w.settle();
            let at = w.focused().unwrap().key.unwrap();
            let ([_, top, _, high], [_, y, _, h]) = (w.rect("group-No date"), w.rect(&at));
            assert!(y >= top + high - 1.0, "{at} at {y}, the heading ends at {}", top + high);
            assert!(y + h <= w.rect("line")[1] + 1.0, "{at} is behind the bar");
        }
    }
    assert_eq!(w.focused().unwrap().key.as_deref(), Some("todo-9"));
}

#[test]
fn a_task_added_to_the_list_of_all_goes_where_its_day_puts_it() {
    let mut w = Window::today("tasks-add", "- [ ] old");
    w.place("tasks");
    w.press(today::ADD);
    for words in ["call Bo @today", "pay @tomorrow", "free"] {
        w.kind(words);
        w.key(Key::Enter, Mods::NONE);
        w.settle();
    }
    assert_eq!(said(&w), ["call Bo", "pay. Due tomorrow", "old", "free"]);
    let written = fs::read_to_string(w.root.join(format!("{}.md", today::day()))).unwrap();
    assert!(written.ends_with(&format!("- [ ] call Bo {}\n- [ ] pay {}\n- [ ] free\n", on(0), on(1))), "{written}");
    assert!(w.rt.state.library.plan().is_empty(), "nothing was chosen for today");
}

#[test]
fn a_task_of_a_few_lines_is_shown_whole_on_today() {
    let long = "we need to generate only daily basis customer's login and logout details in excel and send them to the operations team";
    let w = Window::today("today-whole", &format!("T\n- [ ] {long}"));
    let shown = w.rt.elements().into_iter().find(|e| e.text.as_deref() == Some(long)).expect("the task").rect;
    let room = shown[2];
    let lines = rune::text::measure_line_metrics(long, crate::theme::style(15.0, 400.0, 23.0), Some(room)).len();
    assert!(lines > 2, "{lines} lines");
    assert!((shown[3] - 23.0 * lines as f32).abs() < 1.0, "{lines} lines in {}", shown[3]);
}

#[test]
fn the_name_of_a_note_stays_over_its_tasks_while_they_scroll() {
    let mut w = Window::today("today-sticky", &format!("Development\n{}", "- [ ] a task\n".repeat(40)));
    let [x, top, width, high] = w.rect("todo-list");
    w.rt.wheel(x + width / 2.0, top + high / 2.0, -400.0);
    w.settle();
    assert!(w.rt.presented("todo-0").is_none_or(|p| p.0[1] < top), "it scrolled");
    let [_, y, _, h] = w.rect("from-0");
    assert!((y - top).abs() < 1.0 && h > 18.0, "name at {y}, list at {top}");
}

#[test]
fn a_note_named_after_a_day_is_called_what_that_day_is() {
    let now = "2026-12-23".parse().unwrap();
    for (title, called) in [
        ("2026-12-23", "Today's note"),
        ("2026-12-22", "Yesterday"),
        ("2026-12-20", "Sunday"),
        ("2026-12-16", "16 December"),
        ("2026-12-24", "24 December"),
        ("2025-12-23", "23 December 2025"),
        ("2026-13-45", "2026-13-45"),
        ("Plan", "Plan"),
    ] {
        assert_eq!(today::name(title, now), called);
    }
}

#[test]
fn escape_goes_back_one_step_at_a_time() {
    let mut w = Window::open("escape", "word");
    let back = |w: &mut Window| {
        w.key(Key::Escape, Mods::NONE);
        w.settle();
        w.rt.state.screen()
    };
    w.caret(4);
    w.key(Key::Command('a'), CTRL);
    assert_eq!(back(&mut w), Screen::Page, "first the selection");
    assert_eq!(back(&mut w), Screen::Today);
    w.go("Note.md");
    w.settle();
    assert_eq!(back(&mut w), Screen::Browse, "where it was opened");
    assert_eq!(back(&mut w), Screen::Today);
}

#[test]
fn the_list_is_where_it_was_left_after_a_note() {
    let mut w = Window::today("list-scroll", "x");
    (0..60).for_each(|i| fs::write(w.root.join(format!("N{i}.md")), "words").unwrap());
    w.wait();
    w.browse();
    w.rt.wheel(500.0, 500.0, -1500.0);
    w.settle();
    let scroll = w.rt.state.list_scroll;
    assert!(scroll.abs() > 300.0, "{scroll}");
    w.press_at(500.0, 500.0);
    w.settle();
    assert_eq!(w.rt.state.screen(), Screen::Page);
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert_eq!(w.rt.state.list_scroll, scroll);
}

#[test]
fn the_line_goes_to_a_note_and_makes_one() {
    let mut w = Window::open("line", "Lisbon");
    fs::write(w.root.join("Packing.md"), "Packing list\n\nboots").unwrap();
    w.wait();
    for (query, text) in [("pack", "Packing list\n\nboots"), ("lis", "Lisbon"), ("boots", "Packing list\n\nboots"), ("zebra", "zebra")] {
        w.key(Key::Command('k'), CTRL);
        w.settle();
        w.kind(query);
        w.key(Key::Enter, Mods::NONE);
        w.settle();
        assert_eq!(w.text(), text, "{query}");
        assert!(w.rt.state.palette.is_none());
    }
    w.kind("!");
    assert_eq!(w.text(), "zebra!", "the keyboard is in the note");
    w.press("line");
    w.settle();
    w.kind("today");
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert_eq!((w.text(), w.rt.state.palette.is_none()), ("zebra!", true), "closed, and nothing else");
    w.press("line");
    w.settle();
    w.kind("today");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!(w.rt.state.screen(), Screen::Today);
}

#[test]
fn names_are_ranked_by_how_they_start() {
    let rank = palette::rank;
    assert_eq!(
        (rank("Packing list", "PACK"), rank("Packing list", "li pa"), rank("Packing list", "king"), rank("Packing list", "x")),
        (Some(0), Some(1), Some(2), None)
    );
}

#[test]
fn the_slash_menu_writes_what_was_chosen() {
    let mut w = Window::open("slash", "a");
    for (keys, down, text) in [
        ("/ta", 0, "a\n- [ ] "),
        ("/", 3, "a\n## "),
        ("/tab", 0, "a\n\n|  |  |\n| --- | --- |\n|  |  |\n"),
        ("/div", 0, "a\n\n---\n"),
        ("/usr", 0, "a\n/usr\n"),
    ] {
        w.rt.state.doc.as_mut().unwrap().edit.replace_text("a\n");
        w.settle();
        w.caret(2);
        keys.chars().for_each(|c| w.kind(&c.to_string()));
        (0..down).for_each(|_| w.key(Key::Down, Mods::NONE));
        assert_eq!(w.rt.presented("slash").is_some(), keys != "/usr", "{keys}");
        w.key(Key::Enter, Mods::NONE);
        w.settle();
        assert_eq!(w.text(), text, "{keys}");
        assert!(w.rt.presented("slash").is_none());
    }
}

#[test]
fn escape_closes_the_slash_menu_and_a_slash_in_words_opens_none() {
    let mut w = Window::open("slash-no", "a\n");
    w.caret(2);
    w.kind("/");
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert_eq!((w.rt.state.screen(), w.text()), (Screen::Page, "a\n/"));
    assert!(w.rt.presented("slash").is_none());
    w.kind("\nand");
    w.kind("/");
    w.settle();
    assert!(w.rt.presented("slash").is_none());
}

#[test]
fn a_bar_over_the_selection_styles_it_and_keeps_it() {
    let mut w = Window::open("bar", "one two\nthree");
    w.caret(0);
    assert!(w.rt.presented("tools").is_none());
    let select = |w: &mut Window, a, b| {
        w.caret(a);
        (a..b).for_each(|_| w.key(Key::Right, Mods { shift: true, ..Mods::NONE }));
        w.settle();
    };
    select(&mut w, 4, 7);
    w.press("bold");
    w.settle();
    assert_eq!(w.text(), "one **two**\nthree");
    w.press("bold");
    w.settle();
    w.press("heading");
    w.settle();
    assert_eq!(w.text(), "## one two\nthree");
    let edit = &w.rt.state.doc.as_ref().unwrap().edit;
    assert_eq!(&edit.text[edit.anchor..edit.focus], "two");
    let end = w.text().len();
    select(&mut w, 0, end);
    w.press("bold");
    assert_eq!(w.text(), "## **one two**\n**three**", "each line apart");
    w.press("bold");
    w.settle();
    w.press("task");
    w.settle();
    assert_eq!(w.text(), "- [ ] one two\n- [ ] three");
    w.press("bullets");
    assert_eq!(w.text(), "- one two\n- three");
}

#[test]
fn what_opens_over_the_page_is_inside_the_window_and_off_the_line() {
    let mut w = Window::open("inside", &"line\n".repeat(100));
    w.caret(500);
    w.kind("/");
    w.settle();
    let info = w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(editor::FIELD)).unwrap();
    let (caret, line) = (info.caret.expect("a caret"), w.rect("line"));
    assert!(caret[1] + caret[3] <= line[1], "caret {caret:?} line {line:?}");
    let [_, y, _, h] = w.rect("slash");
    assert!(y >= 0.0 && y + h <= SIZE.1 && (y + h <= caret[1] || y >= caret[1] + caret[3]), "menu {y} {h} caret {caret:?}");
    w.key(Key::Command('a'), CTRL);
    w.settle();
    assert!(w.rect("tools")[1] >= 0.0);
}

const CTRL_SHIFT: Mods = Mods { shift: true, ..CTRL };

impl Window {
    /// Whether the text at `at` is between the top bar and the line at the bottom.
    fn sees(&self, at: usize) -> bool {
        let [_, top, _, high] = self.rect(editor::VIEWPORT);
        self.rt.text_line(editor::FIELD, at).is_some_and(|l| l.rect[1] >= top && l.rect[1] + l.rect[3] <= top + high)
    }

    fn looking_at(&self) -> Option<std::ops::Range<usize>> {
        self.rt.state.find.as_ref().and_then(|f| f.current().cloned())
    }

    /// Opens the line at the bottom and chooses the first thing it offers for `words`.
    fn say(&mut self, words: &str) {
        self.key(Key::Command('k'), CTRL);
        self.settle();
        self.kind(words);
        self.key(Key::Enter, Mods::NONE);
        self.settle();
    }
}

#[test]
fn words_deep_in_a_note_are_found_from_everywhere_and_shown() {
    let filler = "some words\n".repeat(300);
    let text = format!("Trip\n\nred things\n{filler}- [ ] pack the **red** boots\n{filler}");
    let mut w = Window::today("deep", "Other");
    fs::write(w.root.join("Trip.md"), &text).unwrap();
    w.wait();
    let red = text.find("red**").unwrap();
    // The words are apart in the note, and in another order.
    let list = |w: &mut Window| {
        w.key(Key::Command('f'), CTRL_SHIFT);
        w.settle();
        w.kind("boots red");
        w.settle();
        assert!(w.rt.presented(&w.row("Note.md")).is_none());
        assert_eq!(w.rt.state.found.as_ref().unwrap().values().next().unwrap(), "pack the red boots");
        w.key(Key::Enter, Mods::NONE);
    };
    let line = |w: &mut Window| w.say("boots red");
    for (name, search) in [("list", &list as &dyn Fn(&mut Window)), ("line", &line)] {
        search(&mut w);
        w.settle();
        assert_eq!(w.text(), text, "{name}");
        assert!(w.sees(red), "{name}: scrolled to {}", w.rt.state.scroll);
        let at = w.looking_at().unwrap();
        assert_eq!(&w.text()[at], "boots");
        w.kind("!");
        assert!(w.text().contains("red** boots!\n"), "{name}: the keyboard is at the words");
        w.key(Key::Command('z'), CTRL);
        w.key(Key::Escape, Mods::NONE);
        w.settle();
        assert_eq!((w.rt.state.screen(), w.looking_at()), (Screen::Page, None));
        w.key(Key::Escape, Mods::NONE);
        w.settle();
        assert_ne!(w.rt.state.screen(), Screen::Page);
    }
}

#[test]
fn one_character_or_a_number_spaced_otherwise_is_found_in_the_line() {
    let mut w = Window::today("one", "Codes\n\nssh key\n--\n564 - 90");
    // More names that hold a 0 than are offered.
    (10..20).for_each(|i| fs::write(w.root.join(format!("2026-12-{i}.md")), format!("2026-12-{i}\n\nday {i}")).unwrap());
    w.wait();
    for query in ["0", "564-90", "56490"] {
        w.key(Key::Command('k'), CTRL);
        w.settle();
        w.kind(query);
        let items = &w.rt.state.palette.as_ref().unwrap().items;
        let at = items.iter().position(|i| matches!(&i.go, palette::Go::Found(p, _) if p.ends_with("Note.md")));
        assert!(at.is_some_and(|at| at < 5), "{query}: {at:?}");
        w.key(Key::Escape, Mods::NONE);
        w.settle();
    }
    w.say("564-90");
    let at = w.looking_at().unwrap();
    assert_eq!(&w.text()[at], "564 - 90");
}

#[test]
fn notes_holding_a_word_from_its_start_are_offered_first() {
    let mut w = Window::today("best", "Other");
    fs::write(w.root.join("a.md"), "A\n\nthe art of it").unwrap();
    w.wait();
    fs::write(w.root.join("b.md"), "B\n\nat the start").unwrap();
    w.wait();
    w.say("art");
    assert_eq!(w.text(), "A\n\nthe art of it");
}

#[test]
fn a_note_found_by_its_name_opens_where_it_was_left() {
    let mut w = Window::today("by-name", "Boots\n\nold boots, new boots");
    w.say("boots");
    assert_eq!((w.rt.state.screen(), w.looking_at()), (Screen::Page, None));
}

#[test]
fn finding_in_a_note_goes_round_its_matches_and_changes_nothing() {
    let text = format!("T\n\nOne apple\n{}an APPLE\n\n| a | b |\n|---|---|\n| apple | x |\n", "word\n".repeat(200));
    let mut w = Window::open("find", &text);
    w.caret(0);
    w.key(Key::Command('f'), CTRL);
    w.settle();
    w.kind("apple");
    w.settle();
    let places: Vec<usize> = ["apple", "APPLE", "apple | x"].iter().map(|p| text.find(p).unwrap()).collect();
    let order = [(Mods::NONE, 1), (Mods::NONE, 2), (Mods::NONE, 0), (Mods { shift: true, ..Mods::NONE }, 2)];
    assert_eq!(w.looking_at().unwrap().start, places[0]);
    for (mods, i) in order {
        w.key(Key::Enter, mods);
        w.settle();
        assert_eq!(w.looking_at().unwrap().start, places[i]);
        match text[..places[i]].rfind("| a").filter(|_| i == 2) {
            // In a table it is the cell that shows, marked, with the grid around it.
            Some(table) => {
                let [_, y, _, h] = w.rect(&format!("cell-{table}-1-0"));
                let [_, top, _, high] = w.rect(editor::VIEWPORT);
                assert!(y >= top && y + h <= top + high, "the cell is on screen: {y}");
            }
            None => assert!(w.sees(places[i]), "match {i} is on screen"),
        }
    }
    w.press("find-next");
    assert_eq!(w.looking_at().unwrap().start, places[0]);
    w.key(Key::Command('a'), CTRL);
    w.kind("zebra");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!(w.looking_at(), None);
    w.press("find-close");
    w.settle();
    assert!(w.rt.state.find.is_none() && w.rt.presented("find").is_none());
    w.wait();
    assert_eq!((w.text(), w.file().as_str()), (text.as_str(), text.as_str()));
}

#[test]
fn matches_follow_the_text_as_it_changes() {
    let mut w = Window::open("find-edit", "é cat\ncat");
    w.caret(0);
    w.key(Key::Command('f'), CTRL);
    w.settle();
    w.kind("cat");
    w.press("editor");
    w.caret(0);
    w.kind("ü ");
    assert_eq!(w.rt.state.find.as_ref().unwrap().matches, [6..9, 10..13]);
    w.key(Key::Command('a'), CTRL);
    w.kind("x");
    w.settle();
    assert!(w.rt.state.find.as_ref().unwrap().matches.is_empty());
    fs::write(w.root.join("Note.md"), "x").unwrap();
    fs::write(w.root.join("Other.md"), "cat").unwrap();
    w.wait();
    w.go("Other.md");
    assert!(w.rt.state.find.is_none(), "another note, another search");
}

#[test]
fn a_note_is_pinned_copied_and_moved_from_its_menu() {
    let mut w = Window::open("organise", "Plan\n\nwords");
    std::thread::sleep(Duration::from_millis(20));
    fs::write(w.root.join("Newer.md"), "newer").unwrap();
    w.wait();
    let item = |w: &mut Window, label: &str| {
        w.press("more");
        w.settle();
        w.press(&format!("item-{label}"));
        w.settle();
    };
    let first = |w: &Window| w.rt.state.shown().next().unwrap().1.title.clone();
    assert_eq!(first(&w), "newer");
    item(&mut w, "Pin to the top");
    assert_eq!(first(&w), "Plan");
    item(&mut w, "Move to a folder…");
    w.kind("Work/Trips");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!((w.text(), first(&w).as_str()), ("Plan\n\nwords", "Plan"));
    assert!(w.root.join("Work/Trips/Note.md").is_file() && !w.root.join("Note.md").exists());
    item(&mut w, "Unpin");
    item(&mut w, "Duplicate");
    w.caret(w.text().len());
    w.kind("!");
    w.wait();
    let read = |name: &str| fs::read_to_string(w.root.join("Work/Trips").join(name)).unwrap();
    assert_eq!((read("Note.md").as_str(), read("Note 2.md").as_str()), ("Plan\n\nwords", "Plan\n\nwords!"));
    item(&mut w, "Move to a folder…");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert!(w.root.join("Note 2.md").is_file(), "the first choice is out of the folder");
}

#[test]
fn todays_note_is_made_once() {
    let mut w = Window::open("day", "old");
    let day = ZonedDateTime::now().date().to_string();
    // Twice, before the first is on the disk.
    w.key(Key::Command('d'), CTRL);
    w.key(Key::Command('d'), CTRL);
    w.settle();
    w.kind("words");
    w.wait();
    assert_eq!(w.files(), [format!("{day}.md"), "Note.md".into()]);
    w.go("Note.md");
    w.key(Key::Command('d'), CTRL);
    w.settle();
    assert_eq!(w.text(), format!("{day}\n\nwords"));
    assert_eq!(w.files().len(), 2);
}

/// `cargo test --profile quick -- --ignored --nocapture long_note`
#[test]
#[ignore = "a measurement, for an optimised build"]
fn long_note_timing() {
    let mut text = String::from("# Long\n");
    let mut n = 1;
    while n < 5000 {
        text += "## Section\nSome words with **bold**, `code` and a #tag, long enough to wrap on to a second line when the page is narrow.\n- [ ] a task\n- [x] a done task\n- a bullet with *emphasis*\n\n";
        n += 6;
    }
    println!("lines={} bytes={}", text.lines().count(), text.len());
    let timed = |name: &str, times: &mut Vec<f64>| {
        times.sort_by(f64::total_cmp);
        println!("{name}: median {:.1} ms, worst {:.1} ms", times[times.len() / 2], times[times.len() - 1]);
    };
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    let parsed = penguin_core::md::parse(&text);
    println!("parse {:.1} ms, {} tasks", ms(t), parsed.tasks.len());
    let t = Instant::now();
    let mut w = Window::unsettled("long", &text);
    println!("Today {:.1} ms", ms(t));
    w.settle();
    let t = Instant::now();
    w.press("keep");
    println!("open {:.1} ms", ms(t));
    let t = Instant::now();
    w.settle();
    println!("90 idle frames {:.1} ms", ms(t));
    for (name, at) in [("start", 0), ("middle", text.len() / 2), ("end", text.len())] {
        w.caret(md_line_end(&text, at));
        let mut times: Vec<f64> = Vec::new();
        for _ in 0..20 {
            let t = Instant::now();
            w.kind("a");
            times.push(ms(t));
        }
        timed(&format!("type at the {name}"), &mut times);
        w.rt.state.doc.as_mut().unwrap().edit.undo();
        w.settle();
    }
    let mut times: Vec<f64> = Vec::new();
    for _ in 0..30 {
        w.rt.wheel(800.0, 400.0, -120.0);
        let t = Instant::now();
        w.rt.frame(1.0 / 60.0);
        times.push(ms(t));
    }
    timed("scroll", &mut times);
}

fn md_line_end(text: &str, at: usize) -> usize {
    penguin_core::md::line_at(text, at).end
}

/// `cargo test --profile quick -- --ignored --nocapture large_library`
#[test]
#[ignore = "a measurement, for an optimised build"]
fn large_library_timing() {
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let timed = |name: &str, times: &mut Vec<f64>| {
        times.sort_by(f64::total_cmp);
        println!("{name}: median {:.1} ms, worst {:.1} ms", times[times.len() / 2], times[times.len() - 1]);
    };
    let mut w = Window::today("large", "# First\n\nwords");
    for i in 0..2000 {
        let folder = w.root.join(format!("Folder {}", i % 20));
        fs::create_dir_all(&folder).unwrap();
        let body = "Some words with **bold** and `code`, long enough to be a real line of a note.\n- [ ] a task\n- a bullet\n".repeat(20);
        fs::write(folder.join(format!("Note {i}.md")), format!("# Note {i}\n\n{body}")).unwrap();
    }
    let root = w.root.clone();
    let t = Instant::now();
    w.rt.state.open_library(&root);
    println!("open the library: {:.1} ms", ms(t));
    w.settle();
    w.key(Key::Command('f'), CTRL);
    w.settle();
    let mut letters = Vec::new();
    for c in "words with".chars() {
        let t = Instant::now();
        w.kind(&c.to_string());
        letters.push(ms(t));
    }
    timed("a letter in the search box, all match", &mut letters);
    let mut scrolls = Vec::new();
    for _ in 0..20 {
        w.rt.wheel(500.0, 500.0, -300.0);
        let t = Instant::now();
        w.rt.frame(1.0 / 60.0);
        scrolls.push(ms(t));
    }
    timed("scroll the matches", &mut scrolls);
    w.key(Key::Escape, Mods::NONE);
    w.key(Key::Command('k'), CTRL);
    w.settle();
    let mut letters = Vec::new();
    for c in "words with".chars() {
        let t = Instant::now();
        w.kind(&c.to_string());
        letters.push(ms(t));
    }
    timed("a letter in the Ctrl+K line", &mut letters);
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    let t = Instant::now();
    w.rt.state.show_browse(Filter::Tasks);
    w.rt.frame(1.0 / 60.0);
    println!("open the list of {} tasks: {:.1} ms", w.rt.state.today.todo.len(), ms(t));
    w.settle();
    let (mut scrolls, mut ticks, mut letters) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..10 {
        w.rt.wheel(500.0, 500.0, -300.0);
        let t = Instant::now();
        w.rt.frame(1.0 / 60.0);
        scrolls.push(ms(t));
        let t = Instant::now();
        w.rt.state.tick(i);
        w.rt.frame(1.0 / 60.0);
        ticks.push(ms(t));
    }
    for c in "a task".chars() {
        let t = Instant::now();
        w.kind(&c.to_string());
        letters.push(ms(t));
    }
    timed("scroll the tasks", &mut scrolls);
    timed("tick a task", &mut ticks);
    timed("a letter in the search of tasks", &mut letters);
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    let t = Instant::now();
    w.rt.state.show_browse(Filter::Calendar);
    w.rt.frame(1.0 / 60.0);
    println!("open the calendar: {:.1} ms", ms(t));
    w.settle();
    let mut months = Vec::new();
    for _ in 0..10 {
        let t = Instant::now();
        w.press("cal-next");
        months.push(ms(t));
    }
    timed("another month", &mut months);
    // What one press does, to the first frame that shows it.
    let mut steps: Vec<(&str, Vec<f64>)> =
        ["open the list", "a folder", "open a note", "back to the list", "back to Today", "open the line"].map(|n| (n, Vec::new())).into();
    for i in 0..10 {
        w.rt.state.show_browse(Filter::All);
        w.settle();
        w.key(Key::Escape, Mods::NONE);
        w.settle();
        assert_eq!(w.rt.state.screen(), Screen::Today);
        let folder = format!("folder:Folder {}", i % 5);
        for (at, press) in ["all-notes", &folder, "", "back", "home", "line"].iter().enumerate() {
            let row = if press.is_empty() { format!("note:{}", w.rt.state.shown().next().unwrap().1.path.display()) } else { (*press).to_owned() };
            let t = Instant::now();
            w.press(&row);
            steps[at].1.push(ms(t));
            w.settle();
        }
        w.key(Key::Escape, Mods::NONE);
        w.settle();
    }
    for (name, times) in &mut steps {
        timed(name, times);
    }
}

/// Where every text on screen is, by its words. Texts that are there twice are left out.
fn texts(w: &Window) -> std::collections::BTreeMap<String, [i32; 4]> {
    let mut found = std::collections::BTreeMap::new();
    let mut twice = Vec::new();
    for e in w.rt.elements().into_iter().filter(|e| !e.exiting) {
        let Some(words) = e.text.filter(|t| !t.is_empty()) else { continue };
        if found.insert(words.clone(), e.rect.map(|v| (v * 4.0).round() as i32)).is_some() {
            twice.push(words);
        }
    }
    twice.iter().for_each(|words| _ = found.remove(words));
    found
}

/// Asserts that no text of `before` that is still there is elsewhere or another size.
fn still(before: &std::collections::BTreeMap<String, [i32; 4]>, w: &Window, what: &str) {
    let now = texts(w);
    let moved: Vec<_> = before.iter().filter_map(|(t, r)| now.get(t).filter(|n| *n != r).map(|n| (t, r, n))).collect();
    assert!(moved.is_empty(), "{what}: moved, in quarters of a point: {moved:?}");
}

/// Tasks of every length, so one of them is where a little more room would wrap it otherwise.
fn tasks_of_every_length() -> String {
    let words = "pay the bank and ask them for a new card ".repeat(3);
    (4..80).map(|n| format!("- [ ] {n} {}\n", words[..n].trim())).collect()
}

#[test]
fn ticking_hovering_and_choosing_with_keys_move_nothing_on_today() {
    let mut w = Window::today("still-today", &format!("Jobs\n\n{}", tasks_of_every_length()));
    let before = texts(&w);
    assert!(before.len() > 40, "{}", before.len());
    for i in 0..5 {
        w.press(&format!("todo-{i}"));
        w.settle();
        assert_eq!(w.notice(), "");
        still(&before, &w, &format!("ticked {i}"));
    }
    (5..60).for_each(|i| w.rt.state.tick(i));
    w.settle();
    still(&before, &w, "ticked");
    for key in ["todo-7", "choose-7", "keep", "write-tile", "all-notes", "line", "add-task"] {
        let Some(([x, y, wide, high], _)) = w.rt.presented(key).map(|p| (p.0, ())) else { continue };
        w.rt.pointer_move(x + wide / 2.0, y + high / 2.0);
        w.settle();
        still(&before, &w, key);
    }
}

#[test]
fn the_line_opens_in_its_place_and_choosing_in_it_moves_no_words() {
    for screen in ["today", "page", "browse"] {
        let mut w = Window::today("line-still", "Trip\n\nboots and a coat");
        fs::write(
            w.root.join("Other.md"),
            "Something else\n\nmore boots, and a long line that is cut off where the hint at its right begins, whatever it says there",
        )
        .unwrap();
        w.wait();
        if screen == "page" {
            w.press("keep");
            w.settle();
        } else if screen == "browse" {
            w.browse();
        }
        let hint =
            |w: &Window| w.rt.elements().into_iter().rfind(|e| !e.exiting && e.text.as_deref().is_some_and(|t| t.starts_with("Search notes or"))).unwrap().rect;
        let closed = hint(&w);
        w.press("line");
        w.settle();
        let field = w.rect("go");
        assert!((field[0] - closed[0]).abs() < 0.6, "{screen}: {closed:?} {field:?}");
        assert!((field[1] + field[3] / 2.0 - closed[1] - closed[3] / 2.0).abs() < 0.6, "{screen}: {closed:?} {field:?}");
        w.kind("boots");
        w.settle();
        let mut before = texts(&w);
        before.remove("Enter");
        for i in 0..3 {
            w.key(Key::Down, Mods::NONE);
            w.settle();
            still(&before, &w, &format!("{screen}: down {i}"));
        }
    }
}

#[test]
fn what_is_in_a_tile_stays_inside_it_at_every_size() {
    let title = "A long name for a note that takes more than one line";
    let text = format!("{title}\n\nfirst line of the end of this note\nsecond line of the end of this note\nthird line of the end of it");
    for (size, scale) in [
        ((1180.0, 765.0), 100),
        ((1180.0, 480.0), 100),
        ((1000.0, 600.0), 100),
        ((760.0, 480.0), 100),
        ((680.0, 480.0), 100),
        ((700.0, 900.0), 100),
        ((680.0, 480.0), 150),
        ((1800.0, 1000.0), 100),
    ] {
        let mut w = Window::sized("tiles", &text, size);
        for i in 0..5 {
            fs::write(w.root.join(format!("{i}.md")), format!("{i} {text}")).unwrap();
        }
        w.rt.state.config.set_text_size(scale);
        w.wait();
        for tile in ["keep", "write-tile", "lately"] {
            let outer = w.rect(tile);
            let all = w.rt.elements();
            let path = all.iter().find(|e| e.key.as_deref() == Some(tile)).unwrap().path.clone() + "/";
            for e in all.iter().filter(|e| e.path.starts_with(&path) && e.text.as_deref().is_some_and(|t| !t.is_empty())) {
                let inside =
                    e.rect[0] >= outer[0] + 10.0 && e.rect[0] + e.rect[2] <= outer[0] + outer[2] - 10.0 && e.rect[1] + e.rect[3] <= outer[1] + outer[3] - 10.0;
                assert!(inside, "{size:?} {scale}%: {:?} {:?} is not inside {tile} {outer:?}", e.text, e.rect);
            }
        }
    }
}

#[test]
fn selecting_across_styled_words_does_not_move_them() {
    let [(home, home_mods), (end_key, end_mods)] = LINE_ENDS;
    let text = "T\n\nsome **bold** and *slanted* and `code` words\n";
    let mut w = Window::open("select-still", text);
    w.caret(3);
    let x = |w: &Window| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(editor::FIELD)).unwrap().caret.unwrap()[0];
    w.key(end_key.clone(), end_mods);
    w.settle();
    let end = x(&w);
    w.key(home.clone(), Mods { shift: true, ..home_mods });
    w.settle();
    w.key(end_key.clone(), end_mods);
    w.key(home, home_mods);
    w.key(end_key, Mods { shift: true, ..end_mods });
    w.settle();
    let edit = &w.rt.state.doc.as_ref().unwrap().edit;
    assert_eq!(&edit.text[edit.anchor..edit.focus], text.lines().nth(2).unwrap());
    assert!((x(&w) - end).abs() < 0.6, "the line's end is at {} and was at {end}", x(&w));
}

#[test]
fn the_words_of_every_list_start_in_one_column() {
    let long = "words that go on for long enough to wrap to a second line of the page, and then a little more ";
    let text = format!("T\n\n- [ ] {long}\n- [x] {long}\n- {long}\n1. {long}\n2. {long}\n10. {long}\n");
    let mut w = Window::open("columns", &text);
    let x = |w: &mut Window, at: usize| {
        w.caret(at + 1);
        w.key(Key::Left, Mods::NONE);
        w.settle();
        w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(editor::FIELD)).unwrap().caret.unwrap()[0]
    };
    let mut columns = Vec::new();
    for (at, _) in text.match_indices("words that") {
        let line = w.rt.text_line(editor::FIELD, at).unwrap();
        columns.push(x(&mut w, at));
        // One letter into the wrapped line: at its start the caret may be drawn behind the line above.
        let next = line.next.unwrap();
        let wide = rune::text::measure(&text[next..next + 1], &[], style(theme::BODY_SIZE, 400.0, theme::BODY_LINE), None).0;
        columns.push(x(&mut w, next + 1) - wide);
    }
    assert_eq!(columns.len(), 12);
    assert!(columns.iter().all(|c| (c - columns[0]).abs() < 0.6), "{columns:?}");
}

#[test]
fn a_long_notice_does_not_cut_off_the_date() {
    let mut w = Window::today("notice", "T\n\n- [ ] one");
    let before = texts(&w);
    w.rt.state.notice = Some("Something went wrong and it takes a great many words to say what it was. ".repeat(3));
    w.key(Key::Tab, Mods::NONE);
    w.settle();
    assert!(w.rt.elements().iter().any(|e| e.text.as_deref().is_some_and(|t| t.starts_with("Something went wrong"))));
    still(&before, &w, "notice");
}

#[test]
fn the_format_menu_works_on_the_word_at_the_caret_and_its_line() {
    let mut w = Window::open("format", "T\n\none two\nend");
    let pick = |w: &mut Window, key: &str| {
        w.press("here");
        w.settle();
        w.press(key);
        w.settle();
        assert!(w.rt.presented("menu-format").is_none(), "{key}: closed");
    };
    w.caret(8);
    pick(&mut w, "mark");
    assert_eq!(w.text(), "T\n\none ==two==\nend");
    pick(&mut w, "item-Task");
    assert_eq!(w.text(), "T\n\n- [ ] one ==two==\nend");
    w.press("here");
    w.settle();
    w.press("mark");
    w.settle();
    pick(&mut w, "item-Table");
    assert!(w.text().starts_with("T\n\n- [ ] one two\n\n|  |  |\n| ---"), "{:?}", w.text());
    w.kind("x");
    assert!(w.text().contains("| x |  |"), "the keyboard is in the first cell: {:?}", w.text());
}

#[test]
fn keys_give_words_a_look_and_typing_goes_on_after_it() {
    let mut w = Window::open("look-keys", "T\n\n");
    w.caret(3);
    w.key(Key::Command('b'), CTRL);
    w.kind("bold");
    w.key(Key::Command('b'), CTRL);
    w.kind(" plain gone");
    w.key(Key::Command('x'), CTRL_SHIFT);
    assert_eq!(w.text(), "T\n\n**bold** plain ~~gone~~");
    w.key(Key::Command('z'), CTRL);
    assert_eq!(w.text(), "T\n\n**bold** plain gone");
    w.key(Key::Command('k'), CTRL_SHIFT);
    assert_eq!((w.text(), w.rt.state.palette.is_none()), ("T\n\n**bold** plain [gone]()", true));
}

#[test]
fn a_date_is_written_by_its_name() {
    let mut w = Window::open("dates", "T\n\n");
    w.caret(3);
    let keys = |w: &mut Window, words: &str| words.chars().for_each(|c| w.kind(&c.to_string()));
    keys(&mut w, "due @tom");
    w.settle();
    assert!(w.rt.presented("block-Tomorrow").is_some());
    w.key(Key::Enter, Mods::NONE);
    assert_eq!(w.text(), format!("T\n\ndue {}", on(1)));
    keys(&mut w, ", or @today or a@today or @bob ");
    assert_eq!(w.text(), format!("T\n\ndue {}, or {} or a@today or @bob ", on(1), on(0)));
    w.settle();
    assert!(w.rt.presented("slash").is_none());
    w.press("here");
    w.settle();
    w.press("item-Date");
    w.settle();
    w.press("block-Yesterday");
    assert!(w.text().ends_with(&format!("@bob {}", on(-1))), "{:?}", w.text());
    // Where a task is added, and as the first key on Today.
    let mut w = Window::today("dates-today", "T\n\nx");
    w.press("add-task");
    keys(&mut w, "pay @tomorrow");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!((chosen(&w, true).len(), chosen(&w, false)), (0, vec![format!("pay {}", on(1)).as_str()]), "it waits for its day");
    w.press("write-tile");
    keys(&mut w, "@");
    w.settle();
    assert!(w.rt.presented("block-Today").is_some());
}

#[test]
fn the_text_size_is_said_for_a_moment_when_a_key_changes_it() {
    let mut w = Window::today("said", "T");
    let said = |w: &Window| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some("said") && !e.exiting).and_then(|e| e.label);
    assert_eq!(said(&w), None);
    w.key(Key::Command('='), CTRL);
    w.settle();
    assert_eq!(said(&w).as_deref(), Some("Text size 110 %"));
    (0..12).for_each(|_| w.key(Key::Command('='), CTRL));
    assert_eq!(said(&w).as_deref(), Some("Text size 200 %"));
    w.key(Key::Command('0'), CTRL);
    assert_eq!(said(&w).as_deref(), Some("Text size 100 %"));
    std::thread::sleep(Duration::from_millis(1700));
    w.settle();
    assert_eq!(said(&w), None);
}

impl Window {
    fn focused(&self) -> Option<rune::ElementInfo> {
        self.rt.elements().into_iter().find(|e| e.focused && !e.exiting)
    }

    /// Goes round with Tab, or with Shift+Tab, and checks that each stop can be seen whole. Returns
    /// their keys.
    fn walk(&mut self, back: bool) -> Vec<String> {
        let mut stops: Vec<String> = Vec::new();
        for _ in 0..60 {
            self.key(Key::Tab, Mods { shift: back, ..Mods::NONE });
            self.settle();
            let at = self.focused().expect("something has the keyboard");
            let key = at.key.clone().unwrap_or_else(|| at.path.clone());
            if stops.contains(&key) {
                return stops;
            }
            let [x, y, w, h] = at.rect;
            let all = self.rt.elements();
            for part in ["todo-list", "format-list", "places-list", "settings-body", "notes", "today-body"] {
                let Some(outer) = all.iter().find(|e| e.key.as_deref() == Some(part) && at.path.starts_with(&format!("{}/", e.path))) else { continue };
                let [ox, oy, ow, oh] = outer.rect;
                let whole = x >= ox - 0.5 && y >= oy - 0.5 && x + w <= ox + ow + 0.5 && y + h <= oy + oh + 0.5;
                assert!(whole, "{key} {:?} is cut off by {part} {:?}", at.rect, outer.rect);
            }
            if key.starts_with("todo-") {
                for name in all.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("from-"))) {
                    let [_, ny, _, nh] = name.rect;
                    assert!(y >= ny + nh - 0.5 || y + h <= ny + 0.5, "{key} at {y} is under {:?} at {ny}", name.key);
                }
            }
            stops.push(key);
        }
        stops
    }
}

#[test]
fn tab_reaches_every_control_and_shows_it_whole() {
    let mut w = Window::today("tab", &format!("Jobs\n\n{}", (0..12).map(|i| format!("- [ ] job {i}\n")).collect::<String>()));
    fs::write(w.root.join("Two.md"), "Two\n\n- [ ] x\n- [ ] y\n#tag").unwrap();
    w.wait();
    let has = |stops: &[String], keys: &[&str]| keys.iter().for_each(|k| assert!(stops.iter().any(|s| s == k), "no {k} in {stops:?}"));
    for back in [false, true] {
        let stops = w.walk(back);
        has(&stops, &["from-0", "todo-0", "todo-13", "add-task", "keep", "write", "lately-0", "line", "quick-new", "all-notes", "dark", "settings"]);
        assert!(!stops.iter().any(|s| s.starts_with("choose") || s == "close"), "{stops:?}");
    }
    w.browse();
    let stops = w.walk(false);
    has(&stops, &["home", "workspace", "all", "new", "search", "line", "quick-day"]);
    assert_eq!(stops.iter().filter(|s| s.starts_with("note:")).count(), 1, "the notes are one stop: {stops:?}");
    assert!(!stops.iter().any(|s| s == "tasks" || s == "trash"), "the places are one stop: {stops:?}");
    while w.focused().unwrap().key.as_deref() != Some("all") {
        w.key(Key::Tab, Mods::NONE);
        w.settle();
    }
    let mut places = Vec::new();
    for _ in 0..8 {
        w.key(Key::Down, Mods::NONE);
        w.settle();
        places.extend(w.focused().unwrap().key);
    }
    has(&places, &["tasks", "new-folder", "tag:#tag", "trash", "settings"]);
    w.press("settings");
    w.settle();
    has(&w.walk(false), &["theme-auto", "accent-Apricot", "smaller", "larger", "choose", "close-settings"]);
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    w.go("Two.md");
    w.settle();
    w.press("here");
    w.settle();
    has(&w.walk(false), &["bold", "link", "item-Task", "item-Date"]);
}

#[test]
fn tab_in_a_note_indents_and_never_moves_the_caret_away() {
    let mut w = Window::open("tab-note", "T\n\n- one\nword\n\nend");
    w.caret(5);
    w.key(Key::Tab, Mods::NONE);
    assert_eq!(w.text(), "T\n\n  - one\nword\n\nend");
    let shift = Mods { shift: true, ..Mods::NONE };
    w.key(Key::Tab, shift);
    assert_eq!(w.text(), "T\n\n- one\nword\n\nend");
    let caret = w.rt.state.doc.as_ref().unwrap().edit.focus;
    // Nothing left to take away: to the buttons, and back to where the caret was.
    w.key(Key::Tab, shift);
    w.settle();
    assert_eq!(w.focused().unwrap().key.as_deref(), Some("more"));
    w.key(Key::Tab, Mods::NONE);
    w.settle();
    assert_eq!(w.focused().unwrap().key.as_deref(), Some(editor::FIELD));
    let edit = &w.rt.state.doc.as_ref().unwrap().edit;
    assert_eq!((edit.anchor, edit.focus), (caret, caret));
}

#[test]
fn arrows_go_through_tasks_and_notes() {
    let mut w = Window::today("arrows", "Jobs\n\n- [ ] a\n- [ ] b\n- [ ] c");
    fs::write(w.root.join("Two.md"), "Two").unwrap();
    w.wait();
    w.rt.state.choose(2);
    w.settle();
    let at = |w: &Window| w.focused().unwrap().key.unwrap();
    while at(&w) != "todo-2" {
        w.key(Key::Tab, Mods::NONE);
        w.settle();
    }
    for (key, stop) in [(Key::Down, "todo-0"), (Key::Down, "todo-1"), (Key::Down, "todo-1"), (Key::Up, "todo-0"), (Key::Up, "todo-2"), (Key::Up, "todo-2")] {
        w.key(key, Mods::NONE);
        w.settle();
        assert_eq!(at(&w), stop);
    }
    w.browse();
    w.press("search");
    w.key(Key::Down, Mods::NONE);
    w.settle();
    assert_eq!(at(&w), w.row("Two.md"));
    w.key(Key::Down, Mods::NONE);
    w.settle();
    assert_eq!(at(&w), w.row("Note.md"));
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert!(w.text().starts_with("Jobs"));
}

#[test]
fn tab_shows_each_stop_whole_in_the_smallest_window() {
    let jobs = |n: usize| (0..n).map(|i| format!("- [ ] job {i}\n")).collect::<String>();
    let mut w = Window::sized("tab-small", &format!("Jobs\n\n{}", jobs(12)), (520.0, 480.0));
    fs::write(w.root.join("Two.md"), format!("Two\n\n{}", jobs(9))).unwrap();
    w.wait();
    for back in [false, true] {
        let stops = w.walk(back);
        assert!(stops.iter().filter(|s| s.starts_with("todo-")).count() == 21, "{stops:?}");
    }
}

const GRID: &str = "T\n\nabove\n\n| x | y |\n|---|---|\n| 1 | 2 |\n\nbelow";

impl Window {
    fn cell(&self) -> Option<(usize, usize)> {
        self.rt.state.cell.as_ref().map(|c| (c.row, c.column))
    }

    fn in_note(&self) -> bool {
        self.cell().is_none() && self.focused().is_some_and(|e| e.key.as_deref() == Some(editor::FIELD))
    }
}

#[test]
fn a_table_is_written_in_cell_by_cell() {
    let mut w = Window::open("cells", GRID);
    let start = GRID.find("| x").unwrap();
    w.press(&format!("cell-{start}-1-1"));
    w.settle();
    assert_eq!(w.cell(), Some((1, 1)));
    w.kind("5");
    w.kind(" | 6");
    assert_eq!(w.text(), GRID.replace("| 2 |", "| 25 \\| 6 |"));
    // Tab goes on to a new row, and Enter in a row left empty ends the table.
    w.key(Key::Tab, Mods::NONE);
    w.settle();
    assert_eq!(w.cell(), Some((2, 0)));
    w.kind("a");
    w.key(Key::Tab, Mods::NONE);
    w.settle();
    w.kind("b");
    assert!(w.text().contains("\n| a | b |\n\nbelow"), "{}", w.text());
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!(w.cell(), Some((3, 0)));
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert!(w.in_note() && w.text().ends_with("| a | b |\n\nbelow"), "{}", w.text());
    w.kind("z");
    assert!(w.text().ends_with("| a | b |\nz\nbelow"), "{}", w.text());
}

#[test]
fn arrows_go_through_a_table_and_out_of_it() {
    let mut w = Window::open("table-arrows", GRID);
    let start = GRID.find("| x").unwrap();
    w.caret(start - 1);
    // Right goes to the end of a cell first, then on to the next one.
    let walk = [(Key::Down, (0, 0)), (Key::Down, (1, 0)), (Key::End, (1, 0)), (Key::Right, (1, 1)), (Key::Up, (0, 1)), (Key::Down, (1, 1))];
    for (key, at) in walk {
        w.key(key.clone(), Mods::NONE);
        w.settle();
        assert_eq!(w.cell(), Some(at), "{key:?}");
    }
    w.key(Key::Down, Mods::NONE);
    w.settle();
    assert!(w.in_note());
    let under = GRID.find("\nbelow").unwrap();
    assert_eq!(w.rt.state.doc.as_ref().unwrap().edit.focus, under);
    w.key(Key::Up, Mods::NONE);
    w.settle();
    assert_eq!(w.cell(), Some((1, 1)));
    w.key(Key::Up, Mods::NONE);
    w.key(Key::Up, Mods::NONE);
    w.settle();
    assert!(w.in_note());
    assert_eq!(w.rt.state.doc.as_ref().unwrap().edit.focus, start - 1);
    assert_eq!(w.text(), GRID, "moving about changes nothing");
}

#[test]
fn a_table_dragged_over_is_selected_and_removed_and_the_line_above_is_not_the_table() {
    let ends = "T\n\nabove\n\n| x | y |\n|---|---|\n| 1 | 2 |";
    for (note, without) in [(GRID, "T\n\nabove\n\nbelow"), (ends, "T\n\nabove\n")] {
        for key in [Key::Backspace, Key::Delete] {
            let mut w = Window::open("table-drag", note);
            let [x, top, _, high] = w.rect(&format!("grid-{}", note.find("| x").unwrap()));
            let above = top - 20.0;
            w.press_at(x + 5.0, above);
            w.settle();
            assert!(w.in_note(), "a press above a table is not in it");
            let mut drag = |from: f32, to: f32| {
                w.rt.pointer_down(x + 5.0, from);
                w.rt.frame(1.0 / 60.0);
                w.rt.pointer_move(x + 5.0, to);
                w.rt.frame(1.0 / 60.0);
                w.rt.pointer_up(x + 5.0, to);
                w.settle();
                let edit = &w.rt.state.doc.as_ref().unwrap().edit;
                edit.text[edit.anchor.min(edit.focus)..edit.anchor.max(edit.focus)].to_owned()
            };
            let words = drag(above - 27.0, above);
            assert!(words.ends_with('\n') && !words.contains('|'), "{words:?}");
            assert!(drag(above, top + high + 14.0).contains("| 1 | 2 |"));
            w.key(key, Mods::NONE);
            w.settle();
            assert_eq!(w.text(), without);
        }
    }
}

#[test]
fn keys_beside_a_table_never_break_it() {
    let mut w = Window::open("table-join", GRID);
    let end = GRID.find("\n\nbelow").unwrap();
    w.caret(end + 1);
    w.key(Key::Backspace, Mods::NONE);
    w.settle();
    assert_eq!((w.text(), w.cell()), (GRID, Some((1, 1))));
    // At the end of a note, writing goes on under the table.
    let mut w = Window::open("table-last", "T\n\n| x |\n|---|\n| 1 |");
    w.caret(0);
    w.key(Key::End, CTRL);
    w.settle();
    assert_eq!(w.cell(), Some((1, 0)));
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    w.kind("after");
    assert_eq!(w.text(), "T\n\n| x |\n|---|\n| 1 |\nafter");
}

#[test]
fn a_table_changes_from_its_bar_and_undo_returns_it() {
    let mut w = Window::open("table-bar", GRID);
    let start = GRID.find("| x").unwrap();
    w.press(&format!("cell-{start}-1-0"));
    w.settle();
    for (button, has) in
        [("column-add", "| 1 |  | 2 |"), ("row-add", "| 1 |  | 2 |\n|  |  |  |"), ("row-drop", "| 1 |  | 2 |\n\nbelow"), ("column-drop", "| 1 | 2 |\n\nbelow")]
    {
        w.press(button);
        w.settle();
        assert!(w.text().contains(has), "{button}: {}", w.text());
        assert!(w.cell().is_some(), "{button} leaves the keyboard in the table");
    }
    w.press("table-drop");
    w.settle();
    assert!(!w.text().contains('|') && w.in_note(), "{}", w.text());
    w.key(Key::Command('z'), CTRL);
    w.settle();
    assert!(w.text().contains("| 1 | 2 |"));
    let mut w = Window::open("table-undo", GRID);
    w.press(&format!("cell-{start}-0-0"));
    w.settle();
    w.kind("k");
    assert!(w.text().contains("| xk | y |"));
    w.key(Key::Command('z'), CTRL);
    w.settle();
    assert_eq!((w.text(), w.cell()), (GRID, Some((0, 0))));
}

#[test]
fn a_table_can_still_be_typed_as_markdown() {
    let mut w = Window::open("table-typed", "T\n\n");
    w.caret(3);
    for piece in ["| a | b |", "\n", "|---|", "---", "|", "\n", "| 1 | 2 |"] {
        if piece == "\n" {
            w.key(Key::Enter, Mods::NONE)
        } else {
            piece.chars().for_each(|c| w.kind(&c.to_string()))
        }
        w.settle();
    }
    assert_eq!(w.text(), "T\n\n| a | b |\n|---|---|\n| 1 | 2 |");
}

#[test]
fn a_new_table_is_ready_to_be_written_in() {
    let mut w = Window::open("table-new", "T\n\nwords");
    w.caret(8);
    w.key(Key::Enter, Mods::NONE);
    w.kind("/");
    w.kind("table");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!(w.cell(), Some((0, 0)));
    w.kind("Item");
    w.key(Key::Tab, Mods::NONE);
    w.settle();
    w.kind("Cost");
    assert_eq!(w.text(), "T\n\nwords\n\n| Item | Cost |\n| --- | --- |\n|  |  |\n");
}

#[test]
fn the_format_button_stays_beside_the_line_of_the_caret() {
    let text = "# Title\n\nwords\n\n## Part\n\n- [ ] task\n- point\n\nend";
    let mut w = Window::open("here", text);
    for word in ["Title", "words", "Part", "task", "point", "end"] {
        let at = text.find(word).unwrap() + 1;
        w.caret(at + 1);
        w.key(Key::Left, Mods::NONE);
        w.settle();
        let [x, y, bw, h] = w.rect("here");
        let line = w.rt.text_line(editor::FIELD, at).unwrap().rect;
        assert!((y + h / 2.0 - (line[1] + line[3] / 2.0)).abs() < 3.0, "{word}: button {y}+{h}, line {line:?}");
        assert!(x + bw <= w.rect(editor::FIELD)[0], "{word}: the button is beside the words");
    }
    w.key(Key::Command('/'), CTRL);
    w.settle();
    w.press("item-Quote");
    w.settle();
    assert!(w.text().ends_with("\n> end"));
}

#[test]
fn a_right_click_offers_formats_where_the_pointer_is() {
    let mut w = Window::open("right-click", "T\n\none two");
    w.caret(3);
    w.rt.state.doc.as_mut().unwrap().edit.set_selection(3, 6);
    w.settle();
    let line = w.rt.text_line(editor::FIELD, 4).unwrap().rect;
    w.right_click(line[0] + 12.0, line[1] + line[3] / 2.0);
    let menu = w.rect("menu-format");
    assert!((menu[0] - line[0] - 12.0).abs() < 4.0 && menu[1] < line[1] + line[3] + 8.0, "{menu:?} {line:?}");
    w.press("bold");
    w.settle();
    assert_eq!(w.text(), "T\n\n**one** two");
}

impl Window {
    fn right_click(&mut self, x: f32, y: f32) {
        self.rt.secondary_down(x, y);
        self.rt.secondary_up(x, y);
        self.settle();
    }
}

#[test]
fn a_deleted_note_can_be_put_back_at_once() {
    let mut w = Window::open("undo-delete", "Keep me\n\nwords");
    w.press("more");
    w.settle();
    w.press("item-Delete note");
    w.settle();
    assert!(w.files().is_empty() && w.notice() == "Deleted “Keep me”");
    w.press("undo");
    w.settle();
    assert_eq!(w.files(), ["Note.md"]);
    // From the list: with the Delete key, with the button of its row, and with the menu.
    w.browse();
    w.press("search");
    w.key(Key::Down, Mods::NONE);
    w.settle();
    w.key(Key::Delete, Mods::NONE);
    w.settle();
    assert!(w.files().is_empty());
    w.press("undo");
    w.settle();
    let [x, y, _, h] = w.rect(&w.row("Note.md"));
    w.rt.pointer_move(x + 60.0, y + h / 2.0);
    w.settle();
    w.press("bin");
    w.settle();
    assert!(w.files().is_empty());
    w.press("undo");
    w.settle();
    w.right_click(x + 60.0, y + h / 2.0);
    w.press("item-Delete note");
    w.settle();
    assert!(w.files().is_empty() && w.rt.state.screen() == Screen::Browse);
}

#[test]
fn folders_are_made_named_and_deleted_in_the_app() {
    let mut w = Window::today("folders", "Top\n\nwords");
    w.browse();
    w.press("new-folder");
    w.settle();
    w.kind("Work");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!(w.rt.state.filter, Filter::Folder("Work".into()));
    // A new note goes where the user is.
    w.press("new");
    w.settle();
    w.kind("Inside");
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert!(w.root.join("Work/Inside.md").is_file());
    w.press("folder-more");
    w.settle();
    w.press("item-New folder inside…");
    w.settle();
    w.kind("Clients");
    w.press("confirm");
    w.settle();
    assert!(w.root.join("Work/Clients").is_dir());
    w.press("above");
    w.settle();
    assert_eq!(w.rt.state.filter, Filter::Folder("Work".into()));
    // Its old name is selected, so typing replaces it. A bad one is said in the dialog.
    w.press("folder-more");
    w.settle();
    w.press("item-Rename…");
    w.settle();
    w.kind("a/b");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert!(texts(&w).iter().any(|(t, _)| t == "A folder cannot have that name"), "{:?}", texts(&w));
    w.key(Key::Command('a'), CTRL);
    w.kind("Job");
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert!(w.root.join("Job/Inside.md").is_file() && !w.root.join("Work").exists());
    w.press("folder-more");
    w.settle();
    w.press("item-Delete folder");
    w.settle();
    w.press("confirm");
    w.settle();
    assert!(!w.root.join("Job").exists() && w.rt.state.filter == Filter::All);
    w.press("undo");
    w.settle();
    assert!(w.root.join("Job/Inside.md").is_file());
}

#[test]
fn a_note_of_the_list_is_moved_to_a_folder() {
    let mut w = Window::today("list-move", "Top\n\nwords");
    fs::create_dir(w.root.join("Work")).unwrap();
    w.wait();
    w.browse();
    let [x, y, _, h] = w.rect(&w.row("Note.md"));
    w.right_click(x + 60.0, y + h / 2.0);
    w.press("item-Move to a folder…");
    w.settle();
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert!(w.root.join("Work/Note.md").is_file() && w.rt.state.screen() == Screen::Browse);
}

#[test]
fn workspaces_are_switched_in_the_menu() {
    let mut w = Window::today("workspace", "Here\n\nwords");
    let other = w.root.with_extension("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("There.md"), "There").unwrap();
    let home = w.rt.state.library.root.clone();
    w.rt.state.open_library(&other);
    w.settle();
    w.browse();
    w.press("workspace");
    w.settle();
    w.press("workspace-1");
    w.settle();
    assert_eq!(w.rt.state.library.root, home);
    assert!(w.rt.state.menu.is_none() && w.rt.state.screen() == Screen::Browse, "the list stays, with the other notes");
    assert!(w.rt.presented(&w.row("Note.md")).is_some());
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn menus_show_whole_in_the_smallest_window() {
    let text = format!("T\n\n{}end", "words\n\n".repeat(12));
    for size in [(680.0, 480.0), (1100.0, 700.0)] {
        let mut w = Window::sized("menus-whole", &text, size);
        w.press("keep");
        w.settle();
        let whole = |w: &Window, menu: &str, last: &str| {
            let ([_, y, _, h], [_, ly, _, lh]) = (w.rect(menu), w.rect(last));
            assert!(y >= 0.0 && y + h <= size.1, "{menu} in {size:?}: {y} + {h}");
            assert!(ly >= y && ly + lh <= y + h, "{last} is inside {menu} in {size:?}");
        };
        for at in (0..text.len()).step_by(14) {
            w.caret(at);
            w.key(Key::Command('/'), CTRL);
            w.settle();
            whole(&w, "menu-format", "item-Date");
            w.key(Key::Escape, Mods::NONE);
            w.settle();
        }
        w.right_click(300.0, size.1 - 90.0);
        whole(&w, "menu-format", "item-Date");
        w.key(Key::Escape, Mods::NONE);
        w.settle();
        w.say("all notes");
        w.settle();
        assert_eq!(w.rt.state.screen(), Screen::Browse);
        if size.0 < NARROW {
            w.press("places");
            w.settle();
            whole(&w, "menu-places", "settings");
        } else {
            w.press("workspace");
            w.settle();
            whole(&w, "menu-workspace", "add-workspace");
        }
    }
}

#[test]
fn the_line_lists_notes_folders_and_actions_apart_with_the_best_first() {
    let mut w = Window::today("kinds", "Hey plan");
    fs::create_dir_all(w.root.join("Work/Hello")).unwrap();
    fs::write(w.root.join("Development.md"), "Development\n\nother voucher").unwrap();
    w.wait();
    let shown = |w: &mut Window, words: &str| {
        w.key(Key::Command('k'), CTRL);
        w.settle();
        w.kind(words);
        let names = w.rt.state.palette.as_ref().unwrap().items.iter().map(|i| match &i.go {
            palette::Go::Note(_) => "note",
            palette::Go::Found(..) => "found",
            palette::Go::Browse(Filter::Folder(_)) => "folder",
            palette::Go::New(words) if !words.is_empty() => "new",
            _ => "action",
        });
        let names: Vec<_> = names.collect();
        w.key(Key::Escape, Mods::NONE);
        w.settle();
        names
    };
    assert_eq!(shown(&mut w, "he"), ["note", "found", "folder", "new"]);
    assert_eq!(shown(&mut w, "hello"), ["folder", "new"]);
    let names = shown(&mut w, "dark");
    assert_eq!((names[0], *names.last().unwrap()), ("action", "new"));
}

#[test]
fn the_pointer_and_the_keys_mark_one_row_of_the_line() {
    let mut w = Window::today("one-mark", "Note");
    (0..5).for_each(|i| fs::write(w.root.join(format!("{i}.md")), format!("{i}")).unwrap());
    w.wait();
    w.key(Key::Command('k'), CTRL);
    w.settle();
    let [x, y, _, h] = w.rect("go-2");
    w.rt.pointer_move(x + 40.0, y + h / 2.0);
    w.settle();
    let marked = |w: &Window| w.rt.state.palette.as_ref().unwrap().at();
    assert_eq!(marked(&w), 2);
    w.key(Key::Down, Mods::NONE);
    w.settle();
    assert_eq!(marked(&w), 3, "a pointer that rests takes nothing back");
}

#[test]
fn before_anything_is_typed_the_arrows_go_between_notes_and_the_row_of_buttons() {
    let mut w = Window::today("line-buttons", "Note");
    (0..5).for_each(|i| fs::write(w.root.join(format!("{i}.md")), format!("{i}")).unwrap());
    w.wait();
    w.key(Key::Command('k'), CTRL);
    w.settle();
    let tops: Vec<f32> = (0..8).map(|i| w.rect(&format!("go-{i}"))[1]).collect();
    assert!(tops[..5].windows(2).all(|t| t[0] < t[1]) && tops[4..].windows(2).all(|t| t[0] == t[1]), "{tops:?}");
    for (key, at) in [(Key::Up, 4), (Key::Right, 5), (Key::Left, 4), (Key::Left, 4), (Key::Up, 3), (Key::Down, 4), (Key::Down, 0)] {
        w.key(key.clone(), Mods::NONE);
        w.settle();
        assert_eq!(w.rt.state.palette.as_ref().unwrap().at(), at, "{key:?}");
    }
    // Typed words are a list again, where the arrows move the caret.
    w.kind("new");
    w.settle();
    assert!(w.rt.presented("go-buttons").is_none());
}

/// Presses the link called `id`, which is a part of a text.
fn press_link(w: &mut Window, id: &str) {
    let named = w.rt.elements().into_iter().find(|e| e.path.contains("#link-") && e.key.as_deref() == Some(id));
    let [x, y, wide, high] = named.unwrap_or_else(|| panic!("no link {id}")).rect;
    w.press_at(x + wide / 2.0, y + high / 2.0);
}

#[test]
fn a_click_on_an_address_opens_it_and_changes_nothing() {
    let text = "Links\n\n- Site: https://x.y/a\n- [ ] ask [Bo](mailto:bo@x.y)\n\n| Name | Where |\n| --- | --- |\n| Site | https://c.d |\n\nend";
    let mut w = Window::open("links", text);
    let at = |words: &str| format!("link-{}", text.find(words).unwrap());
    press_link(&mut w, &at("https://x"));
    press_link(&mut w, &at("Bo"));
    w.settle();
    press_link(&mut w, "https://c.d");
    w.settle();
    assert_eq!(w.rt.take_url_requests(), ["https://x.y/a", "mailto:bo@x.y", "https://c.d"]);
    assert_eq!((w.text(), w.rt.state.cell.is_none()), (text, true));
    // The page keeps the keyboard, and a pull over one selects it and opens nothing.
    assert!(w.rt.elements().iter().any(|e| e.focused && e.key.as_deref() == Some(editor::FIELD)));
    let link = w.rt.elements().into_iter().find(|e| e.path.contains("#link-") && e.key == Some(at("https://x"))).unwrap().rect;
    w.rt.pointer_down(link[0] + 3.0, link[1] + 10.0);
    w.rt.frame(1.0 / 60.0);
    w.rt.pointer_move(link[0] + link[2] - 3.0, link[1] + 10.0);
    w.rt.frame(1.0 / 60.0);
    w.rt.pointer_up(link[0] + link[2] - 3.0, link[1] + 10.0);
    w.settle();
    let edit = &w.rt.state.doc.as_ref().unwrap().edit;
    assert!(edit.anchor.abs_diff(edit.focus) > 8);
    assert!(w.rt.take_url_requests().is_empty());
    // Beside one, the caret is placed as ever.
    w.caret(text.len());
    w.kind("!");
    assert!(w.text().ends_with("end!"));
}

#[test]
fn a_word_longer_than_a_line_stays_on_the_page() {
    let long = format!("https://example.com/{}", "word/".repeat(60));
    let w = Window::open("long-word", &format!("Long\n\n{long}\n\n| A | B |\n| --- | --- |\n| x | {long} |\n\nend"));
    let [x, _, wide, _] = w.rect(editor::FIELD);
    let links: Vec<[f32; 4]> = w.rt.elements().into_iter().filter(|e| e.path.contains("#link-")).map(|e| e.rect).collect();
    assert_eq!(links.len(), 2);
    assert!(links.iter().all(|r| r[0] >= x && r[0] + r[2] <= x + wide + 1.0), "{links:?} within {x} and {wide}");
}

#[test]
fn a_tag_in_a_note_lists_its_notes_and_back_returns_to_the_note() {
    let mut w = Window::open("tag-press", "Trip\n\nsoon #Travel and #other");
    fs::write(w.root.join("Two.md"), "Two\n\n#travel").unwrap();
    w.wait();
    let title = |w: &Window| w.rt.state.doc.as_ref().map(|d| d.edit.text.lines().next().unwrap().to_owned());
    for way in ["escape", "button"] {
        press_link(&mut w, "link-11");
        w.settle();
        assert_eq!((w.rt.state.filter.clone(), w.rt.state.shown().count()), (Filter::Tag("travel".into()), 2));
        // A look into another note on the way.
        let two = w.row("Two.md");
        w.press(&two);
        w.settle();
        assert_eq!(title(&w).as_deref(), Some("Two"));
        w.key(Key::Escape, Mods::NONE);
        w.settle();
        if way == "escape" {
            w.key(Key::Escape, Mods::NONE)
        } else {
            w.press("home")
        }
        w.settle();
        assert_eq!(title(&w).as_deref(), Some("Trip"), "{way}");
    }
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert_eq!(w.rt.state.screen(), Screen::Today, "where the note was opened");
    // From any other place the way back is as ever.
    w.press("keep");
    w.settle();
    press_link(&mut w, "link-11");
    w.settle();
    w.press("all");
    w.settle();
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    assert_eq!(w.rt.state.screen(), Screen::Today);
}

#[test]
fn a_note_goes_back_to_where_it_was_opened_by_button_key_and_mouse() {
    let mut w = Window::today("ways-back", "Note");
    let named = |w: &Window, to: &str| w.rt.elements().iter().any(|e| e.key.as_deref() == Some("back") && e.label == Some(format!("Back to {to}")));
    for way in ["button", "key", "mouse"] {
        for (from, screen) in [("Today", Screen::Today), ("Tasks", Screen::Browse)] {
            if from == "Tasks" {
                fs::write(w.root.join("Note.md"), "Note\n\n- [ ] one").unwrap();
                w.wait();
                w.place("tasks");
                w.press("of-0");
            } else {
                w.press("keep");
            }
            w.settle();
            assert_eq!(w.rt.state.screen(), Screen::Page);
            assert!(named(&w, from), "the button names {from}");
            match way {
                "button" => w.press("back"),
                "key" => w.key(BACK.0, BACK.1),
                _ => {
                    w.rt.button_down(400.0, 300.0, rune::PointerButton::Back);
                    w.rt.button_up(400.0, 300.0, rune::PointerButton::Back);
                }
            }
            w.settle();
            assert_eq!(w.rt.state.screen(), screen, "{way} to {from}");
        }
        w.key(Key::Escape, Mods::NONE);
        w.settle();
    }
}

#[test]
fn the_mouse_goes_back_no_further_than_what_is_open_over_the_screen() {
    let mut w = Window::open("back-menu", "Note");
    w.press("more");
    w.settle();
    w.key(BACK.0, BACK.1);
    w.settle();
    assert!(w.rt.state.menu.is_none() && w.rt.state.screen() == Screen::Page);
}

#[test]
fn the_open_line_covers_the_closed_one_in_the_smallest_window() {
    for scale in [100, 150] {
        let mut w = Window::sized("line-small", "Note", (680.0, 480.0));
        for _ in 0..(scale - 100) / 10 {
            w.key(Key::Command('='), CTRL);
        }
        w.settle();
        assert_eq!(w.rt.state.config.text_size(), scale);
        let closed = w.rect("field");
        w.press("line");
        w.settle();
        let open = w.rect("palette");
        assert!((open[0] - closed[0]).abs() < 0.6 && (open[2] - closed[2]).abs() < 0.6, "at {scale}: {closed:?} {open:?}");
        assert!((open[1] + open[3] - closed[1] - closed[3]).abs() < 0.6 && open[1] >= 0.0, "at {scale}: {closed:?} {open:?}");
    }
}

#[test]
fn an_open_task_is_not_said_again_in_the_tile_of_its_note() {
    for (note, said, not) in [
        ("Plan\n\nsome words\n- [ ] call **Bo**\n- [x] pay\n- [ ] rest", vec!["some words", "pay"], "2 open tasks"),
        ("Plan\n\n- [ ] call **Bo**\n- [ ] rest", vec!["2 open tasks"], ""),
        ("Plan\n\n- [ ] call **Bo**", vec!["1 open task"], "rest"),
    ] {
        let w = Window::today("said-once", note);
        let all = w.rt.elements();
        let tile = all.iter().find(|e| e.key.as_deref() == Some("keep")).unwrap().path.clone() + "/";
        let words: Vec<&str> = all.iter().filter(|e| e.path.starts_with(&tile)).filter_map(|e| e.text.as_deref()).collect();
        assert!(said.iter().all(|s| words.contains(s)), "{words:?}");
        assert!(!words.contains(&"call Bo") && !words.contains(&not), "{words:?}");
    }
}

#[test]
fn the_theme_changes_at_a_press_on_today_and_back_again() {
    let mut w = Window::today("look", "Plan");
    w.rt.state.config.set_dark(Some(false));
    w.key(Key::Command('='), CTRL);
    w.settle();
    for dark in [true, false] {
        w.press("dark");
        w.settle();
        assert_eq!(w.rt.state.config.dark(), Some(dark));
    }
    w.press("settings");
    w.settle();
    assert!(w.rt.state.dialog.is_some());
}

#[test]
fn a_week_starts_on_monday() {
    for (now, first) in [("2026-12-24", "2026-12-21"), ("2026-12-21", "2026-12-21"), ("2027-01-03", "2026-12-28")] {
        let days: Vec<String> = today::week(now.parse().unwrap()).map(|d| d.to_string()).collect();
        assert_eq!((days.len(), days[0].as_str()), (7, first));
        assert!(days.contains(&now.to_owned()));
    }
}

#[test]
fn a_day_only_looked_at_makes_no_note_and_one_written_in_does() {
    let mut w = Window::today("week-day", "Note");
    let now = ZonedDateTime::now().date();
    let day = today::week(now).find(|d| *d != now).unwrap();
    let file = w.root.join(format!("{day}.md"));
    for written in [false, true] {
        w.press(&format!("day-{day}"));
        w.settle();
        assert_eq!(w.text(), format!("{day}\n\n"));
        if written {
            w.kind("plans");
        }
        w.wait();
        w.press("back");
        w.settle();
        assert_eq!(file.is_file(), written);
        assert_eq!(fs::read_dir(&w.root).unwrap().filter(|e| e.as_ref().unwrap().path().extension().is_some()).count(), 1 + usize::from(written));
    }
    w.press(&format!("day-{day}"));
    w.settle();
    assert_eq!(w.text(), format!("{day}\n\nplans"));
}

#[test]
fn notes_of_one_name_say_when_they_were_written() {
    let mut w = Window::today("same-name", "Plan\n\nother words");
    let two = w.root.join("Two.md");
    fs::write(&two, "Plan\n\nother words").unwrap();
    let older = SystemTime::now() - std::time::Duration::from_secs(86_400 * 10);
    fs::File::options().write(true).open(&two).unwrap().set_modified(older).unwrap();
    w.wait();
    for words in ["plan", "other"] {
        w.key(Key::Command('k'), CTRL);
        w.settle();
        w.kind(words);
        w.settle();
        let items = &w.rt.state.palette.as_ref().unwrap().items;
        let times: Vec<_> = items.iter().map(|i| i.hint.as_str()).filter(|h| h.ends_with('M')).collect();
        assert!(times.len() == 2 && times[0].starts_with("Today") && times[0] != times[1], "{words}: {times:?}");
        w.key(Key::Escape, Mods::NONE);
        w.settle();
    }
}

#[test]
fn typing_goes_on_in_a_note_opened_with_the_pointer() {
    for from in ["keep", "lately-0", "list"] {
        let mut w = Window::today("point-type", "Groceries\n\nmilk");
        fs::write(w.root.join("Other.md"), "Groceries\n\nmilk").unwrap();
        w.wait();
        if from == "list" {
            w.go("Other.md")
        } else {
            w.press(from)
        }
        w.settle();
        w.kind(" and eggs");
        assert_eq!(w.text(), "Groceries\n\nmilk and eggs", "opened from {from}");
    }
}

#[test]
fn a_long_note_opens_at_its_top_and_typing_goes_on_at_its_end() {
    let words = "- [ ] item\nsome words\n".repeat(1500) + "last";
    for (end, typed) in [("\nthe end", "\nthe end!"), ("\n\n| a | b |\n| - | - |\n| c | d |", "!\n\n| a | b |\n| - | - |\n| c | d |")] {
        let mut w = Window::open("long-open", &format!("Long\n{words}{end}"));
        assert_eq!(w.rt.state.scroll, 0.0, "{end}");
        assert!(w.sees(0) && w.rt.presented("task-5").is_some(), "{end}");
        assert!(w.rt.state.cell.is_none());
        w.kind("!");
        let tail = |t: &str| t[t.len() - 60..].to_owned();
        assert_eq!(tail(w.text()), tail(&format!("Long\n{words}{typed}")));
    }
}

#[test]
fn a_press_on_the_empty_page_writes_on_at_the_end_of_the_line_beside_it() {
    let mut w = Window::open("empty-page", "Plan\n\nfirst line\nsecond line");
    let [x, y, wide, high] = w.rect(editor::VIEWPORT);
    let line = w.rt.text_line(editor::FIELD, 8).unwrap().rect;
    for (at, after) in [((x + wide / 2.0, y + high - 30.0), "second line"), ((x + wide - 40.0, line[1] + line[3] / 2.0), "first line")] {
        w.press_at(at.0, at.1);
        w.settle();
        w.kind("+");
        let end = w.text().find(after).unwrap() + after.len();
        assert_eq!(&w.text()[end..end + 1], "+", "{after}: {:?}", w.text());
    }
}

#[test]
fn a_press_under_a_table_that_ends_the_note_writes_on_under_it() {
    let table = "T\n\n| a | b |\n| - | - |\n| c | d |";
    let mut w = Window::open("under-table", table);
    let [x, y, wide, high] = w.rect(editor::VIEWPORT);
    for _ in 0..2 {
        w.press_at(x + wide / 2.0, y + high - 30.0);
        w.settle();
    }
    w.kind("under");
    assert_eq!(w.text(), format!("{table}\nunder"));
}

#[test]
fn a_press_on_the_empty_page_of_a_deleted_note_changes_nothing() {
    let mut w = Window::open("empty-deleted", "x\n\n| a |\n| - |");
    w.rt.state.trash();
    w.place("trash");
    let first = w.rt.state.shown().next().unwrap().1.path.clone();
    w.press(&format!("note:{}", first.display()));
    w.settle();
    let [x, y, wide, high] = w.rect(editor::VIEWPORT);
    w.press_at(x + wide / 2.0, y + high - 30.0);
    w.settle();
    w.kind("no");
    assert_eq!(w.text(), "x\n\n| a |\n| - |");
}

#[test]
fn return_starts_a_line_in_a_new_note_made_from_the_search_box() {
    let mut w = Window::today("new-from-search", "Old");
    w.browse();
    w.press(SEARCH);
    w.settle();
    w.key(Key::Command('n'), CTRL);
    w.settle();
    w.kind("Shopping");
    w.key(Key::Enter, Mods::NONE);
    w.kind("Milk");
    assert_eq!(w.text(), "Shopping\nMilk");
}

#[test]
fn todays_note_has_one_name_in_every_place() {
    let mut w = Window::today("one-name", "Plan");
    let day = today::day();
    fs::write(w.root.join(format!("{day}.md")), format!("{day}\n\nwords")).unwrap();
    w.wait();
    let named = |w: &Window, place: &str| {
        let said: Vec<String> = w.rt.elements().into_iter().filter(|e| !e.exiting).flat_map(|e| [e.text, e.label]).flatten().collect();
        assert!(said.iter().any(|t| t == "Today's note"), "{place}: {said:?}");
        let date = said.iter().filter(|t| t.contains(&day) && !t.contains("words") && !t.starts_with("note:")).count();
        assert_eq!(date, 0, "{place}: {said:?}");
    };
    named(&w, "today");
    w.browse();
    named(&w, "the list");
    w.key(Key::Command('k'), CTRL);
    w.settle();
    named(&w, "the line");
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    w.press(&w.row(&format!("{day}.md")));
    w.settle();
    assert!(texts(&w).contains_key("Today's note"), "over its text");
    w.rt.state.trash();
    w.settle();
    assert_eq!(w.notice(), "Deleted “Today's note”");
}

#[test]
fn todays_note_is_found_by_its_name_and_by_its_date() {
    let mut w = Window::today("name-found", "Plan");
    let day = today::day();
    fs::write(w.root.join(format!("{day}.md")), format!("{day}\n\nwords")).unwrap();
    w.wait();
    let path = w.rt.state.library.notes.iter().find(|n| n.title == day).unwrap().path.clone();
    for query in ["", "today's", &day] {
        w.key(Key::Command('k'), CTRL);
        w.settle();
        w.kind(query);
        w.settle();
        let items = &w.rt.state.palette.as_ref().unwrap().items;
        assert!(items.iter().any(|i| i.go == palette::Go::Note(path.clone())), "{query}");
        assert!(items.iter().all(|i| i.go != palette::Go::Day), "{query}: it is there twice");
        w.key(Key::Escape, Mods::NONE);
        w.settle();
    }
}

#[test]
fn todays_note_is_in_one_tile_of_today_which_opens_it() {
    let mut w = Window::today("one-tile", "Plan\n\nwords");
    let day = today::day();
    fs::write(w.root.join(format!("{day}.md")), format!("{day}\n\nwords")).unwrap();
    w.wait();
    let named = w.rt.elements().iter().filter(|e| !e.exiting && e.text.as_deref() == Some("Today's note")).count();
    assert_eq!(named, 1);
    let [x, y, wide, _] = w.rect("write-tile");
    w.press_at(x + wide / 2.0, y + 30.0);
    w.settle();
    w.kind("!");
    assert_eq!(w.text(), format!("{day}\n\nwords!"));
}

#[test]
fn arabic_starts_at_the_right_with_its_checkbox_and_english_at_the_left() {
    let text = "قائمة\n\n- [ ] شراء الحليب\n- [x] مكالمة\n- [ ] milk\n";
    let mut w = Window::open("arabic", text);
    let [x, _, wide, _] = w.rect(editor::FIELD);
    let boxed = |w: &Window, at: usize| w.rect(&format!("task-{at}"));
    let tasks: Vec<usize> = text.match_indices("- [").map(|m| m.0).collect();
    for &at in &tasks[..2] {
        let [left, _, across, _] = boxed(&w, at);
        assert!((left + across - (x + wide) - 6.0).abs() < 1.0, "box at {left}, page to {}", x + wide);
        w.caret(at + 8);
        let (home, mods) = LINE_ENDS[0].clone();
        w.key(home, mods);
        w.settle();
        let caret = w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(editor::FIELD)).unwrap().caret.unwrap()[0];
        assert!(caret <= left + 6.0 && caret > left - 12.0, "words from {caret}, box at {left}");
        assert!(w.rect("here")[0] >= x + wide, "the button is on their side");
    }
    assert!((boxed(&w, tasks[2])[0] - (x - 6.0)).abs() < 1.0);
    w.press(&format!("task-{}", tasks[0]));
    assert!(w.text().contains("- [x] شراء"));
}

#[test]
fn an_arabic_task_has_its_box_at_the_right_on_today() {
    let mut w = Window::today("arabic-today", "قائمة\n\n- [ ] شراء الحليب\n- [ ] milk\n");
    let boxed = |w: &Window, key: &str| {
        let all = w.rt.elements();
        let row = all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap();
        let path = row.path.clone() + "/";
        let tile = all.iter().find(|e| e.path.starts_with(&path) && e.rect[2] == editor::BOX).unwrap();
        (tile.rect[0] - row.rect[0], row.rect[0] + row.rect[2] - tile.rect[0] - tile.rect[2])
    };
    let ((_, right), (left, _)) = (boxed(&w, "todo-0"), boxed(&w, "todo-1"));
    assert!((right - left).abs() < 0.6 && left < 12.0, "{right} from the right, {left} from the left");
    w.press("todo-0");
    assert!(w.file().contains("- [x] شراء"));
}

#[test]
fn folders_have_the_accent_colour_in_the_menu_too() {
    let mut w = Window::sized("folder-colour", "Plan", (700.0, 1000.0));
    fs::create_dir_all(w.root.join("Work")).unwrap();
    fs::write(w.root.join("Work/A.md"), "a").unwrap();
    w.wait();
    w.browse();
    let icon = |w: &Window, key: &str| {
        let all = w.rt.elements();
        let path = all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}")).path.clone() + "/";
        all.iter().find(|e| e.path.starts_with(&path)).map(|e| (e.fill, e.text_color, e.border_color)).unwrap()
    };
    let chip = icon(&w, "chip:Work");
    w.press("places");
    w.settle();
    assert_eq!(icon(&w, "folder:Work"), chip);
}

#[test]
fn the_text_size_button_stays_under_the_pointer() {
    for size in [SIZE, (680.0, 480.0)] {
        let mut w = Window::sized("size-still", "x", size);
        w.key(Key::Command(','), CTRL);
        w.settle();
        let on_screen = |w: &Window| {
            let zoom = w.rt.state.config.text_size() as f32 / 100.0;
            w.rect("larger").map(|v| v * zoom)
        };
        let before = on_screen(&w);
        let (x, y) = (before[0] + before[2] / 2.0, before[1] + before[3] / 2.0);
        for percent in [110, 120, 130, 140, 150] {
            let zoom = w.rt.state.config.text_size() as f32 / 100.0;
            w.press_at(x / zoom, y / zoom);
            assert_eq!(w.rt.state.config.text_size(), percent, "{size:?}");
            for _ in 0..60 {
                let now = on_screen(&w);
                assert!(now.iter().zip(before).all(|(a, b)| (a - b).abs() < 1.0), "{size:?} {percent} %: {before:?} is at {now:?}");
                w.rt.frame(1.0 / 60.0);
            }
        }
    }
}

#[test]
fn searching_leaves_the_list_where_it_is() {
    let mut w = Window::today("search-still", "Plan\n\nboots");
    fs::create_dir_all(w.root.join("Work")).unwrap();
    fs::write(w.root.join("Work/A.md"), "a").unwrap();
    w.wait();
    w.browse();
    let before = w.rect("notes");
    w.press(SEARCH);
    w.kind("b");
    w.settle();
    assert_eq!(w.rect("notes"), before);
}

#[test]
fn a_box_keeps_its_edge_while_it_is_ticked() {
    let mut w = Window::today("tick-edge", "Jobs\n\n- [ ] one");
    w.press("todo-0");
    for frame in 0..20 {
        let all = w.rt.elements();
        let drawn = |e: &rune::ElementInfo| e.rect[2] == editor::BOX && (e.border_color.is_some_and(|c| c.a > 0.5) || e.fill.a > 0.9);
        assert!(all.iter().any(drawn), "frame {frame}");
        w.rt.frame(1.0 / 60.0);
    }
}

#[test]
fn an_error_on_the_first_page_moves_nothing() {
    let settings = std::env::temp_dir().join(format!("penguin-first-error-{}", std::process::id()));
    let mut rt = app(settings.clone(), None).headless_runtime(SIZE, Env::new(false, 1.0));
    rt.frame(0.0);
    let before = rt.presented("choose").unwrap().0;
    rt.state.notice = Some("Could not open the folder ".repeat(8));
    // The page is drawn anew when a key was used.
    rt.key(KeyEvent { key: Key::Command('0'), mods: CTRL });
    (0..90).for_each(|_| _ = rt.frame(1.0 / 60.0));
    let said = rt.elements().into_iter().find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("Could not"))).expect("the error").rect;
    assert!(said[3] > 30.0 && said[1] > before[1] + before[3], "{said:?} under {before:?}");
    assert_eq!(rt.presented("choose").unwrap().0, before);
    let _ = fs::remove_dir_all(settings);
}

#[test]
fn a_long_note_left_scrolled_has_its_boxes_in_the_first_frame_it_is_back() {
    let mut w = Window::open("long-back", &format!("Long\n{}end", "- [ ] item\nsome words\n".repeat(1500)));
    let [x, y, wide, high] = w.rect(editor::VIEWPORT);
    w.rt.wheel(x + wide / 2.0, y + high / 2.0, -30_000.0);
    w.settle();
    let boxes = |w: &Window| {
        let seen = |e: &rune::ElementInfo| e.role == "checkbox" && e.rect[1] > y && e.rect[1] < y + high;
        w.rt.elements().iter().filter(|e| seen(e)).count()
    };
    let there = boxes(&w);
    assert!(there > 5, "{there}");
    w.key(Key::Escape, Mods::NONE);
    w.settle();
    w.press("keep");
    assert_eq!(boxes(&w), there);
}

#[test]
fn the_words_of_a_note_in_the_list_are_in_the_middle_of_its_row() {
    for title in ["Plan", "قائمة"] {
        let mut w = Window::today("row-middle", &format!("{title}\n\nboots"));
        w.browse();
        let [x, y, _, high] = w.rect(&w.row("Note.md"));
        let all = w.rt.elements();
        let line = |ends: &str| all.iter().find(|e| e.text.as_deref().is_some_and(|t| t.ends_with(ends))).unwrap().rect;
        let (name, words) = (line(title), line("boots"));
        let (over, under) = (name[1] - y, y + high - words[1] - words[3]);
        assert!((over - under).abs() < 1.0, "{title}: {over} over, {under} under");
        assert!((name[0] - x - 12.0).abs() < 1.0, "{title}: from {}, row from {x}", name[0]);
    }
}

/// Signs releases in tests. The app itself accepts only its maker's.
const MAKER: [u8; 32] = [7; 32];

/// Puts a release of `version` in the window's folder, with `file` as the download for `copy`.
fn release(w: &mut Window, version: &str, copy: update::Copy, file: &[u8], maker: &[u8; 32]) -> PathBuf {
    use rune_update::packaging::manifest::{ManifestBuildInput, TargetArtifactInput, build_and_sign_manifest, sha256_checksum};
    let target = TargetArtifactInput {
        target_key: copy.target(),
        url: "https://example.org/file".into(),
        size: file.len() as u64,
        checksum: sha256_checksum(file),
        patches: Vec::new(),
    };
    let input = ManifestBuildInput {
        app: "penguin-notes".into(),
        artifact: "app".into(),
        channel: "stable".into(),
        sequence: 1,
        version: version.into(),
        rollout_percent: 100,
        required: false,
        notes: None,
        targets: vec![target],
    };
    let at = w.root.join(".release");
    fs::create_dir_all(&at).unwrap();
    fs::write(at.join("latest.json"), build_and_sign_manifest(&input, Some(maker)).unwrap()).unwrap();
    fs::write(at.join(if cfg!(windows) { "update.exe" } else { "update" }), file).unwrap();
    let public = rune_update::packaging::manifest::Ed25519Keypair::from_secret(rune_update::zeroize::Zeroizing::new(MAKER)).public_key;
    let updates = &mut w.rt.state.updates;
    (updates.copy, updates.signer, updates.net) = (Some(copy), Some(public), std::sync::Arc::new(update::Folder(at.clone())));
    at
}

fn signer(w: &Window) -> [u8; 32] {
    w.rt.state.updates.signer.unwrap()
}

/// Waits for what is done in the background.
fn done(w: &mut Window) {
    for _ in 0..500 {
        std::thread::sleep(Duration::from_millis(4));
        w.key(Key::Command('0'), CTRL);
        if !matches!(w.rt.state.updates.stage, update::Stage::Looking | update::Stage::Loading(_) | update::Stage::Installing) {
            return w.settle();
        }
    }
    panic!("still {:?}", w.rt.state.updates.stage);
}

fn shows(w: &Window, words: &str) -> bool {
    w.rt.elements().iter().any(|e| e.text.as_deref() == Some(words))
}

/// What the button for the update says, when it is there.
fn offered(w: &Window) -> Option<String> {
    w.rt.elements().iter().find(|e| e.key.as_deref() == Some("update")).map(|e| e.label.clone().unwrap_or_default())
}

#[test]
fn a_newer_version_is_offered_but_not_while_writing() {
    let mut w = Window::today("update-offer", "Note\n\nwords");
    release(&mut w, "99.1.0", update::Copy::Package, b"new", &MAKER);
    // It comes on its own, and moves nothing that may be about to be pressed.
    let beside = |w: &Window| ["dark", "settings", "minimize"].map(|k| w.rect(k));
    let before = beside(&w);
    assert_eq!(offered(&w), None);
    w.rt.state.start(std::sync::Arc::new(|| ()));
    done(&mut w);
    assert_eq!(offered(&w).as_deref(), Some("Update to version 99.1.0"));
    assert_eq!(beside(&w), before);
    let at = w.rect("update");
    for stage in [update::Stage::Loading(40), update::Stage::Installing, update::Stage::Failed("no".into())] {
        w.rt.state.updates.stage = stage;
        w.key(Key::Command('0'), CTRL);
        assert_eq!(w.rect("update"), at);
    }
    w.browse();
    let next = w.rect("minimize");
    assert_eq!(w.rect("update"), [next[0] - 36.0, next[1], at[2], at[3]]);
    w.go("Note.md");
    w.settle();
    assert_eq!((w.rt.state.screen(), offered(&w)), (Screen::Page, None));
}

#[test]
fn this_version_and_older_ones_are_not_offered() {
    for version in [env!("CARGO_PKG_VERSION"), "0.0.1"] {
        let mut w = Window::today("update-old", "Note");
        release(&mut w, version, update::Copy::Package, b"new", &MAKER);
        w.rt.state.updates.look(true, None);
        done(&mut w);
        assert_eq!((w.rt.state.updates.version(), &w.rt.state.updates.stage), (None, &update::Stage::Newest));
    }
}

#[test]
fn a_release_signed_by_someone_else_is_refused() {
    let mut w = Window::today("update-forged", "Note");
    let at = release(&mut w, "99.1.0", update::Copy::Package, b"new", &[8; 32]);
    w.rt.state.updates.look(true, None);
    done(&mut w);
    assert!(matches!(w.rt.state.updates.stage, update::Stage::Failed(_)));
    assert_eq!(w.rt.state.updates.version(), None);
    let own = w.root.join(".own");
    assert!(update::checked(&at, &own, signer(&w)).is_err());
    assert!(!own.join("penguin-notes.deb").exists());
}

#[test]
fn the_administrator_takes_only_the_file_that_was_signed() {
    let mut w = Window::today("update-admin", "Note");
    let at = release(&mut w, "99.1.0", update::Copy::Package, b"new", &MAKER);
    let own = w.root.join(".own");
    let file = update::checked(&at, &own, signer(&w)).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"new");
    fs::remove_file(&file).unwrap();
    // As long as the true one.
    fs::write(at.join(if cfg!(windows) { "update.exe" } else { "update" }), b"bad").unwrap();
    assert!(update::checked(&at, &own, signer(&w)).is_err());
    assert!(!file.exists());
    release(&mut w, "0.0.1", update::Copy::Package, b"new", &MAKER);
    assert!(update::checked(&at, &own, signer(&w)).is_err());
}

#[test]
fn a_failed_look_is_told_only_to_who_asked() {
    let mut w = Window::today("update-offline", "Note");
    let at = release(&mut w, "99.1.0", update::Copy::Package, b"new", &MAKER);
    fs::remove_dir_all(at).unwrap();
    w.rt.state.start(std::sync::Arc::new(|| ()));
    done(&mut w);
    assert_eq!(w.rt.state.updates.stage, update::Stage::Quiet);
    w.key(Key::Command(','), CTRL);
    w.settle();
    w.press("look");
    done(&mut w);
    assert!(shows(&w, "Could not look for updates"));
}

#[test]
fn updates_are_not_looked_for_once_turned_off() {
    let mut w = Window::today("update-off", "Note");
    release(&mut w, "99.1.0", update::Copy::Package, b"new", &MAKER);
    w.key(Key::Command(','), CTRL);
    w.settle();
    w.press("updates");
    assert!(!w.rt.state.config.updates());
    w.rt.state.start(std::sync::Arc::new(|| ()));
    assert_eq!(w.rt.state.updates.stage, update::Stage::Quiet);
}

/// The archive for Linux, with a program that says it was started.
#[cfg(target_os = "linux")]
fn archive(root: &Path, said: &str) -> Vec<u8> {
    use std::os::unix::fs::PermissionsExt;
    let top = root.join(".archive/penguin-notes-99.1.0");
    fs::create_dir_all(top.join("bin")).unwrap();
    fs::create_dir_all(top.join("share/doc/penguin-notes")).unwrap();
    let program = top.join("bin/penguin-notes");
    fs::write(&program, format!("#!/bin/sh\necho {said} > \"$(dirname \"$0\")/started\"\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(top.join("share/doc/penguin-notes/copyright"), said).unwrap();
    let file = root.join(".archive/file.tar.gz");
    assert!(
        std::process::Command::new("tar").arg("-czf").arg(&file).arg("-C").arg(top.parent().unwrap()).arg("penguin-notes-99.1.0").status().unwrap().success()
    );
    fs::read(file).unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn an_update_saves_the_note_replaces_the_program_and_opens_it() {
    let mut w = Window::today("update-archive", "Note");
    let prefix = w.root.join(".local");
    fs::create_dir_all(prefix.join("bin")).unwrap();
    fs::write(prefix.join("bin/penguin-notes"), "old").unwrap();
    fs::write(prefix.join("bin/another"), "kept").unwrap();
    let file = archive(&w.root, "new");
    release(&mut w, "99.1.0", update::Copy::Archive(prefix.clone()), &file, &MAKER);
    w.rt.state.updates.look(false, None);
    done(&mut w);
    // The last words were written just before.
    w.press("keep");
    w.settle();
    w.kind(" more");
    assert_eq!(w.file(), "Note");
    w.rt.state.updates.install(None);
    done(&mut w);
    assert_eq!(w.file(), "Note more");
    let read = |name: &str| fs::read_to_string(prefix.join(name)).unwrap_or_default();
    assert!(read("bin/penguin-notes").starts_with("#!/bin/sh"));
    assert_eq!((read("bin/another"), read("share/doc/penguin-notes/copyright")), ("kept".into(), "new".into()));
    assert!(!prefix.join(".penguin-notes-update").exists());
    for _ in 0..200 {
        if read("bin/started") == "new\n" {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the new version was not started");
}

#[cfg(target_os = "linux")]
#[test]
fn a_damaged_download_leaves_the_program_alone() {
    let mut w = Window::today("update-damaged", "Note");
    let prefix = w.root.join(".local");
    fs::create_dir_all(prefix.join("bin")).unwrap();
    fs::write(prefix.join("bin/penguin-notes"), "old").unwrap();
    let at = release(&mut w, "99.1.0", update::Copy::Archive(prefix.clone()), b"file", &MAKER);
    fs::write(at.join("update"), b"else").unwrap();
    w.rt.state.updates.look(false, None);
    done(&mut w);
    w.press("update");
    done(&mut w);
    assert_eq!(offered(&w).as_deref(), Some("The update did not work. Try again"));
    assert_eq!(fs::read_to_string(prefix.join("bin/penguin-notes")).unwrap(), "old");
}

#[cfg(target_os = "macos")]
#[test]
fn the_app_on_a_disk_image_takes_the_place_of_the_old_one() {
    let root = std::env::temp_dir().join(format!("penguin-swap-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (disk, bundle) = (root.join("disk"), root.join("Applications/Penguin Notes.app"));
    fs::create_dir_all(disk.join("Penguin Notes.app/Contents")).unwrap();
    fs::write(disk.join("Penguin Notes.app/Contents/version"), "new").unwrap();
    fs::create_dir_all(bundle.join("Contents")).unwrap();
    fs::write(bundle.join("Contents/version"), "old").unwrap();
    let image = root.join("update.dmg");
    let made = std::process::Command::new("/usr/bin/hdiutil").args(["create", "-quiet", "-srcfolder"]).arg(&disk).arg(&image).status();
    assert!(made.unwrap().success());
    update::swap(&image, &bundle).unwrap();
    assert_eq!(fs::read_to_string(bundle.join("Contents/version")).unwrap(), "new");
    fs::write(&image, "not an image").unwrap();
    assert!(update::swap(&image, &bundle).is_err());
    assert_eq!(fs::read_to_string(bundle.join("Contents/version")).unwrap(), "new");
    assert_eq!(fs::read_dir(root.join("Applications")).unwrap().count(), 1);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_keyboard_stays_on_its_task_when_other_tasks_come() {
    let mut w = Window::today("keep-task", "Jobs\n\n- [ ] one\n- [ ] two\n- [ ] three");
    fs::write(w.root.join("Phone.md"), "Phone\n\n- [ ] bread").unwrap();
    w.wait();
    let focused = |w: &Window| w.focused().and_then(|f| f.label).unwrap_or_default();
    for place in ["today", "tasks"] {
        if place == "tasks" {
            w.place("tasks");
        }
        for _ in 0..60 {
            let label = focused(&w);
            if label == "two" {
                break;
            }
            w.key(if ["bread", "new in today", "one"].contains(&label.as_str()) { Key::Down } else { Key::Tab }, Mods::NONE);
            w.settle();
        }
        assert_eq!(focused(&w), "two", "in {place}");
        let old = fs::read_to_string(w.root.join("Phone.md")).unwrap();
        fs::write(w.root.join("Phone.md"), old.replacen("- [ ]", &format!("- [ ] new in {place}\n- [ ]"), 1)).unwrap();
        w.wait();
        assert_eq!(focused(&w), "two", "in {place}");
    }
    w.key(Key::Text(" ".into()), Mods::NONE);
    w.settle();
    assert_eq!(w.file(), "Jobs\n\n- [ ] one\n- [x] two\n- [ ] three");
}

#[test]
fn an_address_under_a_list_can_be_pressed_over_all_of_it() {
    let text = "T\n\n- a\n- b\n- c\n- d\n- e\n- f\n\nhttps://x.y/abcdefgh end";
    let mut w = Window::open("under-list", text);
    let key = format!("link-{}", text.find("https").unwrap());
    let link = w.rt.elements().into_iter().find(|e| e.path.contains("#link-") && e.key.as_ref() == Some(&key)).unwrap().rect;
    let [x, y, wide, high] = link;
    for at in [x + 3.0, x + wide - 3.0] {
        w.press_at(at, y + high / 2.0);
        w.settle();
    }
    assert_eq!(w.rt.take_url_requests().len(), 2);
}

#[test]
fn todays_note_can_be_deleted_before_anything_is_written_in_it() {
    let mut w = Window::today("drop-day", "Note");
    w.key(Key::Command('d'), CTRL);
    w.settle();
    assert_eq!(w.rt.state.screen(), Screen::Page);
    w.rt.state.trash();
    w.settle();
    assert_eq!((w.rt.state.screen(), w.files()), (Screen::Today, vec!["Note.md".into()]));
}

#[test]
fn undo_is_not_offered_in_another_workspace() {
    let mut w = Window::today("undo-other", &format!("T\n\n- [ ] pay {}", on(0)));
    let other = w.root.with_extension("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("There.md"), "There").unwrap();
    w.press("choose-0");
    assert!(w.rt.state.can_undo());
    w.rt.state.open_library(&other);
    w.settle();
    assert!(!w.rt.state.can_undo() && w.rt.state.notice.is_none());
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn a_new_note_that_cannot_be_made_leaves_the_open_one_as_it_is() {
    let mut w = Window::open("no-folder", "Note\n\nwords");
    fs::rename(&w.root, w.root.with_extension("away")).unwrap();
    w.key(Key::Command('n'), CTRL);
    w.key(Key::Command('d'), CTRL);
    assert_eq!(w.text(), "Note\n\nwords");
    fs::rename(w.root.with_extension("away"), &w.root).unwrap();
}

#[test]
fn a_time_that_is_not_read_is_said_to_have_no_reminder() {
    let mut w = Window::today("no-reminder", "T");
    assert_eq!(read(&mut w, "Dentist 9:30"), ("No reminder".into(), false));
    assert_eq!(read(&mut w, "call Bo 9:30 @tomorrow"), ("Due tomorrow, no reminder".into(), false));
    w.rt.state.config.set_reminders(false);
    assert_eq!(read(&mut w, "Dentist 9:30"), (String::new(), false));
}

#[test]
fn a_pinned_note_is_pinned_again_when_it_is_put_back() {
    let mut w = Window::open("undo-pin", "Note");
    let path = w.rt.state.library.notes[0].path.clone();
    w.rt.state.toggle_pin();
    w.rt.state.trash();
    w.rt.state.undo();
    assert!(w.rt.state.library.is_pinned(&path));
}

#[test]
fn todays_task_list_goes_on_with_the_day() {
    let mut w = Window::today("next-day", "T");
    w.place("calendar");
    let today = w.rt.state.today.on;
    (w.rt.state.today.on, w.rt.state.calendar.day) = (today.yesterday().unwrap(), today.yesterday().unwrap());
    w.settle();
    assert_eq!((w.rt.state.today.on, w.rt.state.calendar.day), (today, today));
}

/// A picture `w` by `h` as an app puts it on the clipboard.
fn picture(w: u32, h: u32) -> rune::ClipboardImage {
    let dots: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, (i / w % 255) as u8, 120, 255]).collect();
    rune::ClipboardImage::from_rgba(w, h, &dots).unwrap()
}

fn copied(text: &str, w: u32, h: u32) -> rune::ClipboardContent {
    rune::ClipboardContent::new(text).with_image(picture(w, h))
}

impl Window {
    fn paste(&mut self, held: rune::ClipboardContent) {
        self.rt.paste_content(held);
        self.settle();
    }

    fn undo(&mut self) {
        self.key(Key::Command('z'), CTRL);
        self.settle();
    }

    fn at(&self) -> usize {
        self.rt.state.doc.as_ref().unwrap().edit.focus
    }
}

/// The Markdown of the picture that `picture(w, h)` gives.
fn written(w: u32, h: u32) -> String {
    format!("![Image](.penguin/images/{})", penguin_core::images::name_of(picture(w, h).png(), "png"))
}

#[test]
fn a_pasted_screenshot_is_kept_and_shown_on_a_line_of_its_own() {
    let mut w = Window::open("paste-shot", "T\none\nend");
    w.caret(5);
    w.paste(copied("", 1600, 800));
    let link = written(1600, 800);
    assert_eq!(w.text(), format!("T\none\n{link}\n\nend"));
    let [x, y, wide, high] = w.rect("picture-6");
    let field = w.rect(editor::FIELD);
    assert!((wide - field[2]).abs() < 1.0 && (high - wide / 2.0).abs() < 1.0 && x == field[0], "{wide} by {high} in {field:?}");
    // The lines around it are clear of it, and close.
    let line = |w: &Window, at: usize| w.rt.text_line(editor::FIELD, at).unwrap().rect;
    let (above, below) = (line(&w, 3), line(&w, w.at()));
    assert!((0.0..14.0).contains(&(y - above[1] - above[3])) && (0.0..14.0).contains(&(below[1] - y - high)), "{above:?} {y} {high} {below:?}");
    w.kind("on");
    assert!(w.text().contains(&format!("{link}\non\n")));
    w.rt.state.save();
    assert_eq!(w.file(), w.text());
    let kept = fs::read(w.root.join(link.split(['(', ')']).nth(1).unwrap())).unwrap();
    assert_eq!(kept, picture(1600, 800).png());
}

#[test]
fn words_copied_with_a_picture_of_them_are_pasted_as_words() {
    let mut w = Window::open("paste-words", "T\n");
    w.caret(2);
    w.paste(copied("a cell", 40, 40));
    assert_eq!(w.text(), "T\na cell");
}

#[test]
fn a_picture_goes_as_a_whole_and_comes_back() {
    let link = written(300, 200);
    let mut w = Window::open("picture-keys", "T\none\nend");
    w.caret(5);
    w.paste(copied("", 300, 200));
    let whole = w.text().to_owned();
    // At its end, at its start and on the line under it.
    for (pressed, at) in [(Key::Backspace, 6 + link.len()), (Key::Delete, 6), (Key::Backspace, 6)] {
        w.caret(at);
        w.key(pressed, Mods::NONE);
        w.settle();
        assert_eq!(w.text(), "T\none\n\nend");
        w.undo();
        assert_eq!(w.text(), whole);
    }
    w.press("picture-6");
    w.settle();
    w.press("picture-drop");
    w.settle();
    assert_eq!(w.text(), "T\none\n\nend");
}

#[test]
fn words_under_a_picture_do_not_join_its_line() {
    let link = written(30, 20);
    let mut w = Window::open("picture-under", "T\n");
    w.caret(2);
    w.paste(copied("", 30, 20));
    w.kind("under");
    let text = w.text().to_owned();
    w.caret(2 + link.len() + 1);
    w.key(Key::Backspace, Mods::NONE);
    w.settle();
    assert_eq!((w.text(), w.at()), (text.as_str(), 2 + link.len()));
    w.key(Key::Enter, Mods::NONE);
    w.settle();
    assert_eq!(w.text(), format!("T\n{link}\n\nunder"));
}

#[test]
fn dropped_pictures_are_copied_and_other_files_are_named() {
    let mut w = Window::open("drop", "T\none\ntwo");
    let folder = w.root.with_extension("settings");
    fs::create_dir_all(&folder).unwrap();
    let (good, bad) = (folder.join("My shot.PNG"), folder.join("fake.png"));
    fs::write(&good, picture(50, 40).png()).unwrap();
    fs::write(&bad, "words").unwrap();
    let line = w.rt.text_line(editor::FIELD, 5).unwrap().rect;
    w.rt.drop_files(vec![good.clone(), bad], Some((line[0] + 300.0, line[1] + line[3] / 2.0)));
    w.settle();
    assert_eq!(w.text(), format!("T\none\n{}\n\ntwo", written(50, 40)));
    assert_eq!(w.rt.state.notice.as_deref(), Some("One file is not a picture that can be shown"));
    assert!(good.is_file(), "the file itself stays where it was");
}

#[test]
fn a_screenshot_pasted_on_today_goes_into_todays_note() {
    let mut w = Window::today("paste-today", "Note");
    w.paste(copied("", 60, 40));
    assert_eq!(w.rt.state.screen(), Screen::Page);
    assert!(w.text().starts_with(&today::day()) && w.text().contains(&written(60, 40)), "{}", w.text());
}

#[test]
fn a_picture_moves_with_its_note_and_is_found_from_a_folder() {
    let mut w = Window::open("picture-moves", "Trip\n");
    w.caret(5);
    w.paste(copied("", 60, 40));
    fs::create_dir_all(w.root.join("Work")).unwrap();
    w.rt.state.move_to("Work", &mut Tx::default());
    w.settle();
    let text = fs::read_to_string(w.root.join("Work/Trip.md")).or_else(|_| fs::read_to_string(w.root.join("Work/Note.md"))).unwrap();
    assert!(text.contains(&written(60, 40).replace(".penguin", "../.penguin")), "{text}");
    assert!(w.rt.presented("picture-5").is_some());
}

#[test]
fn an_earlier_version_from_before_a_move_links_to_its_pictures() {
    let mut w = Window::open("picture-version", &format!("Trip\n{}\n", written(60, 40)));
    w.caret(4);
    w.kind("s");
    assert!(w.rt.state.save());
    fs::create_dir_all(w.root.join("Work")).unwrap();
    w.rt.state.move_to("Work", &mut Tx::default());
    w.settle();
    let moved = w.rt.state.doc.as_ref().unwrap().file.path.clone();
    let versions = w.rt.state.library.versions(&moved);
    assert!(fs::read_to_string(&versions[0]).unwrap().contains("(.penguin/images/"), "it was kept before the move");
    w.rt.state.recover(&versions[0]);
    let new = w.rt.state.doc.as_ref().unwrap().file.path.clone();
    assert!(new != moved && new.parent() == moved.parent(), "{new:?}");
    let text = fs::read_to_string(new).unwrap();
    assert!(text.contains(&written(60, 40).replace(".penguin", "../.penguin")), "{text}");
}

#[test]
fn a_picture_that_is_not_there_is_left_as_words() {
    let mut w = Window::open("picture-gone", "T\n![a](gone.png)\n![b](https://x.org/b.png)");
    w.caret(1);
    assert!(!w.rt.elements().iter().any(|e| e.key.as_deref().is_some_and(|k| k.starts_with("picture-"))));
    w.caret(16);
    w.key(Key::Backspace, Mods::NONE);
    assert!(w.text().starts_with("T\n![a](gone.png\n"), "{}", w.text());
}

#[test]
fn the_name_of_a_picture_is_neither_found_nor_shown() {
    let link = written(30, 20);
    let mut w = Window::open("picture-name", "T\n");
    w.caret(2);
    w.paste(copied("", 30, 20));
    w.kind("words");
    w.rt.state.save();
    w.browse();
    let listed = texts(&w);
    assert!(!listed.keys().any(|k| k.contains("penguin/images")), "{:?}", listed.keys());
    w.press("search");
    w.kind(&link[25..31]);
    w.settle();
    assert_eq!(w.rt.state.shown().count(), 0);
}
