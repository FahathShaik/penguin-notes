//! What the app remembers between runs, in two files. Settings it does not
//! know are kept as they are.

use crate::disk::atomic_write;
use serde_json::{Map, Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const RECENT: usize = 10;
const POSITIONS: usize = 300;
/// The smallest and the largest text size, in percent.
pub const TEXT_SIZES: (i64, i64) = (70, 200);

pub struct Config {
    dir: PathBuf,
    state: Map<String, Value>,
}

/// A window's content size in points.
pub type Size = (f32, f32);

impl Config {
    pub fn load(dir: &Path) -> Config {
        let state = fs::read_to_string(dir.join("state.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
        Config { dir: dir.to_owned(), state: state.unwrap_or_default() }
    }

    pub fn save(&self) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        atomic_write(&self.dir.join("state.json"), Value::Object(self.state.clone()).to_string())
    }

    /// The library opened last.
    pub fn library(&self) -> Option<PathBuf> {
        let path = fs::read_to_string(self.dir.join("folder")).ok()?;
        let path = path.trim_end_matches(['\n', '\r']);
        (!path.trim().is_empty()).then(|| path.into())
    }

    pub fn set_library(&mut self, root: &Path) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let name = root.to_str().ok_or_else(|| io::Error::other("the folder's name is not valid text"))?;
        atomic_write(&self.dir.join("folder"), name)?;
        let mut recent = self.recent();
        recent.retain(|p| p != root);
        recent.insert(0, root.to_owned());
        recent.truncate(RECENT);
        self.set_recent(&recent);
        Ok(())
    }

    /// Libraries opened before, newest first.
    pub fn recent(&self) -> Vec<PathBuf> {
        let list = self.state.get("recent_libraries").and_then(Value::as_array);
        list.into_iter().flatten().filter_map(|v| v.as_str().map(PathBuf::from)).filter(|p| p.is_absolute()).collect()
    }

    fn set_recent(&mut self, recent: &[PathBuf]) {
        let list: Vec<String> = recent.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        self.state.insert("recent_libraries".into(), json!(list));
    }

    pub fn forget(&mut self, root: &Path) {
        let mut recent = self.recent();
        recent.retain(|p| p != root);
        self.set_recent(&recent);
    }

    /// Where a library's daily archives go.
    pub fn backups(&self, root: &Path) -> PathBuf {
        self.dir.join("backups").join(crate::library::id(root))
    }

    /// Whether to be dark, or `None` to follow the desktop.
    pub fn dark(&self) -> Option<bool> {
        match self.state.get("theme")?.as_str()? {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        }
    }

    pub fn set_dark(&mut self, dark: Option<bool>) {
        let name = dark.map_or("system", |d| if d { "dark" } else { "light" });
        self.state.insert("theme".into(), json!(name));
    }

    /// The name of the accent colour, if one was chosen.
    pub fn accent(&self) -> Option<&str> {
        self.state.get("accent")?.as_str()
    }

    pub fn set_accent(&mut self, name: &str) {
        self.state.insert("accent".into(), json!(name));
    }

    /// Whether to look for newer versions of the app.
    pub fn updates(&self) -> bool {
        self.state.get("updates").and_then(Value::as_bool).unwrap_or(true)
    }

    pub fn set_updates(&mut self, on: bool) {
        self.state.insert("updates".into(), json!(on));
    }

    /// Whether a task with a time is said on the desktop when it is due.
    pub fn reminders(&self) -> bool {
        self.state.get("reminders").and_then(Value::as_bool).unwrap_or(true)
    }

    pub fn set_reminders(&mut self, on: bool) {
        self.state.insert("reminders".into(), json!(on));
    }

    /// The size of everything in the window, in percent of what the desktop asks for.
    pub fn text_size(&self) -> i64 {
        self.state.get("text_size").and_then(Value::as_i64).map_or(100, |n| n.clamp(TEXT_SIZES.0, TEXT_SIZES.1))
    }

    pub fn set_text_size(&mut self, percent: i64) {
        self.state.insert("text_size".into(), json!(percent.clamp(TEXT_SIZES.0, TEXT_SIZES.1)));
    }

    pub fn window(&self) -> (Option<Size>, bool) {
        let side = |name| self.state.get(name).and_then(Value::as_f64).filter(|v| (200.0..20_000.0).contains(v));
        let size = side("width").zip(side("height")).map(|(w, h)| (w as f32, h as f32));
        (size, self.state.get("maximized").and_then(Value::as_bool).unwrap_or(false))
    }

    pub fn set_window(&mut self, size: Option<Size>, maximized: bool) {
        if let Some((w, h)) = size {
            self.state.insert("width".into(), json!(w.round() as i64));
            self.state.insert("height".into(), json!(h.round() as i64));
        }
        self.state.insert("maximized".into(), json!(maximized));
    }

    /// The key of the note that was open.
    pub fn last_note(&self) -> Option<&str> {
        self.state.get("last_note")?.as_str()
    }

    pub fn set_last_note(&mut self, key: Option<&str>) {
        self.state.insert("last_note".into(), json!(key));
    }

    /// The caret, counted in characters, and how far a note was scrolled.
    pub fn position(&self, note: &Path) -> Option<(usize, f32)> {
        let at = self.state.get("positions")?.get(note.to_str()?)?;
        Some((at.get(0)?.as_u64()? as usize, at.get(1)?.as_f64()? as f32))
    }

    pub fn set_position(&mut self, note: &Path, caret: usize, scroll: f32) {
        let slot = self.state.entry("positions").or_insert_with(|| json!({}));
        if !slot.is_object() {
            *slot = json!({});
        }
        let (Some(all), Some(name)) = (slot.as_object_mut(), note.to_str()) else { return };
        // Last in the file is the most recent.
        all.shift_remove(name);
        all.insert(name.to_owned(), json!([caret, scroll]));
        while all.len() > POSITIONS {
            let Some(oldest) = all.keys().next().cloned() else { break };
            all.shift_remove(&oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("penguin-config-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn saved_settings_are_read_and_unknown_ones_kept() {
        let dir = dir("keep");
        let old = r#"{"family":"Inter","positions":{"/n/a.md":[3,12.5]},"width":900,"height":700,"maximized":false,"theme":"dark","last_note":"a.md","recent_libraries":["/n"]}"#;
        fs::write(dir.join("state.json"), old).unwrap();
        fs::write(dir.join("folder"), "/n").unwrap();
        let mut c = Config::load(&dir);
        assert_eq!((c.library(), c.dark(), c.last_note()), (Some("/n".into()), Some(true), Some("a.md")));
        assert_eq!((c.window(), c.position(Path::new("/n/a.md"))), ((Some((900.0, 700.0)), false), Some((3, 12.5))));
        c.set_dark(None);
        c.save().unwrap();
        let new = fs::read_to_string(dir.join("state.json")).unwrap();
        assert_eq!(new, old.replace("\"dark\"", "\"system\""));
    }

    #[test]
    fn damaged_settings_start_afresh() {
        let dir = dir("damaged");
        for text in ["", "[1]", "{\"positions\": 4, \"width\": \"x\"}"] {
            fs::write(dir.join("state.json"), text).unwrap();
            let mut c = Config::load(&dir);
            assert_eq!((c.window(), c.recent().len(), c.library()), ((None, false), 0, None));
            c.set_position(Path::new("/a.md"), 1, 0.0);
            assert_eq!(c.position(Path::new("/a.md")), Some((1, 0.0)));
        }
    }

    #[test]
    fn the_oldest_positions_are_dropped_first() {
        let mut c = Config::load(&dir("positions"));
        for i in 0..=POSITIONS {
            c.set_position(Path::new(&format!("/{i}")), i, 0.0);
            c.set_position(Path::new("/0"), 0, 0.0);
        }
        assert!(c.position(Path::new("/0")).is_some());
        assert!(c.position(Path::new("/1")).is_none());
        assert!(c.position(Path::new("/2")).is_some());
    }
}
