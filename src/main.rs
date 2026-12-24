//! Penguin Notes: the library window and its Markdown editor.
#![forbid(unsafe_code)]
// No console window beside the app.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod calendar;
mod editor;
mod find;
mod list;
mod menus;
mod page;
mod palette;
mod picture;
mod remind;
mod settings;
mod side;
mod state;
mod table;
mod tasks;
#[cfg(test)]
mod tests;
mod theme;
mod today;
mod tools;
mod update;

use penguin_core::config::{Config, TEXT_SIZES};
use rune::dirs::AppDirs;
use rune::{
    App, AppSpec, CloseResponse, Cursor, Cx, El, FontSmoothing, Key, KeyEvent, Mods, PointerButton, QuitResponse, Titlebar, Tx, WindowGeometry, col, icon, row,
    text,
};
use state::{Dialog, Filter, Menu, Screen, State};
use std::path::PathBuf;
use theme::{Theme, style};

const SIZE: (f32, f32) = (1180.0, 765.0);
const MIN_SIZE: (f32, f32) = (680.0, 480.0);
/// Below this width margins are smaller, the tiles of Today stack and the list has no sidebar.
const NARROW: f32 = 760.0;
const SEARCH: &str = "search";
/// How far what scrolls fades out at an edge with more under it.
const FADE: f32 = 18.0;
const APP_ID: &str = "io.github.fahathshaik.penguin-notes";
/// The name of the settings folder.
const SETTINGS: &str = "penguin-notes";

/// What the program that shows folders is called.
const SHOW: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in Explorer"
} else {
    "Show in Files"
};

/// `words` with the names of keys as this computer has them.
fn keyed(words: &str) -> String {
    if !cfg!(target_os = "macos") {
        return words.into();
    }
    words.replace("Ctrl+Shift+", "⇧⌘").replace("Ctrl Shift ", "⇧⌘").replace("Ctrl+", "⌘").replace("Ctrl ", "⌘")
}

fn icon_button(t: &Theme, key: &'static str, label: &'static str, glyph: &'static rune::Icon) -> El {
    tool(t, key, label).child(icon(glyph, 18.0).color(t.soft))
}

