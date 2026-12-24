//! Pictures in notes, and the links to the library's own ones under `.penguin/images`.

use crate::md::{Bytes, Change, line_at};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

/// The kinds of picture that can be shown.
pub const KINDS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// The length of a SHA-256 in hex, which a managed image is named after.
const HASH: usize = 64;

/// The kind of picture a file is by its name, in small letters.
pub fn kind(name: &str) -> Option<&'static str> {
    let (_, end) = name.rsplit_once('.')?;
    KINDS.into_iter().find(|k| k.eq_ignore_ascii_case(end))
}

/// What the library calls a picture made of `bytes`. The same one is kept once.
pub fn name_of(bytes: &[u8], kind: &str) -> String {
    let hash: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    format!("{hash}.{kind}")
}

/// Whether `name` is one that `name_of` gives.
fn is_managed(name: &str) -> bool {
    let hash = name.get(..HASH).is_some_and(|h| h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    hash && name[HASH..].strip_prefix('.').is_some_and(|k| KINDS.contains(&k))
}

/// The file in the library that a note in `folder` means by `address`. Pictures of the web and
/// files outside the library are never read because a note names them.
pub fn file(address: &str, root: &Path, folder: &Path) -> Option<PathBuf> {
    let address = unescaped(address).replace('\\', "/");
    kind(&address)?;
    let name = address.rsplit('/').next().unwrap_or_default();
    if is_managed(name) && address.contains("images/") && !address.contains(':') {
        return Some(root.join(".penguin/images").join(name));
    }
    if address.starts_with('/') || address.contains(':') {
        return None;
    }
    let mut path = folder.to_owned();
    for part in Path::new(&address).components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                // One step too many ends it, even if the next ones lead back in.
                path.pop();
                path.starts_with(root).then_some(())?;
            }
            _ => return None,
        }
    }
    path.starts_with(root).then_some(path)
}

