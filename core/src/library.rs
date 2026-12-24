//! A folder of Markdown files. Only what the note list shows is kept in memory.
//!
//! The app's own files live in the folder's `.penguin`: `trash/` holds deleted notes under the
//! folders they came from, `history/` earlier versions, `images/` pictures, `pins.json` pins,
//! `today.json` the tasks chosen for today.

use crate::disk::{File, LOCAL_COPY, Saved, atomic_write, real, to_editor, unique};
use crate::{due, find, images, md};
use jiff::civil::{Date, DateTime};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The least time between two kept versions of a note.
const VERSION_EVERY: Duration = Duration::from_secs(60);
const VERSIONS: usize = 50;
/// The fewest files worth a thread of their own.
const FEW: usize = 32;
const TRASH: &str = ".penguin/trash";
const PINS: &str = "pins.json";
const PLAN: &str = "today.json";

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub path: PathBuf,
    /// The folder relative to the library, or for a deleted note to the trash; empty at the top.
    pub folder: String,
    pub title: String,
    pub preview: String,
    pub tags: Vec<String>,
    /// The tasks not done yet.
    pub todo: Vec<md::Todo>,
    /// When those with a time are due, each with its place in `todo`.
    pub times: Vec<(DateTime, usize)>,
    pub modified: SystemTime,
    pub deleted: bool,
    /// Not on disk yet: a new note that is still empty.
    pub unsaved: bool,
    size: u64,
}

#[derive(Default)]
pub struct Library {
    pub root: PathBuf,
    pub notes: Vec<Note>,
    pub folders: Vec<String>,
    /// Files that could not be read. They are left alone.
    pub unreadable: Vec<PathBuf>,
    pins: BTreeSet<String>,
    plan: Vec<Planned>,
    /// When a version of each note was last kept.
    kept: HashMap<PathBuf, Instant>,
    /// A note had other tasks than were known when one of them was written.
    news: bool,
}

/// A task chosen for today: the key of its note, and its words.
pub type Planned = (String, String);

/// A note that holds what was searched for.
pub struct Found<'a> {
    pub note: &'a Note,
    /// What the line holding most of the words says, from a little before the first of them. Empty
    /// when only the note's name holds them.
    pub line: String,
}

/// The most letters of a found line, and the most of them before the first word found.
const LINE: (usize, usize) = (200, 32);

/// What Windows has no file names with.
const FORBIDDEN: [char; 8] = ['<', '>', ':', '"', '\\', '|', '?', '*'];

/// The name of a path's own folder among histories and backups.
pub fn id(path: &Path) -> String {
    // Windows takes both slashes in a path, but the name must not depend on which was used.
    let path: PathBuf = path.components().collect();
    Sha256::digest(path.as_os_str().as_encoded_bytes())[..12].iter().map(|b| format!("{b:02x}")).collect()
}

