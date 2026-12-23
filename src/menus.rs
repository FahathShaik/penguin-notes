//! Menus, dialogs and the welcome page.

use crate::list::place_name;
use crate::state::{Dialog, Filter, Menu, Naming, State};
use crate::theme::{self, Theme, style};
use crate::{editor, find, from_left, icon_button, palette, settings, tools, window_buttons};
use penguin_core::library::Note;
use rune::{Align, ClipboardContent, Color, Cursor, El, Icon, ScrollSpec, Side, TextStyle, Tx, col, el, icon, row, text, text_input};
use std::path::Path;

/// The width of the menu under the title of the note list.
const PLACES: f32 = 264.0;
/// The field for a folder's name.
pub const NAME: &str = "folder-name";
/// The most workspaces in the menu. The settings list all.
const WORKSPACES: usize = 4;

fn plain() -> TextStyle {
    style(14.0, 450.0, 20.0)
}

pub fn menu(s: &State, t: &Theme, which: Menu) -> El {
    let (key, anchor, align) = match which {
        Menu::Places => ("menu-places", "places", Align::Start),
        Menu::Format => ("menu-format", "here", Align::Start),
        Menu::Note => ("menu-more", "more", Align::End),
        Menu::Row => ("menu-row", "rows", Align::Start),
        Menu::Folder => ("menu-folder", "folder-more", Align::End),
    };
    let card = col().key(key).role("menu").w(228.0).padding(6.0).radius(14.0).fill(t.pop).border(1.0, t.line).shadow(
        12.0,
        36.0,
        t.shade.alpha((t.shade.a * 2.0).min(0.6)),
    );
    let card = match s.menu_at {
        Some((x, y)) => card.anchored_rect_fit([x, y, 1.0, 1.0], Side::Bottom, Align::Start, 2.0),
        None => card.anchored_fit(anchor, Side::Bottom, align, 6.0),
    };
    card.modal(true, move |s: &mut State| {
        if s.menu == Some(which) {
            s.menu = None;
        }
    })
}

