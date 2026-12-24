//! Pictures in a note. One is drawn in place of its Markdown, which is never shown while its file is
//! there. Alone on a line it covers that line; beside words it is under them.

use crate::editor::{self, FIELD};
use crate::state::State;
use crate::theme::{self, Theme};
use crate::{icon_button, palette};
use penguin_core::images::{self, KINDS};
use penguin_core::md::{self, Bytes, Parsed};
use rune::{
    ClipboardContent, Cursor, El, FileDialogOptions, Image, ImageCache, ImageLimits, Key, KeyEvent, RasterFormat, Tx, Waker, el, probe_raster_with_format, row,
};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The space above and below a picture.
const GAP: f32 = 7.0;
/// How high one is at most, so that the words around it stay in sight.
const HIGH: f32 = 560.0;
/// The smallest one that has room for its buttons.
const ROOM: (f32, f32) = (90.0, 46.0);
/// The largest file taken in.
const MOST: u64 = 32 * 1024 * 1024;
/// How much of a file is read to find out its size. Some photos have a small one before it.
const HEAD: u64 = 128 * 1024;

/// A picture, and how large it is as a file.
type Measured = (Image, [f32; 2]);

/// The pictures of the open note: what is drawn, and how large it is as a file.
#[derive(Default)]
pub struct Pictures {
    cache: OnceCell<ImageCache>,
    /// `None` for a file that cannot be shown.
    seen: RefCell<HashMap<PathBuf, Option<Measured>>>,
}

fn probe(bytes: &[u8]) -> Option<([f32; 2], &'static str)> {
    let (info, format) = probe_raster_with_format(bytes, ImageLimits::new()).ok()?;
    let kind = match format {
        RasterFormat::Png => "png",
        RasterFormat::Jpeg => "jpg",
        RasterFormat::Gif => "gif",
        RasterFormat::Webp => "webp",
        _ => return None,
    };
    Some((info.upright_size.unwrap_or(info.encoded_size).map(|side| side as f32), kind))
}

/// The first `most` bytes of a file, if it is one.
fn read(path: &Path, most: u64) -> Option<Vec<u8>> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path).ok()?.take(most).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

impl Pictures {
    /// The size is known at once, so nothing moves when the picture itself is ready.
    fn get(&self, path: &Path, waker: Option<Waker>) -> Option<Measured> {
        if let Some(seen) = self.seen.borrow().get(path) {
            return seen.clone();
        }
        let size = probe(&read(path, HEAD)?).or_else(|| probe(&read(path, MOST)?)).map(|p| p.0);
        let found = size.map(|size| {
            let cache = self.cache.get_or_init(|| ImageCache::new(waker.unwrap_or_else(|| Arc::new(|| {}))));
            let [w, h] = fit(size, palette::WIDTH);
            // Sharp on a screen with twice as many dots too.
            (cache.file_scaled(path, w.max(h), 2.0), size)
        });
        self.seen.borrow_mut().insert(path.to_owned(), found.clone());
        found
    }

    /// Forgets them all: another note is open, or files changed.
    pub fn clear(&self) {
        self.seen.borrow_mut().clear();
    }
}

/// How large a picture is drawn on a page `wide` points wide. A small one is not made larger.
fn fit([w, h]: [f32; 2], wide: f32) -> [f32; 2] {
    let less = (wide / w).min(HIGH / h).min(1.0);
    [(w * less).max(1.0), (h * less).max(1.0)]
}

/// A picture that is drawn: where its Markdown is, its file, and whether nothing else is on its line.
pub struct Shown {
    pub range: Bytes,
    path: PathBuf,
    image: Image,
    size: [f32; 2],
    pub alone: bool,
}

/// The pictures of the open note whose files are there.
pub fn shown(s: &State, parsed: &Parsed) -> Vec<Shown> {
    let Some(doc) = &s.doc else { return Vec::new() };
    let folder = doc.file.path.parent().unwrap_or(&s.library.root);
    let found = parsed.images.iter().filter_map(|(range, address)| {
        let path = images::file(address, &s.library.root, folder)?;
        let (image, size) = s.pictures.get(&path, s.waker())?;
        Some(Shown { range: range.clone(), path, image, size, alone: is_alone(&doc.edit.text, range) })
    });
    found.collect()
}

fn is_alone(text: &str, range: &Bytes) -> bool {
    text[md::line_at(text, range.start)].trim() == &text[range.clone()]
}