/// `address` with its `%20` and the like as the letters they stand for.
fn unescaped(address: &str) -> String {
    let (mut out, mut rest) = (Vec::with_capacity(address.len()), address.as_bytes());
    while let [first, after @ ..] = rest {
        let digit = |i: usize| after.get(i).and_then(|&b| char::from(b).to_digit(16));
        if let (b'%', Some(a), Some(b)) = (first, digit(0), digit(1)) {
            out.push((a * 16 + b) as u8);
            rest = &after[2..];
        } else {
            out.push(*first);
            rest = after;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| address.to_owned())
}

/// The Markdown for managed images called `names`, in a note in `folder`.
pub fn links(names: &[String], root: &Path, folder: &Path) -> Vec<String> {
    let prefix = prefix(root, folder);
    names.iter().map(|name| format!("![Image]({prefix}{name})")).collect()
}

/// Writes `links` in place of `range`, each on a line of its own, and never on the first one: that
/// is the title's. The caret belongs behind the change, on the line under the pictures.
pub fn place(text: &str, range: Bytes, links: &[String]) -> Change {
    let line = line_at(text, range.start);
    let title = line.start == 0;
    let before = if title || !text[line.start..range.start].trim().is_empty() { "\n" } else { "" };
    // An empty line under them is the one to go on writing in.
    let ready = range.is_empty() && text[range.end..].starts_with('\n') && (!before.is_empty() || line.is_empty());
    let ready = ready && text[range.end + 1..].starts_with('\n');
    Change { range: range.start..range.end + usize::from(ready), text: format!("{before}{}\n", links.join("\n")) }
}

/// The length of the path to a managed image that `text` starts with, up to the closing `)`.
fn image_path(text: &str) -> Option<usize> {
    let seps = |at: usize| text[at..].len() - text[at..].trim_start_matches(['/', '\\']).len();
    let mut at = 0;
    loop {
        let dots = text[at..].len() - text[at..].trim_start_matches('.').len();
        if !(1..=2).contains(&dots) || seps(at + dots) == 0 {
            break;
        }
        at += dots;
        at += seps(at);
    }
    if let Some(rest) = text[at..].strip_prefix(".penguin") {
        at = text.len() - rest.len() + seps(text.len() - rest.len());
    } else if at == 0 {
        // `../images/…` is right for a deleted note, and broken once it is restored.
        return None;
    }
    at += text[at..].strip_prefix("images")?.starts_with(['/', '\\']).then_some("images/".len())?;
    let end = at + text[at..].find(')')?;
    is_managed(&text[at..end]).then_some(end)
}

/// Where the name begins in the path to a managed image.
fn name_at(path: &str) -> usize {
    path.rfind(['/', '\\']).map_or(0, |i| i + 1)
}

/// The images folder as seen from `folder`, always by way of the library's top.
fn prefix(root: &Path, folder: &Path) -> String {
    let depth = folder.strip_prefix(root).map_or(0, |rel| rel.components().count());
    "../".repeat(depth) + ".penguin/images/"
}

/// `text` with its links to managed images corrected for a note in `folder`.
pub fn rebase(text: &str, root: &Path, folder: &Path) -> String {
    let prefix = prefix(root, folder);
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (open, _) in text.match_indices("](") {
        let start = open + 2;
        // Only images: the label's own `![` must be on the same line, with no `]` between.
        let label = text[..open].rfind("![").is_some_and(|i| i >= from && !text[i..open].contains([']', '\n']));
        if let Some(len) = label.then(|| image_path(&text[start..])).flatten() {
            out.push_str(&text[from..start]);
            out.push_str(&prefix);
            out.push_str(&text[start + name_at(&text[start..start + len])..start + len]);
            from = start + len;
        }
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_links_follow_a_note_into_the_trash_and_back() {
        let root = Path::new("/notes");
        let name = format!("{}.png", "a1".repeat(32));
        let top = format!("a ![Image](.penguin/images/{name}) b [x](.penguin/images/{name})");
        let trashed = rebase(&top, root, Path::new("/notes/.penguin/trash/Work"));
        assert_eq!(trashed, top.replacen(".penguin", "../../../.penguin", 1));
        assert_eq!(rebase(&trashed, root, root), top);
    }

    #[test]
    fn a_link_broken_by_restoring_a_note_is_repaired() {
        let name = format!("{}.png", "a1".repeat(32));
        let fixed = rebase(&format!("![Image](../../images/{name})"), Path::new("/notes"), Path::new("/notes/Work"));
        assert_eq!(fixed, format!("![Image](../.penguin/images/{name})"));
    }

    #[test]
    fn every_kind_of_managed_image_follows_its_note() {
        for kind in KINDS {
            let name = name_of(b"x", kind);
            assert_eq!(rebase(&format!("![](.penguin/images/{name})"), Path::new("/n"), Path::new("/n/a")), format!("![](../.penguin/images/{name})"));
        }
    }

    #[test]
    fn a_picture_is_only_read_from_inside_the_library() {
        let (root, folder) = (Path::new("/notes"), Path::new("/notes/Work"));
        let name = name_of(b"x", "png");
        for (address, path) in [
            ("a.png", Some("/notes/Work/a.png")),
            ("my%20pic.JPG", Some("/notes/Work/my pic.JPG")),
            ("./x/../a.webp", Some("/notes/Work/a.webp")),
            ("..\\a.gif", Some("/notes/a.gif")),
            ("../../a.png", None),
            ("../../notes/a.png", None),
            ("%2e%2e/%2e%2e/a.png", None),
            ("/etc/a.png", None),
            ("//server/share/a.png", None),
            ("\\\\server\\a.png", None),
            ("C:/a.png", None),
            ("file:///notes/a.png", None),
            ("https://x.org/a.png", None),
            ("a.svg", None),
            ("a.txt", None),
            ("", None),
        ] {
            assert_eq!(file(address, root, folder), path.map(PathBuf::from), "{address}");
        }
        // The library's own are found however deep the note was when it got the link.
        assert_eq!(file(&format!("../../../.penguin/images/{name}"), root, folder), Some(root.join(".penguin/images").join(&name)));
        assert_eq!(file(&format!("https://x.org/images/{name}"), root, folder), None);
    }

    #[test]
    fn a_picture_gets_its_own_line_under_the_title() {
        // "|" is the caret, or the ends of what is selected.
        for (was, is) in [
            ("|", "\nP\n|"),
            ("Title|", "Title\nP\n|"),
            ("Ti|tle", "Ti\nP\n|tle"),
            ("T\n|", "T\nP\n|"),
            ("T\none|", "T\none\nP\n|"),
            ("T\none| two", "T\none\nP\n| two"),
            ("T\n|one", "T\nP\n|one"),
            ("T\n|one|\ntwo", "T\nP\n|\ntwo"),
            ("T\n|\ntwo", "T\nP\n|\ntwo"),
            ("T\none|\n\ntwo", "T\none\nP\n|\ntwo"),
        ] {
            let at: Vec<usize> = was.match_indices('|').enumerate().map(|(i, m)| m.0 - i).collect();
            let mut text = was.replace('|', "");
            let change = place(&text, at[0]..at[at.len() - 1], &["P".into()]);
            let caret = change.range.start + change.text.len();
            text.replace_range(change.range, &change.text);
            text.insert(caret, '|');
            assert_eq!(text, is, "{was}");
        }
    }

    #[test]
    fn windows_separators_are_read_and_other_images_are_left_alone() {
        let root = Path::new("/notes");
        let name = format!("{}.png", "0f".repeat(32));
        assert_eq!(rebase(&format!("![](..\\.penguin\\images\\{name})"), root, root), format!("![](.penguin/images/{name})"));
        for other in ["![a](photo.png)", "![a](.penguin/images/short.png)", "![é](https://x/y.png)", "![a]("] {
            assert_eq!(rebase(other, root, root), other);
        }
    }
}