fn choice_with(t: &Theme, lead: Option<El>, key: String, label: String, font: TextStyle) -> El {
    row()
        .key(key)
        .role("menuitem")
        .label(label.clone())
        .focusable(true)
        .press_on_return()
        .w_full()
        .h(34.0)
        .px(10.0)
        .items_center()
        .radius(8.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        .children(lead)
        .child(from_left(text(label).font(font).color(t.ink)).grow(1.0))
}

pub fn menu_line(t: &Theme) -> El {
    el().w_full().px(10.0).py(5.0).child(el().w_full().h(1.0).fill(t.line))
}

/// A row of a menu of actions, with its icon.
fn act(t: &Theme, glyph: &'static Icon, label: &'static str, keys: &'static str) -> El {
    let lead = icon(glyph, 18.0).color(t.soft);
    choice_with(t, Some(lead), format!("item-{label}"), label.into(), plain())
        .gap(10.0)
        .child(text(crate::keyed(keys)).font(style(11.5, 450.0, 16.0)).color(t.faint))
}

/// The row that deletes, which is red and comes last.
fn delete_row(t: &Theme, label: &'static str, keys: &'static str) -> El {
    row()
        .key(format!("item-{label}"))
        .role("menuitem")
        .label(label)
        .focusable(true)
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .cursor(Cursor::Pointer)
        .hover(t.danger.alpha(0.1))
        .child(icon(&theme::TRASH, 18.0).color(t.danger))
        .child(text(label).font(style(14.0, 500.0, 20.0)).color(t.danger).grow(1.0))
        .child(text(crate::keyed(keys)).font(style(11.5, 450.0, 16.0)).color(t.faint))
}

/// What can be done with a note, open or in the list.
fn note_rows(s: &State, t: &Theme, menu: El, path: &Path, open: bool) -> El {
    let pinned = s.library.is_pinned(path);
    let menu = menu
        .child(act(t, &theme::PIN, if pinned { "Unpin" } else { "Pin to the top" }, "").on_press(|s: &mut State| s.toggle_pin()))
        .child(act(t, &theme::FOLDER, "Move to a folder…", "").on_press(palette::ask_folder))
        .child(act(t, &theme::COPY, "Duplicate", "").on_press(|s: &mut State, tx: &mut Tx| s.duplicate(tx)))
        .child(act(t, &theme::OUT, crate::SHOW, "").on_press(|s: &mut State, tx: &mut Tx| s.show_in_files(tx)));
    let history = open.then(|| act(t, &theme::CLOCK, "Version history…", "").on_press(|s: &mut State| s.show_history()));
    menu.children(history).child(menu_line(t)).child(delete_row(t, "Delete note", if open { "" } else { "Del" }).on_press(|s: &mut State, tx: &mut Tx| {
        s.trash();
        s.place(tx);
    }))
}

/// The ⋯ menu: what can be done with the open note.
pub fn note_menu(s: &State, t: &Theme) -> Option<El> {
    let doc = s.doc.as_ref()?;
    let find = act(t, &theme::SEARCH, "Find in this note", "Ctrl F").on_press(|s: &mut State, tx: &mut Tx| {
        s.menu = None;
        find::open(s, tx);
    });
    Some(note_rows(s, t, menu(s, t, Menu::Note).child(find).child(menu_line(t)), &doc.file.path, true))
}

/// The menu of a note in the list.
pub fn row_menu(s: &State, t: &Theme) -> Option<El> {
    Some(note_rows(s, t, menu(s, t, Menu::Row), s.on.as_deref()?, false))
}

/// The menu of the folder that is listed.
pub fn folder_menu(s: &State, t: &Theme) -> Option<El> {
    let Filter::Folder(folder) = &s.filter else { return None };
    let above = folder.rsplit_once('/').map_or("", |(above, _)| above).to_owned();
    let (within, old, gone) = (folder.clone(), folder.clone(), folder.clone());
    let menu = menu(s, t, Menu::Folder)
        .child(act(t, &theme::NEW_FOLDER, "New folder inside…", "").on_press(move |s: &mut State, _: &mut Tx| s.ask_folder_name(&within, None)))
        .child(act(t, &theme::RENAME, "Rename…", "").on_press(move |s: &mut State, _: &mut Tx| s.ask_folder_name(&above, Some(&old))))
        .child(act(t, &theme::OUT, crate::SHOW, "").on_press(|s: &mut State, tx: &mut Tx| s.show_folder(tx)))
        .child(menu_line(t));
    Some(menu.child(delete_row(t, "Delete folder", "").on_press(move |s: &mut State, _: &mut Tx| s.ask_drop_folder(&gone))))
}

/// Cut, Copy and Paste, for a menu asked for with the pointer.
fn clipboard(s: &State, t: &Theme) -> El {
    let chosen = s.doc.as_ref().map_or(String::new(), |d| d.edit.text[d.edit.anchor.min(d.edit.focus)..d.edit.anchor.max(d.edit.focus)].to_owned());
    let word = |key: &'static str, label: &'static str, on: bool| {
        let word = row()
            .key(key)
            .role("menuitem")
            .label(label)
            .h(32.0)
            .grow(1.0)
            .center()
            .radius(8.0)
            .child(text(label).font(style(13.5, 500.0, 18.0)).color(if on { t.ink } else { t.faint.alpha(0.6) }));
        if on { word.focusable(true).cursor(Cursor::Pointer).hover(t.hover) } else { word.disabled(true) }
    };
    let (cut, copy) = (chosen.clone(), chosen.clone());
    let some = !chosen.is_empty();
    row()
        .w_full()
        .child(word("cut", "Cut", some).on_press(move |s: &mut State, tx: &mut Tx| {
            tx.copy(cut.clone());
            insert(s, "", tx);
        }))
        .child(word("copy", "Copy", some).on_press(move |s: &mut State, tx: &mut Tx| {
            tx.copy(copy.clone());
            s.menu = None;
            tx.focus(editor::FIELD, false);
        }))
        .child(word("paste", "Paste", true).on_press(|_: &mut State, tx: &mut Tx| {
            tx.read_clipboard(|s: &mut State, held: &ClipboardContent, tx: &mut Tx| insert(s, held.text(), tx));
        }))
}

/// Writes `words` in place of the selection.
fn insert(s: &mut State, words: &str, tx: &mut Tx) {
    s.menu = None;
    if let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) {
        doc.edit.insert(words);
        s.edited(tx);
    }
    tx.focus(editor::FIELD, false);
}

