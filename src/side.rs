//! Every place notes are found: in a sidebar beside the list, or in a menu in a narrow window.

use crate::list::place_name;
use crate::menus::{choice_with, menu, menu_line, plain};
use crate::state::{Filter, Menu, State};
use crate::theme::{self, Theme, style};
use crate::{FADE, from_left, icon_button, palette};
use penguin_core::library::{Library, Note};
use rune::{Cursor, El, Icon, PointerPress, ScrollSpec, Tx, col, icon, row, text};

pub const WIDTH: f32 = 236.0;
/// The width of the menu.
const MENU: f32 = 264.0;
/// The most workspaces in a menu. The settings list all.
const WORKSPACES: usize = 8;

fn heading(t: &Theme, label: &'static str) -> El {
    text(label).font(style(12.0, 600.0, 16.0)).color(t.faint).px(10.0).pt(12.0).pb(5.0)
}

fn show(s: &mut State, to: &Filter, tx: &mut Tx) {
    s.show_place(to.clone());
    tx.scroll_to_instant("notes", 0.0, 0.0);
}

fn go(item: El, to: Filter) -> El {
    item.on_press(move |s: &mut State, tx: &mut Tx| show(s, &to, tx))
}

fn place(s: &State, t: &Theme, key: &str, glyph: &'static Icon, to: Filter, count: usize) -> El {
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

fn trash(s: &State, t: &Theme) -> El {
    place(s, t, "trash", &theme::TRASH, Filter::Trash, s.library.notes.iter().filter(|n| n.deleted).count())
}

fn settings(t: &Theme) -> El {
    choice_with(t, Some(icon(&theme::GEAR, 18.0).color(t.soft)), "settings".into(), "Settings".into(), plain())
        .gap(10.0)
        .child(text(crate::keyed("Ctrl ,")).font(style(11.5, 450.0, 16.0)).color(t.faint))
        .on_press(|s: &mut State| s.show_settings())
}

/// All notes, the tasks and the calendar.
fn whole(s: &State, t: &Theme) -> [El; 3] {
    let notes = || s.library.notes.iter().filter(|n| !n.deleted);
    [
        place(s, t, "all", &theme::NOTE, Filter::All, notes().count()),
        place(s, t, "tasks", &theme::TASKS, Filter::Tasks, notes().map(|n| n.todo.len()).sum()),
        place(s, t, "calendar", &theme::CALENDAR, Filter::Calendar, 0),
    ]
}

/// The folders, a way to make one, and the tags. In the sidebar a right click on a folder opens
/// its menu.
fn folders_and_tags(s: &State, t: &Theme, sidebar: bool) -> Vec<El> {
    let notes: Vec<&Note> = s.library.notes.iter().filter(|n| !n.deleted).collect();
    let new = icon_button(t, "new-folder", "New folder", &theme::PLUS).size(28.0, 26.0).radius(7.0);
    let new = new.on_press(|s: &mut State, _: &mut Tx| s.ask_folder_name("", None));
    let mut list = vec![row().w_full().pr(5.0).items_end().child(row().grow(1.0).child(heading(t, "Folders"))).child(new)];
    for folder in &s.library.folders {
        let count = notes.iter().filter(|n| Library::is_within(&n.folder, folder)).count();
        let to = Filter::Folder(folder.clone());
        let item = place(s, t, &format!("folder:{folder}"), &theme::FOLDER, to.clone(), count);
        list.push(if sidebar {
            item.on_secondary_press(move |s: &mut State, at: PointerPress, tx: &mut Tx| {
                show(s, &to, tx);
                s.menu_here(Menu::Folder, (at.x, at.y));
            })
        } else {
            item
        });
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
        list.push(heading(t, "Tags"));
        list.push(row().w_full().px(8.0).pb(6.0).gap(6.0).flex_wrap().children(chips));
    }
    list
}

/// The workspaces, the open one first, and a way to add one.
fn workspaces(s: &State, t: &Theme) -> Vec<El> {
    let root = &s.library.root;
    let others = s.config.recent().into_iter().filter(|p| p != root).take(WORKSPACES - 1);
    let all = [root.clone()].into_iter().chain(others).enumerate().map(|(i, path)| {
        let on = i == 0;
        let lead = icon(&theme::SHELF, 18.0).color(if on { t.accent } else { t.soft });
        let font = style(14.0, if on { 600.0 } else { 450.0 }, 20.0);
        let item = choice_with(t, Some(lead), format!("workspace-{i}"), palette::workspace(&path), font).gap(10.0).help(path.display().to_string());
        let item = if on { item.child(icon(&theme::CHECK, 13.0).color(t.accent)) } else { item };
        item.on_press(move |s: &mut State, tx: &mut Tx| s.switch_to(&path, tx))
    });
    let add = choice_with(t, Some(icon(&theme::PLUS, 18.0).color(t.soft)), "add-workspace".into(), "Add a workspace…".into(), plain()).gap(10.0);
    all.chain([add.on_press(|s: &mut State, tx: &mut Tx| s.choose_library(tx))]).collect()
}

/// The menu under the list's title.
pub fn places_menu(s: &State, t: &Theme, height: f32) -> El {
    let list = col()
        .key("places-list")
        .w_full()
        // The rest is the title above the menu and the settings at its end.
        .max_h((height - 172.0).max(100.0))
        .scroll(ScrollSpec { stick_bottom: false })
        .children(whole(s, t))
        .child(trash(s, t))
        .children(folders_and_tags(s, t, false))
        .child(heading(t, "Workspaces"))
        .children(workspaces(s, t));
    menu(s, t, Menu::Places).w(MENU).child(list).child(menu_line(t)).child(settings(t))
}

/// The menu under the workspace's name.
pub fn workspace_menu(s: &State, t: &Theme) -> El {
    menu(s, t, Menu::Workspace).w(MENU).children(workspaces(s, t))
}

/// Goes back to Today, or to the note whose tag is listed.
pub fn back(s: &State, t: &Theme) -> El {
    let to = format!("{} (Esc)", s.behind());
    icon_button(t, "home", "Today (Esc)", &theme::BACK).label(to.clone()).help(to).on_press(|s: &mut State, tx: &mut Tx| s.back(tx))
}

/// The sidebar.
pub fn view(s: &State, t: &Theme) -> El {
    let name = palette::workspace(&s.library.root);
    let workspace = row()
        .key("workspace")
        .role("button")
        .label(format!("Workspace {name}"))
        .help("Switch workspace")
        .focusable(true)
        .h(34.0)
        .min_w(0.0)
        .pl(8.0)
        .pr(5.0)
        .gap(3.0)
        .items_center()
        .radius(9.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        // Between the way back and the arrow, where a long name is cut off.
        .child(from_left(text(name).font(style(14.0, 650.0, 20.0)).color(t.ink)).max_w(WIDTH - 83.0))
        .child(icon(&theme::DOWN, 15.0).color(t.soft))
        .on_press(|s: &mut State| s.toggle_menu(Menu::Workspace));
    let workspace = if s.menu == Some(Menu::Workspace) { workspace.fill(t.hover) } else { workspace };
    let top = row().w_full().h(48.0).px(8.0).gap(2.0).items_center().window_drag().child(back(s, t)).child(workspace);
    let list = col()
        .key("places-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(8.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_edge_fade(FADE)
        .children(whole(s, t))
        .children(folders_and_tags(s, t, true));
    let foot = col().w_full().px(8.0).pt(6.0).pb(12.0).child(trash(s, t)).child(settings(t));
    // One stop for Tab, as the list is; the arrows go through the places.
    let places = col().key("places-all").role("list").w_full().grow(1.0).min_h(0.0).focus_group().focus_group_memory(true).child(list).child(foot);
    col().key("side").w(WIDTH).h_full().fill(t.canvas).child(top).child(places)
}
