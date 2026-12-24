//! Reading and writing notes. A note the user did not edit is never rewritten, and an edited one
//! keeps every byte outside the edited lines (line endings and byte-order mark included).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const BOM: &str = "\u{feff}";

/// The text the editor shows for a file's contents: no byte-order mark, `\n` line endings.
pub fn to_editor(raw: &str) -> String {
    raw.strip_prefix(BOM).unwrap_or(raw).replace("\r\n", "\n")
}

/// The file contents for `edited`, given what the file held when it was opened. Lines before and
/// after the edit keep their own endings; new lines take the file's most common one.
pub fn to_disk(raw: &str, edited: &str) -> String {
    if to_editor(raw) == edited {
        return raw.to_owned();
    }
    let (bom, body) = match raw.strip_prefix(BOM) {
        Some(body) => (BOM, body),
        None => ("", raw),
    };
    if !body.contains("\r\n") {
        return format!("{bom}{edited}");
    }
    let old: Vec<&str> = body.split_inclusive('\n').collect();
    let new: Vec<&str> = edited.split_inclusive('\n').collect();
    let same = |a: &str, b: &str| match a.strip_suffix("\r\n") {
        Some(line) => b.strip_suffix('\n') == Some(line),
        None => a == b,
    };
    let limit = old.len().min(new.len());
    let head = (0..limit).take_while(|&i| same(old[i], new[i])).count();
    let tail = (0..limit - head).take_while(|&i| same(old[old.len() - 1 - i], new[new.len() - 1 - i])).count();
    let crlf = body.matches("\r\n").count();
    let ending = if crlf * 2 >= body.matches('\n').count() { "\r\n" } else { "\n" };

    let mut out = String::with_capacity(raw.len() + edited.len() / 8);
    out.push_str(bom);
    old[..head].iter().for_each(|l| out.push_str(l));
    for line in &new[head..new.len() - tail] {
        match line.strip_suffix('\n') {
            Some(text) => {
                out.push_str(text);
                out.push_str(ending);
            }
            None => out.push_str(line),
        }
    }
    old[old.len() - tail..].iter().for_each(|l| out.push_str(l));
    out
}

