//! Links from notes to the library's own images, under `.penguin/images`.

use std::path::Path;

/// The length of an image's name: a SHA-256 in hex and `.png`.
const NAME: usize = 68;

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
        // The GTK app before version 0.3 wrote `../images/…` for a deleted note: right there, broken once restored.
        return None;
    }
    at += text[at..].strip_prefix("images")?.starts_with(['/', '\\']).then_some("images/".len())?;
    let hash = text.get(at..at + NAME)?.strip_suffix(".png")?;
    let hex = hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    (hex && text[at + NAME..].starts_with(')')).then_some(at + NAME)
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
            out.push_str(&text[start + len - NAME..start + len]);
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
    fn a_link_the_gtk_app_broke_by_restoring_is_repaired() {
        let name = format!("{}.png", "a1".repeat(32));
        let fixed = rebase(&format!("![Image](../../images/{name})"), Path::new("/notes"), Path::new("/notes/Work"));
        assert_eq!(fixed, format!("![Image](../.penguin/images/{name})"));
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