/// The height of the format menu with Cut, Copy and Paste, and some space under it.
const POINTER_MENU: f32 = 466.0;
/// The same without them.
const MENU: f32 = 422.0;

/// The menu beside the caret's line, or under the pointer: every way the words can look, with what
/// they look like at the caret marked, and what can be added. `here` is where its button is.
pub fn format_menu(s: &State, t: &Theme, here: Option<[f32; 4]>, height: f32) -> Option<El> {
    let doc = s.doc.as_ref().filter(|d| !d.deleted)?;
    let looks = tools::looks(s, t.ink, t.hover, t.tint, |s| s.menu = None);
    let mut list = col()
        .key("format-list")
        .w_full()
        .max_h((height - 30.0).max(100.0))
        .scroll(ScrollSpec { stick_bottom: false })
        .children(s.menu_at.map(|_| clipboard(s, t)))
        .children(s.menu_at.map(|_| menu_line(t)))
        .child(row().w_full().justify_between().children(looks))
        .child(menu_line(t));
    for (i, block) in tools::BLOCKS.iter().enumerate() {
        if i == tools::MARKS {
            list = list.child(menu_line(t));
        }
        let on = i < tools::MARKS && block.is_at(&doc.edit);
        let keys = if block.name == "Task" { "Ctrl L" } else { "" };
        let item = act(t, block.glyph, block.name, keys);
        let item = if on { item.fill(t.tint) } else { item };
        list = list.child(item.on_press(move |s: &mut State, tx: &mut Tx| {
            s.menu = None;
            tools::add(s, block, tx);
        }));
    }
    let date = act(t, &theme::CALENDAR, "Date", "@").on_press(|s: &mut State, tx: &mut Tx| {
        s.menu = None;
        tools::ask_date(s, tx);
    });
    let menu = menu(s, t, Menu::Format).keeps_text_selection();
    let menu = match s.menu_at {
        // Low on the page it moves up beside the pointer, so that all of it shows.
        Some((x, y)) => menu.anchored_rect_fit([x, y.min(height - POINTER_MENU).max(0.0), 1.0, 1.0], Side::Bottom, Align::Start, 2.0),
        // Rune places a menu before the lines of a note, so it is told where the button is.
        None => match here {
            Some([x, y, w, h]) => {
                let y = y.clamp(0.0, (height - h).max(0.0));
                let fits = y + h + MENU <= height || MENU <= y;
                let side = if fits { Side::Bottom } else { Side::Right };
                menu.anchored_rect_fit([x, y, w, h], side, Align::Start, 6.0)
            }
            None => menu,
        },
    };
    Some(menu.child(list.child(date)))
}

fn heading(t: &Theme, label: &'static str) -> El {
    text(label).font(style(12.0, 600.0, 16.0)).color(t.faint).px(10.0).pt(12.0).pb(5.0)
}

fn go(item: El, to: Filter) -> El {
    item.on_press(move |s: &mut State, tx: &mut Tx| {
        s.menu = None;
        s.filter = to.clone();
        s.list_scroll = 0.0;
        tx.scroll_to_instant("notes", 0.0, 0.0);
    })
}