/// Replaces `path` in one step, so a crash leaves either the old file or the new one.
pub fn atomic_write(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let temp = dir.join(format!(".penguin-{}-{serial}.tmp", std::process::id()));
    let result = (|| {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        if let Ok(meta) = fs::metadata(path) {
            file.set_permissions(meta.permissions())?;
        }
        file.write_all(contents.as_ref())?;
        file.sync_all()?;
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// `path` as it is on disk, without links in it. Windows puts `\\?\` before such a path, which
/// other programs and people cannot use, so it is left out where the path means the same.
pub fn real(path: &Path) -> io::Result<PathBuf> {
    let path = path.canonicalize()?;
    #[cfg(windows)]
    if let Some(plain) = path.to_str().and_then(|p| p.strip_prefix(r"\\?\")).filter(|p| p.as_bytes().get(1) == Some(&b':') && p.len() < 240) {
        return Ok(plain.into());
    }
    Ok(path)
}

/// Makes `path` a link to `to`.
#[cfg(test)]
pub fn link(to: &Path, path: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, path).unwrap();
    #[cfg(windows)]
    if to.is_dir() { std::os::windows::fs::symlink_dir(to, path) } else { std::os::windows::fs::symlink_file(to, path) }.unwrap();
}

/// `path`, or `path` with the first free number after its stem.
pub fn unique(path: PathBuf) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut candidate = path.clone();
    let mut n = 1;
    while candidate.symlink_metadata().is_ok() {
        n += 1;
        candidate = path.with_file_name(format!("{stem} {n}.md"));
    }
    candidate
}

/// Where a save ended up.
#[derive(Debug, PartialEq)]
pub enum Saved {
    Unchanged,
    Written,
    /// The file changed on disk since it was opened, so the edit went to this new file.
    Copy(PathBuf),
}

/// What the name of such a file ends in.
pub const LOCAL_COPY: &str = " (local copy)";

/// A file as it was opened: what a save compares against.
pub struct File {
    pub path: PathBuf,
    /// What the file held, or `None` for a note not written yet.
    raw: Option<String>,
}

impl File {
    pub fn open(path: &Path) -> io::Result<File> {
        Ok(File { path: path.to_owned(), raw: Some(fs::read_to_string(path)?) })
    }

    /// A note that reaches the disk with its first text.
    pub fn fresh(path: PathBuf) -> File {
        File { path, raw: None }
    }

    pub fn is_fresh(&self) -> bool {
        self.raw.is_none()
    }

    pub fn text(&self) -> String {
        to_editor(self.raw.as_deref().unwrap_or(""))
    }

    pub fn same_contents(&self, other: &File) -> bool {
        self.raw == other.raw
    }

    /// Writes `edited` over what was opened. `keep` sees the old file just before it is replaced.
    pub fn save(&mut self, edited: &str, keep: impl FnOnce(&Path)) -> io::Result<Saved> {
        let next = to_disk(self.raw.as_deref().unwrap_or(""), edited);
        if self.raw.as_ref() == Some(&next) || (self.raw.is_none() && next.trim().is_empty()) {
            return Ok(Saved::Unchanged);
        }
        let conflict = match &self.raw {
            // Another file may have taken a new note's name; that is not a conflict to report.
            None => {
                self.path = unique(self.path.clone());
                false
            }
            Some(raw) => {
                let on_disk = match fs::symlink_metadata(&self.path) {
                    Ok(meta) if meta.is_file() => Some(fs::read(&self.path)?),
                    Ok(_) => None,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                    Err(e) => return Err(e),
                };
                on_disk.as_deref() != Some(raw.as_bytes())
            }
        };
        if conflict {
            let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
            self.path = unique(self.path.with_file_name(format!("{stem}{LOCAL_COPY}.md")));
            // The note's folder may have gone with it.
            fs::create_dir_all(self.path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        } else if self.raw.is_some() {
            keep(&self.path);
        }
        atomic_write(&self.path, &next)?;
        self.raw = Some(next);
        Ok(if conflict { Saved::Copy(self.path.clone()) } else { Saved::Written })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str, contents: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("penguin-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Note.md");
        fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn unedited_text_returns_the_exact_original_bytes() {
        for raw in ["", "a", "a\n", "a\r\nb\nc\r\n", "\u{feff}# x\r\n", "a  \n\n\n", "tab\there\n---\n"] {
            assert_eq!(to_disk(raw, &to_editor(raw)), raw, "{raw:?}");
        }
    }

    #[test]
    fn an_edit_keeps_mixed_endings_on_the_other_lines() {
        assert_eq!(to_disk("a\r\nb\nc\r\nd\r\n", "a\nb\nC!\nnew\nd\n"), "a\r\nb\nC!\r\nnew\r\nd\r\n");
    }

    #[test]
    fn an_edit_keeps_a_missing_final_newline_and_the_bom() {
        assert_eq!(to_disk("\u{feff}a\r\nb", "x\nb"), "\u{feff}x\r\nb");
        assert_eq!(to_disk("a\r\nb", "a\nb\nc"), "a\r\nb\r\nc");
    }

    #[test]
    fn repeated_lines_are_not_counted_in_both_head_and_tail() {
        assert_eq!(to_disk("x\r\nx\r\nx\r\n", "x\nx\n"), "x\r\nx\r\n");
        assert_eq!(to_disk("x\r\nx\r\n", "x\nx\nx\nx\n"), "x\r\nx\r\nx\r\nx\r\n");
    }

    #[test]
    fn saving_without_an_edit_does_not_touch_the_file() {
        let path = temp("untouched", "a\r\nb\n");
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        let mut file = File::open(&path).unwrap();
        let text = file.text();
        assert_eq!(file.save(&text, |_| {}).unwrap(), Saved::Unchanged);
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before);
    }

    #[test]
    fn a_file_changed_elsewhere_is_kept_and_the_edit_goes_to_a_copy() {
        let path = temp("conflict", "mine\n");
        let mut file = File::open(&path).unwrap();
        fs::write(&path, "theirs\n").unwrap();
        let Saved::Copy(copy) = file.save("mine, edited\n", |_| {}).unwrap() else { panic!("expected a copy") };
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs\n");
        assert_eq!(fs::read_to_string(&copy).unwrap(), "mine, edited\n");
        assert_eq!(file.save("again\n", |_| {}).unwrap(), Saved::Written);
    }

    #[test]
    fn a_failed_save_leaves_no_temporary_file() {
        let path = temp("failed", "x");
        let blocked = path.with_file_name("dir.md");
        fs::create_dir(&blocked).unwrap();
        fs::write(blocked.join("child"), "x").unwrap();
        assert!(atomic_write(&blocked, "y").is_err());
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 2);
    }

    #[test]
    fn a_new_note_is_not_written_until_it_has_text() {
        let path = temp("fresh", "taken\n");
        let mut file = File::fresh(path.clone());
        assert_eq!(file.save("\n ", |_| {}).unwrap(), Saved::Unchanged);
        assert_eq!(file.save("new\n", |_| panic!("nothing to keep")).unwrap(), Saved::Written);
        assert_eq!(fs::read_to_string(&path).unwrap(), "taken\n");
        assert_eq!(fs::read_to_string(&file.path).unwrap(), "new\n");
    }

    #[test]
    fn a_note_replaced_by_a_link_is_never_written_through() {
        let path = temp("link", "mine\n");
        let mut file = File::open(&path).unwrap();
        let other = path.with_file_name("Other.md");
        fs::rename(&path, &other).unwrap();
        link(&other, &path);
        assert!(matches!(file.save("edited\n", |_| {}).unwrap(), Saved::Copy(_)));
        assert_eq!(fs::read_to_string(&other).unwrap(), "mine\n");
    }
}
