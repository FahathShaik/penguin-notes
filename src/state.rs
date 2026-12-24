//! What the window shows, and what happens to notes when the user does something.

use crate::editor;
use crate::theme::ACCENTS;
use crate::update::{self, Updates};
use crate::{calendar, find, palette, picture, remind, table, tasks, today, tools};
use jiff::ZonedDateTime;
use jiff::civil::{Date, DateTime};
use penguin_core::config::Config;
use penguin_core::disk::{File, Saved, to_editor};
use penguin_core::library::{Library, Note, file_name};
use penguin_core::{backup, dates, due, images, md};
use rune::{FileDialogOptions, TextEdit, Tx, Waker};
use rune_fs_watch::{RecursiveMode, WatchEvent, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

pub const SAVE_AFTER: Duration = Duration::from_millis(600);
/// How long what a key changed is shown.
const SAID_FOR: Duration = Duration::from_millis(1600);
/// Changes made outside often come in bursts; this waits for the end of one.
const REFRESH_AFTER: Duration = Duration::from_millis(300);
const BACKUP_EVERY: Duration = Duration::from_secs(3600);

#[derive(Clone, PartialEq, Debug)]
pub enum Filter {
    All,
    Tasks,
    Calendar,
    Trash,
    Folder(String),
    Tag(String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Menu {
    /// Folders, tags and the other places notes are found, in a window too narrow for the sidebar.
    Places,
    /// The workspaces, from the sidebar.
    Workspace,
    Note,
    /// What can be written in the open note, and how its words look.
    Format,
    /// A note of the list.
    Row,
    /// The folder that is listed.
    Folder,
}

/// What fills the window. An open note always does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Today,
    Page,
    /// Every note, by day, folder or tag.
    Browse,
}

pub struct Version {
    pub path: PathBuf,
    pub label: String,
}

pub enum Dialog {
    /// Asks before removing one deleted note for good.
    Purge {
        path: PathBuf,
        title: String,
    },
    /// Asks before removing all of them.
    Empty,
    History(Vec<Version>),
    /// With the text size it was opened at, which it keeps: its buttons stay under the pointer.
    Settings {
        size: i64,
    },
    Folder(Box<Naming>),
    /// Asks before deleting a folder with this many notes.
    DropFolder {
        folder: String,
        notes: usize,
    },
}

/// A folder being named.
pub struct Naming {
    /// The folder it is in; empty at the top.
    pub within: String,
    /// The one that gets another name. Without it, one is made.
    pub old: Option<String>,
    pub edit: TextEdit,
    /// Why the name cannot be used.
    pub wrong: Option<String>,
}

/// A note that was just deleted.
struct Deleted {
    was: PathBuf,
    is: PathBuf,
    pinned: bool,
}

/// What was just deleted, to put it back.
struct Undo {
    said: String,
    notes: Vec<Deleted>,
    folder: Option<String>,
    /// A task and the day that was written in it.
    task: Option<(PathBuf, md::Todo, String)>,
}

/// A title as a notice says it.
pub fn shortened(title: &str) -> String {
    let short: String = title.chars().take(40).collect();
    format!("{}{}", short.trim_end(), if short.len() < title.len() { "…" } else { "" })
}

pub struct Doc {
    pub file: File,
    pub edit: TextEdit,
    pub dirty: bool,
    pub deleted: bool,
    /// The file name last given to a note made in this visit. Until the user leaves the note, its
    /// name follows its title.
    named: Option<String>,
}

pub struct State {
    pub library: Library,
    pub config: Config,
    pub filter: Filter,
    /// The note whose tag was pressed, and where it goes back to itself.
    tag_from: Option<(PathBuf, bool, Filter)>,
    pub query: TextEdit,
    /// Notes matching the search box, each with the line that does, or `None` when it is empty.
    pub found: Option<HashMap<PathBuf, String>>,
    pub doc: Option<Doc>,
    /// Leaving a note goes to the list of all notes, not to Today.
    browse: bool,
    pub today: today::Today,
    pub calendar: calendar::Calendar,
    /// Until when the tasks that became due were said.
    pub reminded: Option<jiff::civil::DateTime>,
    /// What was said of a task just added that is not on screen, and the task.
    added: Option<(String, PathBuf, md::Todo)>,
    /// The line that goes anywhere, while it is open.
    pub palette: Option<palette::Palette>,
    /// What is looked for in the open note.
    pub find: Option<find::Find>,
    /// What a key just changed, shown for a moment, and when it goes.
    pub said: Option<(i64, Instant)>,
    /// The menu opened by typing "/" or "@", and which of its choices is marked.
    pub slash: Option<usize>,
    /// The cell of a table being written in.
    pub cell: Option<table::Cell>,
    /// The caret was moved, not typed with. Holds where it was, when an arrow moved it.
    pub moved: Option<Option<usize>>,
    pub cache: editor::Cache,
    pub pictures: picture::Pictures,
    pub near: editor::Near,
    /// How far the open note is scrolled.
    pub scroll: f32,
    /// Where to scroll to once the note just opened is laid out.
    scroll_to: Option<f32>,
    /// How far the list of all notes is scrolled, to return to it.
    pub list_scroll: f32,
    list_to: Option<f32>,
    /// What gets the keyboard once the screen just opened is there.
    focus: Option<&'static str>,
    save_at: Option<Instant>,
    refresh_at: Option<Instant>,
    /// What the user should know about the last thing that happened.
    pub notice: Option<String>,
    undo: Option<Undo>,
    /// The save just made left a copy, which is said on the next screen too.
    copied: bool,
    pub menu: Option<Menu>,
    /// Where the menu was asked for with the pointer.
    pub menu_at: Option<(f32, f32)>,
    /// The note of the list that a menu is about. With a note open, it is that one.
    pub on: Option<PathBuf>,
    pub dialog: Option<Dialog>,
    /// Set by the watching thread when a file changed.
    outside: Arc<AtomicBool>,
    watcher: Option<Watcher>,
    waker: Option<Waker>,
    backed_up: Option<Instant>,
    failures: (Sender<String>, Receiver<String>),
    pub updates: Updates,
}

impl State {
    /// Opens `root`, or else the library opened last. With neither, the welcome page shows.
    pub fn new(config: &Path, root: Option<&Path>) -> State {
        let mut s = State {
            library: Library::default(),
            config: Config::load(config),
            filter: Filter::All,
            tag_from: None,
            query: TextEdit::new(""),
            found: None,
            doc: None,
            browse: false,
            today: today::Today::default(),
            calendar: calendar::Calendar::default(),
            reminded: None,
            added: None,
            palette: None,
            find: None,
            said: None,
            slash: None,
            cell: None,
            moved: None,
            cache: editor::Cache::default(),
            pictures: picture::Pictures::default(),
            near: editor::Near::default(),
            scroll: 0.0,
            scroll_to: None,
            list_scroll: 0.0,
            list_to: None,
            focus: Some(today::WRITE),
            save_at: None,
            refresh_at: None,
            notice: None,
            undo: None,
            copied: false,
            menu: None,
            menu_at: None,
            on: None,
            dialog: None,
            outside: Arc::default(),
            watcher: None,
            waker: None,
            backed_up: None,
            failures: channel(),
            updates: Updates::new(config.join("update")),
        };
        if let Some(root) = root.map(Path::to_owned).or_else(|| s.config.library()) {
            s.open_library(&root);
        }
        s
    }

    /// Runs once the window exists: background work can now wake it.
    pub fn start(&mut self, waker: Waker) {
        self.waker = Some(waker);
        self.look_for_updates();
        if self.has_library() {
            self.watch();
            self.back_up();
        }
    }

    pub fn waker(&self) -> Option<Waker> {
        self.waker.clone()
    }

    /// Looks for a newer version once a day, unless the user does not want that.
    pub fn look_for_updates(&mut self) {
        if self.waker.is_some() && self.config.updates() {
            self.updates.look_daily(self.waker());
        }
    }

    pub fn has_library(&self) -> bool {
        !self.library.root.as_os_str().is_empty()
    }

    pub fn screen(&self) -> Screen {
        match (&self.doc, self.browse) {
            (Some(_), _) => Screen::Page,
            (None, true) => Screen::Browse,
            (None, false) => Screen::Today,
        }
    }

    /// What a mouse's Back button and the keys for it do: close what is open over the screen, or go
    /// one step back.
    pub fn step_back(&mut self, tx: &mut Tx) {
        if self.dialog.is_none() && self.palette.take().is_none() && self.menu.take().is_none() && self.screen() != Screen::Today {
            self.back(tx);
        }
    }

    /// What the place is called that the open note goes back to.
    pub fn behind(&self) -> String {
        if let Some(note) = self.tagged_in() {
            today::name_now(&note.title)
        } else if self.browse && self.doc.is_some() {
            crate::list::place_name(&self.filter)
        } else {
            "Today".into()
        }
    }

    /// The note the list of a tag was opened from, while that list is shown.
    fn tagged_in(&self) -> Option<&Note> {
        let from = self.tag_from.as_ref().filter(|_| self.screen() == Screen::Browse)?;
        self.library.find(&from.0).filter(|n| !n.deleted)
    }

    /// Lists the notes with a tag that was pressed in the open note, which is one step back.
    pub fn go_tag(&mut self, tag: String, tx: &mut Tx) {
        // A new note gets its name with its first save.
        if !self.save() {
            return;
        }
        let from = self.doc.as_ref().map(|d| (d.file.path.clone(), self.browse, self.filter.clone()));
        self.go_browse(Filter::Tag(tag), tx);
        if self.doc.is_none() {
            self.tag_from = from;
        }
    }

    /// One step back: from a note to where it was opened, and from the list to Today.
    /// Whether leaving the open note goes to a list of notes, not to Today.
    pub fn is_from_list(&self) -> bool {
        self.browse
    }

    pub fn back(&mut self, tx: &mut Tx) {
        if let Some(path) = self.tagged_in().map(|n| n.path.clone()) {
            if let Some((_, browse, filter)) = self.tag_from.take() {
                (self.browse, self.filter) = (browse, filter);
            }
            self.clear_search();
            self.notice = None;
            self.open_to_write(&path, tx);
        } else if self.doc.is_none() {
            self.go_today(tx);
        } else if self.close() {
            self.arrive();
            self.place(tx);
        }
    }

    /// Puts the open note away. Returns false when it could not be saved and so stays open.
    fn close(&mut self) -> bool {
        self.notice = None;
        if !self.leave() {
            return false;
        }
        self.copied = false;
        self.doc = None;
        (self.cell, self.find, self.slash) = (None, None, None);
        true
    }

    fn lists_tasks(&self) -> bool {
        self.screen() == Screen::Today || self.screen() == Screen::Browse && matches!(self.filter, Filter::Tasks | Filter::Calendar)
    }

    /// Lists another place, from the sidebar.
    pub fn show_place(&mut self, filter: Filter) {
        self.menu = None;
        self.tag_from = None;
        if filter == Filter::Calendar {
            // From another month too, this is the way to today. And it has no search box to clear
            // what was looked for in another place.
            self.clear_search();
            self.calendar = calendar::Calendar::today();
        }
        self.filter = filter;
        self.list_scroll = 0.0;
        self.today.todo.clear();
        self.gather_shown();
    }

    /// Lists the tasks again, on a screen that shows them.
    pub fn gather_shown(&mut self) {
        if self.lists_tasks() {
            self.gather();
        }
    }

    /// Lists what Today shows, or the list of tasks. Its fields keep what is typed in them, and the
    /// keyboard stays on its task.
    fn gather(&mut self) {
        let old = std::mem::take(&mut self.today);
        self.today = today::Today::of(self);
        self.today.know(&old.todo);
        // Today goes on with the day.
        if self.calendar.day == old.on {
            self.calendar.day = self.today.on;
        }
        (self.today.draft, self.today.adding) = (old.draft, old.adding);
    }

    /// Prepares the screen shown now that no note is open.
    fn arrive(&mut self) {
        self.today.todo.clear();
        if self.browse {
            self.list_to = Some(self.list_scroll);
            self.gather_shown();
        } else {
            self.gather();
            self.focus = Some(today::WRITE);
        }
    }

    pub fn go_today(&mut self, tx: &mut Tx) {
        if self.close() {
            self.browse = false;
            self.tag_from = None;
            self.filter = Filter::All;
            self.clear_search();
            self.arrive();
            self.place(tx);
        }
    }

    /// Shows the notes `filter` keeps, with the keyboard in the search box.
    pub fn go_browse(&mut self, filter: Filter, tx: &mut Tx) {
        self.show_browse(filter);
        self.place(tx);
    }

    pub fn show_browse(&mut self, filter: Filter) {
        if self.close() {
            self.browse = true;
            self.tag_from = None;
            self.focus = Some(if filter == Filter::Calendar { calendar::DAY } else { crate::SEARCH });
            self.calendar = calendar::Calendar::today();
            self.filter = filter;
            self.clear_search();
            self.today.todo.clear();
            self.gather_shown();
            self.list_to = Some(0.0);
        }
    }

    /// Gives the open note the keyboard once it is drawn.
    pub fn focus_page(&mut self) {
        self.focus = Some(editor::FIELD);
    }

    pub fn open_library(&mut self, root: &Path) {
        if !self.leave() {
            return;
        }
        self.library = match Library::open(root) {
            Ok(library) => library,
            Err(e) => {
                self.notice = Some(format!("Could not open {}: {e}", root.display()));
                return;
            }
        };
        // What it offers is about the other library.
        let offers = [self.undo.take().map(|u| u.said), self.added.take().map(|a| a.0)];
        if offers.contains(&self.notice) {
            self.notice = None;
        }
        self.dialog = None;
        self.doc = None;
        self.browse = false;
        self.tag_from = None;
        self.filter = Filter::All;
        self.clear_search();
        self.backed_up = None;
        self.arrive();
        match self.library.unreadable.as_slice() {
            [] => {}
            [one] => self.notice = Some(format!("Could not read {}", one.file_name().unwrap_or_default().to_string_lossy())),
            many => self.notice = Some(format!("Could not read {} files", many.len())),
        }
        let root = self.library.root.clone();
        if let Err(e) = self.config.set_library(&root).and_then(|()| self.config.save()) {
            self.notice = Some(format!("This folder will not be remembered: {e}"));
        }
        if self.waker.is_some() {
            self.watch();
            self.back_up();
        }
    }

    /// Opens `menu`, or closes the one that is open.
    pub fn toggle_menu(&mut self, menu: Menu) {
        self.menu = if self.menu.is_some() { None } else { Some(menu) };
        self.menu_at = None;
    }

    /// Closes a menu of places: with other room in the window, the sidebar may come or go.
    pub fn fold_places(&mut self) {
        if matches!(self.menu, Some(Menu::Places | Menu::Workspace)) {
            self.menu = None;
        }
    }

    /// Opens `menu` where the pointer is.
    pub fn menu_here(&mut self, menu: Menu, at: (f32, f32)) {
        (self.menu, self.menu_at) = (Some(menu), Some(at));
    }

    /// Opens another workspace, which is another folder of notes. From the list it goes to the list.
    pub fn switch_to(&mut self, root: &Path, tx: &mut Tx) {
        self.menu = None;
        if root != self.library.root {
            let listed = self.screen() == Screen::Browse;
            self.open_library(root);
            if listed && self.library.root == root {
                let said = self.notice.take();
                self.show_browse(Filter::All);
                self.notice = said;
            }
            self.place(tx);
        }
    }

    pub fn choose_library(&mut self, tx: &mut Tx) {
        self.menu = None;
        let options = FileDialogOptions {
            title: "Choose your notes folder".into(),
            directory: self.has_library().then(|| self.library.root.clone()),
            ..FileDialogOptions::default()
        };
        tx.open_folder(options, |s: &mut State, answer, _| match answer {
            Ok(Some(path)) => s.open_library(&path),
            Ok(None) => {}
            Err(e) => s.notice = Some(format!("Could not show the folder picker: {e}")),
        });
    }

    fn watch(&mut self) {
        self.watcher = None;
        let Some(waker) = self.waker.clone() else { return };
        let (outside, root) = (self.outside.clone(), self.library.root.clone());
        let matters = move |path: &PathBuf| {
            let Ok(inside) = path.strip_prefix(&root) else { return true };
            let hidden = inside.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
            !hidden || inside.starts_with(".penguin/trash") || inside.starts_with(".penguin/images") || inside.ends_with("pins.json")
        };
        let watcher = Watcher::new(move |event: rune_fs_watch::Result<WatchEvent>| {
            let ours = event.is_ok_and(|e| !e.rescan && !e.paths.is_empty() && !e.paths.iter().any(&matters));
            if !ours && !outside.swap(true, Ordering::AcqRel) {
                waker();
            }
        });
        // Without a watcher, changes are still seen each time the window gets focus.
        self.watcher = watcher.ok().and_then(|mut w| w.watch(&self.library.root, RecursiveMode::Recursive).ok().map(|()| w));
    }

    /// Looks for outside changes soon.
    pub fn refresh_soon(&mut self, tx: &mut Tx) {
        if self.has_library() {
            self.refresh_at = Some(Instant::now() + REFRESH_AFTER);
            tx.wake_after(REFRESH_AFTER);
        }
    }

    /// Makes the day's archive in the background, looking at most once an hour.
    fn back_up(&mut self) {
        let Some(waker) = self.waker.clone() else { return };
        if self.backed_up.is_some_and(|at| at.elapsed() < BACKUP_EVERY) {
            return;
        }
        self.backed_up = Some(Instant::now());
        let (root, folder) = (self.library.root.clone(), self.config.backups(&self.library.root));
        let failures = self.failures.0.clone();
        std::thread::spawn(move || {
            if let Err(e) = backup::daily(&root, &folder) {
                let _ = failures.send(format!("Today's backup failed: {e}"));
                waker();
            }
        });
    }

    /// Reads outside changes. An edit not saved yet is left to `save`, which keeps both versions.
    pub fn refresh(&mut self) -> bool {
        let changed = match self.library.refresh() {
            Ok(changed) => changed,
            Err(e) => {
                self.notice = Some(format!("The notes folder is unavailable: {e}"));
                return true;
            }
        };
        // A picture may have come after the note that shows it.
        self.pictures.clear();
        if !changed {
            return self.doc.is_some();
        }
        self.reload();
        self.search();
        self.leave_empty_places();
        self.gather_shown();
        true
    }

    /// Shows what the open note's file holds now, unless it was edited here.
    fn reload(&mut self) {
        if let Some(doc) = self.doc.as_mut().filter(|d| !d.dirty && !d.file.is_fresh()) {
            match File::open(&doc.file.path) {
                Ok(file) if !file.same_contents(&doc.file) => {
                    let mut at = doc.edit.focus;
                    doc.edit = TextEdit::new(file.text());
                    at = at.min(doc.edit.text.len());
                    while !doc.edit.text.is_char_boundary(at) {
                        at -= 1;
                    }
                    doc.edit.set_caret(at);
                    doc.file = file;
                    doc.named = None;
                    if self.cell.take().is_some() {
                        self.focus = Some(editor::FIELD);
                    }
                    find::look(self);
                }
                Ok(_) => {}
                Err(_) => {
                    self.doc = None;
                    self.arrive();
                    self.notice = Some("The open note was moved or deleted outside Penguin Notes".into());
                }
            }
        }
    }

    fn leave_empty_places(&mut self) {
        let gone = match &self.filter {
            Filter::Folder(f) => !self.library.folders.contains(f),
            Filter::Tag(t) => !self.library.notes.iter().any(|n| !n.deleted && n.tags.contains(t)),
            Filter::All | Filter::Tasks | Filter::Calendar | Filter::Trash => false,
        };
        if gone {
            self.filter = Filter::All;
        }
    }

    pub fn search(&mut self) {
        let query = self.query.text.trim().to_owned();
        let found = || self.library.search(&query).into_iter().map(|f| (f.note.path.clone(), f.line)).collect();
        self.found = (!query.is_empty()).then(found);
        // A note called after its day is found by that too.
        if let Some(found) = &mut self.found {
            let called = self.library.notes.iter().filter(|n| palette::named(&n.title, &query).is_some_and(|r| r < 2));
            called.for_each(|n| _ = found.entry(n.path.clone()).or_default());
        }
    }

    /// Shows the notes holding `query`, with it in the search box.
    pub fn go_search(&mut self, query: &str, tx: &mut Tx) {
        self.go_browse(Filter::All, tx);
        if self.doc.is_none() {
            self.query.replace_text(query);
            self.search();
        }
    }

    pub fn clear_search(&mut self) {
        self.query.replace_text("");
        self.found = None;
    }

    pub fn open(&mut self, path: &Path) {
        if self.doc.as_ref().is_some_and(|d| d.file.path == path) || !self.leave() {
            return;
        }
        let file = match File::open(path) {
            Ok(file) => file,
            Err(e) => {
                self.notice = Some(format!("Could not open the note: {e}"));
                return;
            }
        };
        let text = file.text();
        let mut edit = TextEdit::new(text.as_str());
        // The field must hold exactly the file's text, or a save could change the rest of it.
        if edit.text != text {
            self.notice = Some("This note has characters the editor cannot keep, so it was not opened".into());
            return;
        }
        let (caret, scroll) = self.config.position(path).unwrap_or((0, 0.0));
        // One at the very start was never placed. What is typed must not go before the title.
        let caret = if caret == 0 { self.end_of(&text) } else { text.char_indices().nth(caret).map_or(text.len(), |(at, _)| at) };
        edit.set_caret(caret);
        let deleted = self.library.find(path).is_some_and(|n| n.deleted);
        self.show(Doc { file, edit, dirty: false, deleted, named: None }, scroll);
    }

    /// Where writing in `text` goes on: at its end, or after the last words over a table there,
    /// whose cells would take the page down to it.
    fn end_of(&self, text: &str) -> usize {
        let parsed = self.cache.get(text);
        parsed.tables.iter().rev().fold(text.len(), |end, g| if g.range.end == end { text[..g.range.start].trim_end().len() } else { end })
    }

    fn show(&mut self, doc: Doc, scroll: f32) {
        if !std::mem::take(&mut self.copied) {
            self.notice = None;
        }
        self.menu = None;
        self.slash = None;
        self.cell = None;
        self.find = None;
        self.near = editor::Near::around(&doc.edit.text, scroll);
        self.pictures.clear();
        self.scroll = scroll;
        self.scroll_to = Some(scroll);
        self.doc = Some(doc);
    }

    /// Scrolls what was just opened to where it was left, in the same frame that first draws it,
    /// and gives it the keyboard.
    pub fn place(&mut self, tx: &mut Tx) -> bool {
        let to = [(editor::VIEWPORT, self.scroll_to.take()), ("notes", self.list_to.take())];
        let focus = self.focus.take();
        for (key, y) in to {
            if let Some(y) = y {
                tx.scroll_to_instant(key, 0.0, y);
            }
        }
        if let Some(key) = focus {
            if key == calendar::DAY {
                tx.focus(calendar::key(self.calendar.day), false);
            } else {
                tx.focus(key, false);
            }
            if key == editor::FIELD {
                table::enter(self, None, tx);
            }
        }
        let new = focus.is_some() || to.iter().any(|t| t.1.is_some());
        if new {
            // Another screen is there at once: nothing fades or slides in.
            tx.instant();
        }
        new
    }

    /// Opens a note, where the next keys then write.
    pub fn open_to_write(&mut self, path: &Path, tx: &mut Tx) {
        self.open(path);
        if self.doc.as_ref().is_some_and(|d| !d.deleted) {
            self.focus_page();
        }
        self.place(tx);
    }

    /// Opens a note a search found, at the words that were looked for.
    pub fn open_found(&mut self, path: &Path, query: &str, tx: &mut Tx) {
        self.open(path);
        if self.doc.as_ref().is_none_or(|d| d.file.path != path) {
            return;
        }
        let named = self.library.find(path).is_some_and(|n| palette::named(&n.title, query).is_some());
        if !named && find::go_to_found(self, query, tx) {
            // To the words, not to where the note was left.
            self.scroll_to = None;
        }
        self.focus_page();
        self.place(tx);
    }

    /// Makes the open note safe to put away. Returns false when it could not be saved: its text is
    /// then only in the editor, so it must stay open.
    fn leave(&mut self) -> bool {
        if !self.save() {
            return false;
        }
        if let Some(doc) = &self.doc {
            self.library.discard(&doc.file);
            if !doc.file.is_fresh() {
                let caret = doc.edit.text[..doc.edit.focus].chars().count();
                self.config.set_position(&doc.file.path, caret, self.scroll);
                if !doc.deleted {
                    let key = self.library.key(&doc.file.path);
                    self.config.set_last_note(Some(&key));
                }
            }
        }
        true
    }

    /// Saves everything before the window closes.
    pub fn finish(&mut self) -> bool {
        if !self.leave() {
            return false;
        }
        if self.has_library() {
            // Only the window's size and the last place are lost if this fails.
            let _ = self.config.save();
        }
        true
    }

    pub fn edited(&mut self, tx: &mut Tx) {
        if let Some(doc) = self.doc.as_mut().filter(|d| !d.deleted) {
            doc.dirty = true;
            self.save_at = Some(Instant::now() + SAVE_AFTER);
            tx.wake_after(SAVE_AFTER);
            find::look(self);
        }
    }

    /// Writes the open note if it was edited. Returns false when that failed.
    pub fn save(&mut self) -> bool {
        self.save_at = None;
        let Some(doc) = self.doc.as_mut().filter(|d| d.dirty) else { return true };
        let saved = match self.library.save(&mut doc.file, &doc.edit.text) {
            Ok(saved) => saved,
            Err(e) => {
                self.notice = Some(format!("Not saved: {e}"));
                return false;
            }
        };
        doc.dirty = false;
        self.notice = None;
        match saved {
            Saved::Unchanged => return true,
            Saved::Copy(_) => {
                doc.named = None;
                self.copied = true;
                self.notice = Some("Changed elsewhere, so your version was saved as a local copy".into());
            }
            Saved::Written => {}
        }
        let name = file_name(&md::summary(&doc.edit.text, "").title);
        if doc.named.as_ref().is_some_and(|old| !old.is_empty() && *old != name) {
            // The text is safe under the old name if this fails.
            if let Ok(path) = self.library.rename(&doc.file.path, &name) {
                doc.file.path = path;
            }
        }
        if let Some(named) = &mut doc.named {
            *named = name;
        }
        if self.found.is_some() {
            self.search();
        }
        self.back_up();
        self.look_for_updates();
        true
    }

    pub fn create(&mut self, tx: &mut Tx) {
        self.create_with("", tx);
    }

    /// Makes a note that starts with `words`, and writes on after them.
    pub fn create_with(&mut self, words: &str, tx: &mut Tx) {
        if !self.has_library() || !self.leave() {
            return;
        }
        let (folder, text) = match &self.filter {
            Filter::Folder(f) => (f.clone(), String::new()),
            Filter::Tag(tag) => (String::new(), format!("\n\n#{tag}")),
            // The way back is to the calendar.
            Filter::Calendar => Default::default(),
            _ => {
                self.filter = Filter::All;
                Default::default()
            }
        };
        self.clear_search();
        if !self.add(&folder, &text, false) {
            return;
        }
        if let Some(doc) = self.doc.as_mut().filter(|_| !words.is_empty()) {
            doc.edit.insert(words);
            self.edited(tx);
        }
        self.list_scroll = 0.0;
        self.write(tx);
    }

    /// Chooses a task listed on Today for today, or puts it off.
    pub fn choose(&mut self, id: usize) {
        let Some(item) = self.today.todo.iter_mut().find(|t| t.id == id) else { return };
        if item.done {
            return;
        }
        let tomorrow = self.today.on.saturating_add(jiff::Span::new().days(1));
        match item.due.as_ref().filter(|_| item.today && item.is_due(self.today.on)) {
            // Its day keeps it here, so that is what changes.
            Some(due) => {
                let (path, todo, day) = (item.path.clone(), item.todo.clone(), due.moved(tomorrow));
                self.redate(&path, &todo, &day, "Moved to tomorrow");
            }
            None => {
                item.today = !item.today;
                self.notice = None;
                self.keep_plan();
            }
        }
    }

    /// Writes another day in a task, which can be undone until something else is said.
    fn redate(&mut self, path: &Path, todo: &md::Todo, day: &str, said: &str) {
        let (new, old) = match self.library.redate(path, todo, day) {
            Ok(Some(done)) => done,
            Ok(None) => {
                self.gather();
                self.notice = Some("Its day could not be changed here. Open the note to change it".into());
                return;
            }
            Err(e) => {
                self.notice = Some(format!("Not saved: {e}"));
                return;
            }
        };
        let longer = day.len() as isize - old.len() as isize;
        let on = self.today.on;
        let mut listed = false;
        for item in self.today.todo.iter_mut().filter(|t| t.path == *path) {
            if item.todo == *todo {
                listed = true;
                (item.due, item.todo) = (due::due(&new.label), new.clone());
                item.today = item.is_due(on);
            } else if item.todo.at > todo.at {
                item.todo.at = item.todo.at.saturating_add_signed(longer);
            }
        }
        if !listed {
            // Its note was changed elsewhere, so it is not where it was.
            self.gather_shown();
        }
        self.notice = None;
        self.keep_plan();
        if self.notice.is_none() {
            self.notice = Some(said.into());
            self.undo = Some(Undo { said: said.into(), notes: Vec::new(), folder: None, task: Some((path.to_owned(), new, old)) });
        }
    }

    fn keep_plan(&mut self) {
        // A task that is due needs no choice.
        let chosen = self.today.todo.iter().filter(|t| t.today && !t.done && !t.is_due(self.today.on));
        let plan = chosen.map(|t| (self.library.key(&t.path), t.todo.label.clone())).collect();
        if let Err(e) = self.library.set_plan(plan) {
            self.notice = Some(format!("Today's tasks will not be remembered: {e}"));
        }
    }

    /// The task being typed, as it will be written.
    pub fn adding(&self) -> Option<String> {
        let words = Some(self.today.adding.text.trim()).filter(|w| !w.is_empty())?;
        let now = ZonedDateTime::now().datetime();
        // A time alone gets its day too, so that it can be said when it comes.
        Some(due::on_day(&dates::expand(words, now), now.date(), self.shown_day()))
    }

    /// The day of the calendar, when it is shown.
    pub fn shown_day(&self) -> Option<Date> {
        (self.screen() == Screen::Browse && self.filter == Filter::Calendar).then_some(self.calendar.day)
    }

    /// Tasks with a time after this are said when it comes. None when reminders are off.
    pub fn reminds_after(&self) -> Option<DateTime> {
        self.config.reminders().then(|| ZonedDateTime::now().datetime())
    }

    /// Writes the task typed on Today in today's note. Returns its id in the list.
    pub fn add_task(&mut self) -> Option<usize> {
        let words = self.adding()?;
        match self.library.add_task(&today::day(), &words) {
            Ok((path, todo)) => {
                self.today.adding.replace_text("");
                let at = self.today.add(path, todo, self.screen() == Screen::Today);
                self.notice = None;
                self.keep_plan();
                if self.found.is_some() {
                    self.search();
                }
                if self.notice.is_none() && !self.is_listed(at) {
                    let item = &self.today.todo[at];
                    let due = item.due.as_ref().map_or(String::new(), |d| format!(". {}", today::when_at(d, self.today.on)));
                    let said = format!("Task added{due}");
                    self.added = Some((said.clone(), item.path.clone(), item.todo.clone()));
                    self.notice = Some(said);
                }
                Some(self.today.todo[at].id)
            }
            Err(e) => {
                self.notice = Some(format!("The task was not added: {e}"));
                None
            }
        }
    }

    /// Whether the task at `at` is in the list that is shown.
    fn is_listed(&self, at: usize) -> bool {
        match self.filter {
            _ if self.screen() != Screen::Browse => true,
            Filter::Calendar => calendar::of_day(self, self.calendar.day).contains(&at),
            _ => tasks::lists(self, at),
        }
    }

    pub fn can_show(&self) -> bool {
        self.added.as_ref().is_some_and(|a| self.lists_tasks() && self.notice.as_ref() == Some(&a.0))
    }

    /// Goes to the task just added: past what was looked for, or to its day.
    pub fn show_added(&mut self, tx: &mut Tx) {
        self.notice = None;
        let Some((_, path, todo)) = self.added.take() else { return };
        let all = || self.today.todo.iter().filter(|t| t.path == path);
        let Some(item) = all().find(|t| t.todo == todo).or_else(|| all().find(|t| t.todo.label == todo.label)) else { return };
        let id = item.id;
        if let Some(due) = &item.due {
            self.calendar.day = due.day;
        }
        self.clear_search();
        tx.instant();
        tx.scroll_center(format!("todo-{id}"));
        // One far down the list is drawn only after that.
        tx.focus_when_shown(format!("todo-{id}"), true);
    }

    /// Opens the note of a task that a reminder was about.
    pub fn open_reminded(&mut self, path: &Path, tx: &mut Tx) {
        (self.dialog, self.menu, self.palette) = (None, None, None);
        if self.library.find(path).is_some_and(|n| !n.deleted) {
            self.open_to_write(path, tx);
        } else {
            self.go_today(tx);
        }
    }

    /// Ticks the task that a reminder was about.
    pub fn tick_reminded(&mut self, path: &Path, label: &str) {
        // The open note may hold more than its file.
        if !self.save() {
            return;
        }
        let task = self.library.find(path).and_then(|n| n.todo.iter().find(|t| t.label == label)).cloned();
        self.notice = Some(match task.map(|task| self.library.tick(path, &task, true)) {
            Some(Ok(true)) => {
                self.reload();
                self.gather_shown();
                format!("Done: {}", shortened(label))
            }
            Some(Err(e)) => format!("Not saved: {e}"),
            _ => "That task was changed in its note".into(),
        });
    }

    /// Opens the note named after today, or makes it.
    pub fn open_day(&mut self, tx: &mut Tx) {
        self.open_date(jiff::ZonedDateTime::now().date(), tx);
    }

    /// Opens the note named after a day. One that is not there yet is kept once it is written in.
    pub fn open_date(&mut self, day: jiff::civil::Date, tx: &mut Tx) {
        // It may be the open note, and not on the disk yet.
        if !self.save() {
            return;
        }
        let path = self.library.root.join(format!("{day}.md"));
        if path.is_file() {
            self.open_to_write(&path, tx);
        } else {
            if self.filter != Filter::Calendar {
                self.filter = Filter::All;
            }
            if !self.leave() {
                return;
            }
            self.clear_search();
            if self.add_called(&day.to_string(), "", "", false)
                && let Some(doc) = &mut self.doc
            {
                doc.edit.insert(&format!("{day}\n\n"));
                // Its file is called after the day, whatever its title becomes.
                doc.named = None;
                self.list_scroll = 0.0;
                self.write(tx);
            }
        }
    }

    /// Opens today's note to go on at its end.
    pub fn go_to_end_of_day(&mut self, tx: &mut Tx) {
        self.open_day(tx);
        if let Some(doc) = &mut self.doc {
            doc.edit.set_caret(doc.edit.text.len());
            doc.edit.insert(md::gap(&doc.edit.text, false));
            // To its end, not to where it was left.
            self.near = editor::Near::around(&doc.edit.text, 1e7);
            self.scroll_to = Some(1e7);
        }
    }

    /// Writes what was typed on Today at the end of today's note, where the next keys go on.
    pub fn start_writing(&mut self, tx: &mut Tx) {
        let text = std::mem::take(&mut self.today.draft.text);
        self.today.draft = TextEdit::new("");
        if text.is_empty() {
            return;
        }
        if self.doc.is_none() {
            self.go_to_end_of_day(tx);
        }
        // Keys that came before the page was drawn belong at the end of the same note.
        if let Some(doc) = &mut self.doc {
            doc.edit.insert(&text);
            tools::text_changed(self);
            self.edited(tx);
            self.write(tx);
        } else {
            self.today.draft = TextEdit::new(text);
        }
    }

    fn write(&mut self, tx: &mut Tx) {
        self.focus_page();
        self.place(tx);
    }

    /// Ticks or unticks a task listed on Today.
    pub fn tick(&mut self, id: usize) {
        let Some(at) = self.today.todo.iter().position(|t| t.id == id) else { return };
        let item = &self.today.todo[at];
        let done = !item.done;
        match self.library.tick(&item.path, &item.todo, done) {
            Ok(true) => {
                self.today.todo[at].done = done;
                self.notice = None;
                self.keep_plan();
            }
            Ok(false) => {
                self.gather();
                self.notice = Some("That task was changed in its note".into());
            }
            Err(e) => self.notice = Some(format!("Not saved: {e}")),
        }
    }

    /// Opens a new note. Returns false when it could not be made: another one may still be open.
    fn add(&mut self, folder: &str, text: &str, dirty: bool) -> bool {
        self.add_called("New Note", folder, text, dirty)
    }

    fn add_called(&mut self, name: &str, folder: &str, text: &str, dirty: bool) -> bool {
        match self.library.create_called(folder, name) {
            Ok(file) => {
                let mut edit = TextEdit::new(text);
                edit.set_caret(0);
                self.show(Doc { file, edit, dirty, deleted: false, named: Some(String::new()) }, 0.0);
                true
            }
            Err(e) => {
                self.notice = Some(format!("Could not create a note: {e}"));
                false
            }
        }
    }

    /// Moves the open note's file with `change` and closes the note. Returns what `change` does.
    fn move_open<T>(&mut self, change: impl FnOnce(&mut Library, &Path) -> std::io::Result<T>) -> Option<T> {
        if !self.leave() {
            return None;
        }
        let path = self.doc.as_ref().filter(|d| !d.file.is_fresh())?.file.path.clone();
        match change(&mut self.library, &path) {
            Ok(to) => {
                self.doc = None;
                Some(to)
            }
            Err(e) => {
                self.notice = Some(format!("Could not move the note: {e}"));
                None
            }
        }
    }

    /// The open note's file, with everything typed in it, or the file of the note a menu of the list
    /// is about. `None` when it is deleted or has none.
    fn on_disk(&mut self) -> Option<PathBuf> {
        self.menu = None;
        let Some(doc) = &mut self.doc else { return self.on.clone() };
        if doc.file.is_fresh() {
            if doc.edit.text.trim().is_empty() {
                self.notice = Some("Write something in this note first".into());
                return None;
            }
            // Today's note starts with its day, which is not written by itself.
            doc.dirty = true;
        }
        if !self.save() {
            return None;
        }
        self.doc.as_ref().filter(|d| !d.deleted && !d.file.is_fresh()).map(|d| d.file.path.clone())
    }

    pub fn toggle_pin(&mut self) {
        let Some(path) = self.on_disk() else { return };
        let on = !self.library.is_pinned(&path);
        self.notice = Some(match self.library.pin(&path, on) {
            Ok(()) if on => "Pinned to the top of All notes".into(),
            Ok(()) => "No longer pinned".into(),
            Err(e) => format!("Could not pin the note: {e}"),
        });
    }

    pub fn duplicate(&mut self, tx: &mut Tx) {
        let Some(path) = self.on_disk() else { return };
        match self.library.duplicate(&path) {
            Ok(_) if self.doc.is_none() => {
                self.search();
                self.notice = Some("Copied".into());
            }
            Ok(copy) => {
                self.search();
                self.open_to_write(&copy, tx);
                self.notice = Some("This is the copy".into());
            }
            Err(e) => self.notice = Some(format!("Could not copy the note: {e}")),
        }
    }

    pub fn show_in_files(&mut self, tx: &mut Tx) {
        if self.on_disk().is_some_and(|path| tx.reveal_path(path).is_err()) {
            self.notice = Some("Could not show the note's file".into());
        }
    }

    /// Moves the note to `folder`. An open one stays open.
    pub fn move_to(&mut self, folder: &str, tx: &mut Tx) {
        let Some(from) = self.on_disk() else { return };
        let open = self.doc.is_some();
        let to = if open {
            self.move_open(|library, path| library.move_to(path, folder))
        } else {
            let moved = self.library.move_to(&from, folder);
            moved.map_err(|e| self.notice = Some(format!("Could not move the note: {e}"))).ok()
        };
        let Some(to) = to else { return };
        if let Some((caret, scroll)) = self.config.position(&from) {
            self.config.set_position(&to, caret, scroll);
        }
        if let Some(back) = self.tag_from.as_mut().filter(|t| t.0 == from) {
            back.0 = to.clone();
        }
        self.search();
        if open {
            self.open_to_write(&to, tx);
        } else {
            self.leave_empty_places();
        }
        self.notice = Some(if folder.is_empty() { "Moved out of its folder".into() } else { format!("Moved to {}", folder.replace('/', " / ")) });
    }

    pub fn trash(&mut self) {
        self.menu = None;
        // Today's note starts with its day, and is nothing until more is written.
        if self.doc.as_ref().is_some_and(|d| d.file.is_fresh() && (!d.dirty || d.edit.text.trim().is_empty())) {
            self.leave();
            self.doc = None;
            self.after_removal();
            return;
        }
        let delete = |library: &mut Library, path: &Path| {
            let (was, pinned) = (path.to_owned(), library.is_pinned(path));
            library.trash(path).map(|is| Deleted { was, is, pinned })
        };
        let gone = if self.doc.is_some() {
            self.move_open(delete)
        } else {
            let Some(path) = self.on.take() else { return };
            delete(&mut self.library, &path).map_err(|e| self.notice = Some(format!("Could not delete the note: {e}"))).ok()
        };
        if let Some(gone) = gone {
            let title = self.library.find(&gone.is).map(|n| today::name_now(&n.title)).unwrap_or_default();
            self.after_removal();
            self.deleted(title, vec![gone], None);
        }
    }

    /// Says what was deleted. It can be put back until something else is said.
    fn deleted(&mut self, name: String, notes: Vec<Deleted>, folder: Option<String>) {
        let said = format!("Deleted “{}”", shortened(&name));
        self.notice = Some(said.clone());
        self.undo = Some(Undo { said, notes, folder, task: None });
    }

    pub fn can_undo(&self) -> bool {
        self.undo.as_ref().is_some_and(|u| self.notice.as_ref() == Some(&u.said))
    }

    /// Puts back what was just deleted.
    pub fn undo(&mut self) {
        let Some(undo) = self.undo.take() else { return };
        if let Some((path, todo, day)) = undo.task {
            self.redate(&path, &todo, &day, "Put back");
            // Once is enough.
            self.undo = None;
            return;
        }
        let mut result = undo.notes.iter().try_for_each(|note| {
            let back = self.library.restore_to(&note.is, &note.was)?;
            if note.pinned { self.library.pin(&back, true) } else { Ok(()) }
        });
        if let Some(folder) = undo.folder.filter(|f| !self.library.folders.contains(f)) {
            result = result.and(self.library.create_folder(&folder));
        }
        self.search();
        self.gather_shown();
        self.notice = Some(result.map_or_else(|e| format!("Not everything could be put back: {e}"), |()| "Put back".into()));
    }

    /// Asks for the name of a new folder in `within`, or with `old` for another name for that one.
    pub fn ask_folder_name(&mut self, within: &str, old: Option<&str>) {
        self.menu = None;
        let mut edit = TextEdit::new(old.map_or("", |f| f.rsplit('/').next().unwrap_or(f)));
        edit.set_selection(0, edit.text.len());
        self.dialog = Some(Dialog::Folder(Box::new(Naming { within: within.to_owned(), old: old.map(str::to_owned), edit, wrong: None })));
        self.focus = Some(crate::menus::NAME);
    }

    /// Makes or renames the folder with the name typed, and shows it. The dialog stays when it cannot.
    pub fn name_folder(&mut self, tx: &mut Tx) {
        let Some(Dialog::Folder(naming)) = self.dialog.as_ref() else { return };
        let (name, old, within) = (naming.edit.text.trim().to_owned(), naming.old.clone(), naming.within.clone());
        if name.is_empty() {
            return;
        }
        let made = match &old {
            Some(old) => self.library.rename_folder(old, &name).map(|(folder, moved)| {
                for (from, to) in moved {
                    if let Some((caret, scroll)) = self.config.position(&from) {
                        self.config.set_position(&to, caret, scroll);
                    }
                }
                folder
            }),
            None => {
                let folder = self.library.spelled(&if within.is_empty() { name } else { format!("{within}/{name}") });
                self.library.create_folder(&folder).map(|()| folder)
            }
        };
        match made {
            Ok(folder) => {
                self.dialog = None;
                self.go_browse(Filter::Folder(folder), tx);
            }
            Err(e) => {
                if let Some(Dialog::Folder(naming)) = &mut self.dialog {
                    let e = e.to_string();
                    naming.wrong = Some(e[..1].to_uppercase() + &e[1..]);
                }
            }
        }
    }

    /// Deletes a folder, asking first when it holds notes.
    pub fn ask_drop_folder(&mut self, folder: &str) {
        self.menu = None;
        let notes = self.library.notes.iter().filter(|n| !n.deleted && Library::is_within(&n.folder, folder)).count();
        let folder = folder.to_owned();
        self.dialog = Some(Dialog::DropFolder { folder, notes });
        if notes == 0 {
            self.confirm();
        }
    }

    fn drop_folder(&mut self, folder: &str) {
        let pinned: Vec<PathBuf> = self.library.notes.iter().filter(|n| self.library.is_pinned(&n.path)).map(|n| n.path.clone()).collect();
        match self.library.delete_folder(folder) {
            Ok((notes, gone)) => {
                let notes: Vec<Deleted> = notes.into_iter().map(|(was, is)| Deleted { pinned: pinned.contains(&was), was, is }).collect();
                self.search();
                if gone {
                    self.filter = folder.rsplit_once('/').map_or(Filter::All, |(above, _)| Filter::Folder(above.to_owned()));
                }
                let name = folder.rsplit('/').next().unwrap_or(folder).to_owned();
                if !gone && notes.is_empty() {
                    self.notice = Some("The folder has other files, so it stays".into());
                } else {
                    self.deleted(name, notes, Some(folder.to_owned()));
                    if !gone && let Some(undo) = &mut self.undo {
                        undo.said = "Its notes were deleted. The folder has other files, so it stays".into();
                        self.notice = Some(undo.said.clone());
                    }
                }
            }
            Err(e) => {
                self.search();
                self.notice = Some(format!("Could not delete the folder: {e}"));
            }
        }
        self.leave_empty_places();
    }

    /// Shows the folder that is listed in the desktop's Files.
    pub fn show_folder(&mut self, tx: &mut Tx) {
        self.menu = None;
        if let Filter::Folder(folder) = &self.filter
            && tx.open_path(self.library.at(folder)).is_err()
        {
            self.notice = Some("Could not open the folder".into());
        }
    }

    fn after_removal(&mut self) {
        self.search();
        self.leave_empty_places();
        self.arrive();
    }

    pub fn restore(&mut self) {
        if let Some(path) = self.move_open(|library, path| library.restore(path)) {
            self.filter = Filter::All;
            self.clear_search();
            self.open(&path);
            self.notice = Some("Note restored".into());
        }
    }

    /// Restores the note of the Trash that was asked for. The Trash stays, for the next one.
    pub fn put_back(&mut self) {
        self.menu = None;
        let Some(path) = self.on.take() else { return };
        let title = self.library.find(&path).map(|n| today::name_now(&n.title)).unwrap_or_default();
        self.notice = Some(match self.library.restore(&path) {
            Ok(to) => {
                let folder = self.library.find(&to).map(|n| n.folder.replace('/', " / ")).filter(|f| !f.is_empty());
                format!("Restored “{}”{}", shortened(&title), folder.map_or(String::new(), |f| format!(" to {f}")))
            }
            Err(e) => format!("Could not restore the note: {e}"),
        });
        self.search();
    }

    /// Asks before a deleted note is removed for good: the open one, or the one of the Trash that was
    /// asked for.
    pub fn ask_purge(&mut self) {
        self.menu = None;
        let path = self.doc.as_ref().map(|d| d.file.path.clone()).or_else(|| self.on.take());
        if let Some(path) = path.filter(|p| self.library.find(p).is_some_and(|n| n.deleted)) {
            let title = self.library.find(&path).map(|n| today::name_now(&n.title)).unwrap_or_default();
            self.dialog = Some(Dialog::Purge { path, title });
        }
    }

    /// The user agreed to what the dialog asked.
    pub fn confirm(&mut self) {
        let result = match self.dialog.take() {
            Some(Dialog::Purge { path, .. }) => self.library.purge(&path),
            Some(Dialog::Empty) => self.library.empty_trash(),
            Some(Dialog::DropFolder { folder, .. }) => return self.drop_folder(&folder),
            _ => return,
        };
        if self.doc.as_ref().is_some_and(|d| d.deleted) {
            self.doc = None;
        }
        // What was deleted before may be among it.
        (self.undo, self.notice) = (None, None);
        self.after_removal();
        if let Err(e) = result {
            self.notice = Some(format!("Could not delete: {e}"));
        }
    }

    pub fn show_settings(&mut self) {
        self.menu = None;
        self.dialog = Some(Dialog::Settings { size: self.config.text_size() });
    }

    pub fn show_history(&mut self) {
        self.menu = None;
        let Some(doc) = &self.doc else { return };
        let versions = self.library.versions(&doc.file.path).into_iter().map(|path| {
            // The time the text was written: a version is the note's own old file.
            let time = std::fs::metadata(&path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            let label = ZonedDateTime::try_from(time).map(|t| t.strftime("%-d %B %Y, %-I:%M %p").to_string()).unwrap_or_default();
            Version { path, label }
        });
        self.dialog = Some(Dialog::History(versions.collect()));
    }

    /// Opens an earlier version as a new note beside the current one, which stays as it is.
    pub fn recover(&mut self, version: &Path) {
        self.dialog = None;
        let folder = self.doc.as_ref().and_then(|d| self.library.find(&d.file.path)).map(|n| n.folder.clone()).unwrap_or_default();
        match std::fs::read_to_string(version) {
            Ok(text) if self.leave() => {
                // The note may have been in another folder then.
                let text = images::rebase(&to_editor(&text), &self.library.root, &self.library.root.join(&folder));
                if self.add(&folder, &text, true) && self.save() && self.notice.is_none() {
                    self.notice = Some("Earlier version opened as a new note".into());
                }
            }
            Ok(_) => {}
            Err(e) => self.notice = Some(format!("Could not read that version: {e}")),
        }
    }

    /// Writes the settings now, not only when the window closes.
    pub fn keep_settings(&mut self) {
        if let Err(e) = self.config.save() {
            self.notice = Some(format!("The setting will not be remembered: {e}"));
        }
    }

    /// Which of the accent colours is used.
    pub fn accent(&self) -> usize {
        ACCENTS.iter().position(|a| Some(a.name) == self.config.accent()).unwrap_or(0)
    }

    pub fn zoom_by(&mut self, percent: i64, tx: &mut Tx) {
        self.fold_places();
        self.config.set_text_size(self.config.text_size() + percent);
        self.said = Some((self.config.text_size(), Instant::now() + SAID_FOR));
        tx.instant();
        tx.wake_after(SAID_FOR);
        self.keep_settings();
    }

    /// Whether a note is listed above the others.
    pub fn on_top(&self, n: &Note) -> bool {
        !n.deleted && self.library.is_pinned(&n.path)
    }

    /// The notes listed now, each with its place in the library.
    pub fn shown(&self) -> impl Iterator<Item = (usize, &Note)> {
        let kept = move |n: &Note| {
            let kept = match &self.filter {
                Filter::All | Filter::Trash => true,
                Filter::Tasks | Filter::Calendar => !n.todo.is_empty(),
                Filter::Folder(f) => n.folder == *f || n.folder.strip_prefix(f.as_str()).is_some_and(|r| r.starts_with('/')),
                Filter::Tag(t) => n.tags.contains(t),
            };
            kept && n.deleted == (self.filter == Filter::Trash) && self.found.as_ref().is_none_or(|f| f.contains_key(&n.path))
        };
        let notes = move |top| self.library.notes.iter().enumerate().filter(move |(_, n)| self.on_top(n) == top && kept(n));
        notes(true).chain(notes(false))
    }

    /// Runs what is due. Returns whether anything changed on screen.
    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        let now = Instant::now();
        let mut changed = false;
        changed |= self.place(tx);
        changed |= update::poll(self, tx);
        changed |= remind::poll(self, tx);
        if let Some(from) = self.moved.take() {
            table::enter(self, from, tx);
            changed |= self.cell.is_some();
        }
        if self.outside.swap(false, Ordering::AcqRel) {
            self.refresh_at = Some(now + REFRESH_AFTER);
        }
        while let Ok(failure) = self.failures.1.try_recv() {
            self.notice = Some(failure);
            changed = true;
        }
        if self.save_at.is_some_and(|at| at <= now) {
            self.save();
            self.copied = false;
            changed = true;
        }
        if self.refresh_at.is_some_and(|at| at <= now) {
            self.refresh_at = None;
            changed |= self.refresh();
        }
        // Another day began while the window was open.
        if self.has_library() && self.lists_tasks() && self.today.on != ZonedDateTime::now().date() {
            self.gather();
            changed = true;
        }
        if self.has_library() && self.lists_tasks() {
            // Seen soon after midnight, also when the computer slept.
            let clock = ZonedDateTime::now().time();
            if clock.hour() == 23 && clock.minute() == 59 {
                tx.wake_after(Duration::from_secs(61 - u64::from(clock.second().unsigned_abs().min(59))));
            } else {
                let left = (23 - i32::from(clock.hour())) * 60 + 59 - i32::from(clock.minute());
                tx.wake_after(Duration::from_secs(60 * u64::from(left.clamp(1, 60).unsigned_abs())));
            }
        }
        if self.said.is_some_and(|(_, until)| until <= now) {
            self.said = None;
            changed = true;
        }
        if let Some(next) = self.save_at.into_iter().chain(self.refresh_at).chain(self.said.map(|s| s.1)).min() {
            tx.wake_after(next.saturating_duration_since(now));
        }
        changed
    }
}