fn place(s: &State, t: &Theme, key: &str, glyph: &'static rune::Icon, to: Filter, count: usize) -> El {
    let on = s.filter == to;
    let depth = if let Filter::Folder(f) = &to { f.matches('/').count() } else { 0 };
    let font = style(14.0, if on { 600.0 } else { 450.0 }, 20.0);
    let lead = icon(glyph, 18.0).color(if on || matches!(to, Filter::Folder(_)) { t.accent } else { t.soft });
    let mut item = choice_with(t, Some(lead), key.into(), place_name(&to), font).pl(10.0 + depth as f32 * 18.0).gap(10.0);
    if on {
        item = item.fill(t.pick);
    }
    if count > 0 {
        item = item.child(text(count.to_string()).font(style(12.0, 450.0, 16.0)).color(t.faint));
    }
    go(item, to)
}

/// The menu under the list's title: every place notes are found, and the settings.
pub fn places_menu(s: &State, t: &Theme, height: f32) -> El {
    let notes: Vec<&Note> = s.library.notes.iter().filter(|n| !n.deleted).collect();
    let deleted = s.library.notes.len() - notes.len();
    let mut list = col()
        .key("places-list")
        .w_full()
        // The rest is the title above the menu and the settings at its end.
        .max_h((height - 172.0).max(100.0))
        .scroll(ScrollSpec { stick_bottom: false })
        .child(place(s, t, "all", &theme::NOTE, Filter::All, notes.len()))
        .child(place(s, t, "tasks", &theme::TASKS, Filter::Tasks, notes.iter().map(|n| n.todo.len()).sum()));
    if deleted > 0 {
        list = list.child(place(s, t, "trash", &theme::TRASH, Filter::Trash, deleted));
    }
    let new = icon_button(t, "new-folder", "New folder", &theme::PLUS).size(28.0, 26.0).radius(7.0);
    let new = new.on_press(|s: &mut State, _: &mut Tx| s.ask_folder_name("", None));
    list = list.child(row().w_full().pr(5.0).items_end().child(row().grow(1.0).child(heading(t, "Folders"))).child(new));
    for folder in &s.library.folders {
        let count = notes.iter().filter(|n| n.folder == *folder).count();
        list = list.child(place(s, t, &format!("folder:{folder}"), &theme::FOLDER, Filter::Folder(folder.clone()), count));
    }
    let tags = s.library.tags();
    if !tags.is_empty() {
        let chips = tags.into_iter().map(|tag| {
            let to = Filter::Tag(tag);
            let (label, on) = (place_name(&to), s.filter == to);
            let chip = row()
                .key(format!("tag:{label}"))
                .role("menuitem")
                .label(label.clone())
                .focusable(true)
                .press_on_return()
                .h(28.0)
                .px(10.0)
                .items_center()
                .radius(9.0)
                .fill(if on { t.tint } else { t.hover })
                .cursor(Cursor::Pointer)
                .child(text(label).font(style(13.0, 500.0, 18.0)).color(if on { t.accent } else { t.soft }));
            go(chip, to)
        });
        list = list.child(heading(t, "Tags")).child(row().w_full().px(8.0).pb(6.0).gap(6.0).flex_wrap().children(chips));
    }
    list = list.child(heading(t, "Workspaces"));
    let root = &s.library.root;
    let others = s.config.recent().into_iter().filter(|p| p != root).take(WORKSPACES - 1);
    for (i, path) in [root.clone()].into_iter().chain(others).enumerate() {
        let on = i == 0;
        let lead = icon(&theme::SHELF, 18.0).color(if on { t.accent } else { t.soft });
        let font = style(14.0, if on { 600.0 } else { 450.0 }, 20.0);
        let item = choice_with(t, Some(lead), format!("workspace-{i}"), palette::workspace(&path), font).gap(10.0).help(path.display().to_string());
        let item = if on { item.child(icon(&theme::CHECK, 13.0).color(t.accent)) } else { item };
        list = list.child(item.on_press(move |s: &mut State, tx: &mut Tx| s.switch_to(&path, tx)));
    }
    let add = choice_with(t, Some(icon(&theme::PLUS, 18.0).color(t.soft)), "add-workspace".into(), "Add a workspace…".into(), plain()).gap(10.0);
    list = list.child(add.on_press(|s: &mut State, tx: &mut Tx| s.choose_library(tx)));
    let settings = choice_with(t, Some(icon(&theme::GEAR, 18.0).color(t.soft)), "settings".into(), "Settings".into(), plain())
        .gap(10.0)
        .child(text(crate::keyed("Ctrl ,")).font(style(11.5, 450.0, 16.0)).color(t.faint))
        .on_press(|s: &mut State| s.show_settings());
    menu(s, t, Menu::Places).w(PLACES).child(list).child(menu_line(t)).child(settings)
}

