//! The Settings sheet: rows on cards, each with its control at the right.

use crate::state::State;
use crate::theme::{self, ACCENTS, Theme, style};
use crate::{from_left, icon_button, update};
use rune::tok::motion;
use rune::{Color, Cursor, El, ScrollSpec, Tx, col, el, row, text};
use std::path::{Path, PathBuf};

const WIDTH: f32 = 560.0;

fn section(t: &Theme, title: &'static str, rows: Vec<El>) -> El {
    let mut card = col().w_full().px(16.0).py(4.0).radius(12.0).fill(t.paper).border(1.0, t.line).shadow(1.0, 3.0, t.shade.alpha(t.shade.a * 0.5));
    for (i, item) in rows.into_iter().enumerate() {
        if i > 0 {
            card = card.child(el().w_full().h(1.0).fill(t.line));
        }
        card = card.child(item);
    }
    let title = text(title).font(style(12.0, 600.0, 16.0)).color(t.faint).pl(16.0);
    col().w_full().gap(8.0).child(title).child(card)
}

fn setting(t: &Theme, label: String, control: El) -> El {
    row().w_full().h(44.0).gap(12.0).items_center().child(from_left(text(label).font(style(14.0, 400.0, 20.0)).color(t.ink)).grow(1.0)).child(control)
}

pub fn button(t: &Theme, key: String, label: &'static str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .h(28.0)
        .px(12.0)
        .center()
        .radius(8.0)
        .fill(t.track)
        .cursor(Cursor::Pointer)
        .hover(t.raised)
        .child(text(label).font(style(13.0, 500.0, 18.0)).color(t.ink))
}

fn themes(s: &State, t: &Theme) -> El {
    const CHOICES: [(&str, &str, Option<bool>); 3] = [("theme-auto", "Auto", None), ("theme-light", "Light", Some(false)), ("theme-dark", "Dark", Some(true))];
    const SIZE: (f32, f32) = (68.0, 26.0);
    let now = CHOICES.iter().position(|c| c.2 == s.config.dark()).unwrap_or(0);
    let choices = CHOICES.iter().enumerate().map(|(i, &(key, label, dark))| {
        row()
            .key(key)
            .role("radio")
            .label(label)
            .checked(i == now)
            .focusable(true)
            .press_on_return()
            .size(SIZE.0, SIZE.1)
            .center()
            .radius(6.0)
            .focus_selected(i == now)
            .cursor(Cursor::Pointer)
            .child(text(label).font(style(13.0, 500.0, 18.0)).color(if i == now { t.ink } else { t.soft }))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.config.set_dark(dark);
                s.keep_settings();
                // The page changes at once, so the rest does too.
                tx.instant();
            })
    });
    let thumb = el()
        .key("thumb")
        .size(SIZE.0, SIZE.1)
        .absolute(2.0 + now as f32 * SIZE.0, 2.0)
        .radius(6.0)
        .fill(t.raised)
        .shadow(1.0, 3.0, t.shade)
        .lead(motion::LEAD, motion::DEFAULT);
    el().key("themes")
        .role("radiogroup")
        .label("Theme")
        .focus_group()
        .size(3.0 * SIZE.0 + 4.0, SIZE.1 + 4.0)
        .padding(2.0)
        .radius(8.0)
        .fill(t.track)
        .motion(motion::SNAPPY)
        .child(thumb)
        .child(row().children(choices))
}

fn accents(s: &State, t: &Theme, dark: bool) -> El {
    const DOT: f32 = 18.0;
    const GAP: f32 = 12.0;
    let now = s.accent();
    let ring = el().key("ring").size(DOT + 8.0, DOT + 8.0).absolute(now as f32 * (DOT + GAP) - 4.0, -4.0).radius(DOT / 2.0 + 4.0).border(2.0, t.edge);
    let dots = ACCENTS.iter().enumerate().map(|(i, accent)| {
        el().key(format!("accent-{}", accent.name))
            .role("radio")
            .label(accent.name)
            .checked(i == now)
            .focus_selected(i == now)
            .focusable(true)
            .press_on_return()
            // Not in the colour of the ring around the one that is used.
            .focus_ring(2.0, 2.0, t.ink)
            .size(DOT, DOT)
            .radius(DOT / 2.0)
            .fill(Color::srgb(if dark { accent.dark } else { accent.light }))
            .border(1.0, theme::theme(dark, i).edge)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.config.set_accent(accent.name);
                s.keep_settings();
                tx.color_motion(motion::CALM);
            })
    });
    row().role("radiogroup").label("Accent colour").focus_group().gap(GAP).pr(4.0).motion(motion::SNAPPY).child(ring).children(dots)
}

fn text_size(s: &State, t: &Theme) -> El {
    let step = |key: &'static str, label: &'static str, glyph, by| {
        icon_button(t, key, label, glyph)
            .size(30.0, 26.0)
            .radius(6.0)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut State, tx: &mut Tx| s.zoom_by(by, tx))
    };
    let size = text(format!("{} %", s.config.text_size())).font(style(13.0, 500.0, 18.0)).color(t.ink);
    row()
        .h(30.0)
        .padding(2.0)
        .items_center()
        .radius(8.0)
        .fill(t.track)
        .child(step("smaller", "Smaller (Ctrl+−)", &theme::MINIMIZE, -10))
        .child(row().w(54.0).center().child(size))
        .child(step("larger", "Larger (Ctrl++)", &theme::PLUS, 10))
}