/// The picture that the caret is at, and whether it is alone on its line: then all of that is its place.
fn at(s: &State, caret: usize) -> Option<Shown> {
    let text = s.doc.as_ref()?.edit.text.as_str();
    let line = md::line_at(text, caret);
    let here = |p: &Shown| if p.alone { line.start <= p.range.start && p.range.end <= line.end } else { p.range.start <= caret && caret <= p.range.end };
    shown(s, &s.cache.get(text)).into_iter().find(here)
}

/// Draws `picture`, `down` points under the line it is on, on a page `wide` points wide. Returns how
/// much room it takes there too.
pub fn view(s: &State, t: &Theme, picture: &Shown, wide: f32, down: f32) -> (f32, El) {
    let Some(doc) = &s.doc else { return (down, el()) };
    let edit = &doc.edit;
    let [w, h] = fit(picture.size, wide);
    let top = down + if picture.alone { GAP - theme::BODY_LINE } else { GAP };
    let (a, b) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
    let range = &picture.range;
    let on = edit.focused && a == b && !doc.deleted && range.start <= a && a <= range.end && (picture.alone || a > range.start);
    let chosen = edit.focused && a < b && a <= range.start && range.end <= b;
    let image = el().w_full().h_full().radius(8.0).fill(t.hover).pixels(picture.image.pixels());
    let mut frame = el().key(format!("picture-{}", range.start)).role("img").label("Picture").size(w, h).absolute(0.0, top).child(image);
    if on || chosen {
        frame = frame.child(el().absolute(-3.0, -3.0).size(w + 6.0, h + 6.0).radius(11.0).border(2.0, t.edge));
    }
    if on && w >= ROOM.0 && h >= ROOM.1 {
        let path = picture.path.clone();
        let open = icon_button(t, "picture-open", "Open the picture", &theme::OUT).size(30.0, 30.0).on_press(move |s: &mut State, tx: &mut Tx| {
            if tx.open_path(&path).is_err() {
                s.notice = Some("Could not open the picture".into());
            }
        });
        let drop = icon_button(t, "picture-drop", "Take the picture out", &theme::TRASH).size(30.0, 30.0);
        let drop = drop.on_press(|s: &mut State, tx: &mut Tx| _ = take_out(s, tx));
        let bar = row().absolute(w - 76.0, 8.0).padding(2.0).gap(2.0).radius(10.0).fill(t.pop).border(1.0, t.line).child(open).child(drop);
        frame = frame.child(bar);
    }
    if !doc.deleted {
        let end = range.end;
        frame = frame.cursor(Cursor::Pointer).on_press(move |s: &mut State, tx: &mut Tx| {
            s.cell = None;
            s.slash = None;
            if let Some(doc) = s.doc.as_mut().filter(|d| d.edit.text.is_char_boundary(end)) {
                doc.edit.set_caret(end);
            }
            tx.focus(FIELD, false);
        });
    }
    (top + h + GAP, frame)
}

/// Takes the picture at the caret out of the note, with its line when it has one. Its file stays:
/// other notes and earlier versions may show it.
fn take_out(s: &mut State, tx: &mut Tx) -> bool {
    let caret = s.doc.as_ref().map_or(0, |d| d.edit.focus);
    let Some(picture) = at(s, caret) else { return false };
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) else { return false };
    let mut range = picture.range;
    if picture.alone {
        range = md::line_at(&doc.edit.text, range.start);
        if range.end < doc.edit.text.len() {
            range.end += 1;
        } else {
            range.start = range.start.saturating_sub(1);
        }
    }
    doc.edit.set_selection(range.start, range.end);
    doc.edit.insert("");
    s.edited(tx);
    tx.focus(FIELD, false);
    true
}

/// Keys at a picture: it goes as a whole, never letter by letter.
pub fn on_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let pressed = &event.key;
    let Some(doc) = s.doc.as_ref().filter(|d| !d.deleted && d.edit.anchor == d.edit.focus) else { return false };
    if !matches!(pressed, Key::Backspace | Key::Delete | Key::Enter) {
        return false;
    }
    let caret = doc.edit.focus;
    let line = md::line_at(&doc.edit.text, caret);
    if let Some(picture) = at(s, caret) {
        return match pressed {
            Key::Enter => {
                // The new line comes under the picture, wherever in its hidden words the caret is.
                if let Some(doc) = s.doc.as_mut().filter(|_| picture.alone) {
                    doc.edit.set_caret(line.end);
                }
                false
            }
            Key::Backspace if picture.alone || caret > picture.range.start => take_out(s, tx),
            Key::Delete if picture.alone || caret < picture.range.end => take_out(s, tx),
            _ => false,
        };
    }
    // Words under a picture do not go up beside it: the first press only marks it.
    if *pressed == Key::Backspace
        && caret == line.start
        && caret > 0
        && !line.is_empty()
        && let Some(above) = at(s, caret - 1).filter(|p| p.alone)
        && let Some(doc) = &mut s.doc
    {
        doc.edit.set_caret(above.range.end);
        return true;
    }
    false
}