fn sheet(t: &Theme, title: String, body: String, content: El) -> El {
    col()
        .key("dialog")
        .role("dialog")
        .label(title.clone())
        .modal(true, |s: &mut State| s.dialog = None)
        .w(380.0)
        .padding(22.0)
        .gap(8.0)
        .radius(16.0)
        .fill(t.pop)
        .border(1.0, t.line)
        .shadow(16.0, 48.0, t.shade.alpha((t.shade.a * 2.0).min(0.6)))
        .child(text(title).font(style(17.0, 650.0, 24.0)).color(t.ink).w_full().wrap())
        .children((!body.is_empty()).then(|| text(body).font(style(14.0, 400.0, 21.0)).color(t.soft).w_full().wrap()))
        .child(content)
}

fn dialog_button(key: &'static str, label: &'static str, fill: Color, ink: Color) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .h(36.0)
        .px(16.0)
        .center()
        .radius(10.0)
        .fill(fill)
        .cursor(Cursor::Pointer)
        .child(text(label).font(style(14.0, 600.0, 20.0)).color(ink))
}

/// Asks for a folder's name.
fn folder_name(t: &Theme, naming: &Naming, cancel: El, foot: El) -> El {
    let (title, go) = match (&naming.old, naming.within.as_str()) {
        (Some(_), _) => ("Rename the folder".to_owned(), "Rename"),
        (None, "") => ("New folder".to_owned(), "Create"),
        (None, within) => (format!("New folder in {}", within.replace('/', " / ")), "Create"),
    };
    let input = text_input(&naming.edit, style(15.0, 400.0, 22.0))
        .key(NAME)
        .label("Folder name")
        .single_line()
        .autofocus()
        .grow(1.0)
        .min_w(0.0)
        .color(t.ink)
        .caret(t.accent, t.accent.alpha(0.22))
        .placeholder("Name", t.faint)
        .on_edit(|s: &mut State| match &mut s.dialog {
            Some(Dialog::Folder(naming)) => &mut naming.edit,
            _ => unreachable!("the field is drawn only in its dialog"),
        })
        .on_input_change(|s: &mut State, _: &mut Tx| {
            if let Some(Dialog::Folder(naming)) = &mut s.dialog {
                naming.wrong = None;
            }
        })
        .on_submit(|s: &mut State, tx: &mut Tx| s.name_folder(tx));
    let field = row().w_full().h(40.0).px(12.0).items_center().radius(10.0).border(1.5, if naming.wrong.is_some() { t.danger } else { t.edge }).child(input);
    // Its line is there before it is needed, so the buttons do not move.
    let wrong = text(naming.wrong.clone().unwrap_or_default()).font(style(13.0, 450.0, 18.0)).color(t.danger).truncate();
    let ready = !naming.edit.text.trim().is_empty();
    let go = dialog_button("confirm", go, if ready { t.fill } else { t.hover }, if ready { t.on_fill } else { t.faint });
    let go = go.on_press(|s: &mut State, tx: &mut Tx| s.name_folder(tx));
    let body = col().w_full().pt(6.0).child(field).child(row().w_full().h(24.0).px(2.0).items_end().child(wrong)).child(foot.pt(4.0).child(cancel).child(go));
    sheet(t, title, String::new(), body)
}

