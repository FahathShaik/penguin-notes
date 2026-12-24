//! The open note, alone on its page.

use crate::list::Written;
use crate::state::{Doc, Menu, State};
use crate::theme::{self, Theme, style};
use crate::{FADE, all_notes, editor, icon_button, notice, palette, picture, today, window_buttons, word_button};
use jiff::ZonedDateTime;
use rune::{Cursor, Drag, El, Phase, ScrollSpec, Tx, col, icon, row, text};

/// When the note was written, and its folder, which a press changes.
pub fn about(s: &State, t: &Theme, doc: &Doc) -> El {
    let font = || style(13.0, 400.0, 18.0);
    let Some(note) = s.library.find(&doc.file.path) else { return row() };
    let when = Written::new(note.modified, &ZonedDateTime::now()).map_or(String::new(), |w| w.full());
    let dot = || text("·").font(font()).color(t.faint);
    let line = row().gap(6.0).items_center().min_w(0.0);
    // Its title stays as it is in the file.
    let name = today::name_now(&note.title);
    let line = if name == note.title { line } else { line.child(text(name).font(font()).color(t.faint)).child(dot()) };
    let line = line.child(text(when).font(font()).color(t.faint));
    if note.deleted || note.unsaved {
        return line;
    }
    let name = if note.folder.is_empty() { "Add to a folder".to_owned() } else { note.folder.replace('/', " / ") };
    let folder = row()
        .key("in-folder")
        .role("button")
        .label(name.clone())
        .help("Move to a folder")
        .h(24.0)
        .px(6.0)
        .ml(-4.0)
        .my(-3.0)
        .gap(5.0)
        .items_center()
        .min_w(0.0)
        .radius(7.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        .child(icon(&theme::FOLDER, 15.0).color(t.faint))
        .child(text(name).font(font()).color(t.faint).truncate())
        .on_press(palette::ask_folder);
    line.child(dot()).child(folder)
}

/// A press beside or under the words puts the caret where they end there.
fn press(_: &mut State, at: &mut Drag, tx: &mut Tx) {
    // A finger may be about to scroll.
    let pressed = if at.touch() { at.phase == Phase::Up && !at.cancelled() && at.dx.hypot(at.dy) < 8.0 } else { at.phase == Phase::Down };
    if pressed {
        let [x, y] = at.window_point();
        tx.text_offset_at(editor::FIELD, x, y, editor::write_at);
    }
}

pub fn view(s: &State, t: &'static Theme, maximized: bool, window: f32, narrow: bool) -> El {
    let mut bar = row().key("bar").w_full().h(48.0).pl(8.0).pr(8.0).gap(2.0).items_center().window_drag();
    let back = icon_button(t, "home", "Back (Esc)", &theme::BACK).on_press(|s: &mut State, tx: &mut Tx| s.back(tx));
    // From the list, the arrow goes there already.
    let all = (!s.is_from_list()).then(|| all_notes(t, "Notes, folders, tasks and calendar (Ctrl+Shift+F)"));
    bar = bar.child(back).children(all).child(notice(s, t).pl(8.0).grow(1.0));
    let deleted = s.doc.as_ref().is_some_and(|d| d.deleted);
    if deleted {
        bar = bar
            .child(word_button(t, "restore", "Restore").on_press(|s: &mut State, tx: &mut Tx| {
                s.restore();
                s.place(tx);
            }))
            .child(word_button(t, "purge", "Delete for good").on_press(|s: &mut State| s.ask_purge()));
    } else {
        let more = icon_button(t, "more", "Note actions", &theme::MORE);
        let more = if s.menu == Some(Menu::Note) { more.fill(t.hover) } else { more };
        bar = bar.child(more.on_press(|s: &mut State| s.toggle_menu(Menu::Note)));
    }
    let page = col().key("page").grow(1.0).w_full().min_h(0.0).fill(t.paper);
    let page = page.child(window_buttons(t, bar, maximized));
    let side = if narrow { 24.0 } else { 44.0 };
    let wide = (window - 2.0 * side).min(crate::palette::WIDTH);
    let sheet = col().grow(1.0).min_w(0.0).max_w(wide).child(editor::view(s, t, wide, side));
    let body = col()
        .key(editor::VIEWPORT)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        // Another note, or the lines after an edit, are in place at once: nothing slides or fades.
        .instant_changes()
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_edge_fade(FADE)
        .scroll_margin(40.0)
        .on_scroll_offset_state(editor::on_scroll)
        .cursor(Cursor::Text)
        .on_drag(press)
        .on_drop_files(picture::dropped)
        .accepts_extensions(&penguin_core::images::KINDS)
        .child(row().w_full().justify_center().pt(if narrow { 10.0 } else { 34.0 }).pb(120.0).px(side).child(sheet));
    page.child(body)
}
