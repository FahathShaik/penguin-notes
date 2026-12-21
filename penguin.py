#!/usr/bin/env python3
import json
import time
from datetime import date, datetime
from pathlib import Path

from gi.repository import Gio, GLib

from editor import Editor, Gdk, Gtk, Pango, css_font_family, resolve_font_family
from library import Library, export_html
from widgets import (
    LibraryEntry,
    ResponsiveLayout,
    box,
    button,
    clear,
    icon,
    label,
    menu,
    pad,
    refresh_icon_scale,
    refresh_themed_icons,
    scroll,
    separator,
    set_icon_tone,
    text_scale,
)
from workspace import Workspace
import daily

HERE = Path(__file__).resolve().parent
CONFIG = Path(GLib.get_user_config_dir()) / "penguin-notes" / "folder"
COMPACT_BREAKPOINT = 680
MEDIUM_BREAKPOINT = 980
COMPACT_TOOLBAR_WIDTH = 500
COMPACT_FIND_WIDTH = 440
RECENT_LIMIT = 10


class Window(Workspace, Gtk.ApplicationWindow):
    def __init__(self, app):
        self.state = self.load_state()
        self.recent_libraries = self.load_recents(self.state)
        super().__init__(
            application=app,
            title="Penguin Notes",
            default_width=self.state.get("width", 1190),
            default_height=self.state.get("height", 775),
        )
        if self.state.get("maximized"):
            self.maximize()
        self.set_icon_name("io.github.fahathshaik.penguin-notes")
        self.set_titlebar(Gtk.Box(visible=False))
        self.lib = self.note = self.timer = self.editor = None
        self.theme = self.state.get("theme", "system")
        self.font_size = max(13, min(28, int(self.state.get("font_size", 16))))
        self.positions = self.state.get("positions", {})
        self.family = resolve_font_family(self.state.get("family", "Default"))
        self.line_gap = self.state.get("line_gap", 8)
        self.hide_done = self.state.get("hide_done", True)
        self.sidebar_pref = bool(self.state.get("sidebar", True))
        self.sidebar_medium_override = None
        self.layout_mode = "wide"
        self.compact_view = "list"
        self._responsive_pending = False
        self._stay_in_list = False
        self._compact_tools = False
        self._compact_find = False
        self.backing_up = set()
        self.backup_timer = None
        self.dragged = self.saved_timeout = None
        self.focused = False
        self.font_css = Gtk.CssProvider()
        if display := Gdk.Display.get_default():
            Gtk.StyleContext.add_provider_for_display(
                display, self.font_css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION + 1
            )
        self._dpi_handler = None
        if settings := Gtk.Settings.get_default():
            self._dpi_handler = settings.connect("notify::gtk-xft-dpi", self._on_dpi_changed)
        self.apply_theme(self.theme, save=False)
        self.apply_font_size(self.font_size, save=False)
        self.connect("close-request", self.on_close)
        self.connect("destroy", self._cleanup_providers)
        self.welcome()
        if CONFIG.is_file():
            saved = CONFIG.read_text(encoding="utf8").strip()
            if saved:
                self.open_library(Path(saved), restore_note=self.state.get("last_note"))

    @staticmethod
    def state_path():
        return CONFIG.with_name("state.json")

    @classmethod
    def load_state(cls):
        path = cls.state_path()
        if path.is_file():
            try:
                data = json.loads(path.read_text(encoding="utf8"))
                if isinstance(data, dict):
                    return data
            except (OSError, UnicodeError, json.JSONDecodeError):
                pass
        return {}

    @staticmethod
    def load_recents(state):
        paths = state.get("recent_libraries")
        recent = []
        if isinstance(paths, list):
            for value in paths:
                if not isinstance(value, str) or "\0" in value:
                    continue
                path = Path(value)
                if path.is_absolute() and path not in recent:
                    recent.append(path)
                    if len(recent) == RECENT_LIMIT:
                        break
        return recent

    def save_state(self):
        if not self.lib:
            return
        width, height = self.get_default_size()
        if self.get_width() > 0 and not self.is_maximized():
            width, height = self.get_width(), self.get_height()
        self.remember_position()
        data = {
            "positions": self.positions, "family": self.family,
            "line_gap": self.line_gap, "hide_done": self.hide_done,
            "sidebar_width": self.state.get("sidebar_width", 220),
            "list_width": self.state.get("list_width", 278),
            "width": width,
            "height": height,
            "maximized": self.is_maximized(),
            "sidebar": self.sidebar_pref,
            "sort_title": getattr(self, "sort_title", False),
            "theme": getattr(self, "theme", "system"),
            "font_size": getattr(self, "font_size", 16),
            "last_note": self.lib.key(self.note) if self.note else None,
            "recent_libraries": [str(path) for path in self.recent_libraries],
        }
        try:
            path = self.state_path()
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps(data), encoding="utf8")
        except OSError:
            pass

    def on_close(self, *_):
        if not self.flush():
            return True
        self.save_state()
        if self.backup_timer:
            GLib.source_remove(self.backup_timer)
            self.backup_timer = None
        return False

    @staticmethod
    def system_prefers_dark():
        source = Gio.SettingsSchemaSource.get_default()
        if source and source.lookup("org.gnome.desktop.interface", True):
            scheme = Gio.Settings.new("org.gnome.desktop.interface").get_string(
                "color-scheme"
            )
            return scheme == "prefer-dark"
        return False

    def _cleanup_providers(self, *_):
        if self._dpi_handler and (settings := Gtk.Settings.get_default()):
            settings.disconnect(self._dpi_handler)
            self._dpi_handler = None
        if display := Gdk.Display.get_default():
            Gtk.StyleContext.remove_provider_for_display(display, self.font_css)

    def _on_dpi_changed(self, *_):
        refresh_icon_scale()
        self.apply_font_size(self.font_size, save=False)
        if hasattr(self, "root"):
            self.root.queue_resize()

    def apply_font_size(self, size, *, save=True):
        self.font_size = max(13, min(28, int(size)))
        source_size = max(12, self.font_size - 1)
        family = css_font_family(self.family)
        editor_pt = self.font_size * 0.75
        source_pt = source_size * 0.75
        self.font_css.load_from_string(
            f".editor {{ font-size: {editor_pt:.2f}pt; {family} }} "
            f".editor.source {{ font-size: {source_pt:.2f}pt; }} "
            f".reading {{ font-size: {editor_pt:.2f}pt; {family} }}"
        )
        if self.editor:
            self.editor.set_pixels_below_lines(self.line_gap)
            self.editor.set_pixels_inside_wrap(self.line_gap // 2)
            self.editor.b.get_tag_table().lookup("task").props.pixels_inside_wrap = self.line_gap // 2
            self.editor.set_font_size(self.font_size, text_scale())
        if save:
            self.save_state()

    def adjust_font(self, delta):
        self.apply_font_size(self.font_size + delta)

    def reset_font(self):
        self.apply_font_size(16)

    def cycle_theme(self):
        next_theme = {"system": "light", "light": "dark", "dark": "system"}[self.theme]
        self.apply_theme(next_theme)

    def _update_theme_button(self):
        btn = getattr(self, "theme_btn", None)
        if not btn:
            return
        icon_name = {"system": "monitor", "light": "sun", "dark": "moon"}[self.theme]
        tip = {
            "system": "Theme: System (click for Light)",
            "light": "Theme: Light (click for Dark)",
            "dark": "Theme: Dark (click for System)",
        }[self.theme]
        btn.set_child(icon(icon_name, size=15))
        btn.set_tooltip_text(tip)

    def apply_theme(self, mode, *, save=True):
        self.theme = mode if mode in ("system", "light", "dark") else "system"
        dark = (
            self.system_prefers_dark()
            if self.theme == "system"
            else self.theme == "dark"
        )
        if dark:
            self.add_css_class("dark")
        else:
            self.remove_css_class("dark")
        refresh_themed_icons(dark)
        self._update_theme_button()
        settings = Gtk.Settings.get_default()
        if settings:
            settings.set_property("gtk-application-prefer-dark-theme", dark)
        if self.editor:
            self.editor.set_dark(dark)
        if save:
            self.save_state()

    def welcome(self):
        outer = box(True, css="welcome-screen")
        bar = Gtk.WindowHandle()
        bar.add_css_class("bar")
        bar.set_child(Gtk.WindowControls(
            side=Gtk.PackType.END, halign=Gtk.Align.END, valign=Gtk.Align.CENTER
        ))
        outer.append(bar)
        content = box(True, 14)
        content.set_valign(Gtk.Align.CENTER)
        content.set_vexpand(True)
        content.set_halign(Gtk.Align.CENTER)
        logo = icon("penguin", 96)
        logo.set_margin_bottom(6)
        content.append(logo)
        welcome_title = label("Penguin Notes", "welcome")
        welcome_title.set_halign(Gtk.Align.CENTER)
        content.append(welcome_title)
        detail = label(
            "A quiet local workspace for plain Markdown notes.\nChoose a folder to open your library.",
            "welcome-sub",
        )
        detail.set_justify(Gtk.Justification.CENTER)
        detail.set_halign(Gtk.Align.CENTER)
        content.append(detail)
        choose = button(None, "Choose a notes folder", self.choose, "Choose folder…")
        choose.add_css_class("primary")
        choose.set_halign(Gtk.Align.CENTER)
        choose.set_margin_top(12)
        content.append(choose)
        outer.append(content)
        self.set_child(outer)

    def choose(self):
        if not self.flush():
            return
        dialog = Gtk.FileDialog(title="Choose your Penguin Notes folder")

        def picked(dialog, result):
            try:
                path = dialog.select_folder_finish(result).get_path()
            except GLib.Error:
                return
            if path:
                self.open_library(Path(path))

        dialog.select_folder(self, None, picked)

    def error(self, message):
        dialog, body, actions = self.note_dialog("Penguin Notes", str(message), "Close")
        body.append(actions)
        dialog.present()

    def open_library(self, path, restore_note=None):
        if not self.flush():
            return
        try:
            if not path.is_dir():
                raise ValueError(f"Folder unavailable: {path}\nCheck the folder or reconnect the drive and try again.")
            lib = Library(path)
            CONFIG.parent.mkdir(parents=True, exist_ok=True)
            CONFIG.write_text(str(lib.root))
        except (OSError, ValueError) as error:
            self.error(error)
            return
        self.remember_position()
        self.lib = lib
        self.recent_libraries = [
            lib.root, *(p for p in self.recent_libraries if p != lib.root)
        ][:RECENT_LIMIT]
        self.dragged = None
        self.backup_folder = CONFIG.parent / "backups" / daily.library_id(lib.root)
        self.focused = False
        self.set_title("Penguin Notes — " + lib.root.name)
        self.note = None
        self.scope = None
        self.query = ""
        self.sort_title = bool(self.state.get("sort_title", False))
        self.build()
        preferred = None
        if isinstance(restore_note, str) and restore_note:
            restore_note = daily.portable_key(restore_note)
            for candidate in lib.notes:
                if lib.key(candidate) == restore_note:
                    preferred = candidate
                    break
        self.select_scope(None, preferred)
        self.save_state()
        if self.get_application():
            self.backup_now()
            if not self.backup_timer:
                self.backup_timer = GLib.timeout_add_seconds(3600, self.periodic_backup)
        if lib.errors:
            self.error(f"Could not read {len(lib.errors)} item(s).\n{lib.errors[0]}")

    def bar(self, parent):
        handle = Gtk.WindowHandle()
        row = box(gap=4, css="bar")
        handle.set_child(row)
        parent.append(handle)
        return row

    def _pane_widths(self):
        scale = max(1.0, text_scale())
        min_side = min(380, round(220 * scale))
        min_list = min(480, round(278 * scale))
        side_w = max(min_side, min(440, self.state.get("sidebar_width", min_side)))
        list_w = max(min_list, min(560, self.state.get("list_width", min_list)))
        return side_w, list_w

    def build(self):
        root = box()
        self.root = root
        root.set_layout_manager(ResponsiveLayout(self._pane_widths))
        self.set_child(root)
        self.side = box(True, css="sidebar")
        self.side.set_hexpand(False)
        self.resize_pane(self.side, "sidebar_width", 220, 440)
        root.append(self.side)
        header = self.bar(self.side)
        header.add_css_class("pane-header")
        header.set_spacing(8)
        header.append(icon("penguin", 24))
        header.append(label("Penguin Notes", "brand-title", True))
        header.append(button("commands", "Commands and notes  Ctrl+K", self.commands, size=16))
        self.side_controls = Gtk.WindowControls(side=Gtk.PackType.END, valign=Gtk.Align.CENTER)
        self.side_controls.set_visible(False)
        header.append(self.side_controls)
        self.nav = pad(box(True, 2), 10)
        self.nav.set_margin_top(14)
        self.nav.set_margin_bottom(10)
        self.side.append(scroll(self.nav))
        self.trash_nav = pad(box(True), 10)
        self.trash_nav.set_margin_bottom(8)
        self.side.append(self.trash_nav)

        side_footer = box(gap=4, css="sidebar-footer")
        lib_row = box(gap=7)
        lib_row.append(icon("folder", 14, tone="muted"))
        lib_name = label(self.lib.root.name or "Library", "footer-label", True)
        lib_name.set_tooltip_text(str(self.lib.root))
        lib_row.append(lib_name)
        lib_btn = menu("folder", "Library settings", self.library_items)
        lib_btn.set_direction(Gtk.ArrowType.UP)
        lib_btn.set_child(lib_row)
        lib_btn.set_hexpand(True)
        lib_btn.add_css_class("library-btn")
        side_footer.append(lib_btn)
        self.theme_btn = button("monitor", "Cycle theme", self.cycle_theme, size=15)
        self.theme_btn.add_css_class("theme-toggle")
        side_footer.append(self.theme_btn)
        self._update_theme_button()
        self.side.append(side_footer)

        middle = box(True, css="middle")
        middle.set_hexpand(False)
        self.middle = middle
        self.resize_pane(middle, "list_width", 278, 560)
        root.append(middle)
        top = self.bar(middle)
        top.add_css_class("pane-header")
        top.set_spacing(3)
        top.append(button("panel-left", "Toggle sidebar", self.toggle_side, size=16))
        title_wrap = box(gap=6)
        title_wrap.set_hexpand(True)
        title_wrap.set_valign(Gtk.Align.CENTER)
        self.heading = label("", "pane-title", True)
        self.count = label("", "count-badge")
        self.count.set_valign(Gtk.Align.CENTER)
        title_wrap.append(self.heading)
        title_wrap.append(self.count)
        top.append(title_wrap)
        top.append(
            menu(
                "ellipsis",
                "Sort and folder actions",
                self.list_menu_items,
                size=16,
            )
        )
        self.compose = button("square-pen", "New note  Ctrl+N", self.new, size=16)
        top.append(self.compose)
        self.middle_controls = Gtk.WindowControls(side=Gtk.PackType.END, valign=Gtk.Align.CENTER)
        self.middle_controls.set_visible(False)
        top.append(self.middle_controls)

        search_wrap = pad(box(True), 12)
        search_wrap.set_margin_top(14)
        search_wrap.set_margin_bottom(6)
        self.search = Gtk.SearchEntry(placeholder_text="Search notes…", width_chars=8)
        self.search_pending = None
        self.search.connect("changed", self.queue_search)
        search_wrap.append(self.search)
        middle.append(search_wrap)

        self.row_cache = {}
        self.group_cache = {}
        self.collapsed_groups = {}
        self.collapsed_search = set()
        self.stamp_cache = {}
        self.empty_list_label = None
        self.search_limit = 24
        self.more_results = button(None, None, self.show_more, "Show more results")
        self.rows = pad(box(True, 2), 10)
        self.rows.set_margin_bottom(14)
        middle.append(scroll(self.rows))

        main = box(True, css="paper")
        main.set_hexpand(True)
        self.main = main
        root.append(main)
        tools = self.bar(main)
        tools.add_css_class("pane-header")
        tools.set_spacing(2)
        self.back_btn = button("chevron-left", "Back to notes", self.back_to_list, size=16)
        self.back_btn.set_visible(False)
        tools.append(self.back_btn)
        tools.append(
            button("calendar-days", "Open today’s note  Ctrl+D", self.today, size=16)
        )
        self.exit_focus = button("panel-left", "Exit focus mode  F11", self.focus_mode)
        self.exit_focus.set_visible(False)
        tools.append(self.exit_focus)
        tools.append(label("", expand=True))
        self.tools = box(gap=2, css="toolbar-group")
        self.tools.set_valign(Gtk.Align.CENTER)
        tools.append(self.tools)
        self.restore_btn = button(None, "Restore note", self.restore, "Restore note")
        self.restore_btn.add_css_class("restore")
        tools.append(self.restore_btn)
        aa = menu(None, "Text formatting", self.formats, "Aa")
        aa.add_css_class("aa-btn")
        self.tools.append(aa)
        self._quick_format_widgets = []
        for name, tip, marker in [
            ("bold", "Bold  Ctrl+B", "**"),
            ("italic", "Italic  Ctrl+I", "*"),
        ]:
            btn = button(name, tip, lambda m=marker: self.editor.format(m), size=15)
            self.tools.append(btn)
            self._quick_format_widgets.append(btn)
        sep = separator()
        self.tools.append(sep)
        self._quick_format_widgets.append(sep)
        for name, tip, marker in [
            ("list-checks", "Checklist  Ctrl+Shift+C", "- [ ] "),
            ("list", "Bulleted list", "- "),
        ]:
            btn = button(name, tip, lambda m=marker: self.editor.format(m), size=15)
            self.tools.append(btn)
            self._quick_format_widgets.append(btn)
        self.source_btn = button(
            "code", "Toggle Markdown source  Ctrl+M", self.toggle_source, size=15
        )
        self.tools.append(self.source_btn)
        self._quick_format_widgets.append(self.source_btn)
        tools.append(label("", expand=True))
        self.actions = menu("ellipsis", "Note actions", self.note_items, size=16)
        tools.append(self.actions)
        self.delete = button(
            "trash-2", "Move to Recently Deleted", self.trash_or_delete, size=16
        )
        self.delete.add_css_class("danger-btn")
        tools.append(self.delete)
        self.control_separator = separator()
        tools.append(self.control_separator)
        tools.append(Gtk.WindowControls(side=Gtk.PackType.END, valign=Gtk.Align.CENTER))
        self.warning = label("", "warning", True)
        self.warning.set_vexpand(False)
        self.warning.set_visible(False)
        main.append(self.warning)

        self.find_bar = box(True, 6, "find-bar")
        self.find_row = box(gap=6)
        self.replace_row = box(gap=6)
        self.find_bar.append(self.find_row)
        self.find_bar.append(self.replace_row)
        self.find_bar.set_visible(False)
        self.find_entry = Gtk.Entry(placeholder_text="Find in note…", hexpand=True, width_chars=8)
        self.find_entry.connect("changed", lambda *_: self.update_find())
        self.find_count = label("", "find-count")
        self.replace_entry = Gtk.Entry(placeholder_text="Replace with…", hexpand=True, width_chars=8)
        self.find_prev = button(None, "Previous match", lambda: self.step_find(-1), "‹")
        self.find_next = button(None, "Next match", lambda: self.step_find(1), "›")
        self.replace_btn = button(
            None, "Replace current match", self.replace_one, "Replace"
        )
        self.replace_all_btn = button(
            None, "Replace all matches", self.replace_all_matches, "Replace all"
        )
        find_close = button(None, "Close  Esc", self.close_find, "✕")
        find_actions = box(gap=4)
        replace_actions = box(gap=4)
        find_actions.set_halign(Gtk.Align.END)
        replace_actions.set_halign(Gtk.Align.END)
        self.find_row.append(self.find_entry)
        self.find_row.append(find_actions)
        self.replace_row.append(self.replace_entry)
        self.replace_row.append(replace_actions)
        self.find_count.set_hexpand(True)
        self.find_count.set_xalign(0.5)
        self.replace_btn.set_hexpand(True)
        self.replace_all_btn.set_hexpand(True)
        for widget in (self.find_count, self.find_prev, self.find_next, find_close):
            find_actions.append(widget)
        replace_actions.append(self.replace_btn)
        replace_actions.append(self.replace_all_btn)

        def on_find_key(_ctrl, key, _code, state):
            if key == Gdk.KEY_Escape:
                self.close_find()
                return True
            if key in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
                self.step_find(-1 if (state & Gdk.ModifierType.SHIFT_MASK) else 1)
                return True
            return False

        def on_replace_key(_ctrl, key, _code, _state):
            if key == Gdk.KEY_Escape:
                self.close_find()
                return True
            if key in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
                self.replace_one()
                return True
            return False

        fk = Gtk.EventControllerKey()
        fk.connect("key-pressed", on_find_key)
        self.find_entry.add_controller(fk)
        rk = Gtk.EventControllerKey()
        rk.connect("key-pressed", on_replace_key)
        self.replace_entry.add_controller(rk)
        main.append(self.find_bar)

        self.meta_bar = box(gap=8, css="note-meta")
        self.stamp = label("", "date")
        self.meta_bar.append(self.stamp)
        self.state_pill = label("", "state-pill")
        self.state_pill.set_valign(Gtk.Align.CENTER)
        self.meta_bar.append(self.state_pill)
        self.stack = Gtk.Stack(vexpand=True)
        editor_box = box(True)
        editor_box.append(self.meta_bar)
        self.editor = Editor(
            self.edited,
            open_link=self.open_link,
            on_margin=self._sync_meta_margin,
        )
        self.editor.edit_table = self.insert_table
        self.editor.image_root = self.lib.root
        self.editor.connect("paste-clipboard", self.paste_image)
        self.editor.set_vexpand(True)
        editor_box.append(self.editor)
        self.apply_theme(self.theme, save=False)
        self.apply_font_size(self.font_size, save=False)
        self.area = scroll(editor_box)
        self.editor.viewport = self.area.get_vadjustment()
        self.editor.viewport.connect("value-changed", lambda *_: self.editor.queue_draw())
        self.stack.add_named(self.area, "edit")
        empty = box(True, 12)
        empty.set_valign(Gtk.Align.CENTER)
        empty.set_halign(Gtk.Align.CENTER)
        empty_icon = icon("penguin", 68)
        empty_icon.set_margin_bottom(4)
        empty.append(empty_icon)
        self.empty_text = label("No notes yet", "big")
        self.empty_text.set_halign(Gtk.Align.CENTER)
        empty.append(self.empty_text)
        self.empty_sub = label("", "dim")
        self.empty_sub.set_halign(Gtk.Align.CENTER)
        empty.append(self.empty_sub)
        self.empty_action = button(None, None, self.empty_action_clicked)
        self.empty_action.add_css_class("primary")
        self.empty_action.set_margin_top(6)
        self.empty_action.set_halign(Gtk.Align.CENTER)
        empty.append(self.empty_action)
        self.stack.add_named(empty, "empty")
        self.status_bar = box(gap=10, css="status-bar")
        self.status = label("", "status")
        self.status.set_ellipsize(Pango.EllipsizeMode.START)
        self.status.set_width_chars(1)
        self.status.set_max_width_chars(45)
        self.status_bar.append(self.status)
        overlay = Gtk.Overlay()
        overlay.set_child(self.stack)
        self.status_bar.set_valign(Gtk.Align.END)
        self.status_bar.set_halign(Gtk.Align.END)
        self.status_bar.set_can_target(False)
        overlay.add_overlay(self.status_bar)
        main.append(overlay)
        self._sync_responsive_layout()

    @staticmethod
    def layout_mode_for(width):
        if width < COMPACT_BREAKPOINT:
            return "compact"
        if width < MEDIUM_BREAKPOINT:
            return "medium"
        return "wide"

    def do_size_allocate(self, width, height, baseline):
        Gtk.Window.do_size_allocate(self, width, height, baseline)
        if width <= 0 or not self.lib or not hasattr(self, "main"):
            return
        mode = self.layout_mode_for(width)
        main_w = self.main.get_width() if self.main.get_visible() else width
        compact_tools = main_w > 0 and main_w < COMPACT_TOOLBAR_WIDTH
        compact_find = main_w > 0 and main_w < COMPACT_FIND_WIDTH
        if (
            mode != self.layout_mode
            or compact_tools != self._compact_tools
            or compact_find != self._compact_find
        ) and not self._responsive_pending:
            self._responsive_pending = True
            GLib.idle_add(self._on_responsive_tick)

    def _on_responsive_tick(self):
        self._responsive_pending = False
        if self.lib and hasattr(self, "main"):
            self._sync_responsive_layout()
        return False

    def _sync_responsive_layout(self, width=None):
        if not hasattr(self, "side"):
            return
        if width is None:
            width = self.get_width() or self.get_default_size()[0] or 1190
        previous = self.layout_mode
        mode = self.layout_mode_for(width)
        self.layout_mode = mode
        if mode == "wide":
            self.sidebar_medium_override = None
        if mode == "compact" and previous != "compact":
            self.compact_view = "editor" if self.note else "list"

        if self.focused:
            show_side, show_mid, show_main = False, False, True
        elif mode == "compact":
            show_side = self.compact_view == "sidebar"
            show_mid = self.compact_view == "list"
            show_main = self.compact_view == "editor"
        elif mode == "medium":
            show_side = bool(self.sidebar_medium_override)
            show_mid, show_main = True, True
        else:
            show_side = self.sidebar_pref
            show_mid, show_main = True, True

        self.side.set_visible(show_side)
        self.middle.set_visible(show_mid)
        self.main.set_visible(show_main)
        self.exit_focus.set_visible(self.focused)
        self.back_btn.set_visible(mode == "compact" and not self.focused)
        self.side_controls.set_visible(mode == "compact" and show_side)
        self.middle_controls.set_visible(mode == "compact" and show_mid)

        main_w = self.main.get_width() if show_main and self.main.get_width() > 0 else width
        compact_tools = main_w < COMPACT_TOOLBAR_WIDTH
        self._compact_tools = compact_tools
        for widget in self._quick_format_widgets:
            widget.set_visible(not compact_tools)
        compact_find = main_w < COMPACT_FIND_WIDTH
        self._compact_find = compact_find
        orient = Gtk.Orientation.VERTICAL if compact_find else Gtk.Orientation.HORIZONTAL
        self.find_row.set_orientation(orient)
        self.replace_row.set_orientation(orient)

    def back_to_list(self):
        self.compact_view = "list"
        self._sync_responsive_layout()

    def empty_action_clicked(self):
        if self.query:
            self.select_scope(self.scope)
        elif self.scope in ("trash", "Pinned"):
            self.select_scope(None)
        else:
            self.new()

    def _sync_meta_margin(self, margin):
        if hasattr(self, "meta_bar"):
            self.meta_bar.set_margin_start(margin)
            self.meta_bar.set_margin_end(margin)

    def forget_library(self, path):
        if path in self.recent_libraries:
            self.recent_libraries.remove(path)
            self.save_state()

    def library_items(self):
        next_theme = {"system": "light", "light": "dark", "dark": "system"}[self.theme]
        theme_label = {
            "system": "Theme: System (switch to Light)",
            "light": "Theme: Light (switch to Dark)",
            "dark": "Theme: Dark (switch to System)",
        }[self.theme]
        recent = [
            LibraryEntry(path, lambda p=path: self.open_library(p),
                         lambda p=path: self.forget_library(p))
            for path in self.recent_libraries if path != self.lib.root
        ]
        return [
            LibraryEntry(self.lib.root, lambda: Gio.AppInfo.launch_default_for_uri(
                self.lib.root.as_uri(), None
            )),
            ("Choose another folder…", self.choose),
            *recent,
            "Workspace",
            ("Commands and notes", self.commands, "Ctrl+K"),
            ("New folder…", self.new_folder),
            ("Focus mode", self.focus_mode, "F11"),
            ("Writing preferences…", self.typography),
            ("Set up global capture…", self.global_capture),
            ("Reload from disk", self.reload),
            "Backups",
            ("Back up now", lambda: self.backup_now(True)),
            ("Open backups", self.open_backups),
            "Appearance",
            (theme_label, lambda: self.apply_theme(next_theme)),
            (f"Larger text  ({self.font_size}pt)", lambda: self.adjust_font(1)),
            ("Smaller text", lambda: self.adjust_font(-1)),
            ("Reset text size", self.reset_font),
        ]

    def list_menu_items(self):
        items = [
            ("New from template…", self.templates),
            ("Quick capture…", self.capture),
            (
                "Sort by title" if not self.sort_title else "Sort by date",
                self.sort,
            ),
            ("Reload from disk", self.reload),
        ]
        if isinstance(self.scope, Path) and self.scope != self.lib.root:
            items.extend(self.folder_actions(self.scope))
        if self.scope == "trash" and any(self.deleted(n) for n in self.lib.notes):
            items.append(("Empty Recently Deleted…", self.empty_trash))
        return items

    def formats(self):
        return [
            ("Insert image…", self.image),
            ("Insert or edit table…", self.insert_table),
            ("Link to note…", self.insert_link),
            ("Reading view", self.preview),
        ] + [
            (name, lambda value=marker: self.editor.format(value))
            for name, marker in [
                ("Title", "# "),
                ("Heading", "## "),
                ("Subheading", "### "),
                ("Bold", "**"),
                ("Italic", "*"),
                ("Strikethrough", "~~"),
                ("Inline code", "`"),
                ("Quote", "> "),
                ("Numbered list", "1. "),
                ("Bulleted list", "- "),
                ("Checklist", "- [ ] "),
            ]
        ]

    def note_items(self):
        if not self.note:
            return []
        if self.deleted(self.note):
            return [
                ("Restore note", self.restore),
                ("Delete permanently…", self.delete_permanently),
            ]
        pinned = self.lib.key(self.note) in self.lib.pinned
        return [
            ("Unpin note" if pinned else "Pin note", self.pin),
            ("Reading view", self.preview),
            ("Version history…", self.history),
            ("Insert image…", self.image),
            ("Insert or edit table…", self.insert_table),
            ("Link to note…", self.insert_link),
            ("Rename file…", self.rename_note),
            ("Show in Files", self.show_in_files),
            ("Duplicate note", self.duplicate_note),
            ("Find in note…", self.open_find),
            ("Copy Markdown", lambda: self.get_clipboard().set(self.note.text)),
            ("Export as HTML…", self.export_note),
            ("Undo", self.editor.b.undo),
            ("Redo", self.editor.b.redo),
        ] + [
            ("Move to " + self.folder_name(f), lambda dest=f: self.move(dest))
            for f in self.lib.folders
            if f != self.note.path.parent
        ]

    def toggle_side(self):
        if self.focused:
            self.focus_mode()
            return
        if self.layout_mode == "compact":
            self.compact_view = "list" if self.compact_view == "sidebar" else "sidebar"
            self._sync_responsive_layout()
            return
        if self.layout_mode == "medium":
            self.sidebar_medium_override = not self.side.get_visible()
            self._sync_responsive_layout()
            return
        self.sidebar_pref = not self.sidebar_pref
        self._sync_responsive_layout()
        self.save_state()

    def toggle_source(self):
        if not self.note:
            return
        self.editor.source = not self.editor.source
        (
            self.editor.add_css_class
            if self.editor.source
            else self.editor.remove_css_class
        )("source")
        (
            self.source_btn.add_css_class
            if self.editor.source
            else self.source_btn.remove_css_class
        )("active")
        self.editor.render()
        self.update_status()
        if self.layout_mode == "compact" and note is not None and not self._stay_in_list:
            self.compact_view = "editor"
            self._sync_responsive_layout()
        elif self.layout_mode == "compact" and note is None and self.compact_view == "editor":
            self.compact_view = "list"
            self._sync_responsive_layout()
        self.editor.grab_focus()

    def folder_name(self, path):
        return (
            "Notes" if path == self.lib.root else str(path.relative_to(self.lib.root))
        )

    def deleted(self, note):
        return self.lib.is_deleted(note)

    def nav_row(self, name, scope, count, image, tone="auto"):
        row = box(gap=8)
        row.append(icon(image, size=15, tone=tone))
        row.append(label(name, expand=True))
        if count:
            row.append(label(str(count), "nav-count"))
        item = button(None, name, lambda: self.navigate(scope))
        item.set_child(row)
        item.add_css_class("folder")
        if self.scope == scope:
            item.add_css_class("chosen")
        if isinstance(scope, Path):
            self.folder_drop(item, scope)
            if scope != self.lib.root:
                self.folder_context(item, scope)
        self.nav_buttons[scope] = item
        (self.trash_nav if scope == "trash" else self.nav).append(item)

    def sidebar(self):
        clear(self.nav)
        clear(self.trash_nav)
        self.nav_buttons = {}
        active = [n for n in self.lib.notes if not self.deleted(n)]
        self.nav_row("All Notes", None, len(active), "folders", tone="auto")
        for title, symbol, fn in (
            ("Today", "calendar-days", self.today),
            ("Tasks", "list-checks", self.task_view),
        ):
            action = button(None, title, fn)
            row = box(gap=8)
            row.append(icon(symbol, 15, "muted"))
            row.append(label(title, expand=True))
            action.set_child(row)
            action.add_css_class("folder")
            self.nav.append(action)
        self.nav_row("Pinned", "Pinned", len(self.lib.pinned), "pin", tone="muted")
        self.nav_row(
            "Recently Deleted",
            "trash",
            len(self.lib.notes) - len(active),
            "trash-2",
            tone="danger" if self.scope == "trash" else "muted",
        )
        if self.lib.folders:
            folders = box(css="folder-heading")
            folders.append(label("Folders", "section", True))
            folders.append(button("folder-plus", "New folder", self.new_folder, size=15, tone="muted"))
            self.nav.append(folders)
            for folder in self.lib.folders:
                self.nav_row(
                    self.folder_name(folder),
                    folder,
                    sum(n.path.parent == folder for n in active),
                    "folder",
                    tone="muted",
                )
        tags = sorted(set().union(*(n.tags for n in active)))
        if tags:
            self.nav.append(label("Tags", "section"))
            flow = Gtk.FlowBox(
                selection_mode=Gtk.SelectionMode.NONE,
                homogeneous=False,
                row_spacing=5,
                column_spacing=5,
                min_children_per_line=1,
                max_children_per_line=12,
            )
            flow.add_css_class("tag-flow")
            flow.set_margin_start(4)
            flow.set_margin_end(4)
            for tag in tags:
                scope = "#" + tag
                chip = button(
                    None, scope, lambda s=scope: self.navigate(None if self.scope == s else s), scope
                )
                chip.get_child().set_ellipsize(Pango.EllipsizeMode.END)
                chip.get_child().set_max_width_chars(18)
                chip.add_css_class("chip")
                chip.set_halign(Gtk.Align.START)
                if self.scope == scope:
                    chip.add_css_class("chosen")
                self.nav_buttons[scope] = chip
                flow.append(chip)
                if flow_child := chip.get_parent():
                    flow_child.set_focusable(False)
            self.nav.append(flow)

    def matches(self):
        scope = self.scope
        query = self.query
        trash_scope = scope == "trash"
        folder_scope = scope if isinstance(scope, Path) else None
        tag_scope = (
            scope[1:] if isinstance(scope, str) and scope.startswith("#") else None
        )
        is_deleted = self.lib.is_deleted

        def match(n):
            if is_deleted(n) != trash_scope:
                return False
            if scope == "Pinned" and self.lib.key(n) not in self.lib.pinned:
                return False
            if folder_scope is not None and n.path.parent != folder_scope:
                return False
            if tag_scope is not None and tag_scope not in n.tags:
                return False
            return not query or query in n.search_text

        pinned = self.lib.pinned
        lib_key = self.lib.key
        sort_title = self.sort_title
        return sorted(
            filter(match, self.lib.notes),
            key=lambda n: (
                lib_key(n) not in pinned,
                n.title.casefold() if sort_title else -n.modified,
            ),
        )

    def folded_groups(self):
        if self.query:
            return self.collapsed_search
        return self.collapsed_groups.setdefault(self.scope, set())

    def toggle_group(self, category):
        folded = self.folded_groups()
        folded.symmetric_difference_update({category})
        header = self.group_cache[category]
        expanded = category not in folded
        self.set_group_arrow(header, expanded)
        row = header.get_next_sibling()
        while row and row.has_css_class("note"):
            row.set_visible(expanded)
            row = row.get_next_sibling()

    @staticmethod
    def set_group_arrow(header, expanded):
        arrow = header.get_child().get_last_child()
        arrow.set_from_icon_name("pan-down-symbolic" if expanded else "pan-end-symbolic")
        header.update_state([Gtk.AccessibleState.EXPANDED], [int(expanded)])

    def list_notes(self, notes):
        children = []
        self.heading.set_text(
            self.folder_name(self.scope)
            if isinstance(self.scope, Path)
            else "Recently Deleted"
            if self.scope == "trash"
            else self.scope or "All Notes"
        )
        self.heading.set_tooltip_text(self.heading.get_text())
        self.compose.set_visible(self.scope != "trash")
        self.count.set_text(str(len(notes)))
        show_folder = not isinstance(self.scope, Path)
        group = None
        folded = self.folded_groups()
        today_ord = date.today().toordinal()
        pinned = self.lib.pinned
        lib_key = self.lib.key
        is_deleted = self.lib.is_deleted
        sort_title = self.sort_title
        visible_notes = notes[:self.search_limit] if self.query else notes
        for n in visible_notes:
            key = lib_key(n)
            stamp_cached = self.stamp_cache.get(id(n))
            if stamp_cached is None or stamp_cached[0] != n.modified or stamp_cached[1] != today_ord:
                stamp = datetime.fromtimestamp(n.modified)
                age = today_ord - stamp.date().toordinal()
                date_label = stamp.strftime("%-I:%M %p" if age == 0 else "%-d %b")
                month_label = stamp.strftime("%B %Y")
                self.stamp_cache[id(n)] = (n.modified, today_ord, age, date_label, month_label)
            else:
                _, _, age, date_label, month_label = stamp_cached
            category = (
                "Pinned"
                if key in pinned
                else "Notes"
                if sort_title
                else "Today"
                if age <= 0
                else "Yesterday"
                if age == 1
                else "Previous 7 Days"
                if age <= 7
                else "Previous 30 Days"
                if age <= 30
                else month_label
            )
            if group != category:
                header = self.group_cache.get(category)
                if header is None:
                    header = button(None, None, lambda name=category: self.toggle_group(name))
                    header.add_css_class("note-group")
                    content = box(gap=5)
                    content.set_halign(Gtk.Align.START)
                    content.append(label(category, "group"))
                    content.append(Gtk.Image(pixel_size=12, css_classes=["group"]))
                    header.set_child(content)
                    self.group_cache[category] = header
                expanded = category not in folded
                self.set_group_arrow(header, expanded)
                children.append(header)
                group = category
            # Keep the GTK subtree while its displayed data is unchanged.
            folder = n.path.parent
            if is_deleted(n):
                folder = self.lib.root / folder.relative_to(self.lib.trash)
            folder_label = self.folder_name(folder)
            signature = (n.title, n.preview, date_label, folder_label, key)
            cached = self.row_cache.get(id(n))
            if cached is None:
                row = self.note_row(n, date_label, folder_label, key)
                self.row_cache[id(n)] = (signature, row)
            else:
                old_sig, row = cached
                if old_sig != signature:
                    self.update_note_row(row, old_sig, signature)
                    self.row_cache[id(n)] = (signature, row)
            if row._search != (self.query, n.modified):
                if self.query or row._search[0]:
                    self.highlight_result(row, n)
                row._search = (self.query, n.modified)
            selected = n is self.note
            if selected != row.has_css_class("selected"):
                (row.add_css_class if selected else row.remove_css_class)("selected")
            row.set_visible(expanded)
            row._loc.set_visible(show_folder)
            children.append(row)
        if len(visible_notes) < len(notes):
            children.append(self.more_results)
        if not notes:
            if self.empty_list_label is None:
                self.empty_list_label = label("", "section")
            self.empty_list_label.set_text(
                "No matching notes" if self.query else "No notes"
            )
            children.append(self.empty_list_label)

        # Leave unchanged rows attached so an autosave does not unmap them.
        wanted = set(children)
        child = self.rows.get_first_child()
        while child:
            following = child.get_next_sibling()
            if child not in wanted:
                self.rows.remove(child)
            child = following
        previous = None
        for child in children:
            if child.get_parent() is None:
                self.rows.insert_child_after(child, previous)
            elif child.get_prev_sibling() != previous:
                self.rows.reorder_child_after(child, previous)
            previous = child

    def note_row(self, n, date_label, folder_label, key):
        body = box(True, 4)
        title_lbl = label(n.title, "note-title", True)
        body.append(title_lbl)
        preview_lbl = label(n.preview or "", "preview", True)
        preview_lbl.set_visible(bool(n.preview))
        body.append(preview_lbl)
        loc = box(gap=6)
        loc.add_css_class("note-meta-row")
        date_lbl = label(date_label, "note-date")
        loc.append(date_lbl)
        folder_wrap = box(gap=5)
        folder_wrap.append(label("·", "note-folder"))
        folder_wrap.append(icon("folder", 12, tone="muted"))
        folder_lbl = label(folder_label, "note-folder", True)
        folder_wrap.append(folder_lbl)
        loc.append(folder_wrap)
        body.append(loc)
        row = button(None, key, lambda note=n: self.select(note))
        row.set_child(body)
        row.add_css_class("note")
        self.row_controls(row, n)
        row._labels = (title_lbl, date_lbl, preview_lbl, folder_lbl)
        row._search = ("", n.modified)
        row._loc = folder_wrap
        return row

    @staticmethod
    def update_note_row(row, old_sig, signature):
        old_title, old_preview, old_date, old_folder, old_key = old_sig
        title, preview, date_label, folder_label, key = signature
        title_lbl, date_lbl, preview_lbl, folder_lbl = row._labels
        if title != old_title:
            title_lbl.set_text(title)
        if preview != old_preview:
            preview_lbl.set_text(preview or "")
            preview_lbl.set_visible(bool(preview))
        if date_label != old_date:
            date_lbl.set_text(date_label)
        if folder_label != old_folder:
            folder_lbl.set_text(folder_label)
        if key != old_key:
            row.set_tooltip_text(key)

    def navigate(self, scope):
        if self.layout_mode == "compact" and self.compact_view == "sidebar":
            self.compact_view = "list"
            self._sync_responsive_layout()
        if scope == self.scope and not self.search.get_text():
            return
        self._stay_in_list = self.layout_mode == "compact"
        try:
            self.select_scope(scope, self.note, refresh=False)
        finally:
            self._stay_in_list = False

    def select_scope(self, scope, preferred=None, *, refresh=True):
        if not self.flush():
            return
        previous = self.scope
        self.scope = scope
        self.query = ""
        self.search.set_text("")
        if refresh:
            self.sidebar()
        else:
            if previous in self.nav_buttons:
                self.nav_buttons[previous].remove_css_class("chosen")
                if previous == "trash":
                    set_icon_tone(self.nav_buttons[previous].get_child().get_first_child(), "muted")
            self.nav_buttons[scope].add_css_class("chosen")
            if scope == "trash":
                set_icon_tone(self.nav_buttons[scope].get_child().get_first_child(), "danger")
        self.pick(preferred)

    def queue_search(self, entry):
        if self.search_pending is None:
            self.search_pending = GLib.idle_add(self.search_changed, entry)

    def search_changed(self, entry):
        if entry is not self.search:
            return
        self.search_pending = None
        query = entry.get_text().strip().casefold()
        if query != self.query and self.flush():
            self.query = query
            self.collapsed_search.clear()
            self.search_limit = 24
            self.pick(self.note)

    def pick(self, preferred):
        notes = self.matches()
        options = notes[:self.search_limit] if self.query else notes
        self.select(preferred if preferred in options else notes[0] if notes else None, notes)

    def select(self, note, notes=None):
        if not self.flush():
            return
        changed = self.note is not note
        previous = self.note
        if changed:
            self.remember_position()
        self.note = note
        if changed:
            self.saved_tags = note.tags if note else set()
        if notes is not None:
            self.list_notes(notes)
        elif changed:
            for item, selected in ((previous, False), (note, True)):
                cached = self.row_cache.get(id(item))
                if cached:
                    row = cached[1]
                    if selected:
                        row.add_css_class("selected")
                    else:
                        row.remove_css_class("selected")
        deleted_note = bool(note and self.deleted(note))
        editable = bool(note and not deleted_note)
        self.control_separator.set_visible(bool(note))
        self.actions.set_visible(bool(note))
        self.tools.set_visible(editable)
        self.restore_btn.set_visible(deleted_note)
        self.delete.set_visible(bool(note))
        self.delete.set_sensitive(bool(note))
        if deleted_note:
            self.delete.add_css_class("permanent")
            set_icon_tone(self.delete.get_child(), "danger")
        else:
            self.delete.remove_css_class("permanent")
            set_icon_tone(self.delete.get_child(), "auto")
        self.delete.set_tooltip_text(
            "Delete permanently"
            if deleted_note
            else "Move to Recently Deleted"
        )
        self.editor.set_editable(editable)
        self.replace_row.set_visible(editable)
        self.replace_entry.set_sensitive(editable)
        self.stack.set_visible_child_name("edit" if note else "empty")
        self.status_bar.set_visible(False)
        if not note:
            if self.find_bar.get_visible():
                self.close_find()
            if self.query:
                title, hint, action = "No matching notes", "Try a different search.", "Clear search"
            elif self.scope == "Pinned":
                title, hint, action = "No pinned notes", "Pin notes from the note menu.", "View all notes"
            elif self.scope == "trash":
                title, hint, action = "Trash is empty", "Deleted notes will appear here.", "View all notes"
            else:
                title, hint, action = "No notes yet", "Create your first note here.", "Create note"
            self.empty_text.set_text(title)
            self.empty_sub.set_text(hint)
            self.empty_action.set_label(action)
        if changed:
            self.warning.set_visible(False)
            self.editor.load(note.text if note else "")
            self.area.get_vadjustment().set_value(0)
            if note:
                self.resume_position(note)
            if self.find_bar.get_visible():
                self.update_find_count()
        self.update_status()
        if self.layout_mode == "compact" and note is not None and not self._stay_in_list:
            self.compact_view = "editor"
            self._sync_responsive_layout()
        elif self.layout_mode == "compact" and note is None and self.compact_view == "editor":
            self.compact_view = "list"
            self._sync_responsive_layout()

    def update_status(self):
        if not self.note:
            self.meta_bar.set_visible(False)
            self.stamp.set_text("")
            self.state_pill.set_text("")
            self.status.set_text("")
            return
        n = self.note
        self.meta_bar.set_visible(True)
        self.stamp.set_text(
            datetime.fromtimestamp(n.modified).strftime("%b %-d, %Y  ·  %-I:%M %p")
        )
        dirty = n.original != n.text
        if self.deleted(n):
            self.state_pill.set_text("Recently Deleted")
            self.state_pill.add_css_class("danger")
            self.state_pill.set_visible(True)
            state = "Read only"
        elif self.editor.source:
            self.state_pill.set_text("Markdown")
            self.state_pill.remove_css_class("danger")
            self.state_pill.set_visible(True)
            state = "Saving…" if dirty else "Saved"
        else:
            self.state_pill.remove_css_class("danger")
            self.state_pill.set_visible(False)
            state = "Saving…" if dirty else "Saved"
        words = self.editor.words
        word_label = "word" if words == 1 else "words"
        self.status.set_text(f"{self.lib.key(n)}  ·  {words} {word_label}  ·  {state}")

    def edited(self, text):
        if not self.note:
            return
        self.note.text = text
        self.note.modified = time.time()
        self.status_bar.set_visible(False)
        if self.find_bar.get_visible():
            self.update_find_count()
        if self.timer:
            GLib.source_remove(self.timer)
        self.timer = GLib.timeout_add(450, self.autosave)

    def autosave(self):
        self.timer = None
        self.flush()
        return False

    def flush(self):
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = None
        if self.note and self.note.original != self.note.text:
            try:
                conflict = self.lib.save(self.note)
            except (OSError, ValueError) as error:
                self.warning.set_text("Could not save. Ctrl+S to retry. " + str(error))
                self.warning.set_visible(True)
                return False
            self.warning.set_text(
                "File changed outside Penguin Notes. Your edits were saved as a local copy."
            )
            self.warning.set_visible(conflict)
            self.update_status()
            self.show_saved()
            tags = self.note.tags
            if tags != self.saved_tags:
                self.saved_tags = tags
                self.sidebar()
            cached = self.row_cache.get(id(self.note))
            if (cached and not self.query and not self.sort_title
                    and self.rows.get_first_child() is not None
                    and self.rows.get_first_child().get_next_sibling() == cached[1]
                    and self.rows.get_first_child() in (self.group_cache.get("Today"), self.group_cache.get("Pinned"))):
                old, row = cached
                signature = (self.note.title, self.note.preview,
                             datetime.fromtimestamp(self.note.modified).strftime("%-I:%M %p"),
                             old[3], self.lib.key(self.note))
                self.update_note_row(row, old, signature)
                self.row_cache[id(self.note)] = (signature, row)
            else:
                self.list_notes(self.matches())
        return True

    def new(self, daily=False):
        if not self.lib or not self.flush():
            return
        folder = (
            self.lib.root if daily or not isinstance(self.scope, Path) else self.scope
        )
        try:
            n = self.lib.new(folder, daily)
        except ValueError as error:
            self.error(error)
            return
        if isinstance(self.scope, str) and self.scope.startswith("#") and not daily:
            n.text = "\n\n" + self.scope
        self.select_scope(None if daily or self.scope in ("trash", "Pinned") else self.scope, n)
        self.editor.grab_focus()
        self.editor.b.place_cursor(self.editor.at(len(n.text) if daily else 0))
        if daily:
            self.flush()
        self.update_status()
        if self.layout_mode == "compact" and note is not None and not self._stay_in_list:
            self.compact_view = "editor"
            self._sync_responsive_layout()
        elif self.layout_mode == "compact" and note is None and self.compact_view == "editor":
            self.compact_view = "list"
            self._sync_responsive_layout()

    def today(self):
        self.new(True)

    def fit_dialog(self, dialog, width, height=-1):
        scale = text_scale()
        parent_w = self.get_width() or self.get_default_size()[0] or 1190
        parent_h = self.get_height() or self.get_default_size()[1] or 775
        max_w = max(280, parent_w - 32)
        target_w = min(max_w, round(width * min(scale, 1.35)))
        target_h = -1
        if height > 0:
            max_h = max(240, parent_h - 32)
            target_h = min(max_h, round(height * min(scale, 1.25)))
        dialog.set_default_size(target_w, target_h)

    def note_dialog(self, title, detail=None, dismiss="Cancel"):
        dialog = Gtk.Window(
            title=title, transient_for=self, modal=True, resizable=False,
            destroy_with_parent=True,
        )
        self.fit_dialog(dialog, 416)
        dialog.set_titlebar(Gtk.Box(visible=False))
        dialog.add_css_class("note-dialog")
        if self.has_css_class("dark"):
            dialog.add_css_class("dark")
        body = box(True, 12, "dialog-body")
        heading = Gtk.WindowHandle()
        heading.set_child(label(title, "dialog-title"))
        body.append(heading)
        if detail:
            message = label(detail, "dialog-detail")
            message.set_wrap(True)
            message.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
            message.set_max_width_chars(44)
            scroll_area = Gtk.ScrolledWindow(
                propagate_natural_height=True, max_content_height=220
            )
            scroll_area.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
            scroll_area.set_child(message)
            body.append(scroll_area)
        actions = box(gap=10, css="dialog-actions")
        actions.set_halign(Gtk.Align.END)
        cancel = button(None, dismiss, dialog.destroy, dismiss)
        cancel.add_css_class("secondary")
        actions.append(cancel)
        dialog.set_child(body)
        keys = Gtk.EventControllerKey()
        keys.connect(
            "key-pressed",
            lambda _c, key, _code, _s: dialog.destroy() or True
            if key == Gdk.KEY_Escape
            else False,
        )
        dialog.add_controller(keys)
        return dialog, body, actions

    def prompt_name(self, title, placeholder, submit_label, on_submit, initial="",
                    detail=None, suggestion=None):
        dialog, body, actions = self.note_dialog(title, detail)
        name = Gtk.Entry(placeholder_text=placeholder, width_chars=18, hexpand=True, text=initial)
        body.append(name)
        if suggestion:
            body.append(button(None, suggestion, lambda: name.set_text(suggestion), "Use note title"))
        problem = label("", "validation")
        problem.set_wrap(True)
        problem.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        problem.set_max_width_chars(42)
        problem.set_visible(False)
        body.append(problem)

        def submit(*_):
            if not add.get_sensitive():
                return
            try:
                on_submit(name.get_text().strip())
            except (OSError, ValueError) as error:
                problem.set_text(
                    "That name is already in use. Try another."
                    if isinstance(error, FileExistsError) else str(error)
                )
                problem.set_visible(True)
                name.grab_focus()
                return
            dialog.destroy()

        def update_action(*_):
            problem.set_visible(False)
            add.set_sensitive(bool(name.get_text().strip()))

        add = button(None, submit_label, submit, submit_label)
        add.add_css_class("primary")
        name.connect("changed", update_action)
        name.connect("activate", submit)
        update_action()
        dialog.set_focus(name)
        name.select_region(0, -1)
        actions.append(add)
        body.append(actions)
        dialog.present()

    def confirm(self, title, detail, confirm_label, on_confirm):
        dialog, body, actions = self.note_dialog(title, detail)

        def accept():
            dialog.destroy()
            on_confirm()

        delete = button(None, confirm_label, accept, confirm_label)
        delete.add_css_class("destructive")
        actions.append(delete)
        body.append(actions)
        dialog.set_focus(actions.get_first_child())
        dialog.present()

    def new_folder(self, parent=None):
        self.prompt_name(
            "New subfolder" if parent else "New folder",
            "Folder name",
            "Create folder",
            lambda name: self.select_scope(self.lib.folder(name, parent)),
            detail=self.folder_name(parent) if parent else None,
        )

    def folder_actions(self, folder):
        return [
            ("New subfolder…", lambda: self.new_folder(folder)),
            ("Rename folder…", lambda: self.rename_folder(folder)),
            ("Delete folder…", lambda: self.delete_folder(folder)),
        ]

    def rename_folder(self, folder):
        if folder == self.lib.root or not self.flush():
            return
        self.prompt_name(
            "Rename folder",
            "Folder name",
            "Rename folder",
            lambda name: self.relocate_folder(folder, folder.parent, name),
            initial=folder.name,
            detail=self.folder_name(folder),
        )

    def refresh_rewrites(self, previous_errors):
        if self.note and self.editor.text() != self.note.text:
            cursor = self.editor.cursor()
            self.editor.load(self.note.text)
            self.editor.b.place_cursor(self.editor.at(min(cursor, len(self.note.text))))
        if len(self.lib.errors) > previous_errors:
            self.error("\n".join(map(str, self.lib.errors[previous_errors:])))

    def relocate_folder(self, folder, parent, name=None):
        previous_errors = len(self.lib.errors)
        target = self.lib.move_folder(folder, parent, name)
        self.refresh_rewrites(previous_errors)
        if self.note:
            target = "trash" if self.deleted(self.note) else self.note.path.parent
        self.select_scope(target, self.note)

    def delete_folder(self, folder):
        if folder == self.lib.root:
            return
        count = sum(
            1
            for n in self.lib.notes
            if not self.deleted(n) and n.path.is_relative_to(folder)
        )
        notes = "note" if count == 1 else "notes"
        detail = (
            f"Move {count} {notes} to Recently Deleted and remove “{self.folder_name(folder)}”?"
            if count
            else f"Remove empty folder “{self.folder_name(folder)}”?"
        )
        self.confirm(
            "Delete folder?",
            detail,
            "Delete folder",
            lambda: self.perform_delete_folder(folder),
        )

    def perform_delete_folder(self, folder):
        if not self.flush():
            return
        try:
            self.lib.delete_folder(folder)
        except (OSError, ValueError) as error:
            self.error(error)
            return
        self.select_scope(None)

    def rename_note(self):
        if not self.note or self.deleted(self.note) or not self.flush():
            return
        note = self.note
        self.prompt_name(
            "Rename file",
            "File name",
            "Rename",
            lambda name: self._finish_rename_note(note, name),
            initial=note.path.stem,
            suggestion=note.suggested_filename(),
        )

    def _finish_rename_note(self, note, name):
        previous_errors = len(self.lib.errors)
        self.lib.rename_note(note, name)
        self.refresh_rewrites(previous_errors)
        self.list_notes(self.matches())
        self.update_status()
        if self.layout_mode == "compact" and note is not None and not self._stay_in_list:
            self.compact_view = "editor"
            self._sync_responsive_layout()
        elif self.layout_mode == "compact" and note is None and self.compact_view == "editor":
            self.compact_view = "list"
            self._sync_responsive_layout()

    def show_in_files(self):
        if not self.note or self.deleted(self.note) or not self.flush():
            return
        file = Gio.File.new_for_path(str(self.note.path))
        if not file.query_exists():
            self.error("This note's file is no longer on disk. Try Reload from disk.")
            return
        # The portal selects the file where the file manager supports it, else opens the folder.
        Gtk.FileLauncher.new(file).open_containing_folder(self, None, self._finish_show_in_files)

    def _finish_show_in_files(self, launcher, result):
        try:
            launcher.open_containing_folder_finish(result)
        except GLib.Error as error:
            self.error(error.message)

    def duplicate_note(self):
        if not self.note or not self.flush():
            return
        try:
            copy = self.lib.duplicate(self.note)
        except (OSError, ValueError) as error:
            self.error(error)
            return
        self.select_scope(self.scope, copy)

    def export_note(self):
        if not self.note or not self.flush():
            return
        note = self.note
        dialog = Gtk.FileDialog(
            title="Export Note as HTML", initial_name=f"{note.path.stem}.html"
        )

        def picked(dlg, result):
            try:
                file = dlg.save_finish(result)
            except GLib.Error:
                return
            path = file.get_path() if file else None
            if not path:
                return
            try:
                Path(path).write_text(export_html(note, self.lib.root), encoding="utf8")
            except OSError as error:
                self.error(error)

        dialog.save(self, None, picked)

    def open_find(self, replace=False):
        if not self.note:
            return
        self.find_bar.set_visible(True)
        bounds = self.editor.b.get_selection_bounds()
        if bounds:
            selected = self.editor.b.get_text(*bounds, True)
            if selected and "\n" not in selected:
                self.find_entry.set_text(selected)
        if replace and self.replace_row.get_visible() and self.find_entry.get_text():
            self.replace_entry.grab_focus()
        else:
            self.find_entry.grab_focus()
            self.find_entry.select_region(0, -1)
        self.update_find()

    def close_find(self):
        self.find_bar.set_visible(False)
        self.editor.clear_find()
        self.find_count.set_text("")
        if self.note:
            self.editor.grab_focus()

    def update_find(self):
        query = self.find_entry.get_text()
        self.editor.apply_find(query)
        self.update_find_count()

    def update_find_count(self):
        query = self.find_entry.get_text()
        total = len(self.editor.find_matches)
        self.find_prev.set_sensitive(total > 1)
        self.find_next.set_sensitive(total > 1)
        can_replace = total > 0 and self.editor.get_editable()
        self.replace_btn.set_sensitive(can_replace)
        self.replace_all_btn.set_sensitive(can_replace)
        if not query:
            self.find_count.set_text("")
            return
        if total == 0:
            self.find_count.set_text("0 matches")
        else:
            self.find_count.set_text(f"{self.editor.find_index + 1} of {total}")

    def step_find(self, delta):
        if not self.editor.find_matches:
            return
        self.editor.select_find_match(self.editor.find_index + delta)
        self.update_find_count()

    def replace_one(self):
        if self.editor.replace_current(self.replace_entry.get_text()):
            self.update_find_count()

    def replace_all_matches(self):
        self.editor.replace_all(
            self.find_entry.get_text(), self.replace_entry.get_text()
        )
        self.update_find_count()

    def sort(self):
        self.sort_title = not self.sort_title
        self.list_notes(self.matches())
        self.save_state()

    def reload(self):
        if self.flush():
            self.open_library(self.lib.root)

    def pin(self):
        if self.note and self.flush():
            try:
                self.lib.pin(self.note, self.lib.key(self.note) not in self.lib.pinned)
                self.sidebar()
                self.pick(self.note)
            except OSError as error:
                self.error(error)

    def move(self, folder):
        if self.note and self.flush():
            try:
                self.lib.move(self.note, folder)
            except (OSError, ValueError) as error:
                self.error(error)
                return
            if self.editor.text() != self.note.text:
                self.editor.load(self.note.text)
            if folder.is_relative_to(self.lib.trash):
                self.select_scope(self.scope)
            else:
                self.select_scope(folder, self.note)

    def trash(self):
        if self.note and not self.deleted(self.note):
            self.move(self.lib.trash / self.note.path.parent.relative_to(self.lib.root))

    def restore(self):
        if self.note and self.deleted(self.note):
            self.move(self.lib.root / self.note.path.parent.relative_to(self.lib.trash))

    def trash_or_delete(self):
        if not self.note:
            return
        if self.deleted(self.note):
            self.delete_permanently()
        else:
            self.trash()

    def delete_permanently(self):
        if not self.note or not self.deleted(self.note):
            return
        note = self.note
        self.confirm(
            "Delete note permanently?",
            f"“{note.title}” will be deleted from disk. This can’t be undone.",
            "Delete permanently",
            lambda: self.perform_delete_permanently(note),
        )

    def perform_delete_permanently(self, note):
        try:
            self.lib.delete_permanently(note)
        except (OSError, ValueError) as error:
            self.error(error)
            return
        self.row_cache.pop(id(note), None)
        self.stamp_cache.pop(id(note), None)
        self.select_scope(self.scope)

    def empty_trash(self):
        count = sum(1 for n in self.lib.notes if self.deleted(n))
        if not count:
            return
        notes = "note" if count == 1 else "notes"
        self.confirm(
            "Empty Recently Deleted?",
            f"Permanently delete {count} {notes}? This cannot be undone.",
            "Empty trash",
            self.perform_empty_trash,
        )

    def perform_empty_trash(self):
        trashed = [n for n in self.lib.notes if self.deleted(n)]
        try:
            self.lib.empty_trash()
        except (OSError, ValueError) as error:
            self.error(error)
            return
        for n in trashed:
            self.row_cache.pop(id(n), None)
            self.stamp_cache.pop(id(n), None)
        self.select_scope(self.scope)


class Penguin(Gtk.Application):
    def __init__(self):
        super().__init__(
            application_id="io.github.fahathshaik.penguin-notes",
            flags=Gio.ApplicationFlags.HANDLES_OPEN | Gio.ApplicationFlags.HANDLES_COMMAND_LINE,
        )

        self.add_main_option("capture", 0, GLib.OptionFlags.NONE, GLib.OptionArg.NONE, "Quick capture", None)

    def do_command_line(self, command):
        if command.get_options_dict().contains("capture"):
            win = self.ensure_window()
            win.present()
            if win.lib:
                win.capture()
        elif len(command.get_arguments()) > 1:
            files = [command.create_file_for_arg(arg) for arg in command.get_arguments()[1:]]
            self.do_open(files, len(files), "")
        else:
            self.do_activate()
        return 0

    def ensure_window(self):
        win = next((w for w in self.get_windows() if isinstance(w, Window)), None)
        if win:
            return win
        css = Gtk.CssProvider()
        css.load_from_path(str(HERE / "style.css"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )
        win = Window(self)
        for name, shortcuts, callback in [
            ("new", ["<Control>n"], win.new),
            ("commands", ["<Control>k"], win.commands),
            ("capture", ["<Control><Shift>n"], win.capture),
            ("focus", ["F11"], win.focus_mode),
            ("reading", ["<Control><Shift>p"], win.preview),
            ("task-view", ["<Control><Shift>t"], win.task_view),
            ("next-note", ["<Alt>Down"], lambda: win.step_note(1)),
            ("previous-note", ["<Alt>Up"], lambda: win.step_note(-1)),
            ("today", ["<Control>d"], win.today),
            ("save", ["<Control>s"], win.flush),
            ("search", ["<Control>f"], win.search_notes),
            ("find", ["<Control>h", "<Control><Shift>f"], win.open_find),
            ("source", ["<Control>m"], win.toggle_source),
            ("reload", ["<Control>r"], win.reload),
            ("bold", ["<Control>b"], lambda: win.editor.format("**")),
            ("italic", ["<Control>i"], lambda: win.editor.format("*")),
            ("code", ["<Control>e"], lambda: win.editor.format("`")),
            ("strike", ["<Control><Shift>x"], lambda: win.editor.format("~~")),
            ("h1", ["<Control>1"], lambda: win.editor.format("# ")),
            ("h2", ["<Control>2"], lambda: win.editor.format("## ")),
            ("h3", ["<Control>3"], lambda: win.editor.format("### ")),
            ("tasks", ["<Control><Shift>c"], lambda: win.editor.format("- [ ] ")),
            ("zoom-in", ["<Control>equal", "<Control>plus", "<Control>KP_Add"], lambda: win.adjust_font(1)),
            ("zoom-out", ["<Control>minus", "<Control>KP_Subtract"], lambda: win.adjust_font(-1)),
            ("zoom-reset", ["<Control>0", "<Control>KP_0"], win.reset_font),
        ]:
            action = Gio.SimpleAction.new(name, None)
            action.connect(
                "activate", lambda *_, fn=callback: fn() if win.lib else None
            )
            win.add_action(action)
            self.set_accels_for_action("win." + name, shortcuts)
        return win

    def do_activate(self):
        self.ensure_window().present()

    def do_open(self, files, _n_files, _hint):
        win = self.ensure_window()
        target = Path(files[0].get_path()).resolve() if files and files[0].get_path() else None
        if target and target.is_dir():
            win.open_library(target)
        elif target and target.is_file():
            if not win.lib or not target.is_relative_to(win.lib.root):
                win.open_library(target.parent)
            if win.lib:
                for note in win.lib.notes:
                    if note.path == target:
                        win.select_scope(None, note)
                        break
        win.present()


if __name__ == "__main__":
    import sys

    GLib.set_prgname("penguin-notes")
    GLib.set_application_name("Penguin Notes")
    Penguin().run(sys.argv)