fn tool(t: &Theme, key: &'static str, label: &'static str) -> El {
    row()
        .key(key)
        .role("button")
        .label(keyed(label))
        .help(keyed(label))
        .focusable(true)
        .size(34.0, 34.0)
        .center()
        .radius(9.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
}

/// A name cut off where its room ends. It starts at the left, beside its icon, in Arabic too.
fn from_left(name: El) -> El {
    row().min_w(0.0).child(name.truncate())
}

fn word_button(t: &Theme, key: &'static str, label: &'static str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(32.0)
        .px(12.0)
        .center()
        .radius(9.0)
        .cursor(Cursor::Pointer)
        .hover(t.hover)
        .child(text(label).font(style(13.0, 550.0, 18.0)).color(t.soft))
}

/// The way to the screen with every note, and with the sidebar that goes to all other places.
fn all_notes(t: &Theme, keys: &'static str) -> El {
    row()
        .key("all-notes")
        .role("button")
        .label("All notes")
        .help(keyed(keys))
        .focusable(true)
        .h(32.0)
        .pl(9.0)
        .pr(12.0)
        .gap(7.0)
        .items_center()
        .radius(9.0)
        .cursor(Cursor::Pointer)
        .fill(t.hover)
        .hover(t.track)
        .child(icon(&theme::BULLETS, 17.0).color(t.soft))
        .child(text("All notes").font(style(13.5, 550.0, 18.0)).color(t.ink))
        .on_press(|s: &mut State, tx: &mut Tx| s.go_browse(Filter::All, tx))
}

fn window_buttons(t: &Theme, bar: El, maximized: bool) -> El {
    let (size, glyph) = if maximized { ("Restore the window", &theme::UNMAXIMIZE) } else { ("Maximize", &theme::MAXIMIZE) };
    bar.child(icon_button(t, "minimize", "Minimize", &theme::MINIMIZE).tab_index(-1).on_press(|_: &mut State, tx: &mut Tx| tx.minimize()))
        .child(icon_button(t, "maximize", size, glyph).tab_index(-1).on_press(|_: &mut State, tx: &mut Tx| tx.toggle_maximized()))
        .child(icon_button(t, "close", "Close", &theme::CLOSE).tab_index(-1).on_press(|s: &mut State, tx: &mut Tx| {
            if s.finish() {
                tx.close_window();
            }
        }))
}

/// What the user should know, with a way back when something was deleted.
fn notice(s: &State, t: &Theme) -> El {
    let words = text(s.notice.clone().unwrap_or_default()).font(style(13.0, 500.0, 18.0)).color(t.ink).truncate();
    let line = row().min_w(0.0).gap(6.0).items_center().child(words);
    if s.can_show() {
        let show = word_button(t, "show-added", "Show").h(28.0).fill(t.hover);
        return line.child(show.on_press(|s: &mut State, tx: &mut Tx| s.show_added(tx)));
    }
    if !s.can_undo() {
        return line;
    }
    let undo = word_button(t, "undo", "Undo").h(28.0).fill(t.hover).on_press(|s: &mut State| s.undo());
    line.child(undo)
}

/// The text size, shown for a moment after a key changed it.
fn said(t: &Theme, size: i64, window: (f32, f32)) -> El {
    let more = match size {
        100 => "Normal",
        s if s <= TEXT_SIZES.0 => "Smallest",
        s if s >= TEXT_SIZES.1 => "Largest",
        _ => "Ctrl 0 for normal",
    };
    let pill = row()
        .key("said")
        .role("status")
        .label(format!("Text size {size} %"))
        .h(38.0)
        .px(16.0)
        .gap(10.0)
        .items_center()
        .radius(19.0)
        .fill(t.pop)
        .border(1.0, t.line)
        .shadow(8.0, 26.0, t.shade.alpha((t.shade.a * 2.0).min(0.6)))
        .child(text(format!("Text size {size} %")).font(style(14.0, 600.0, 20.0)).color(t.ink))
        .child(text(keyed(more)).font(style(13.0, 450.0, 18.0)).color(t.soft));
    row().absolute(0.0, window.1 - palette::LINE - 54.0).w_full().justify_center().child(pill)
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let system_dark = cx.system_dark();
    let dark = s.config.dark().unwrap_or(system_dark);
    let t = theme::theme(dark, s.accent());
    // The desktop's own text size first, then the user's for this app.
    cx.zoom(cx.system_text_scale() * s.config.text_size() as f32 / 100.0);
    // Inside a control's own edge, where no list or heading beside it can cut it off.
    cx.focus_ring(2.0, -2.0, t.edge);
    cx.help_look(rune::HelpLook::system(dark).fill(t.pop).ink(t.ink).ring(1.0, t.line).radius(7.0));
    // A press leaves the keyboard where it is; Tab takes it to every control.
    cx.keyboard_focus_only();
    cx.press_on_return();
    let window = cx.window_size();
    let narrow = window.0 < NARROW;
    let root = col().key("root").w_full().h_full().fill(t.canvas).on_button(|s: &mut State, button, tx: &mut Tx| {
        let back = button == PointerButton::Back && s.has_library();
        if back {
            s.step_back(tx);
        }
        back
    });
    let maximized = cx.is_maximized();
    if !s.has_library() {
        return root.child(menus::welcome(s, t, maximized));
    }
    // The places notes are found are beside the list, which has the rest of the window.
    let sidebar = s.screen() == Screen::Browse && !narrow;
    let room = if sidebar { window.0 - side::WIDTH } else { window.0 };
    // The field at the bottom keeps to the margins of what is over it.
    let snug = narrow || sidebar;
    let screen = match s.screen() {
        Screen::Today => today::view(s, t, dark, maximized, window, narrow),
        Screen::Page => page::view(s, t, maximized, window.0, narrow),
        Screen::Browse => list::view(s, t, maximized, (room, window.1), narrow),
    };
    let ground = if s.screen() == Screen::Today { t.canvas } else { t.paper };
    let line = find::view(s, t, room, snug).unwrap_or_else(|| palette::line(s, t, room, snug));
    let main = col().key("main").grow(1.0).min_w(0.0).h_full().fill(ground).child(screen).child(line);
    let body = row().w_full().grow(1.0).min_h(0.0).children(sidebar.then(|| side::view(s, t))).child(main);
    let root = root.child(body).children(tools::view(s, t, cx, window));
    let root = match s.menu {
        Some(Menu::Note) => root.children(menus::note_menu(s, t)),
        Some(Menu::Row) => root.children(menus::row_menu(s, t)),
        Some(Menu::Folder) => root.children(menus::folder_menu(s, t)),
        Some(Menu::Format) => root.children(menus::format_menu(s, t, cx.window_layout("here"), window.1)),
        Some(Menu::Places) => root.child(side::places_menu(s, t, window.1)),
        Some(Menu::Workspace) => root.child(side::workspace_menu(s, t)),
        None => root,
    };
    // The settings show the size themselves.
    let root = root.children(s.said.filter(|_| s.dialog.is_none()).map(|(size, _)| said(t, size, window)));
    let root = root.children(palette::view(s, t, (room, window.1), snug));
    root.children(menus::dialog(s, t, dark, window))
}

fn shortcuts(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    if key.is_command('=') || key.is_command('+') {
        s.zoom_by(10, tx);
        return true;
    } else if key.is_command('-') {
        s.zoom_by(-10, tx);
        return true;
    } else if key.is_command('0') {
        s.zoom_by(100 - s.config.text_size(), tx);
        return true;
    }
    if s.dialog.is_some() || !s.has_library() {
        return false;
    }
    if key.is_command('k') && !key.mods.shift {
        palette::toggle(s);
        return true;
    }
    // On a Mac, Option with an arrow moves by words.
    let back = if cfg!(target_os = "macos") { key.is_command('[') } else { key.key == Key::Left && key.mods == Mods { alt: true, ..Mods::NONE } };
    if back || key.key == Key::BrowserBack {
        s.step_back(tx);
        return true;
    }
    if s.palette.is_some() {
        return false;
    }
    if key.is_command('n') {
        s.create(tx);
    } else if key.is_command('d') {
        s.open_day(tx);
    } else if key.is_command('f') && s.doc.is_some() && !key.mods.shift {
        find::open(s, tx);
    } else if key.is_command('f') {
        if s.screen() != Screen::Browse || s.filter == Filter::Calendar {
            s.go_browse(Filter::All, tx);
        }
        tx.focus(SEARCH, false);
        tx.select_all_text(SEARCH);
    } else if key.is_command(',') {
        s.show_settings();
    } else if key.is_command('s') {
        s.save();
    } else if key.is_command('/') && s.doc.as_ref().is_some_and(|d| !d.deleted) {
        table::close(s, tx);
        s.toggle_menu(Menu::Format);
    } else if key.is_command('l') && s.cell.is_none() {
        tools::mark_lines(s, "- [ ] ", tx);
    } else if s.menu.is_none() && key.key == Key::Escape {
        // One step at a time: what is open over the page, then the page itself.
        if tools::close(s) || table::close(s, tx) || tools::deselect(s) || find::close(s, tx) {
        } else if s.doc.is_none() && s.found.is_some() {
            s.clear_search();
        } else {
            s.back(tx);
        }
    } else if s.screen() == Screen::Browse && s.query.focused && s.menu.is_none() && key.key == Key::Enter {
        if s.filter == Filter::Tasks {
            // To the first task, which the next key can tick.
            list::first(s).into_iter().for_each(|task| tx.focus(task, true));
            return true;
        }
        let first = s.shown().next().map(|(_, n)| n.path.clone());
        if let Some(path) = first {
            let query = s.query.text.clone();
            if query.trim().is_empty() { s.open_to_write(&path, tx) } else { s.open_found(&path, &query, tx) }
        }
    } else {
        return false;
    }
    true
}

fn resized(s: &mut State, g: WindowGeometry, _: &mut Tx) -> bool {
    let side = |pixels: u32| (f64::from(pixels) / g.scale_factor) as f32;
    let size = (!g.maximized && !g.full_screen && g.physical_size.0 > 0).then(|| (side(g.physical_size.0), side(g.physical_size.1)));
    s.config.set_window(size, g.maximized);
    s.fold_places();
    false
}

/// Opens the newest note, for a screenshot.
fn scene_page(s: &mut State) {
    let first = s.shown().next().map(|(_, n)| n.path.clone());
    first.iter().for_each(|path| s.open(path));
    s.focus_page();
}

/// The app with its settings in `settings`, over the library at `root` or else the last one.
fn app(settings: PathBuf, root: Option<PathBuf>) -> App<State> {
    let (size, maximized) = Config::load(&settings).window();
    let size = size.map_or(SIZE, |(w, h)| (w.max(MIN_SIZE.0), h.max(MIN_SIZE.1)));
    let spec = AppSpec {
        min_size: Some(MIN_SIZE),
        setup: Some(|s: &mut State, waker| s.start(waker)),
        poll: Some(|s: &mut State, _, tx: &mut Tx| s.poll(tx)),
        // Pages for screenshots.
        scenes: &[
            ("dark", |s: &mut State| s.config.set_dark(Some(true))),
            ("light", |s: &mut State| s.config.set_dark(Some(false))),
            ("page", scene_page),
            ("browse", |s: &mut State| s.show_browse(Filter::All)),
            ("tasks", |s: &mut State| s.show_browse(Filter::Tasks)),
            ("calendar", |s: &mut State| s.show_browse(Filter::Calendar)),
            ("palette", palette::toggle),
            ("slash", |s: &mut State| {
                scene_page(s);
                if let Some(doc) = &mut s.doc {
                    doc.edit.set_caret(doc.edit.text.len());
                    doc.edit.insert("\n\n/");
                }
                tools::text_changed(s);
            }),
            ("selection", |s: &mut State| {
                scene_page(s);
                if let Some(doc) = &mut s.doc {
                    let line = penguin_core::md::line_at(&doc.edit.text, doc.edit.text.find("\n\n").map_or(0, |i| i + 2));
                    doc.edit.set_selection(line.start, line.end);
                }
            }),
            ("note-menu", |s: &mut State| {
                scene_page(s);
                s.menu = Some(Menu::Note);
            }),
            ("format", |s: &mut State| {
                scene_page(s);
                s.menu = Some(Menu::Format);
            }),
            ("places", |s: &mut State| {
                s.show_browse(Filter::All);
                s.menu = Some(Menu::Places);
            }),
            ("settings", |s: &mut State| s.show_settings()),
            ("history", |s: &mut State| {
                scene_page(s);
                s.show_history();
            }),
            ("workspaces", |s: &mut State| {
                s.show_browse(Filter::All);
                s.menu = Some(Menu::Workspace);
            }),
            ("bin", |s: &mut State| s.show_browse(Filter::Trash)),
            ("trash", |s: &mut State| {
                s.show_browse(Filter::Trash);
                let first = s.shown().next().map(|(_, n)| n.path.clone());
                first.iter().for_each(|path| s.open(path));
            }),
            ("empty", |s: &mut State| s.dialog = Some(Dialog::Empty)),
        ],
        ..AppSpec::without_init("Penguin Notes", size, view)
    };
    spec.with_init(move || State::new(&settings, root.as_deref()))
        .app_id(APP_ID)
        .maximized(maximized)
        // The page draws the only window buttons, whatever the desktop.
        .titlebar(Titlebar::new(48.0).controls(false).own_frame(true))
        // The weight text has on a Mac: Linux's own default is thinner.
        .font_smoothing(FontSmoothing::Windfoil)
        .on_key_capture(shortcuts)
        .on_window_geometry(resized)
        .on_focus(|s: &mut State, on, tx: &mut Tx| if on { s.refresh_soon(tx) } else { _ = s.save() })
        .on_close_request(|s: &mut State, _: &mut Tx| if s.finish() { CloseResponse::Close } else { CloseResponse::Defer })
        .on_close(|s: &mut State, _: &mut Tx| _ = s.finish())
        .on_quit_request(|s: &mut State, _: &mut Tx| if s.finish() { QuitResponse::Quit } else { QuitResponse::Defer })
}

/// `penguin-notes [FOLDER]` or `penguin-notes --version`
fn main() {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--version") {
        println!("Penguin Notes {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if std::env::args_os().nth(1).is_some_and(|arg| arg == update::INSTALL) {
        let folder = std::env::args_os().nth(2).unwrap_or_default();
        if let Err(e) = update::install_package(folder.as_ref()) {
            eprintln!("The update was not installed: {e}");
            std::process::exit(1);
        }
        return;
    }
    // Screenshots are taken beside an open window.
    if !cfg!(feature = "tooling") && !rune::single_instance(APP_ID) {
        return;
    }
    // The icon the build script put in the program.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    let settings = AppDirs::new(SETTINGS).map(|dirs| dirs.config().to_owned()).unwrap_or_default();
    let root = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.is_dir());
    let app = app(settings, root);
    remind::listen(app.handle());
    app.run();
}