fn is_note(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

/// Whether Windows cannot have a file or folder of this name.
fn windows_refuses(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let numbered = |s: &str| stem.strip_prefix(s).is_some_and(|n| n.len() == 1 && n != "0" && n.bytes().all(|b| b.is_ascii_digit()));
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT");
    device || name.contains(FORBIDDEN) || name.ends_with(['.', ' '])
}

/// The folder the user means by `words`, `/`-separated. `None` when it cannot be one of the
/// library's: hidden, or outside it.
pub fn folder_name(words: &str) -> Option<String> {
    let parts: Vec<&str> = words.split('/').map(str::trim).filter(|p| !p.is_empty()).collect();
    let fits = |p: &&str| !p.starts_with('.') && p.len() <= 200 && !p.contains(char::is_control) && !(cfg!(windows) && windows_refuses(p));
    (!parts.is_empty() && parts.iter().all(fits)).then(|| parts.join("/"))
}

/// The line of `text` under its title that holds most of `words`. `small` is `text` in small
/// letters, which has the same lines.
fn found_line(text: &str, small: &str, words: &[String]) -> String {
    let line = find::line(small, words).and_then(|i| text.lines().nth(i)).map(md::plain).unwrap_or_default();
    let first = find::any(&line, words).first().map_or(0, |r| r.start);
    let from = match line[..first].char_indices().rev().nth(LINE.1) {
        None => 0,
        // From a whole word on.
        Some((at, _)) => line[at..first].find(' ').map_or(first, |i| at + i + 1),
    };
    let cut: String = line[from..].chars().take(LINE.0).collect();
    if from == 0 { cut } else { format!("…{cut}") }
}

/// A file name for a note called `title`.
pub fn file_name(title: &str) -> String {
    name_on(title, cfg!(windows))
}

fn name_on(title: &str, windows: bool) -> String {
    let unfit = |c: char| c == '/' || c.is_control() || (windows && FORBIDDEN.contains(&c));
    let safe: String = title.chars().map(|c| if unfit(c) { '-' } else { c }).collect();
    let edge = [' ', '.'];
    let mut stem: &str = &safe.trim_matches(edge).chars().take(55).collect::<String>();
    stem = stem.trim_end_matches(edge);
    while stem.len() >= 3 && stem.is_char_boundary(stem.len() - 3) && stem[stem.len() - 3..].eq_ignore_ascii_case(".md") {
        stem = stem[..stem.len() - 3].trim_end_matches(edge);
    }
    let device = if windows && windows_refuses(stem) { "_" } else { "" };
    format!("{device}{}.md", if stem.is_empty() { "New Note" } else { stem })
}

/// Whether two tasks have much the same words: the start and the end they share are over half of
/// the shorter one.
fn is_alike(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let short = a.len().min(b.len());
    let start = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let end = a.iter().rev().zip(b.iter().rev()).take(short - start).take_while(|(a, b)| a == b).count();
    (start + end) * 2 > short
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

impl Library {
    pub fn open(root: &Path) -> io::Result<Library> {
        let mut lib = Library { root: real(root)?, ..Library::default() };
        lib.refresh()?;
        Ok(lib)
    }

    fn trash_root(&self) -> PathBuf {
        self.at(TRASH)
    }

    /// Reads what changed on disk. Returns whether anything did. When the library itself cannot
    /// be read, what is known stays, so an unplugged drive does not look like deleted notes.
    pub fn refresh(&mut self) -> io::Result<bool> {
        let mut known: HashMap<PathBuf, Note> = self.notes.iter().map(|n| (n.path.clone(), n.clone())).collect();
        let (mut notes, mut folders, mut unreadable) = (Vec::new(), Vec::new(), Vec::new());
        let mut unread = Vec::new();
        for deleted in [false, true] {
            let base = if deleted { self.trash_root() } else { self.root.clone() };
            if deleted && !fs::symlink_metadata(&base).is_ok_and(|m| m.is_dir()) {
                continue;
            }
            let mut pending = vec![base.clone()];
            while let Some(dir) = pending.pop() {
                let entries = match fs::read_dir(&dir) {
                    Ok(entries) => entries,
                    Err(e) if dir == self.root => return Err(e),
                    Err(_) => {
                        unreadable.push(dir);
                        continue;
                    }
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    // `file_type` does not follow links, so a linked file or folder is skipped.
                    let Ok(kind) = entry.file_type() else { continue };
                    if entry.file_name().to_string_lossy().starts_with('.') {
                        continue;
                    }
                    if kind.is_dir() {
                        if !deleted {
                            folders.push(relative(&path, &base));
                        }
                        pending.push(path);
                    } else if kind.is_file() && is_note(&path) {
                        let Ok(meta) = entry.metadata() else { continue };
                        let modified = meta.modified().unwrap_or(UNIX_EPOCH);
                        match known.remove(&path) {
                            Some(n) if n.modified == modified && n.size == meta.len() && !n.unsaved => notes.push(n),
                            _ => unread.push((path, modified, meta.len())),
                        }
                    }
                }
            }
        }
        for read in self.read(&unread) {
            match read {
                Ok(note) => notes.push(note),
                Err(path) => unreadable.push(path),
            }
        }
        notes.extend(known.into_values().filter(|n| n.unsaved));
        folders.sort_by_key(|f| (f.to_lowercase(), f.clone()));
        unreadable.sort();
        let pins = self.read_pins().unwrap_or_else(|_| {
            unreadable.push(self.own(PINS));
            BTreeSet::new()
        });
        let plan = self.read_plan().unwrap_or_else(|_| {
            unreadable.push(self.own(PLAN));
            Vec::new()
        });
        let before = std::mem::replace(&mut self.notes, notes);
        self.sort();
        let changed = before != self.notes || folders != self.folders || unreadable != self.unreadable || pins != self.pins || plan != self.plan;
        (self.folders, self.unreadable, self.pins, self.plan) = (folders, unreadable, pins, plan);
        Ok(std::mem::take(&mut self.news) || changed)
    }

    /// Reads note files. Gives back the path of each that
    /// cannot be read.
    fn read(&self, files: &[(PathBuf, SystemTime, u64)]) -> Vec<Result<Note, PathBuf>> {
        let read = |(path, modified, size): &(PathBuf, SystemTime, u64)| match fs::read_to_string(path) {
            Ok(text) => Ok(self.note(path.clone(), &text, *modified, *size)),
            Err(_) => Err(path.clone()),
        };
        spread(files, read)
    }

    fn note(&self, path: PathBuf, text: &str, modified: SystemTime, size: u64) -> Note {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let trash = self.trash_root();
        let deleted = path.starts_with(&trash);
        let folder = path.parent().map(|p| relative(p, if deleted { &trash } else { &self.root })).unwrap_or_default();
        let s = md::summary(text, &stem);
        let time = |task: &md::Todo| due::due(&task.label).and_then(|due| Some(due.day.to_datetime(due.time?)));
        let times = s.todo.iter().enumerate().filter_map(|(i, task)| Some((time(task)?, i))).collect();
        Note { path, folder, title: s.title, preview: s.preview, tags: s.tags, todo: s.todo, times, modified, deleted, unsaved: false, size }
    }

    fn sort(&mut self) {
        self.notes.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
    }

    pub fn find(&self, path: &Path) -> Option<&Note> {
        self.notes.iter().find(|n| n.path == path)
    }

    /// The path of what is called `name` in the library, `/`-separated, with this system's slashes.
    pub fn at(&self, name: &str) -> PathBuf {
        let mut path = self.root.clone();
        path.extend(name.split('/').filter(|part| !part.is_empty()));
        path
    }

    /// A note's name within the library, `/`-separated.
    pub fn key(&self, path: &Path) -> String {
        relative(path, &self.root)
    }

    /// Records the text of a note that is on disk, adding the note when it is new.
    fn record(&mut self, path: &Path, text: &str) {
        let meta = fs::metadata(path).ok();
        let modified = meta.as_ref().and_then(|m| m.modified().ok()).unwrap_or_else(SystemTime::now);
        let note = self.note(path.to_owned(), text, modified, meta.map_or(0, |m| m.len()));
        match self.notes.iter_mut().find(|n| n.path == path) {
            Some(slot) => {
                let old = std::mem::replace(slot, note.clone());
                self.reword(&self.key(path), &old.todo, &note.todo);
            }
            None => self.notes.push(note),
        }
        self.sort();
    }

    /// Fails when `folder` is missing or leads outside the library through a link.
    fn check_folder(&self, folder: &Path) -> io::Result<()> {
        if real(folder)?.starts_with(&self.root) { Ok(()) } else { Err(invalid("that folder is outside the library")) }
    }

    /// Creates `folder` and those above it, never through a link out of the library.
    fn make_folder(&self, folder: &Path) -> io::Result<()> {
        if !self.root.is_dir() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "the notes folder is not there"));
        }
        if let Some(there) = folder.ancestors().find(|d| d.symlink_metadata().is_ok()) {
            self.check_folder(there)?;
        }
        fs::create_dir_all(folder)
    }

    /// Keeps a picture in the library and returns its name there.
    pub fn keep_image(&self, bytes: &[u8], kind: &str) -> io::Result<String> {
        let (name, folder) = (images::name_of(bytes, kind), self.own("images"));
        self.make_folder(&folder)?;
        let path = folder.join(&name);
        if !path.is_file() {
            atomic_write(&path, bytes)?;
        }
        Ok(name)
    }

    /// Lists an empty note in `folder`. It reaches the disk with its first text.
    pub fn create(&mut self, folder: &str) -> io::Result<File> {
        self.create_called(folder, "New Note")
    }

    /// The same for a note whose file is to be called `name`. One called after a day stays so.
    pub fn create_called(&mut self, folder: &str, name: &str) -> io::Result<File> {
        let dir = self.at(folder);
        self.check_folder(&dir)?;
        let path = unique(dir.join(format!("{name}.md")));
        let mut note = self.note(path.clone(), "", SystemTime::now(), 0);
        note.unsaved = true;
        self.notes.retain(|n| n.path != path);
        self.notes.push(note);
        self.sort();
        Ok(File::fresh(path))
    }

    /// Takes a note that never got any text off the list.
    pub fn discard(&mut self, file: &File) {
        if file.is_fresh() {
            self.notes.retain(|n| !(n.unsaved && n.path == file.path));
        }
    }

    /// Writes a note, first keeping the version it replaces. A new note is named after its title.
    pub fn save(&mut self, file: &mut File, text: &str) -> io::Result<Saved> {
        let (old, fresh) = (file.path.clone(), file.is_fresh());
        if fresh {
            if !text.trim().is_empty() {
                // Its folder may be gone since.
                self.make_folder(file.path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
            }
            let of_day = file.path.file_stem().is_some_and(|stem| stem.to_string_lossy().parse::<Date>().is_ok());
            if !of_day {
                file.path = file.path.with_file_name(file_name(&md::summary(text, "").title));
            }
        }
        let saved = file.save(text, |path| self.keep_version(path));
        if !matches!(saved, Ok(Saved::Written | Saved::Copy(_))) {
            file.path = old;
            return saved;
        }
        if fresh {
            self.notes.retain(|n| n.path != old);
        }
        self.record(&file.path.clone(), text);
        saved
    }

    /// Compares the tasks a file holds, before it is written, with those known. Others are news to
    /// the next `refresh`, which would find the file as it was written here.
    fn see(&mut self, note: &Path, text: &str) {
        let known = self.find(note).map(|n| n.todo.iter().map(|t| t.label.clone()).collect::<Vec<_>>());
        let now = || md::summary(text, "").todo.into_iter().map(|t| t.label).collect::<Vec<_>>();
        self.news |= known.is_some_and(|known| known != now());
    }

    /// Ticks or unticks a task of a note that is not open. Returns false when the task is gone.
    pub fn tick(&mut self, note: &Path, task: &md::Todo, done: bool) -> io::Result<bool> {
        let mut file = File::open(note)?;
        let mut text = file.text();
        let Some(change) = md::tick(&text, task, done) else { return Ok(false) };
        self.see(note, &text);
        text.replace_range(change.range, &change.text);
        self.save(&mut file, &text).map(|_| true)
    }

    /// Writes `day` where a task of a note that is not open has its day. Returns the task as it is
    /// now and what was written there, or `None` when the task or its day is not found.
    pub fn redate(&mut self, note: &Path, task: &md::Todo, day: &str) -> io::Result<Option<(md::Todo, String)>> {
        let mut file = File::open(note)?;
        let mut text = file.text();
        let Some(change) = md::redate(&text, task, day) else { return Ok(None) };
        self.see(note, &text);
        let (at, old) = (change.range.start, text[change.range.clone()].to_owned());
        text.replace_range(change.range, &change.text);
        let task = md::summary(&text, "").todo.into_iter().rfind(|t| t.at <= at);
        self.save(&mut file, &text)?;
        Ok(task.map(|task| (task, old)))
    }

    fn history(&self, note: &Path) -> PathBuf {
        self.at(".penguin/history").join(id(note.strip_prefix(&self.root).unwrap_or(note)))
    }

    /// Earlier versions of a note, newest first.
    pub fn versions(&self, note: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = fs::read_dir(self.history(note))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "txt"))
            .collect();
        found.sort();
        found.reverse();
        found
    }

    /// Saving replaces a note's file, so the old file is kept by linking to it, not by copying.
    /// A version that cannot be kept must not stop the user's text from being saved.
    fn keep_version(&mut self, note: &Path) {
        if self.kept.get(note).is_some_and(|at| at.elapsed() < VERSION_EVERY) {
            return;
        }
        let (dir, now) = (self.history(note), SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default());
        let version = dir.join(format!("{}.txt", now.as_nanos()));
        let old = self.versions(note);
        let kept = self.make_folder(&dir).and_then(|()| fs::hard_link(note, &version).or_else(|_| atomic_write(&version, &fs::read_to_string(note)?)));
        if kept.is_ok() {
            self.kept.insert(note.to_owned(), Instant::now());
            for extra in old.iter().skip(VERSIONS - 1) {
                let _ = fs::remove_file(extra);
            }
        }
    }

    /// One of the app's own files.
    fn own(&self, name: &str) -> PathBuf {
        self.root.join(".penguin").join(name)
    }

    /// The JSON list in one of the app's own files, empty when there is none.
    fn read_list(&self, name: &str) -> io::Result<String> {
        fs::read_to_string(self.own(name)).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok("[]".into()) } else { Err(e) })
    }

    fn write_list(&self, name: &str, list: &str) -> io::Result<()> {
        fs::create_dir_all(self.root.join(".penguin"))?;
        atomic_write(&self.own(name), list)
    }

    fn read_pins(&self) -> io::Result<BTreeSet<String>> {
        Ok(serde_json::from_str(&self.read_list(PINS)?)?)
    }

    fn read_plan(&self) -> io::Result<Vec<Planned>> {
        Ok(serde_json::from_str(&self.read_list(PLAN)?)?)
    }

    /// The tasks chosen for today.
    pub fn plan(&self) -> &[Planned] {
        &self.plan
    }

    pub fn set_plan(&mut self, plan: Vec<Planned>) -> io::Result<()> {
        if plan != self.plan {
            // A damaged file is not replaced.
            self.read_plan()?;
            self.write_list(PLAN, &serde_json::to_string(&plan)?)?;
            self.plan = plan;
        }
        Ok(())
    }

    /// Keeps tasks of the note `key` chosen when their words are edited. The one in the same place
    /// is the same task while there are as many as before, and else a new one with much the same words.
    fn reword(&mut self, key: &str, old: &[md::Todo], new: &[md::Todo]) {
        if self.plan.is_empty() {
            return;
        }
        let gone = |label: &str| !new.iter().any(|t| t.label == label);
        let mut added: Vec<&str> = new.iter().map(|t| t.label.as_str()).filter(|l| !old.iter().any(|t| t.label == *l)).collect();
        let mut plan = self.plan.clone();
        for (i, was) in old.iter().enumerate().filter(|(_, was)| gone(&was.label)) {
            let Some(task) = plan.iter_mut().find(|t| t.0 == key && t.1 == was.label) else { continue };
            if old.len() == new.len() {
                task.1 = new[i].label.clone();
            } else if let Some(at) = added.iter().position(|l| is_alike(&was.label, l)) {
                task.1 = added.swap_remove(at).to_owned();
            }
        }
        // The note is safe either way; only the choice is lost if this fails.
        let _ = self.set_plan(plan);
    }

    /// Adds a task to the note named `day`, which is made if there is none.
    pub fn add_task(&mut self, day: &str, words: &str) -> io::Result<(PathBuf, md::Todo)> {
        let path = self.root.join(format!("{day}.md"));
        let mut file = if path.symlink_metadata().is_ok() { File::open(&path)? } else { File::fresh(path) };
        let mut text = if file.is_fresh() { format!("{day}\n\n") } else { file.text() };
        self.see(&file.path, &text);
        text += md::gap(&text, true);
        let at = text.len();
        text += &format!("- [ ] {words}\n");
        let task = md::summary(&text, "").todo.pop().filter(|t| t.at == at);
        let task = task.ok_or_else(|| invalid("today's note ends in code that is not closed"))?;
        self.save(&mut file, &text)?;
        Ok((file.path, task))
    }

    /// Whether a note is the version kept beside one that was changed elsewhere at the same time,
    /// while both are there.
    pub fn is_local_copy(&self, note: &Path) -> bool {
        let stem = note.file_stem().unwrap_or_default().to_string_lossy();
        let Some((name, rest)) = stem.rsplit_once(LOCAL_COPY) else { return false };
        let numbered = rest.is_empty() || rest.strip_prefix(' ').is_some_and(|n| n.parse::<u32>().is_ok());
        numbered && self.find(&note.with_file_name(format!("{name}.md"))).is_some()
    }

    pub fn is_pinned(&self, path: &Path) -> bool {
        !self.pins.is_empty() && self.pins.contains(&self.key(path))
    }

    pub fn pin(&mut self, path: &Path, on: bool) -> io::Result<()> {
        // Read again: another window may have pinned something. A damaged file is not replaced.
        let mut pins = self.read_pins()?;
        let key = self.key(path);
        if if on { pins.insert(key) } else { pins.remove(&key) } {
            self.write_list(PINS, &serde_json::to_string(&pins)?)?;
        }
        self.pins = pins;
        Ok(())
    }

    /// Moves a note's file, with its history, pin and image links. Returns where it went.
    fn relocate(&mut self, note: &Path, to: &Path) -> io::Result<PathBuf> {
        let folder = to.parent().ok_or(io::ErrorKind::InvalidInput)?;
        self.make_folder(folder)?;
        if !fs::symlink_metadata(note)?.is_file() {
            return Err(invalid("this note is no longer a file"));
        }
        let text = fs::read_to_string(note)?;
        let target = unique(to.to_owned());
        let moved = if note.parent() == Some(folder) { text.clone() } else { images::rebase(&text, &self.root, folder) };
        if moved == text {
            fs::rename(note, &target)?;
        } else {
            atomic_write(&target, &moved)?;
            if let Err(e) = fs::remove_file(note) {
                let _ = fs::remove_file(&target);
                return Err(e);
            }
        }
        let (old, new) = (self.history(note), self.history(&target));
        if !new.exists() {
            let _ = fs::rename(old, new);
        }
        if let Some(at) = self.kept.remove(note) {
            self.kept.insert(target.clone(), at);
        }
        if self.is_pinned(note) {
            // The note has moved either way; a pin that cannot be written is only a lost pin.
            let _ = self.pin(note, false);
            if !target.starts_with(self.trash_root()) {
                let _ = self.pin(&target, true);
            }
        }
        let (old, new) = (self.key(note), self.key(&target));
        if self.plan.iter().any(|t| t.0 == old) {
            let mut plan = self.plan.clone();
            plan.iter_mut().filter(|t| t.0 == old).for_each(|t| t.0 = new.clone());
            let _ = self.set_plan(plan);
        }
        self.notes.retain(|n| n.path != note);
        self.record(&target, &to_editor(&moved));
        Ok(target)
    }

    /// Gives a note's file another name in the same folder.
    pub fn rename(&mut self, note: &Path, name: &str) -> io::Result<PathBuf> {
        self.relocate(note, &note.with_file_name(name))
    }

    /// Moves a note to the Trash.
    pub fn trash(&mut self, note: &Path) -> io::Result<PathBuf> {
        let inside = note.strip_prefix(&self.root).map_err(|_| invalid("not a note of this library"))?;
        if note.starts_with(self.trash_root()) {
            return Err(invalid("this note is already deleted"));
        }
        self.relocate(note, &self.trash_root().join(inside))
    }

    /// Moves a deleted note back to the folder it came from.
    pub fn restore(&mut self, note: &Path) -> io::Result<PathBuf> {
        let inside = note.strip_prefix(self.trash_root()).map_err(|_| invalid("this note is not deleted"))?;
        self.restore_to(note, &self.root.join(inside))
    }

    /// Moves a deleted note back to where it was. In the Trash it may have got another name.
    pub fn restore_to(&mut self, note: &Path, to: &Path) -> io::Result<PathBuf> {
        let trash = self.trash_root();
        let inside = to.strip_prefix(&self.root).map_err(|_| invalid("not a note of this library"))?;
        if !note.starts_with(&trash) {
            return Err(invalid("this note is not deleted"));
        }
        let restored = self.relocate(note, to)?;
        self.remove_empty(note.parent(), &trash);
        self.list_folders(inside.parent());
        Ok(restored)
    }

    /// `folder` with the part of it that is there written as it is there: "work/New" is in "Work".
    pub fn spelled(&self, folder: &str) -> String {
        let ends = folder.char_indices().rev().filter(|(_, c)| *c == '/').map(|(at, _)| at);
        for end in std::iter::once(folder.len()).chain(ends) {
            let (part, rest) = folder.split_at(end);
            if self.folders.iter().any(|f| f == part) {
                break;
            }
            if let Some(there) = self.folders.iter().find(|f| f.to_lowercase() == part.to_lowercase()) {
                return format!("{there}{rest}");
            }
        }
        folder.to_owned()
    }

    /// Adds `folder` and those above it to the list of folders.
    fn list_folders(&mut self, folder: Option<&Path>) {
        for dir in folder.into_iter().flat_map(Path::ancestors).filter(|d| !d.as_os_str().is_empty()) {
            let name = slashes(dir);
            if !self.folders.contains(&name) {
                self.folders.push(name);
            }
        }
        self.folders.sort_by_key(|f| (f.to_lowercase(), f.clone()));
    }

    /// Moves a note to `folder`, made if it is not there; empty is the library's top.
    pub fn move_to(&mut self, note: &Path, folder: &str) -> io::Result<PathBuf> {
        if !folder.is_empty() && folder_name(folder).as_deref() != Some(folder) {
            return Err(invalid("a folder cannot have that name"));
        }
        let to = self.at(folder).join(note.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        if to == note {
            return Ok(to);
        }
        let moved = self.relocate(note, &to)?;
        self.list_folders(Some(Path::new(folder)));
        Ok(moved)
    }

    /// Whether `inner` is `folder` or somewhere in it.
    pub fn is_within(inner: &str, folder: &str) -> bool {
        inner.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// Makes an empty folder. Fails when there is one of that name, whatever its capitals.
    pub fn create_folder(&mut self, folder: &str) -> io::Result<()> {
        self.check_new(folder, None)?;
        self.make_folder(&self.at(folder))?;
        self.list_folders(Some(Path::new(folder)));
        Ok(())
    }

    fn check_new(&self, folder: &str, old: Option<&str>) -> io::Result<()> {
        if folder_name(folder).as_deref() != Some(folder) {
            return Err(invalid("a folder cannot have that name"));
        }
        let taken = self.folders.iter().any(|f| Some(f.as_str()) != old && f.to_lowercase() == folder.to_lowercase());
        // It may be a file, or a folder not listed.
        if taken || (old != Some(folder) && self.at(folder).symlink_metadata().is_ok() && old.is_none_or(|o| o.to_lowercase() != folder.to_lowercase())) {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "there is already one of that name"));
        }
        Ok(())
    }

    /// Gives a folder another name in the same place, with everything in it. Returns its new path,
    /// and where each of its notes was and is.
    pub fn rename_folder(&mut self, folder: &str, name: &str) -> io::Result<(String, Vec<(PathBuf, PathBuf)>)> {
        let above = folder.rsplit_once('/').map(|(above, _)| above);
        if name.contains('/') {
            return Err(invalid("a folder cannot have that name"));
        }
        let new = above.map_or(name.to_owned(), |above| format!("{above}/{name}"));
        self.check_new(&new, Some(folder))?;
        if new == folder {
            return Ok((new, Vec::new()));
        }
        let (from, to) = (self.at(folder), self.at(&new));
        self.check_folder(&from)?;
        fs::rename(&from, &to)?;
        // The folder has moved whatever happens to what is kept about its notes.
        let inside = |path: &Path| path.strip_prefix(&from).ok().map(|rest| to.join(rest));
        let moved: Vec<(PathBuf, PathBuf)> = self.notes.iter().filter_map(|n| Some((n.path.clone(), inside(&n.path)?))).collect();
        for (old, new) in &moved {
            let _ = fs::rename(self.history(old), self.history(new));
            if let Some(at) = self.kept.remove(old) {
                self.kept.insert(new.clone(), at);
            }
        }
        let keys: HashMap<String, String> = moved.iter().map(|(old, new)| (self.key(old), self.key(new))).collect();
        if let Ok(pins) = self.read_pins()
            && pins.iter().any(|p| keys.contains_key(p))
        {
            let pins: BTreeSet<String> = pins.into_iter().map(|p| keys.get(&p).cloned().unwrap_or(p)).collect();
            let _ = serde_json::to_string(&pins).map_err(io::Error::from).and_then(|list| self.write_list(PINS, &list));
        }
        let plan: Vec<Planned> = self.plan.iter().cloned().map(|(key, words)| (keys.get(&key).cloned().unwrap_or(key), words)).collect();
        let _ = self.set_plan(plan);
        self.refresh()?;
        Ok((new, moved))
    }

    /// Moves the notes of a folder to the Trash and removes it. Returns where each was and went, and
    /// whether the folder is gone: one that holds other files stays.
    pub fn delete_folder(&mut self, folder: &str) -> io::Result<(Vec<(PathBuf, PathBuf)>, bool)> {
        if folder_name(folder).as_deref() != Some(folder) {
            return Err(invalid("not a folder of this library"));
        }
        let dir = self.at(folder);
        self.check_folder(&dir)?;
        let notes: Vec<PathBuf> =
            self.notes.iter().filter(|n| !n.deleted && !n.unsaved && Self::is_within(&n.folder, folder)).map(|n| n.path.clone()).collect();
        let trashed = notes.iter().map(|path| Ok((path.clone(), self.trash(path)?))).collect::<io::Result<Vec<_>>>();
        if trashed.is_ok() {
            // The deepest first. Only empty ones can be removed.
            let mut inside: Vec<&String> = self.folders.iter().filter(|f| Self::is_within(f, folder)).collect();
            inside.sort_by_key(|f| std::cmp::Reverse(f.len()));
            for f in inside {
                let _ = fs::remove_dir(self.at(f));
            }
        }
        self.refresh()?;
        Ok((trashed?, !dir.exists()))
    }

    /// Writes a copy of a note beside it.
    pub fn duplicate(&mut self, note: &Path) -> io::Result<PathBuf> {
        let raw = fs::read_to_string(note)?;
        let copy = unique(note.to_owned());
        atomic_write(&copy, &raw)?;
        self.record(&copy, &to_editor(&raw));
        Ok(copy)
    }

    /// Deletes a note in the Trash from the disk, with its earlier versions.
    pub fn purge(&mut self, note: &Path) -> io::Result<()> {
        let trash = self.trash_root();
        if !note.starts_with(&trash) || note.components().any(|c| c == Component::ParentDir) {
            return Err(invalid("only deleted notes can be removed for good"));
        }
        fs::remove_file(note).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })?;
        for version in self.versions(note) {
            let _ = fs::remove_file(version);
        }
        let _ = fs::remove_dir(self.history(note));
        self.remove_empty(note.parent(), &trash);
        self.notes.retain(|n| n.path != note);
        Ok(())
    }

    pub fn empty_trash(&mut self) -> io::Result<()> {
        let deleted: Vec<PathBuf> = self.notes.iter().filter(|n| n.deleted).map(|n| n.path.clone()).collect();
        deleted.iter().try_for_each(|path| self.purge(path))
    }

    /// Removes `dir` and the folders above it, up to `top`, while they are empty.
    fn remove_empty(&self, dir: Option<&Path>, top: &Path) {
        let mut dir = dir;
        while let Some(d) = dir.filter(|d| *d != top && d.starts_with(top)) {
            if fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
    }

    pub fn tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = self.notes.iter().filter(|n| !n.deleted).flat_map(|n| n.tags.iter().cloned()).collect();
        tags.sort();
        tags.dedup();
        tags
    }

    /// The notes holding every word of `query` in their name or text, in any order and case.
    pub fn search<'a>(&'a self, query: &str) -> Vec<Found<'a>> {
        let words = find::words(query);
        let found = |n: &'a Note| {
            let text = if n.unsaved { String::new() } else { fs::read_to_string(&n.path).unwrap_or_default() };
            let small = md::searched(&text);
            let name = format!("{}\n{}", n.title, n.path.file_stem().unwrap_or_default().to_string_lossy()).to_lowercase();
            let holds = words.iter().all(|w| find::holds(&small, w) || find::holds(&name, w));
            holds.then(|| Found { note: n, line: found_line(&text, &small, &words) })
        };
        spread(&self.notes, found).into_iter().flatten().collect()
    }
}

