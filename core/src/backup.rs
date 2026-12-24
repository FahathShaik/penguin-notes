//! One archive of the library a day. Restoring is unpacking it into an empty folder.

use jiff::ZonedDateTime;
use std::fs;
use std::io;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

const DAYS: usize = 14;

/// Writes today's archive of `root` into `folder` unless it exists, and drops the oldest ones.
/// Links are never followed, and an archive appears only once it is complete.
pub fn daily(root: &Path, folder: &Path) -> io::Result<PathBuf> {
    backup(root, folder, &ZonedDateTime::now().date().to_string())
}

fn backup(root: &Path, folder: &Path, day: &str) -> io::Result<PathBuf> {
    let mut builder = fs::DirBuilder::new();
    // Only the user may read the archives. On Windows the settings folder is theirs already.
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(folder)?;
    let target = folder.join(format!("{day}.zip"));
    if target.exists() {
        return Ok(target);
    }
    let temp = folder.join(format!(".{day}-{}.tmp", std::process::id()));
    let written = write(root, folder, &temp).and_then(|()| fs::rename(&temp, &target));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written?;
    let mut days: Vec<PathBuf> = fs::read_dir(folder)?.flatten().map(|e| e.path()).filter(|p| is_daily(p)).collect();
    days.sort();
    let extra = days.len().saturating_sub(DAYS);
    for old in &days[..extra] {
        let _ = fs::remove_file(old);
    }
    Ok(target)
}

/// Whether `path` is named like `2026-12-22.zip`. Archives made by hand have other names.
fn is_daily(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.strip_suffix(".zip")
        .is_some_and(|d| d.len() == 10 && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }))
}

fn write(root: &Path, skip: &Path, temp: &Path) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    let file = options.write(true).create(true).truncate(true).open(temp)?;
    let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
    let options = SimpleFileOptions::default().compression_level(Some(2)).large_file(false);
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let (path, kind) = (entry.path(), entry.file_type()?);
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            if kind.is_dir() {
                if path != skip && (!hidden || path == root.join(".penguin")) {
                    pending.push(path);
                }
                continue;
            }
            let Ok(inside) = path.strip_prefix(root) else { continue };
            let note = !hidden && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"));
            let ours = [".penguin/pins.json", ".penguin/today.json"].iter().any(|f| inside == Path::new(f)) || inside.starts_with(".penguin/images");
            if kind.is_file() && (note || ours) {
                zip.start_file_from_path(inside, options)?;
                io::copy(&mut fs::File::open(&path)?, &mut zip)?;
            }
        }
    }
    zip.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_holds_notes_images_pins_todays_tasks_and_trash_but_no_links_or_history() {
        let top = std::env::temp_dir().join(format!("penguin-backup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        let root = top.join("notes");
        for dir in ["Work", ".penguin/images", ".penguin/trash", ".penguin/history/x", ".git"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "A.md",
            "Work/é.md",
            ".penguin/pins.json",
            ".penguin/today.json",
            ".penguin/images/i.png",
            ".penguin/trash/T.md",
            ".penguin/history/x/1.txt",
            ".git/G.md",
            "other.pdf",
        ] {
            fs::write(root.join(file), file).unwrap();
        }
        crate::disk::link(&root.join("A.md"), &root.join("Link.md"));
        let out = root.join("backups");
        let path = backup(&root, &out, "2026-01-02").unwrap();
        let mut zip = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
        names.sort();
        assert_eq!(names, [".penguin/images/i.png", ".penguin/pins.json", ".penguin/today.json", ".penguin/trash/T.md", "A.md", "Work/é.md"]);
        assert_eq!(io::read_to_string(zip.by_name("Work/é.md").unwrap()).unwrap(), "Work/é.md");
        fs::remove_dir_all(&top).unwrap();
    }

    #[test]
    fn two_weeks_are_kept_and_archives_made_by_hand_stay() {
        let top = std::env::temp_dir().join(format!("penguin-backup-days-{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        fs::create_dir_all(top.join("notes")).unwrap();
        let out = top.join("out");
        fs::create_dir_all(&out).unwrap();
        fs::write(out.join("manual-20260101-000000.zip"), "").unwrap();
        for day in 1..=20 {
            backup(&top.join("notes"), &out, &format!("2026-03-{day:02}")).unwrap();
        }
        let mut names: Vec<String> = fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!((names.len(), names[0].as_str(), names[14].as_str()), (15, "2026-03-07.zip", "manual-20260101-000000.zip"));
        fs::remove_dir_all(&top).unwrap();
    }
}
