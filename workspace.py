"""Workspace commands shared by shortcuts, menus and navigation."""
import shlex
import sys
import threading
from datetime import date, datetime
from pathlib import Path

from gi.repository import Gio, GLib

import daily
from editor import Gdk, Gtk, Pango, font_choices, resolve_font_family
from widgets import action_popover, box, button, clear, label, scroll


class Workspace:
    def remember_position(self):
        if self.note and self.editor:
            key = str(self.note.path)
            self.positions.pop(key, None)
            self.positions[key] = [self.editor.cursor(), self.area.get_vadjustment().get_value()]
            if len(self.positions) > 300:
                self.positions.pop(next(iter(self.positions)))

    def resume_position(self, note):
        saved = self.positions.get(str(note.path))
        if not saved or saved == [0, 0]:
            return
        offset, top = saved
        offset = min(offset, len(note.text))
        if offset:
            self.editor.b.place_cursor(self.editor.at(offset))

        # Wait for layout to compute the new document height before scrolling.
        frames = 0

        def resume(area, clock):
            nonlocal frames
            if self.note is not note or self.editor.cursor() != offset:
                return False
            frames += 1
            adjustment = area.get_vadjustment()
            if frames == 1 or (frames < 6 and adjustment.get_upper() <= adjustment.get_page_size()):
                return True
            adjustment.set_value(top)
            return False

        if top:
            self.area.add_tick_callback(resume)

    def resize_pane(self, pane, key, minimum, maximum):
        self.state.setdefault(key, minimum)
        drag = Gtk.GestureDrag()
        drag.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)

        def begin(controller, x, y):
            controller.width = None
            if x < pane.get_width() - 7:
                controller.set_state(Gtk.EventSequenceState.DENIED)
                return
            controller.set_state(Gtk.EventSequenceState.CLAIMED)
            controller.width = pane.get_width()

        def resize(controller, dx, dy):
            if getattr(controller, "width", None) is not None:
                width = max(minimum, min(maximum, controller.width + round(dx)))
                self.state[key] = width
                if hasattr(self, "root"):
                    self.root.queue_resize()

        drag.connect("drag-begin", begin)
        drag.connect("drag-update", resize)
        pane.add_controller(drag)
        motion = Gtk.EventControllerMotion()
        motion.connect("motion", lambda _, x, y: pane.set_cursor_from_name(
            "col-resize" if x >= pane.get_width() - 7 else None))
        pane.add_controller(motion)

    def focus_mode(self):
        self.focused = not self.focused
        self._sync_responsive_layout()
        self.editor.grab_focus()

    def typography(self):
        dialog, body, actions = self.note_dialog("Writing preferences")
        self.fit_dialog(dialog, 460)
        families = font_choices()
        current_family = resolve_font_family(self.family, families)
        fonts = Gtk.DropDown.new_from_strings(families)
        fonts.set_expression(Gtk.PropertyExpression.new(Gtk.StringObject, None, "string"))
        fonts.set_enable_search(True)
        fonts.set_search_match_mode(Gtk.StringFilterMatchMode.SUBSTRING)
        fonts.set_selected(families.index(current_family))
        body.append(label("Editor font", "section"))
        body.append(fonts)
        size = Gtk.SpinButton.new_with_range(13, 28, 1)
        size.set_value(self.font_size)
        gap = Gtk.SpinButton.new_with_range(0, 20, 1)
        gap.set_value(self.line_gap)
        for title, control in (("Text size", size), ("Line spacing", gap)):
            row = box(gap=12)
            row.append(label(title, expand=True))
            row.append(control)
            body.append(row)

        preview_wrap = box(True, 4, "typo-preview-box")
        preview_view = Gtk.TextView(
            editable=False,
            cursor_visible=False,
            wrap_mode=Gtk.WrapMode.WORD_CHAR,
            left_margin=4,
            right_margin=4,
            top_margin=2,
            bottom_margin=2,
        )
        preview_view.add_css_class("typo-preview-view")
        pbuf = preview_view.get_buffer()
        pbuf.set_text("Meeting notes\nClear, readable Markdown at any scale.\n○  Review weekly goals")
        ptag = pbuf.create_tag("sample")
        htag = pbuf.create_tag("heading", weight=600, scale=1.35)
        preview_wrap.append(preview_view)
        body.append(label("Preview", "section"))
        body.append(preview_wrap)

        def update_preview(*_):
            item = fonts.get_selected_item()
            chosen = item.get_string() if item else "Default"
            px = size.get_value_as_int()
            spacing = gap.get_value_as_int()
            desc = Pango.FontDescription()
            if chosen == "Serif":
                desc.set_family("serif")
            elif chosen == "Monospace":
                desc.set_family("monospace")
            elif chosen != "Default":
                desc.set_family(chosen)
            desc.set_size(round(px * 0.75 * Pango.SCALE))
            ptag.set_property("font-desc", desc)
            pbuf.apply_tag(ptag, pbuf.get_start_iter(), pbuf.get_end_iter())
            first_end = pbuf.get_iter_at_line(0)[1]
            first_end.forward_to_line_end()
            pbuf.apply_tag(htag, pbuf.get_start_iter(), first_end)
            preview_view.set_pixels_below_lines(spacing)
            preview_view.set_pixels_inside_wrap(spacing // 2)

        fonts.connect("notify::selected", update_preview)
        size.connect("value-changed", update_preview)
        gap.connect("value-changed", update_preview)
        update_preview()

        def reset_defaults():
            fonts.set_selected(families.index("Default"))
            size.set_value(16)
            gap.set_value(8)

        def apply():
            item = fonts.get_selected_item()
            self.family = resolve_font_family(item.get_string() if item else "Default", families)
            self.line_gap = gap.get_value_as_int()
            self.apply_font_size(size.get_value_as_int())
            dialog.destroy()

        reset = button(None, "Restore default typography", reset_defaults, "Reset")
        reset.add_css_class("secondary")
        actions.prepend(reset)
        save = button(None, None, apply, "Apply")
        save.add_css_class("primary")
        actions.append(save)
        body.append(actions)
        dialog.present()

    def picker(self, title, items, query=""):
        dialog, body, actions = self.note_dialog(title, dismiss="Close")
        self.fit_dialog(dialog, 510, 455)
        entry = Gtk.SearchEntry(placeholder_text="Filter…")
        body.append(entry)
        results = Gtk.ListBox(selection_mode=Gtk.SelectionMode.SINGLE)
        results.add_css_class("picker")
        results.set_placeholder(label("No matches", "dim"))
        body.append(scroll(results))
        body.append(actions)
        matches = []

        def filter_rows(*_):
            term = entry.get_text().strip().casefold()
            # The placeholder is also a direct child on some GTK versions.
            for row in list(results):
                if isinstance(row, Gtk.ListBoxRow):
                    results.remove(row)
            matches.clear()
            for title, callback in items:
                if term and term not in title.casefold():
                    continue
                matches.append(callback)
                item = label(title, "picker-item", True)
                item.set_tooltip_text(title)
                results.append(item)
                if len(matches) == 100:
                    break
            if matches:
                results.select_row(results.get_row_at_index(0))

        def activate(*_):
            if row := results.get_selected_row():
                callback = matches[row.get_index()]
                dialog.destroy()
                callback()

        def move(_, key, *_args):
            if key not in (Gdk.KEY_Up, Gdk.KEY_Down) or not matches:
                return False
            selected = results.get_selected_row()
            index = selected.get_index() if selected else 0
            row = results.get_row_at_index((index + (1 if key == Gdk.KEY_Down else -1)) % len(matches))
            results.select_row(row)
            row.grab_focus()
            entry.grab_focus()
            return True

        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", move)
        entry.add_controller(keys)
        entry.connect("changed", filter_rows)
        entry.connect("activate", activate)
        results.connect("row-activated", lambda _, row: (results.select_row(row), activate()))
        entry.set_text(query)
        filter_rows()
        dialog.set_focus(entry)
        dialog.present()

    def note_choices(self, action):
        return [(f"{n.title}   ·   {self.lib.key(n)}", lambda note=n: action(note))
                for n in self.lib.notes if not self.deleted(n)]

    def commands(self):
        items = [
            ("New note     Ctrl+N", self.new), ("Quick capture", self.capture),
            ("Today", self.today), ("Tasks", self.task_view),
            ("New from template", self.templates), ("New folder", self.new_folder),
            ("Toggle focus mode     F11", self.focus_mode),
            ("Writing preferences", self.typography),
            ("Toggle sidebar", self.toggle_side), ("All notes", lambda: self.select_scope(None)),
            ("Back up now", lambda: self.backup_now(True)),
            ("Open backups", self.open_backups), ("Set up global capture", self.global_capture),
        ]
        if self.note:
            items += self.note_items()
        items += self.note_choices(lambda n: self.select_scope(None, n))
        self.picker("Commands and notes", items)

    def templates(self):
        items = [(name, lambda text=value: self.new_from_text(text.replace("{date}", date.today().isoformat())))
                 for name, value in daily.TEMPLATES.items()]
        folder = self.lib.root / "Templates"
        items += [(n.title, lambda note=n: self.new_from_text(note.text))
                  for n in self.lib.notes if n.path.parent == folder]
        self.picker("New from template", items)

    def new_from_text(self, text):
        if not self.flush():
            return
        if self.scope and not isinstance(self.scope, Path):
            self.select_scope(None)
        self.new()
        if self.note and self.note.original is None:
            text = daily.rebase_images(text, self.lib.root, self.note.path.parent)
            self.editor.b.insert(self.editor.at(0), text)
            self.flush()

    def capture(self):
        dialog, body, actions = self.note_dialog("Quick capture")
        area = Gtk.TextView(wrap_mode=Gtk.WrapMode.WORD_CHAR, accepts_tab=False)
        area.add_css_class("capture")
        field = scroll(area)
        field.set_min_content_height(150)
        body.append(field)
        buf = area.get_buffer()

        def save():
            text = buf.get_text(*buf.get_bounds(), True).strip()
            if text and self.flush():
                self.select_scope(None)
                self.new_from_text(text)
                if self.note and self.note.original == text:
                    dialog.destroy()

        add = button(None, "Save note", save, "Save note")
        add.set_sensitive(False)
        buf.connect("changed", lambda *_: add.set_sensitive(bool(buf.get_text(*buf.get_bounds(), True).strip())))
        add.add_css_class("primary")
        actions.append(add)
        body.append(actions)
        dialog.set_focus(area)
        dialog.present()

    def global_capture(self):
        command = shlex.join([sys.executable, str(Path(__file__).with_name("penguin.py")), "--capture"])
        schema = "org.gnome.settings-daemon.plugins.media-keys"
        source = Gio.SettingsSchemaSource.get_default()
        if not source or not source.lookup(schema, True) or not source.lookup(schema + ".custom-keybinding", True):
            self.error("Assign this command to a desktop shortcut:\n" + command)
            return
        settings = Gio.Settings.new(schema)
        path = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/penguin-notes/"
        custom = Gio.Settings.new_with_path(schema + ".custom-keybinding", path)
        dialog, body, actions = self.note_dialog("Quick capture shortcut",
            "Register Super+Shift+N on GNOME. On other desktops, bind this command:\n" + command)

        def register():
            paths = settings.get_strv("custom-keybindings")
            for name, value in (("name", "Penguin Notes"), ("command", command), ("binding", "<Super><Shift>n")):
                if not custom.set_string(name, value):
                    self.error("Could not register the keyboard shortcut.")
                    return
            if path not in paths:
                settings.set_strv("custom-keybindings", [*paths, path])
            dialog.destroy()

        actions.append(button(None, None, register, "Register on GNOME"))
        body.append(actions)
        dialog.present()

    def task_view(self):
        if not self.flush():
            return
        dialog, body, actions = self.note_dialog("Tasks", dismiss="Close")
        self.fit_dialog(dialog, 560, 520)
        hide = Gtk.CheckButton(label="Hide completed", active=self.hide_done)
        body.append(hide)
        rows = box(True, 4)
        body.append(scroll(rows))
        body.append(actions)

        def show_note(note, number):
            dialog.destroy()
            self.select_scope(None, note)
            it = self.editor.b.get_iter_at_line(number)[1]
            self.editor.b.place_cursor(it)
            self.editor.scroll_to_iter(it, 0.2, False, 0, 0)

        def toggle(check, note, index):
            line = note.text.split("\n")[index]
            position = daily.TASK.match(line).start(2)
            self.select_scope(None, note)
            if self.note is note:
                start = self.editor.b.get_iter_at_line(index)[1].get_offset() + position
                self.editor.replace(start, start + 1, "x" if check.get_active() else " ")
                if self.flush():
                    populate()

        def populate(*_):
            clear(rows)
            self.hide_done = hide.get_active()
            for note in sorted(self.lib.notes, key=lambda n: -n.modified):
                if self.deleted(note) or "[" not in note.text:
                    continue
                header = False
                for index, done, text in daily.tasks(note.text):
                    if done and self.hide_done:
                        continue
                    if not header:
                        rows.append(label(note.title, "section", True))
                        header = True
                    row = box(gap=6)
                    check = Gtk.CheckButton(active=done)
                    check.connect("toggled", toggle, note, index)
                    row.append(check)
                    jump = button(None, text, lambda n=note, i=index: show_note(n, i))
                    jump.set_child(label(text or "Untitled task", expand=True))
                    jump.set_hexpand(True)
                    row.append(jump)
                    rows.append(row)
            if not rows.get_first_child():
                rows.append(label("No open tasks" if self.hide_done else "No tasks", "dim"))

        hide.connect("toggled", populate)
        populate()
        dialog.present()

    def history(self):
        if not self.note or not self.flush():
            return
        try:
            versions = self.lib.versions(self.note)
        except (OSError, ValueError) as error:
            self.error(error)
            return
        if not versions:
            self.error("No previous versions yet. A checkpoint is kept when you edit a saved note.")
            return

        def recover(path):
            try:
                if path.is_symlink():
                    raise ValueError("Invalid version file.")
                self.new_from_text(path.read_text(encoding="utf8"))
            except (OSError, ValueError) as error:
                self.error(error)

        self.picker("Restore a copy", [(datetime.fromtimestamp(p.stat().st_mtime).strftime("%d %b %Y  ·  %H:%M:%S"),
                                        lambda path=p: recover(path)) for p in versions if not p.is_symlink()])

    def backup_now(self, manual=False):
        if manual and not self.flush():
            return
        root, folder = self.lib.root, self.backup_folder
        if root in self.backing_up:
            return
        self.backing_up.add(root)

        def finished(error):
            self.backing_up.discard(root)
            if self.lib.root == root:
                if error:
                    self.error("Backup failed. " + error)
                elif manual:
                    self.open_backups()
            return False

        def work():
            try:
                daily.backup(root, folder, manual)
            except Exception as error:
                GLib.idle_add(finished, str(error))
            else:
                GLib.idle_add(finished, None)

        threading.Thread(target=work, name="penguin-backup").start()

    def open_backups(self):
        self.backup_folder.mkdir(parents=True, exist_ok=True)
        Gio.AppInfo.launch_default_for_uri(self.backup_folder.as_uri(), None)

    def open_link(self, url):
        if not url.startswith("[["):
            Gio.AppInfo.launch_default_for_uri(url, None)
            return
        name = url[2:-2].casefold()
        key = daily.portable_key(name)
        notes = [n for n in self.lib.notes if not self.deleted(n) and (
            key == self.lib.key(n).casefold()
            or name in (n.title.casefold(), n.path.stem.casefold())
        )]
        if len(notes) == 1:
            self.select_scope(None, notes[0])
        elif notes:
            self.picker("Choose note", [(self.lib.key(n), lambda note=n: self.select_scope(None, note))
                                        for n in notes])
        else:
            self.error("Linked note not found. Check its title or file name.")

    def insert_link(self):
        def insert(note):
            key = self.lib.key(note)
            self.editor.b.insert_at_cursor(f"[[{key}]]")
        self.picker("Link to note", self.note_choices(insert))

    def insert_block(self, text):
        if self.note and self.editor.get_editable():
            it = self.editor.at(self.editor.cursor())
            self.editor.b.insert_at_cursor(("" if it.starts_line() else "\n") + text + "\n")
            self.editor.grab_focus()

    def image(self, clipboard=False):
        note = self.note
        if not note or not self.editor.get_editable():
            return

        def loaded(source, result):
            try:
                if self.note is not note or not self.editor.get_editable():
                    return
                if clipboard:
                    texture = source.read_texture_finish(result)
                else:
                    texture = Gdk.Texture.new_from_file(source.open_finish(result))
                png = texture.save_to_png_bytes().get_data()
                self.insert_block(daily.store_image(self.lib.root, note, png))
            except GLib.Error as error:
                if not error.matches(Gtk.DialogError.quark(), Gtk.DialogError.DISMISSED):
                    self.error("Could not load the image. " + str(error))
            except (ValueError, OSError) as error:
                self.error(error)

        if clipboard:
            self.get_clipboard().read_texture_async(None, loaded)
        else:
            dialog = Gtk.FileDialog(title="Insert image")
            images = Gtk.FileFilter()
            images.add_mime_type("image/*")
            dialog.set_default_filter(images)
            dialog.open(self, None, loaded)

    def paste_image(self, editor):
        formats = editor.get_clipboard().get_formats()
        if editor.get_editable() and (any(t.is_a(Gdk.Texture.__gtype__) for t in formats.get_gtypes())
                                      or formats.contain_mime_type("image/png")):
            editor.stop_emission_by_name("paste-clipboard")
            self.image(True)

    def insert_table(self, column=0, row=0):
        selected = daily.table_at(self.note.text, self.editor.cursor())
        dialog, body, actions = self.note_dialog("Edit table" if selected else "Insert table")
        self.fit_dialog(dialog, 500)
        limits = box(gap=8)
        cols = Gtk.SpinButton.new_with_range(1, 12, 1)
        rows = Gtk.SpinButton.new_with_range(1, 50, 1)
        cols.set_value(len(selected[2][0]) if selected else 3)
        rows.set_value(len(selected[2]) - 1 if selected else 2)
        for name, field in (("Columns", cols), ("Rows", rows)):
            limits.append(label(name))
            limits.append(field)
        body.append(limits)
        min_grid_w = min(435, max(240, (self.get_width() or 1190) - 96))
        area = Gtk.ScrolledWindow(min_content_height=172, min_content_width=min_grid_w)
        grid = Gtk.Grid(column_spacing=4, row_spacing=4)
        area.set_child(grid)
        body.append(area)
        fields = {}

        def resize(*_):
            for (x, y), entry in fields.items():
                entry.set_visible(x < cols.get_value_as_int() and y <= rows.get_value_as_int())
            for y in range(rows.get_value_as_int() + 1):
                for x in range(cols.get_value_as_int()):
                    if (x, y) not in fields:
                        entry = Gtk.Entry(width_chars=10, placeholder_text=f"Header {x+1}" if not y else "")
                        if selected and y < len(selected[2]) and x < len(selected[2][y]):
                            entry.set_text(selected[2][y][x])
                        fields[x, y] = entry
                        grid.attach(entry, x, y, 1, 1)

        def insert():
            data = [[fields[x, y].get_text() or (f"Header {x+1}" if not y else "")
                     for x in range(cols.get_value_as_int())] for y in range(rows.get_value_as_int()+1)]
            dialog.destroy()
            markdown = daily.table_markdown(data)
            if selected:
                self.editor.replace(selected[0], selected[1], markdown)
            else:
                self.insert_block(markdown)

        resize()
        for field in (cols, rows):
            field.connect("value-changed", resize)
        add = button(None, None, insert, "Update table" if selected else "Insert table")
        add.add_css_class("primary")
        actions.append(add)
        body.append(actions)
        dialog.set_focus(fields[column, row])
        dialog.present()

    def preview(self):
        if not self.note:
            return
        dialog, body, actions = self.note_dialog("Reading view", dismiss="Close")
        dialog.set_resizable(True)
        self.fit_dialog(dialog, 740, 620)
        content = box(True, 12)
        content.set_halign(Gtk.Align.CENTER)
        content.set_margin_start(12)
        content.set_margin_end(12)
        area = scroll(content)
        area.set_policy(Gtk.PolicyType.AUTOMATIC, Gtk.PolicyType.AUTOMATIC)
        body.append(area)
        body.append(actions)
        hide = Gtk.CheckButton(label="Hide completed", active=self.hide_done)
        actions.prepend(hide)

        def refresh(*_):
            self.hide_done = hide.get_active()
            dialog.destroy()
            self.preview()

        hide.connect("toggled", refresh)
        pending = []
        fenced = False

        def paragraph():
            if pending:
                item = label("\n".join(pending).strip("\n"), "reading")
                item.set_wrap(True)
                item.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
                item.set_max_width_chars(68)
                item.set_selectable(True)
                content.append(item)
                pending.clear()

        for i, (kind, value) in enumerate(daily.blocks(self.note.text)):
            if kind == "text":
                if value.startswith("```"):
                    fenced = not fenced
                    continue
                if fenced:
                    pending.append(value)
                    continue
                task = daily.TASK.match(value)
                if task:
                    done = task[2] != " "
                    if done and self.hide_done:
                        continue
                    value = ("✓  " if done else "○  ") + value[task.end():]
                if not i or value.startswith(("# ", "## ", "### ")):
                    paragraph()
                    title = label(value.lstrip("# "), "dialog-title")
                    title.set_wrap(True)
                    content.append(title)
                else:
                    pending.append(value)
                continue
            paragraph()
            if kind == "image":
                alt, name = value
                try:
                    path = daily.attachment(self.lib.root, name)
                    texture = Gdk.Texture.new_from_filename(str(path))
                    picture = Gtk.Picture.new_for_paintable(texture)
                    picture.set_alternative_text(alt)
                    picture.set_can_shrink(True)
                    picture.set_size_request(-1, min(texture.get_height(), 360))
                    content.append(picture)
                except (GLib.Error, OSError, ValueError):
                    content.append(label("Missing image · " + alt, "dim"))
            else:
                table = Gtk.Grid(column_homogeneous=True, hexpand=True)
                for y, row in enumerate(value):
                    for x, cell in enumerate(row):
                        item = label(cell, "table-cell")
                        item.set_selectable(True)
                        item.set_wrap(True)
                        item.set_max_width_chars(32)
                        if y == 0:
                            item.add_css_class("table-heading")
                        table.attach(item, x, y, 1, 1)
                content.append(table)
        paragraph()
        dialog.set_focus(actions.get_last_child())
        dialog.present()

    def drag_source(self, row, value):
        source = Gtk.DragSource(actions=Gdk.DragAction.MOVE)

        def prepare(*_):
            if isinstance(value, Path):
                key = self.folder_name(value)
            elif self.deleted(value):
                return None
            else:
                key = self.lib.key(value)
            self.dragged = value
            return Gdk.ContentProvider.new_for_value(key)

        source.connect("prepare", prepare)
        source.connect("drag-end", lambda *_: setattr(self, "dragged", None))
        row.add_controller(source)

    def row_controls(self, row, note):
        self.drag_source(row, note)
        click = Gtk.GestureClick(button=3)

        def context(gesture, count, x, y):
            self.select(note)
            if self.note is not note:
                return
            items = self.note_items()
            if not self.deleted(note):
                items = [item for item in items if item[1] not in (
                    self.insert_table, self.insert_link, self.image, self.open_find,
                    self.editor.b.undo, self.editor.b.redo)]
                items.insert(3, ("Move to Recently Deleted", self.trash))
            self.show_context(row, items, x, y)

        click.connect("pressed", context)
        row.add_controller(click)

    def show_context(self, row, items, x, y):
        pop = action_popover(items)
        pop.set_parent(row)
        rect = Gdk.Rectangle()
        rect.x, rect.y, rect.width, rect.height = int(x), int(y), 1, 1
        pop.set_pointing_to(rect)
        pop.connect("closed", lambda *_: pop.unparent())
        pop.popup()

    def folder_context(self, item, folder):
        self.drag_source(item, folder)

        def show(_gesture, _count, x, y):
            self.show_context(item, self.folder_actions(folder), x, y)

        def key_pressed(_controller, key, _code, state):
            if key == Gdk.KEY_Menu or (
                key == Gdk.KEY_F10 and state & Gdk.ModifierType.SHIFT_MASK
            ):
                show(None, 0, item.get_width() / 2, item.get_height() / 2)
                return True
            return False

        click = Gtk.GestureClick(button=3)
        click.connect("pressed", show)
        item.add_controller(click)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", key_pressed)
        item.add_controller(keys)

    def folder_drop(self, item, folder):
        target = Gtk.DropTarget.new(str, Gdk.DragAction.MOVE)

        def drop(_, key, x, y):
            note = self.dragged
            if isinstance(note, Path):
                if key != self.folder_name(note) or not self.flush():
                    return False
                try:
                    self.relocate_folder(note, folder)
                except (OSError, ValueError) as error:
                    self.error(error)
                    return False
                return True
            if not note or key != self.lib.key(note) or self.deleted(note):
                return False
            self.select(note)
            if self.note is not note:
                return False
            self.move(folder)
            return note.path.parent == folder

        target.connect("drop", drop)
        item.add_controller(target)

    def step_note(self, delta):
        notes = self.matches()
        if self.note and self.note in notes:
            index = notes.index(self.note) + delta
            while 0 <= index < len(notes):
                if self.query and index >= self.search_limit:
                    self.show_more()
                row = self.row_cache[id(notes[index])][1]
                if row.get_visible():
                    self.select(notes[index])
                    row.grab_focus()
                    return
                index += delta

    def show_saved(self):
        if self.saved_timeout:
            GLib.source_remove(self.saved_timeout)
        self.status_bar.set_visible(True)

        def hide():
            self.saved_timeout = None
            self.status_bar.set_visible(False)
            return False

        self.saved_timeout = GLib.timeout_add(1800, hide)

    def periodic_backup(self):
        self.backup_now()
        return True

    def show_more(self):
        self.search_limit += 40
        self.list_notes(self.matches())

    def search_notes(self):
        if self.focused:
            self.focus_mode()
        if self.layout_mode == "compact":
            self.compact_view = "list"
            self._sync_responsive_layout()
        self.search.grab_focus()

    def highlight_result(self, row, note):
        title, _, preview, _ = row._labels
        title.set_text(note.title)
        preview.set_text(note.preview)
        preview.set_visible(bool(note.preview))
        if not self.query:
            return
        match = daily.excerpt(note.title, self.query)
        target = title
        if not match:
            match = daily.excerpt(note.text, self.query) or daily.excerpt(note.path.stem, self.query)
            target = preview
        if match:
            before, term, after = map(GLib.markup_escape_text, match)
            target.set_markup(f'{before}<span background="#f8d776" foreground="#20232b">{term}</span>{after}')
            target.set_visible(True)