/// What `work` makes of each file, in their order. Many are shared out among threads.
fn spread<'a, T: Sync, R: Send>(files: &'a [T], work: impl Fn(&'a T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(files.len() / FEW);
    if threads < 2 {
        return files.iter().map(work).collect();
    }
    let work = &work;
    std::thread::scope(|scope| {
        let parts: Vec<_> = files.chunks(files.len().div_ceil(threads)).map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<R>>())).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

fn slashes(path: &Path) -> String {
    path.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

fn relative(path: &Path, base: &Path) -> String {
    slashes(path.strip_prefix(base).unwrap_or(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::link;

    struct Temp(PathBuf);

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn library(name: &str, files: &[(&str, &str)]) -> (Temp, Library) {
        let root = std::env::temp_dir().join(format!("penguin-lib-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for (path, text) in files {
            fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            fs::write(root.join(path), text).unwrap();
        }
        let lib = Library::open(&root).unwrap();
        (Temp(root), lib)
    }

    fn read(root: &Temp, path: &str) -> String {
        fs::read_to_string(root.0.join(path)).unwrap()
    }

    #[test]
    fn a_path_has_one_history_however_it_is_written() {
        let (_root, lib) = library("one-history", &[("Work/In/a.md", "a")]);
        assert_eq!(lib.at("Work/In/a.md"), lib.notes[0].path);
        assert_eq!(id(Path::new("Work/In/a.md")), id(&["Work", "In", "a.md"].iter().collect::<PathBuf>()));
        assert_eq!((lib.at(""), id(Path::new("Work//a.md"))), (lib.root.clone(), id(Path::new("Work/a.md"))));
    }

    #[test]
    fn a_renamed_folder_keeps_what_is_known_about_its_notes() {
        let (root, mut lib) = library("rename-folder", &[("Work/a.md", "a\n\n- [ ] call"), ("Work/In/b.md", "b"), ("Works/c.md", "c"), ("Work/pic.png", "x")]);
        let old = lib.root.join("Work/a.md");
        let mut file = File::open(&old).unwrap();
        lib.save(&mut file, "a\n\n- [ ] call\nmore").unwrap();
        lib.pin(&old, true).unwrap();
        lib.set_plan(vec![("Work/a.md".into(), "call".into())]).unwrap();
        let (name, moved) = lib.rename_folder("Work", "Job").unwrap();
        let new = lib.root.join("Job/a.md");
        assert_eq!((name.as_str(), moved.len()), ("Job", 2));
        assert_eq!(lib.folders, ["Job", "Job/In", "Works"]);
        assert!(lib.is_pinned(&new) && lib.versions(&new).len() == 1);
        assert_eq!(lib.plan(), [("Job/a.md".to_owned(), "call".to_owned())]);
        assert!(root.0.join("Job/pic.png").is_file() && !root.0.join("Work").exists());
        assert_eq!(lib.rename_folder("Job/In", "Out").unwrap().0, "Job/Out");
    }

    #[test]
    fn a_folder_never_takes_the_name_of_another() {
        let (_root, mut lib) = library("folder-names", &[("Work/a.md", "a"), ("Home/b.md", "b")]);
        assert!(lib.rename_folder("Work", "home").is_err() && lib.create_folder("work").is_err());
        assert!(lib.create_folder("../out").is_err() && lib.create_folder(".penguin/x").is_err() && lib.rename_folder("Work", "a/b").is_err());
        assert_eq!(lib.rename_folder("Work", "WORK").unwrap().0, "WORK");
        lib.create_folder("Home/New").unwrap();
        assert_eq!(lib.folders, ["Home", "Home/New", "WORK"]);
    }

    #[test]
    fn a_deleted_folder_can_be_put_back_and_other_files_are_never_removed() {
        let (root, mut lib) = library("delete-folder", &[("Work/a.md", "a"), ("Work/In/b.md", "b"), ("Files/c.md", "c"), ("Files/pic.png", "x")]);
        let (trashed, gone) = lib.delete_folder("Work").unwrap();
        assert!(gone && trashed.len() == 2 && lib.folders == ["Files"]);
        for note in trashed {
            lib.restore(&note.1).unwrap();
        }
        assert_eq!((read(&root, "Work/a.md").as_str(), read(&root, "Work/In/b.md").as_str()), ("a", "b"));
        let (_, gone) = lib.delete_folder("Files").unwrap();
        assert!(!gone && root.0.join("Files/pic.png").is_file());
    }

    #[test]
    fn hidden_linked_and_unreadable_files_are_left_out() {
        let (root, _) =
            library("scan", &[(".penguin/trash/Old/gone.md", "gone"), ("Work/Trips/Lisbon.md", "# Lisbon\n#travel\n- [ ] maps"), ("image.png", "x")]);
        fs::write(root.0.join("bad.md"), [0xff, 0xfe, 0x00]).unwrap();
        link(&root.0.join("Work"), &root.0.join("Loop"));
        let lib = Library::open(&root.0).unwrap();
        let live: Vec<&Note> = lib.notes.iter().filter(|n| !n.deleted).collect();
        assert_eq!(live.len(), 1);
        assert_eq!((live[0].folder.as_str(), live[0].todo.len()), ("Work/Trips", 1));
        assert_eq!(lib.notes.iter().find(|n| n.deleted).unwrap().folder, "Old");
        assert_eq!(lib.folders, ["Work", "Work/Trips"]);
        assert_eq!(lib.unreadable.len(), 1);
        assert_eq!(lib.search("MAPS").len(), 1);
    }

    #[test]
    fn histories_stay_where_they_were_kept() {
        // The name comes from the path with the system's own slashes.
        let name = if cfg!(windows) { "e965a316c30aa2b2eee693fd" } else { "79d845e156c530f11ae813e8" };
        assert_eq!(id(Path::new("Work/Trip.md")), name);
    }

    #[test]
    fn a_new_note_takes_its_titles_name_and_never_another_notes_file() {
        let (root, mut lib) = library("new", &[("Work/Plan.md", "old")]);
        let mut file = lib.create("Work").unwrap();
        assert_eq!(lib.save(&mut file, "").unwrap(), Saved::Unchanged);
        assert_eq!(fs::read_dir(root.0.join("Work")).unwrap().count(), 1);
        assert_eq!(lib.save(&mut file, "# Plan\nnew").unwrap(), Saved::Written);
        assert_eq!((read(&root, "Work/Plan.md").as_str(), read(&root, "Work/Plan 2.md").as_str()), ("old", "# Plan\nnew"));
        assert_eq!(lib.notes.len(), 2);
        assert!(lib.notes.iter().all(|n| !n.unsaved));
    }

    #[test]
    fn a_new_note_left_empty_leaves_nothing_behind() {
        let (root, mut lib) = library("empty", &[]);
        let file = lib.create("").unwrap();
        assert_eq!(lib.notes.len(), 1);
        lib.refresh().unwrap();
        assert_eq!(lib.notes.len(), 1);
        lib.discard(&file);
        assert_eq!((lib.notes.len(), fs::read_dir(&root.0).unwrap().count()), (0, 0));
    }

    #[test]
    fn file_names_are_safe() {
        for (title, name) in [
            ("a/b", "a-b.md"),
            (" ..hidden. ", "hidden.md"),
            ("notes.MD", "notes.md"),
            ("", "New Note.md"),
            ("...", "New Note.md"),
            (&"é".repeat(80), &format!("{}.md", "é".repeat(55))),
        ] {
            assert_eq!(file_name(title), name);
        }
    }

    #[test]
    fn names_windows_cannot_have_are_changed_there_and_kept_elsewhere() {
        for (title, there) in [("Why? a:b", "Why- a-b.md"), ("con", "_con.md"), ("COM1.x", "_COM1.x.md"), ("Console", "Console.md"), ("é", "é.md")] {
            assert_eq!((name_on(title, true), name_on(title, false)), (there.into(), format!("{title}.md")));
        }
        for bad in ["C:", "a\\b", "..", "nul", "Work ", "lpt9.txt"] {
            assert!(windows_refuses(bad), "{bad}");
        }
        assert!(!windows_refuses("Work 2026"));
    }

    #[test]
    fn the_version_before_an_edit_is_kept_once_a_minute() {
        let (_root, mut lib) = library("history", &[("a.md", "one\r\n")]);
        let path = lib.root.join("a.md");
        let mut file = File::open(&path).unwrap();
        lib.save(&mut file, "two\n").unwrap();
        lib.save(&mut file, "three\n").unwrap();
        let versions = lib.versions(&path);
        assert_eq!(versions.len(), 1);
        assert_eq!(fs::read_to_string(&versions[0]).unwrap(), "one\r\n");
        lib.kept.clear();
        lib.save(&mut file, "four\n").unwrap();
        assert_eq!(fs::read_to_string(&lib.versions(&path)[0]).unwrap(), "three\r\n");
    }

    #[test]
    fn fifty_versions_are_kept() {
        let (_root, mut lib) = library("fifty", &[("a.md", "0")]);
        let path = lib.root.join("a.md");
        let mut file = File::open(&path).unwrap();
        for i in 1..=60 {
            lib.kept.clear();
            lib.save(&mut file, &i.to_string()).unwrap();
        }
        let versions = lib.versions(&path);
        assert_eq!(versions.len(), 50);
        assert_eq!(fs::read_to_string(&versions[0]).unwrap(), "59");
    }

    #[test]
    fn a_deleted_note_comes_back_whole() {
        let name = format!("{}.png", "a1".repeat(32));
        let text = format!("# Trip\n![Image](../.penguin/images/{name})\n");
        let (root, mut lib) = library("trash", &[("Work/Trip.md", &text)]);
        let path = lib.root.join("Work/Trip.md");
        let mut file = File::open(&path).unwrap();
        lib.save(&mut file, &format!("{text}more")).unwrap();
        lib.pin(&path, true).unwrap();
        let gone = lib.trash(&path).unwrap();
        assert_eq!(gone, lib.root.join(".penguin/trash/Work/Trip.md"));
        assert!(!path.exists() && !lib.is_pinned(&gone) && lib.find(&gone).unwrap().deleted);
        // The folder can go too before the note is wanted again.
        fs::remove_dir(root.0.join("Work")).unwrap();
        lib.refresh().unwrap();
        assert!(lib.folders.is_empty());
        assert_eq!(lib.restore(&gone).unwrap(), path);
        assert_eq!(read(&root, "Work/Trip.md"), format!("{text}more"));
        assert_eq!((lib.versions(&path).len(), lib.folders.as_slice()), (1, ["Work".to_owned()].as_slice()));
        assert!(!root.0.join(".penguin/trash/Work").exists());
        assert!(!lib.refresh().unwrap(), "what is in memory is what is on disk");
    }

    #[test]
    fn deleting_or_restoring_never_replaces_another_note() {
        let (root, mut lib) = library("clash", &[("a.md", "new"), (".penguin/trash/a.md", "old")]);
        let gone = lib.trash(&lib.root.join("a.md")).unwrap();
        assert_eq!((read(&root, ".penguin/trash/a.md").as_str(), read(&root, ".penguin/trash/a 2.md").as_str()), ("old", "new"));
        lib.restore(&lib.root.join(".penguin/trash/a.md")).unwrap();
        lib.restore(&gone).unwrap();
        assert_eq!((read(&root, "a.md").as_str(), read(&root, "a 2.md").as_str()), ("old", "new"));
    }

    #[test]
    fn only_deleted_notes_can_be_removed_for_good() {
        let (root, mut lib) = library("purge", &[("a.md", "a"), ("Work/b.md", "b")]);
        let a = lib.root.join("a.md");
        assert!(lib.purge(&a).is_err());
        assert!(lib.purge(&lib.root.join(".penguin/trash/../../a.md")).is_err());
        let mut file = File::open(&lib.root.join("Work/b.md")).unwrap();
        lib.save(&mut file, "b2").unwrap();
        lib.trash(&file.path).unwrap();
        lib.empty_trash().unwrap();
        assert_eq!((lib.notes.len(), read(&root, "a.md").as_str()), (1, "a"));
        assert_eq!(fs::read_dir(root.0.join(".penguin/trash")).unwrap().count(), 0);
        assert_eq!(fs::read_dir(root.0.join(".penguin/history")).unwrap().count(), 0);
    }

    #[test]
    fn a_refresh_sees_changes_and_an_unplugged_drive_deletes_nothing() {
        let (root, mut lib) = library("refresh", &[("a.md", "a"), ("b.md", "b")]);
        assert!(!lib.refresh().unwrap());
        fs::write(root.0.join("a.md"), "# Changed").unwrap();
        fs::remove_file(root.0.join("b.md")).unwrap();
        fs::write(root.0.join("c.md"), "c").unwrap();
        assert!(lib.refresh().unwrap());
        let mut titles: Vec<&str> = lib.notes.iter().map(|n| n.title.as_str()).collect();
        titles.sort();
        assert_eq!(titles, ["Changed", "c"]);
        fs::rename(&root.0, root.0.with_extension("away")).unwrap();
        assert!(lib.refresh().is_err());
        assert_eq!(lib.notes.len(), 2);
        fs::remove_dir_all(root.0.with_extension("away")).unwrap();
    }

    #[test]
    fn words_are_found_in_any_order_with_the_line_that_holds_them() {
        let long = format!("Plan\n\nintro\n{} the **red** Boots are packed", "word ".repeat(30));
        let (_root, lib) = library("words", &[("a.md", &long), ("b.md", "Boots\n\nnothing more"), ("c.md", "# Red\r\n\r\n- [ ] buy _boots_\r\n")]);
        let lines = |query: &str| {
            let mut found: Vec<(String, String)> = lib.search(query).into_iter().map(|f| (lib.key(&f.note.path), f.line)).collect();
            found.sort();
            found
        };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        let found = lines("boots RED");
        assert_eq!(found.len(), 2);
        assert!(found[0].1.starts_with('…') && found[0].1.ends_with("the red Boots are packed"), "{found:?}");
        assert_eq!(found[1], pair("c.md", "buy boots"));
        assert_eq!(lines("boots")[1], pair("b.md", ""), "only its name");
        assert!(lines("boots zebra").is_empty());
    }

    #[test]
    fn many_notes_are_all_read_and_the_unreadable_one_is_named() {
        let files: Vec<(String, String)> = (0..300).map(|i| (format!("F{}/{i}.md", i % 7), format!("Note {i}"))).collect();
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        let (root, _) = library("many", &files);
        fs::write(root.0.join("bad.md"), [0xff, 0xfe]).unwrap();
        let mut lib = Library::open(&root.0).unwrap();
        assert_eq!((lib.notes.len(), lib.unreadable.len()), (300, 1));
        assert!(lib.notes.iter().all(|n| n.title == format!("Note {}", n.path.file_stem().unwrap().to_string_lossy())));
        assert!(!lib.refresh().unwrap());
    }

    #[test]
    fn a_moved_note_keeps_its_pin_and_history_and_replaces_nothing() {
        let (root, mut lib) = library("move", &[("a.md", "one"), ("Work/a.md", "other")]);
        let path = lib.root.join("a.md");
        let mut file = File::open(&path).unwrap();
        lib.save(&mut file, "two").unwrap();
        lib.pin(&path, true).unwrap();
        let there = lib.move_to(&path, "Work").unwrap();
        assert_eq!((lib.key(&there).as_str(), read(&root, "Work/a.md").as_str()), ("Work/a 2.md", "other"));
        assert_eq!((lib.move_to(&there, "Work").unwrap(), lib.versions(&there).len(), lib.is_pinned(&there)), (there.clone(), 1, true));
        let there = lib.move_to(&there, "New/Deep").unwrap();
        assert_eq!(lib.folders, ["New", "New/Deep", "Work"]);
        let top = lib.move_to(&there, "").unwrap();
        assert_eq!(lib.key(&top), "a 2.md");
        assert!(!lib.refresh().unwrap(), "what is in memory is what is on disk");
    }

    #[test]
    fn a_folder_name_never_leads_out_of_the_library_or_hides_notes() {
        assert_eq!(folder_name(" Work / Trips/ ").as_deref(), Some("Work/Trips"));
        for bad in ["", " / ", "..", "Work/../..", ".hidden/x", "a\nb"] {
            assert_eq!(folder_name(bad), None, "{bad}");
        }
        let (root, mut lib) = library("escape", &[("a.md", "a")]);
        let path = lib.root.join("a.md");
        for bad in ["../out", "/out", ".hidden"] {
            assert!(lib.move_to(&path, bad).is_err(), "{bad}");
        }
        assert_eq!(read(&root, "a.md"), "a");
    }

    #[test]
    fn a_local_copy_is_told_apart_while_the_other_version_is_there() {
        let files = ["a.md", "a (local copy).md", "a (local copy) 2.md", "b (local copy).md", "a (local copy) x.md", " (local copy).md"];
        let (_, lib) = library("local-copy", &files.map(|f| (f, "x")));
        let copies: Vec<&str> = files.into_iter().filter(|f| lib.is_local_copy(&lib.root.join(f))).collect();
        assert_eq!(copies, ["a (local copy).md", "a (local copy) 2.md"]);
    }

    #[test]
    fn a_copy_is_the_same_to_the_byte() {
        let (root, mut lib) = library("copy", &[("a.md", "\u{feff}one\r\ntwo\n")]);
        let copy = lib.duplicate(&lib.root.join("a.md")).unwrap();
        assert_eq!((lib.key(&copy).as_str(), read(&root, "a 2.md")), ("a 2.md", read(&root, "a.md")));
        assert!(!lib.refresh().unwrap());
    }

    #[test]
    fn a_chosen_task_stays_chosen_when_its_words_or_its_note_change() {
        let (root, mut lib) = library("plan", &[("a.md", "- [ ] one\n- [ ] two")]);
        let path = lib.root.join("a.md");
        let plan = |key: &str, words: &str| vec![(key.to_owned(), words.to_owned())];
        lib.set_plan(plan("a.md", "two")).unwrap();
        let mut file = File::open(&path).unwrap();
        lib.save(&mut file, "- [ ] one!\n- [ ] two **more**").unwrap();
        assert_eq!(lib.plan(), plan("a.md", "two more"));
        lib.save(&mut file, "- [ ] two more\n- [ ] one!").unwrap();
        assert_eq!(lib.plan(), plan("a.md", "two more"), "only its place changed");
        let there = lib.move_to(&path, "Work").unwrap();
        assert_eq!(lib.plan(), plan("Work/a.md", "two more"));
        let gone = lib.trash(&there).unwrap();
        lib.restore(&gone).unwrap();
        assert_eq!(Library::open(&root.0).unwrap().plan(), plan("Work/a.md", "two more"));
    }

    #[test]
    fn a_task_is_added_to_the_days_note_and_the_rest_is_kept_to_the_byte() {
        let (root, mut lib) = library("add-task", &[("old.md", "T\r\n- [ ] a"), ("code.md", "T\n```\nx")]);
        let (path, task) = lib.add_task("2026-12-23", "call **Bo**").unwrap();
        assert_eq!((lib.key(&path).as_str(), task.label.as_str()), ("2026-12-23.md", "call Bo"));
        lib.add_task("2026-12-23", "pay").unwrap();
        assert_eq!(read(&root, "2026-12-23.md"), "2026-12-23\n\n- [ ] call **Bo**\n- [ ] pay\n");
        lib.add_task("old", "b").unwrap();
        assert_eq!(read(&root, "old.md"), "T\r\n- [ ] a\n- [ ] b\r\n".replace("a\n", "a\r\n"));
        assert!(lib.add_task("code", "lost").is_err());
        assert_eq!(read(&root, "code.md"), "T\n```\nx", "a task no list would show is not written");
    }

    #[test]
    fn a_damaged_list_of_todays_tasks_is_not_replaced() {
        let (root, mut lib) = library("bad-plan", &[("a.md", "a"), (".penguin/today.json", "{oops")]);
        assert_eq!(lib.unreadable.len(), 1);
        assert!(lib.set_plan(vec![("a.md".into(), "x".into())]).is_err());
        assert_eq!(read(&root, ".penguin/today.json"), "{oops");
    }

    #[test]
    fn a_damaged_pins_file_is_reported_and_not_replaced() {
        let (root, mut lib) = library("pins", &[("a.md", "a"), (".penguin/pins.json", "{oops")]);
        assert_eq!(lib.unreadable.len(), 1);
        assert!(lib.pin(&lib.root.join("a.md"), true).is_err());
        assert_eq!(read(&root, ".penguin/pins.json"), "{oops");
    }

    #[test]
    fn nothing_is_written_through_a_link_out_of_the_library() {
        let (root, mut lib) = library("outside", &[("Work/a.md", "a")]);
        let outside = root.0.with_extension("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(root.0.join(".penguin")).unwrap();
        link(&outside, &root.0.join(".penguin/trash"));
        link(&outside, &root.0.join("Out"));
        assert!(lib.trash(&lib.root.join("Work/a.md")).is_err());
        assert!(lib.create("Out").is_err());
        assert_eq!((read(&root, "Work/a.md").as_str(), fs::read_dir(&outside).unwrap().count()), ("a", 0));
        fs::remove_dir_all(&outside).unwrap();
    }

    #[test]
    fn a_chosen_task_stays_chosen_when_it_is_edited_and_others_are_added() {
        let (_root, mut lib) = library("reword", &[("a.md", "- [ ] call Bo\n")]);
        let path = lib.root.join("a.md");
        let mut file = File::open(&path).unwrap();
        lib.set_plan(vec![("a.md".into(), "call Bo".into())]).unwrap();
        lib.save(&mut file, "- [ ] call Bob\n- [ ] buy milk\n").unwrap();
        assert_eq!(lib.plan(), [("a.md".to_owned(), "call Bob".to_owned())]);
        lib.save(&mut file, "- [x] call Bob\n- [ ] eggs\n- [ ] milk\n- [ ] tea\n").unwrap();
        assert!(lib.plan().iter().all(|t| t.1 == "call Bob"), "another task was never chosen");
    }

    #[test]
    fn a_note_of_a_day_keeps_its_file_name_whatever_its_title_becomes() {
        let (_root, mut lib) = library("day-name", &[]);
        let mut file = lib.create_called("", "2026-12-24").unwrap();
        lib.save(&mut file, "2026-12-24 Christmas Eve\n\nwords").unwrap();
        assert_eq!(file.path, lib.root.join("2026-12-24.md"));
    }

    #[test]
    fn a_new_note_is_saved_though_its_folder_was_removed() {
        let (root, mut lib) = library("folder-gone", &[("Work/a.md", "a")]);
        let mut file = lib.create("Work").unwrap();
        fs::remove_dir_all(lib.at("Work")).unwrap();
        lib.save(&mut file, " ").unwrap();
        assert!(!lib.at("Work").exists(), "nothing was written");
        lib.save(&mut file, "words").unwrap();
        assert_eq!(read(&root, "Work/words.md"), "words");
    }

    #[test]
    fn a_task_added_elsewhere_is_news_though_the_note_was_written_here_since() {
        let (_root, mut lib) = library("news", &[("a.md", "- [ ] one\n- [ ] two\n")]);
        let path = lib.root.join("a.md");
        let one = lib.find(&path).unwrap().todo[0].clone();
        fs::write(&path, "- [ ] one\n- [ ] two\n- [ ] three\n").unwrap();
        assert!(lib.tick(&path, &one, true).unwrap());
        assert!(lib.refresh().unwrap());
        assert!(!lib.refresh().unwrap(), "it is said once");
    }

    #[test]
    fn a_deleted_note_goes_back_to_its_own_name() {
        let (root, mut lib) = library("own-name", &[("a.md", "first")]);
        let path = lib.root.join("a.md");
        lib.trash(&path).unwrap();
        fs::write(&path, "second").unwrap();
        lib.refresh().unwrap();
        let gone = lib.trash(&path).unwrap();
        lib.restore_to(&gone, &path).unwrap();
        assert_eq!(read(&root, "a.md"), "second");
    }

    #[test]
    fn a_folder_typed_with_other_capitals_is_the_one_that_is_there() {
        let (_root, lib) = library("capitals", &[("Work/In/a.md", "a")]);
        for (typed, is) in [("work/Trips", "Work/Trips"), ("WORK/in/New", "Work/In/New"), ("Work/New", "Work/New"), ("Home/x", "Home/x"), ("work", "Work")] {
            assert_eq!(lib.spelled(typed), is);
        }
    }
}