fn show_folder(s: &mut State, tx: &mut Tx, path: &Path) {
    if std::fs::create_dir_all(path).is_err() || tx.open_path(path).is_err() {
        s.dialog = None;
        s.notice = Some("Could not open the folder".into());
    }
}

fn folders(s: &State, t: &Theme) -> Vec<El> {
    let root = &s.library.root;
    let others: Vec<PathBuf> = s.config.recent().into_iter().filter(|p| p != root).collect();
    let name = |path: &Path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // Folders of the same name are told apart by where they are.
        let twin = others.iter().chain([root]).filter(|p| p.file_name() == path.file_name()).count() > 1;
        let above = path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
        if twin { format!("{above}/{name}") } else { name }
    };
    let now = row()
        .gap(8.0)
        .items_center()
        .child(button(t, "show-folder".into(), crate::SHOW).on_press(|s: &mut State, tx: &mut Tx| {
            let root = s.library.root.clone();
            show_folder(s, tx, &root);
        }))
        .child(button(t, "choose".into(), "Add…").on_press(|s: &mut State, tx: &mut Tx| s.choose_library(tx)));
    let mut rows = vec![setting(t, name(root), now).help(root.display().to_string())];
    for path in &others {
        let (to, gone) = (path.clone(), path.clone());
        let open = button(t, format!("open:{}", path.display()), "Open").on_press(move |s: &mut State, tx: &mut Tx| {
            s.open_library(&to);
            s.place(tx);
        });
        let forget = icon_button(t, "forget", "Forget this folder. Its files stay.", &theme::CLOSE).size(28.0, 28.0).on_press(move |s: &mut State| {
            s.config.forget(&gone);
            s.keep_settings();
        });
        rows.push(setting(t, name(path), row().gap(4.0).items_center().child(open).child(forget)).help(path.display().to_string()));
    }
    let backups = button(t, "show-backups".into(), crate::SHOW).on_press(|s: &mut State, tx: &mut Tx| {
        let folder = s.config.backups(&s.library.root);
        show_folder(s, tx, &folder);
    });
    rows.push(setting(t, "Daily backups, kept for 14 days".into(), backups));
    rows
}

/// A setting that is on or off, which `set` changes.
fn switch(t: &Theme, key: &'static str, label: &'static str, on: bool, set: fn(&mut State, bool)) -> El {
    const KNOB: f32 = 20.0;
    let (track, knob, at) = if on { (t.edge, t.check, 18.0) } else { (t.track, t.raised, 2.0) };
    let knob = el().key(format!("knob-{key}")).size(KNOB, KNOB).absolute(at, 2.0).radius(KNOB / 2.0).fill(knob).shadow(1.0, 3.0, t.shade);
    let switch = el()
        .key(key)
        .role("switch")
        .label(label)
        .checked(on)
        .focusable(true)
        .press_on_return()
        .size(40.0, KNOB + 4.0)
        .radius(KNOB / 2.0 + 2.0)
        .fill(track)
        .cursor(Cursor::Pointer)
        .motion(motion::SNAPPY)
        .child(knob)
        .on_press(move |s: &mut State| {
            set(s, !on);
            s.keep_settings();
        });
    setting(t, label.into(), switch)
}

/// The version, and newer ones where this copy of the app can have them.
fn about(s: &State, t: &Theme) -> Vec<El> {
    let (words, more) = update::status(s);
    if !s.updates.able() {
        return vec![setting(t, words, el())];
    }
    let version = setting(t, words, update::control(s, t));
    let version = if let Some(more) = more { version.help(more) } else { version };
    let daily = switch(t, "updates", "Look for updates every day", s.config.updates(), |s, on| {
        s.config.set_updates(on);
        s.look_for_updates();
    });
    vec![version, daily]
}

pub fn view(s: &State, t: &Theme, dark: bool, window: (f32, f32)) -> El {
    let looks = vec![
        setting(t, "Theme".into(), themes(s, t)),
        setting(t, "Accent colour".into(), accents(s, t, dark)),
        setting(t, "Text size".into(), text_size(s, t)),
    ];
    let remind = switch(t, "reminders", "Remind me when a task with a time is due", s.config.reminders(), |s, on| s.config.set_reminders(on));
    let close = icon_button(t, "close-settings", "Close (Esc)", &theme::CLOSE).size(30.0, 30.0).on_press(|s: &mut State| s.dialog = None);
    let top = row()
        .w_full()
        .h(48.0)
        .px(10.0)
        .items_center()
        .child(el().w(30.0))
        .child(row().grow(1.0).center().child(text("Settings").font(style(14.0, 600.0, 20.0)).color(t.ink)))
        .child(close);
    let body = col().key("settings-body").w_full().max_h((window.1 - 96.0).max(200.0)).scroll(ScrollSpec { stick_bottom: false }).child(
        col()
            .w_full()
            .px(24.0)
            .pt(4.0)
            .pb(24.0)
            .gap(24.0)
            .child(section(t, "Appearance", looks))
            .child(section(t, "Tasks", vec![remind]))
            .child(section(t, "Workspaces", folders(s, t)))
            .child(section(t, "About", about(s, t))),
    );
    col()
        .key("dialog")
        .role("dialog")
        .label("Settings")
        .modal(true, |s: &mut State| s.dialog = None)
        .w(WIDTH.min(window.0 - 32.0))
        .radius(16.0)
        .fill(t.canvas)
        .border(1.0, t.line)
        .shadow(16.0, 48.0, t.shade.alpha((t.shade.a * 2.0).min(0.6)))
        .child(top)
        .child(body)
}