/// A picture to put in a note, and its kind.
type Taken = (Vec<u8>, &'static str);

/// Whether what is on the clipboard is pasted as pictures. Words copied from an office app come with
/// a picture of themselves, and are still words.
pub fn is_held(held: &ClipboardContent) -> bool {
    pictures_of(held.files()).next().is_some() || (held.image().is_some() && held.text().trim().is_empty())
}

fn pictures_of(files: &[PathBuf]) -> impl Iterator<Item = &PathBuf> {
    files.iter().filter(|f| f.file_name().is_some_and(|n| images::kind(&n.to_string_lossy()).is_some()))
}

/// Puts the pictures on the clipboard in the note. Returns false when it holds none.
pub fn paste(s: &mut State, held: &ClipboardContent, tx: &mut Tx) -> bool {
    if !is_held(held) {
        return false;
    }
    if pictures_of(held.files()).next().is_some() {
        put_files(s, held.files(), tx);
    } else if let Some(image) = held.image() {
        put(s, &[(image.png().to_vec(), "png")], tx);
    }
    true
}

/// Puts copies of the pictures among `files` in the note at the caret.
pub fn put_files(s: &mut State, files: &[PathBuf], tx: &mut Tx) {
    let take = |path: &PathBuf| -> Option<Taken> {
        let bytes = read(path, MOST + 1).filter(|b| b.len() as u64 <= MOST)?;
        let kind = probe(&bytes)?.1;
        Some((bytes, kind))
    };
    let taken: Vec<Taken> = pictures_of(files).filter_map(take).collect();
    s.notice = None;
    put(s, &taken, tx);
    let left = files.len() - taken.len();
    if left > 0 && s.notice.is_none() {
        s.notice = Some(match left {
            1 => "One file is not a picture that can be shown".into(),
            _ => format!("{left} files are not pictures that can be shown"),
        });
    }
}

fn put(s: &mut State, pictures: &[Taken], tx: &mut Tx) {
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted && !pictures.is_empty()) else { return };
    let names: Result<Vec<String>, _> = pictures.iter().map(|(bytes, kind)| s.library.keep_image(bytes, kind)).collect();
    let names = match names {
        Ok(names) => names,
        Err(e) => {
            s.notice = Some(format!("Could not keep the picture: {e}"));
            return;
        }
    };
    s.slash = None;
    s.cell = None;
    let folder = doc.file.path.parent().unwrap_or(&s.library.root);
    let links = images::links(&names, &s.library.root, folder);
    let edit = &mut doc.edit;
    let (mut a, mut b) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
    // Not into the Markdown of a table or of another picture.
    let parsed = s.cache.get(&edit.text);
    let whole = parsed.tables.iter().map(|g| &g.range).chain(parsed.images.iter().map(|i| &i.0));
    if a == b
        && let Some(end) = whole.filter(|r| r.start <= a && a <= r.end).map(|r| r.end).max()
    {
        (a, b) = (end, end);
    }
    let change = images::place(&edit.text, a..b, &links);
    edit.set_selection(change.range.start, change.range.end);
    edit.insert(&change.text);
    s.edited(tx);
    tx.focus(FIELD, false);
}

/// Puts files dropped on the page where they were let go.
pub fn dropped(s: &mut State, files: &[PathBuf], tx: &mut Tx) {
    if s.doc.as_ref().is_none_or(|d| d.deleted) {
        return;
    }
    let Some(point) = tx.drop_point() else { return put_files(s, files, tx) };
    let (at, files) = (point.window(), files.to_vec());
    tx.text_offset_at(FIELD, at.x, at.y, move |s: &mut State, at, tx| {
        editor::write_at(s, at, tx);
        put_files(s, &files, tx);
    });
}

/// Asks for picture files to put in the note.
pub fn choose(s: &mut State, tx: &mut Tx) {
    s.menu = None;
    let options = FileDialogOptions {
        title: "Choose pictures".into(),
        filters: vec![("Pictures".into(), KINDS.map(String::from).to_vec())],
        ..FileDialogOptions::default()
    };
    tx.open_files(options, |s: &mut State, answer, tx| match answer {
        Ok(Some(files)) => put_files(s, &files, tx),
        Ok(None) => tx.focus(FIELD, false),
        Err(e) => s.notice = Some(format!("Could not show the file picker: {e}")),
    });
}