/// The open dialog, in the middle of a dimmed window.
pub fn dialog(s: &State, t: &Theme, dark: bool, window: (f32, f32)) -> Option<El> {
    let cancel = |label| dialog_button("cancel", label, t.hover, t.ink).autofocus().on_press(|s: &mut State| s.dialog = None);
    let foot = || row().w_full().pt(12.0).gap(8.0).justify_end();
    let delete = |label| {
        let go = dialog_button("confirm", label, t.danger, t.on_danger).on_press(|s: &mut State, tx: &mut Tx| {
            s.confirm();
            s.place(tx);
        });
        foot().child(cancel("Cancel")).child(go)
    };
    let card = match s.dialog.as_ref()? {
        Dialog::Settings { size } => {
            let scale = *size as f32 / s.config.text_size() as f32;
            settings::view(s, t, dark, (window.0 / scale, window.1 / scale)).scale(scale)
        }
        Dialog::Purge { title, .. } => {
            let body = format!("“{title}” and its earlier versions will be removed. This cannot be undone.");
            sheet(t, "Delete this note for good?".into(), body, delete("Delete"))
        }
        Dialog::Empty => {
            let n = s.library.notes.iter().filter(|n| n.deleted).count();
            let notes = if n == 1 { "1 note".to_owned() } else { format!("{n} notes") };
            let body = format!("{notes} will be removed for good. This cannot be undone.");
            sheet(t, "Empty Recently Deleted?".into(), body, delete("Empty"))
        }
        Dialog::DropFolder { folder, notes } => {
            let name = folder.rsplit('/').next().unwrap_or(folder);
            let notes = if *notes == 1 { "Its note moves".to_owned() } else { format!("Its {notes} notes move") };
            sheet(t, format!("Delete the folder “{name}”?"), format!("{notes} to Recently Deleted, where they can be restored."), delete("Delete"))
        }
        Dialog::Folder(naming) => folder_name(t, naming, dialog_button("cancel", "Cancel", t.hover, t.ink).on_press(|s: &mut State| s.dialog = None), foot()),
        Dialog::History(versions) => {
            let body = if versions.is_empty() {
                "No earlier versions yet. One is kept when you edit a saved note, at most once a minute."
            } else {
                "Choose one to open it as a new note. The current note stays as it is."
            };
            let rows = versions.iter().enumerate().map(|(i, v)| {
                let path = v.path.clone();
                choice_with(t, None, format!("version-{i}"), v.label.clone(), plain()).role("button").on_press(move |s: &mut State, tx: &mut Tx| {
                    s.recover(&path);
                    s.place(tx);
                })
            });
            let list = col().key("versions").w_full().max_h(290.0).scroll(ScrollSpec { stick_bottom: false }).children(rows);
            sheet(t, "Version history".into(), body.into(), col().w_full().child(list).child(foot().child(cancel("Close"))))
        }
    };
    Some(el().key("dim").absolute(0.0, 0.0).w_full().h_full().center().fill(Color::BLACK.alpha(0.32)).child(card))
}

/// The first page: no library has been chosen, or it cannot be opened.
pub fn welcome(s: &State, t: &Theme, maximized: bool) -> El {
    let choose = dialog_button("choose", "Choose a folder…", t.fill, t.on_fill).h(42.0).px(22.0).radius(12.0);
    // It hangs under the button: what is over it stays in place.
    let notice = s.notice.clone().map(|n| text(n).font(style(13.0, 500.0, 19.0)).color(t.danger).max_w(520.0).wrap());
    let body = col()
        .w_full()
        .grow(1.0)
        .center()
        .gap(10.0)
        .pb(60.0)
        .child(icon(&theme::PENGUIN, 96.0))
        .child(text("Penguin Notes").font(style(28.0, 680.0, 36.0)).color(t.ink))
        .child(text("Your notes are plain Markdown files in a folder you choose.").font(style(15.0, 400.0, 23.0)).color(t.soft))
        .child(el().h(8.0))
        .child(choose.on_press(|s: &mut State, tx: &mut Tx| s.choose_library(tx)))
        .child(col().h(0.0).items_center().children(notice));
    let bar = row().key("bar").w_full().h(48.0).pr(8.0).gap(2.0).items_center().justify_end().window_drag();
    col().key("page").w_full().h_full().fill(t.paper).child(window_buttons(t, bar, maximized)).child(body)
}
