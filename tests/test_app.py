import unittest
from itertools import pairwise
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import penguin as app
from editor import adaptive_margins, css_font_family, font_choices, resolve_font_family
from widgets import action_popover, text_scale


class WindowTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        config = patch.object(app, "CONFIG", self.root / "config")
        config.start()
        self.addCleanup(config.stop)
        self.w = app.Window(None)
        self.addCleanup(self.w.destroy)
        self.assertIsNone(self.w.lib)
        self.w.open_library(self.root)
        self.e = self.w.editor

    def test_show_in_files(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("Reveal me")
        w.flush()
        path = w.note.path
        self.assertIn("Show in Files", [label for label, _ in w.note_items()])
        with patch.object(app.Gtk.FileLauncher, "open_containing_folder") as launch:
            w.show_in_files()
        launch.assert_called_once_with(w, None, w._finish_show_in_files)
        path.unlink()
        with patch.object(app.Gtk.FileLauncher, "open_containing_folder") as launch, patch.object(
            w, "error"
        ) as error:
            w.show_in_files()
        launch.assert_not_called()
        error.assert_called_once()
        w.new()
        self.e.b.insert_at_cursor("Trashed")
        w.flush()
        w.trash()
        w.select_scope("trash")
        w.select(w.note)
        self.assertNotIn("Show in Files", [label for label, _ in w.note_items()])
    def test_restore_and_open_nested_note_by_native_or_portable_key(self):
        relative = Path("Work") / "Plan.md"
        self.w.lib.folder("Work")
        (self.root / relative).write_text("# Plan")
        (self.root / "Index.md").write_text("# Index")
        self.w.open_library(self.root, restore_note=str(relative))
        self.assertEqual(self.w.note.path, self.root / relative)
        for key in (str(relative), relative.as_posix()):
            self.w.open_link("[[Index.md]]")
            self.assertEqual(self.w.note.path, self.root / "Index.md")
            self.w.open_link(f"[[{key}]]")
            self.assertEqual(self.w.note.path, self.root / relative)

    def test_edit_and_reopen(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("My day\nWrite #daily")
        self.e.b.select_range(self.e.at(7), self.e.at(12))
        self.e.format("**")
        w.flush()
        self.assertEqual(
            (self.root / "My day.md").read_text(), "My day\n**Write** #daily"
        )
        w.today()
        w.today()
        self.assertEqual(len(w.lib.notes), 2)
        w.reload()
        w.select_scope("#daily")
        self.assertEqual(w.note.title, "My day")
        w.trash()
        self.assertIsNone(w.note)
        w.select_scope("trash")
        self.assertFalse(w.editor.get_editable())
        w.restore()
        self.assertTrue(w.editor.get_editable())
        w.search.set_text("absent")
        w.search_changed(w.search)
        self.assertIsNone(w.note)

    def test_checklist(self):
        self.w.new()
        self.e.b.insert_at_cursor("Title\nOne")
        self.e.format("- [ ] ")
        self.assertEqual(self.e.text(), "Title\n- [ ] One")
        self.e.key(None, app.Gdk.KEY_Return, None, 0)
        self.assertEqual(self.e.text(), "Title\n- [ ] One\n- [ ] ")
        self.e.key(None, app.Gdk.KEY_Return, None, 0)
        self.assertEqual(self.e.text(), "Title\n- [ ] One\n")
        self.w.toggle_source()
        self.assertFalse(self.e.task_lines)
        self.w.flush()

    def test_toggle_preserves_caret_and_selection(self):
        from unittest.mock import Mock

        self.w.new()
        self.e.b.insert_at_cursor("Hello\n- [x] first\n- [ ] second")
        self.assertEqual(self.w.note.preview, "first second")
        self.w.present()
        while app.GLib.MainContext.default().iteration(False):
            pass
        e = self.e
        rect = e.get_iter_location(e.b.get_iter_at_line(1)[1])
        point = e.buffer_to_window_coords(
            app.Gtk.TextWindowType.WIDGET, rect.x + 9, rect.y + rect.height // 2
        )
        initial = e.cursor()
        e.click(Mock(), 1, *point)
        self.assertIn("- [ ] first", e.text())
        self.assertEqual(e.cursor(), initial)
        e.b.select_range(e.at(initial - 6), e.at(initial))
        e.click(Mock(), 1, *point)
        self.assertIn("- [x] first", e.text())
        self.assertEqual(e.cursor(), initial - 6)
        self.assertEqual(
            [it.get_offset() for it in e.b.get_selection_bounds()],
            [initial - 6, initial],
        )
        self.w.toggle_source()
        self.assertIsNone(e.task_at(*point))
        self.w.flush()

    def test_incremental_render_matches_full_render(self):
        self.w.new()
        e = self.e
        e.b.set_text("Title\n- [ ] first\n- [x] second\n#tag **bold**")

        def state():
            tags = [
                sorted(tag.props.name for tag in e.at(i).get_tags())
                for i in range(e.b.get_char_count())
            ]
            return (tags, e.task_lines.copy(), e.words)

        def compare():
            incremental = state()
            e.render()
            self.assertEqual(incremental, state())

        e.b.insert(e.at(2), "🐧 new ")
        compare()
        e.b.insert(e.at(e.text().index("first")), "**a** ")
        compare()
        e.b.insert(e.at(0), "```")
        compare()
        self.assertFalse(e.task_lines)
        e.b.delete(e.at(0), e.at(3))
        compare()
        e.b.insert(e.at(0), "Above\n")
        compare()
        e.b.undo()
        compare()
        self.w.flush()

    def test_rows_survive_select_search_and_save(self):
        w = self.w
        for title in ("Alpha", "Bravo", "Charlie"):
            w.new()
            w.editor.b.insert_at_cursor(title)
            w.flush()
        a, b, c = w.lib.notes
        row = w.row_cache[id(b)][1]
        w.select(b)
        self.assertTrue(row.has_css_class("selected"))
        w.select(a)
        self.assertFalse(row.has_css_class("selected"))
        w.editor.b.insert_at_cursor("Updated ")
        w.flush()
        self.assertIs(w.row_cache[id(b)][1], row)
        self.assertEqual(
            w.row_cache[id(a)][1].get_child().get_first_child().get_text(), a.title
        )
        w.search.set_text("charlie")
        w.search_changed(w.search)
        self.assertIs(w.note, c)
        self.assertIsNone(row.get_parent())
        w.select_scope(None)
        self.assertIs(row.get_parent(), w.rows)
        w.pin()
        self.assertIs(w.rows.get_first_child(), w.group_cache["Pinned"])
        self.assertEqual(w.group_cache["Pinned"].get_child().get_first_child().get_text(), "Pinned")

    def test_open_with_pointer_over_formatted_checklist(self):
        text = "Hello\n- [x] " + "a" * 23 + "\n- [ ] \n## Heading\n- [ ] **Bold**"
        (self.root / "Checklist.md").write_text(text)
        self.w.reload()
        self.w.present()
        while app.GLib.MainContext.default().iteration(False):
            pass
        e = self.w.editor
        for line in (1, 2, 3, 4):
            it = e.b.get_iter_at_line(line)[1]
            rect = e.get_iter_location(it)
            y = rect.y + rect.height // 2
            for x in range(0, e.get_width(), 4):
                point = e.buffer_to_window_coords(app.Gtk.TextWindowType.WIDGET, x, y)
                e.hover(None, *point)
                # GTK also resolves text positions for ordinary clicks.
                e.get_iter_at_location(x, y)
        self.assertEqual(e.text(), text)

    def test_inline_code_is_not_styled_as_tag(self):
        self.e.b.set_text("Title\n`#fff` #css")
        tag = self.e.b.get_tag_table().lookup("tag")
        self.assertFalse(self.e.at(8).has_tag(tag))
        self.assertTrue(self.e.at(14).has_tag(tag))

    def test_click_active_tag_returns_to_all_notes(self):
        w = self.w
        for tag in ("demo", "history"):
            (self.root / f"{tag}.md").write_text(f"{tag}\n#{tag}", encoding="utf8")
        w.reload()
        for tag in ("#demo", "#history"):
            w.nav_buttons[tag].emit("clicked")
            self.assertEqual(w.scope, tag)
            self.assertTrue(w.nav_buttons[tag].has_css_class("chosen"))
            self.assertEqual([n.title for n in w.matches()], [tag[1:]])
        self.assertFalse(w.nav_buttons["#demo"].has_css_class("chosen"))
        w.nav_buttons["#history"].emit("clicked")
        self.assertIsNone(w.scope)
        self.assertTrue(w.nav_buttons[None].has_css_class("chosen"))
        self.assertFalse(w.nav_buttons["#history"].has_css_class("chosen"))
        self.assertEqual(len(w.matches()), 2)

    def test_folder_clicks_keep_dividers_and_sidebar_stable(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("A title\nA long preview " + "word " * 100)
        w.trash()
        w.new()
        self.e.b.insert_at_cursor("Short\n#tag")
        w.flush()
        w.present()
        middle = w.side.get_next_sibling()

        def measure():
            # Allow GTK to finish the queued size allocation before measuring.
            loop = app.GLib.MainLoop()
            app.GLib.timeout_add(60, loop.quit)
            loop.run()
            return w.side.get_width(), middle.get_width(), self.e.get_width()

        initial = measure()
        self.assertTrue(all(initial))
        buttons = w.nav_buttons.copy()
        active = w.note
        row = w.row_cache[id(active)][1]
        self.e.b.place_cursor(self.e.at(3))
        for scope in (self.root, "#tag", None, "trash", self.root, None):
            buttons[scope].emit("clicked")
            self.assertEqual(measure(), initial)
            self.assertEqual(w.scope, scope)
            self.assertIs(w.nav_buttons[scope], buttons[scope])
            self.assertTrue(buttons[scope].has_css_class("chosen"))
            if scope != "trash":
                self.assertIs(w.row_cache[id(active)][1], row)
            if scope == "#tag":
                self.assertEqual(self.e.cursor(), 3)

    def test_task_alignment(self):
        self.w.new()
        e = self.e
        e.b.insert_at_cursor(
            "Sample\n\n- [ ] Hey buddy\n- [x] sss\n- [ ] \n- [ ] " + "word " * 50
        )
        self.w.present()
        loop = app.GLib.MainLoop()
        app.GLib.timeout_add(80, loop.quit)
        loop.run()
        positions = []
        for line in range(2, 6):
            marker = e.b.get_iter_at_line(line)[1]
            circle = e.box_bounds(marker)
            text = e.get_iter_location(e.at(marker.get_offset() + 6))
            self.assertAlmostEqual(
                circle.get_y() + circle.get_height() / 2,
                text.y + text.height / 2,
                delta=1,
            )
            self.assertEqual(circle.get_x(), e.get_left_margin())
            positions.append((text.x, text.y))
        self.assertEqual(len({x for x, y in positions}), 1)
        self.assertEqual(len({b[1] - a[1] for a, b in pairwise(positions)}), 1)
        self.assertTrue(e.forward_display_line(marker))
        self.assertAlmostEqual(e.get_iter_location(marker).x, positions[-1][0], delta=2)
        self.w.flush()

    def test_local_copy_filename_and_config_whitespace(self):
        note_path = self.root / "Notes (local copy).md"
        note_path.write_text("Notes (local copy)\nBody")
        self.w.reload()
        self.e.b.insert_at_cursor(" update")
        self.assertTrue(self.w.flush())
        self.assertFalse(self.w.warning.get_visible())

        cfg = self.root / "saved_config"
        cfg.write_text(f"  {self.root}\n")
        with patch.object(app, "CONFIG", cfg):
            w2 = app.Window(None)
            self.addCleanup(w2.destroy)
            self.assertIsNotNone(w2.lib)
            self.assertEqual(w2.lib.root, self.root.resolve())

    def test_trash_permanent_delete_and_empty_in_window(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("First")
        w.new()
        self.e.b.insert_at_cursor("Second")
        w.flush()
        first, second = w.lib.notes
        w.select(first)
        w.trash()
        w.select(second)
        w.trash()
        w.select_scope("trash")
        self.assertTrue(w.delete.get_sensitive())
        self.assertIn("Delete permanently", [label for label, _ in w.note_items()][1])
        w.perform_delete_permanently(w.note)
        self.assertEqual(len(w.lib.notes), 1)
        w.perform_empty_trash()
        self.assertEqual(w.lib.notes, [])
        self.assertIsNone(w.note)

    def test_search_without_notes_closes_find_and_preserves_library(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("Journal")
        w.open_find()
        w.find_entry.set_text("Journal")
        w.search.set_text("absent")
        w.search_changed(w.search)
        self.assertFalse(w.find_bar.get_visible())
        self.assertFalse(self.e.find_matches)
        w.empty_action.emit("clicked")
        self.assertEqual(w.note.title, "Journal")
        self.assertEqual(len(w.lib.notes), 1)

    def test_empty_trash_action_returns_to_notes_without_creating_one(self):
        w = self.w
        w.select_scope("trash")
        w.empty_action.emit("clicked")
        self.assertIsNone(w.scope)
        self.assertFalse(w.lib.notes)

    def test_daily_editor_features_and_find_replace(self):
        w = self.w
        w.new()
        e = self.e
        e.b.set_text(
            "### Sub\n> Quote\n---\n- [ ] Task [link](https://example.com) https://penguin.test\nPlain"
        )
        e.render()
        self.assertEqual(e.task_lines, {3: (0, False)})

        # Ctrl+Enter toggles task line, Tab indents, Shift+Tab outdents
        e.b.place_cursor(e.b.get_iter_at_line(3)[1])
        e.key(None, app.Gdk.KEY_Return, None, app.Gdk.ModifierType.CONTROL_MASK)
        self.assertIn("- [x] Task", e.text())
        e.key(None, app.Gdk.KEY_Tab, None, 0)
        self.assertIn("\n  - [x] Task", e.text())
        e.key(None, app.Gdk.KEY_ISO_Left_Tab, None, app.Gdk.ModifierType.SHIFT_MASK)
        self.assertIn("\n- [x] Task", e.text())

        # Ctrl+Enter on plain line converts to checklist
        e.b.place_cursor(e.b.get_iter_at_line(4)[1])
        e.key(None, app.Gdk.KEY_Return, None, app.Gdk.ModifierType.CONTROL_MASK)
        self.assertTrue(e.text().endswith("\n- [ ] Plain"))

        # Blockquote continuation and exit
        end_quote = e.b.get_iter_at_line(1)[1]
        end_quote.forward_to_line_end()
        e.b.place_cursor(end_quote)
        e.key(None, app.Gdk.KEY_Return, None, 0)
        self.assertIn("> Quote\n> ", e.text())
        e.key(None, app.Gdk.KEY_Return, None, 0)
        self.assertNotIn("> Quote\n> ", e.text())

        # In-note Find & Replace
        w.open_find()
        w.find_entry.set_text("task")
        self.assertEqual(len(e.find_matches), 1)
        w.replace_entry.set_text("Item")
        w.replace_one()
        self.assertIn("- [x] Item", e.text())
        w.find_entry.set_text("Item")
        w.replace_entry.set_text("Todo")
        w.replace_all_matches()
        self.assertIn("- [x] Todo", e.text())
        w.close_find()
        self.assertFalse(e.find_matches)

    def test_theme_and_state_persistence_and_note_actions(self):
        w = self.w
        folder = w.lib.folder("NotesDir")
        w.select_scope(folder)
        w.new()
        self.e.b.insert_at_cursor("Original")
        w.flush()
        orig = w.note
        w.duplicate_note()
        self.assertEqual(len(w.lib.notes), 2)
        self.assertIsNot(w.note, orig)
        w._finish_rename_note(w.note, "Renamed Copy")
        self.assertEqual(w.note.path.name, "Renamed Copy.md")

        w.apply_theme("dark")
        self.assertTrue(w.has_css_class("dark"))
        w.toggle_side()
        w.sort()
        w.save_state()

        w2 = app.Window(None)
        self.addCleanup(w2.destroy)
        self.assertEqual(w2.theme, "dark")
        self.assertTrue(w2.has_css_class("dark"))
        self.assertFalse(w2.side.get_visible())
        self.assertTrue(w2.sort_title)
        self.assertEqual(w2.note.path.name, "Renamed Copy.md")

        w2.perform_delete_folder(folder)
        self.assertFalse(folder.exists())
        self.assertEqual(len([n for n in w2.lib.notes if not w2.deleted(n)]), 0)

    def test_cursor_is_restored_per_note(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("First\nAn unfinished thought")
        first = w.note
        self.e.b.place_cursor(self.e.at(9))
        w.new()
        self.e.b.insert_at_cursor("Second")
        w.select(first)
        self.assertEqual(self.e.cursor(), 9)

    def test_link_resolves_exact_relative_path(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("First")
        first = w.note
        w.new()
        self.e.b.insert_at_cursor("Second")
        w.open_link("[[First.md]]")
        self.assertIs(w.note, first)

    def test_focus_mode_preserves_hidden_sidebar(self):
        w = self.w
        w.toggle_side()
        w.focus_mode()
        self.assertFalse(w.middle.get_visible())
        w.focus_mode()
        self.assertTrue(w.middle.get_visible())
        self.assertFalse(w.side.get_visible())

    def test_search_highlight_preserves_literal_markup(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("Topic\nSome\n<em>Needle</em>")
        w.flush()
        w.search.set_text("needle")
        w.search_changed(w.search)
        preview = w.row_cache[id(w.note)][1]._labels[2]
        self.assertEqual(preview.get_text(), "<em>Needle</em>")

    def test_live_table_preserves_markdown_across_source_toggle(self):
        self.w.new()
        text = "Plan\n| Task | Owner |\n| --- | --- |\n| Ship | Sam |\nNext"
        self.e.b.set_text(text)
        self.assertEqual(self.e.table_rows[3][2], ["Ship", "Sam"])
        self.w.toggle_source()
        self.assertFalse(self.e.table_rows)
        self.w.toggle_source()
        self.assertEqual(self.e.table_rows[1][2], ["Task", "Owner"])
        self.assertEqual(self.e.text(), text)

    def test_table_reparses_when_separator_changes_without_newlines(self):
        self.w.new()
        text = "Plan\n| A |\n| -- |\n| B |"
        self.e.b.set_text(text)
        self.assertFalse(self.e.table_rows)
        self.e.b.insert(self.e.at(text.index("--")), "-")
        self.assertEqual(self.e.table_rows[3][2], ["B"])
        self.e.b.undo()
        self.assertFalse(self.e.table_rows)

    def test_collapsing_group_preserves_edits_and_search_reveals_matches(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("Journal")
        note = w.note
        row = w.row_cache[id(note)][1]
        w.group_cache["Today"].emit("clicked")
        self.assertFalse(row.get_visible())
        self.assertIs(w.note, note)
        self.assertTrue(w.flush())
        self.assertEqual(note.path.read_text(), "Journal")
        w.search.set_text("journal")
        w.search_changed(w.search)
        self.assertTrue(row.get_visible())
        w.select_scope(None)
        self.assertFalse(row.get_visible())
        w.group_cache["Today"].emit("clicked")
        self.assertTrue(row.get_visible())

    @staticmethod
    def _pump(ms=70):
        loop = app.GLib.MainLoop()
        app.GLib.timeout_add(ms, loop.quit)
        loop.run()

    def test_font_discovery_fallback_and_typography_persistence(self):
        choices = font_choices(["DejaVu Sans", "serif", "Noto Sans", "DejaVu Sans"])
        self.assertEqual(choices[:3], ["Default", "Serif", "Monospace"])
        self.assertEqual(choices.count("DejaVu Sans"), 1)
        self.assertEqual(resolve_font_family("dejavu sans", choices), "DejaVu Sans")
        self.assertEqual(resolve_font_family("Missing Font Family", choices), "Default")
        self.assertEqual(css_font_family("Default"), "")
        self.assertEqual(css_font_family("Serif"), "font-family: serif;")
        self.assertEqual(css_font_family('My "Font"'), 'font-family: "My \\"Font\\"", sans-serif;')

        w = self.w
        w.family = resolve_font_family("Monospace")
        w.line_gap = 12
        w.apply_font_size(20)
        w.save_state()

        cfg = self.root / "saved_font_cfg"
        cfg.write_text(str(self.root))
        with patch.object(app, "CONFIG", cfg):
            w2 = app.Window(None)
            self.addCleanup(w2.destroy)
            self.assertEqual(w2.family, "Monospace")
            self.assertEqual(w2.font_size, 20)
            self.assertEqual(w2.line_gap, 12)

    def test_system_text_scaling_updates_editor_icons_and_tag_flow(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("Tags\n#alpha #beta #gamma #delta")
        w.flush()
        flow = w.nav.get_last_child()
        self.assertIsInstance(flow, app.Gtk.FlowBox)
        self.assertIn("#alpha", w.nav_buttons)
        self.assertIn("#delta", w.nav_buttons)

        settings = app.Gtk.Settings.get_default()
        original_dpi = settings.get_property("gtk-xft-dpi")
        self.addCleanup(settings.set_property, "gtk-xft-dpi", original_dpi)

        settings.set_property("gtk-xft-dpi", 98304)
        self._pump(40)
        base_scale = text_scale()
        base_box = self.e.box_size
        base_icon = w.compose.get_child().get_pixel_size()

        settings.set_property("gtk-xft-dpi", int(96 * 1.5 * 1024))
        self._pump(40)
        self.assertAlmostEqual(text_scale(), 1.5, places=2)
        self.assertGreater(self.e.box_size, base_box)
        self.assertGreater(w.compose.get_child().get_pixel_size(), base_icon)
        self.assertGreater(base_scale, 0)

    def test_responsive_breakpoints_and_compact_navigation(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("First note")
        w.flush()

        # Breakpoint transitions preserve the user's wide sidebar preference.
        w._sync_responsive_layout(1190)
        self.assertEqual(w.layout_mode, "wide")
        self.assertTrue(w.side.get_visible())
        w._sync_responsive_layout(800)
        self.assertEqual(w.layout_mode, "medium")
        self.assertFalse(w.side.get_visible())
        w._sync_responsive_layout(440)
        self.assertEqual(w.layout_mode, "compact")
        w._sync_responsive_layout(1190)
        self.assertEqual(w.layout_mode, "wide")
        self.assertTrue(w.side.get_visible())
        self.assertFalse(w.back_btn.get_visible())

        w.present()
        self._pump(80)
        self.assertEqual(w.layout_mode, "wide")
        self.assertTrue(w.side.get_visible())
        self.assertTrue(w.middle.get_visible())
        self.assertTrue(w.main.get_visible())

        cfg = self.root / "resp_cfg"
        cfg.write_text(str(self.root))
        with patch.object(app, "CONFIG", cfg):
            w_med = app.Window(None)
            self.addCleanup(w_med.destroy)
            w_med.set_default_size(800, 600)
            w_med.present()
            self._pump(90)
            self.assertEqual(w_med.layout_mode, "medium")
            self.assertFalse(w_med.side.get_visible())
            self.assertTrue(w_med.middle.get_visible())
            self.assertTrue(w_med.main.get_visible())
            w_med.toggle_side()
            self.assertTrue(w_med.side.get_visible())

            w_compact = app.Window(None)
            self.addCleanup(w_compact.destroy)
            w_compact.set_default_size(440, 560)
            w_compact.present()
            self._pump(90)
            self.assertEqual(w_compact.layout_mode, "compact")
            self.assertLessEqual(w_compact.get_width(), 460)
            self.assertTrue(w_compact.main.get_visible())
            self.assertFalse(w_compact.middle.get_visible())
            self.assertTrue(w_compact.back_btn.get_visible())
            self.assertFalse(w_compact._quick_format_widgets[0].get_visible())

            w_compact.back_btn.emit("clicked")
            self._pump(40)
            self.assertTrue(w_compact.middle.get_visible())
            self.assertTrue(w_compact.middle_controls.get_visible())
            self.assertFalse(w_compact.main.get_visible())

            w_compact.toggle_side()
            self._pump(40)
            self.assertTrue(w_compact.side.get_visible())
            self.assertTrue(w_compact.side_controls.get_visible())

            w_compact.navigate(None)
            self._pump(40)
            self.assertTrue(w_compact.middle.get_visible())
            self.assertFalse(w_compact.side.get_visible())

    def test_narrow_find_bar_and_dialog_clamping(self):
        w = self.w
        w.new()
        self.e.b.insert_at_cursor("Find me here")
        w.flush()
        w.set_default_size(400, 520)
        w.present()
        self._pump(90)

        w.open_find(replace=True)
        self._pump(60)
        self.assertEqual(w.find_row.get_orientation(), app.Gtk.Orientation.VERTICAL)
        self.assertEqual(w.replace_row.get_orientation(), app.Gtk.Orientation.VERTICAL)
        w.close_find()

        w.preview()
        self._pump(60)
        dialogs = [t for t in app.Gtk.Window.list_toplevels() if t is not w and t.get_visible()]
        self.assertEqual(len(dialogs), 1)
        self.assertLessEqual(dialogs[0].get_width(), w.get_width())
        dialogs[0].destroy()

    def test_adaptive_editor_margins_scale_with_width_and_font_size(self):
        self.assertEqual(adaptive_margins(400, 16.0), 23)
        self.assertEqual(adaptive_margins(320, 16.0), 16)
        self.assertEqual(adaptive_margins(1000, 16.0), 140)
        # Larger text widens the comfortable reading measure instead of wrapping early.
        self.assertLess(adaptive_margins(1200, 24.0), adaptive_margins(1200, 16.0))
        self.assertEqual(adaptive_margins(1000, 24.0, source=True), 36)

    def test_semantic_destructive_styles_and_scaled_pane_widths(self):
        pop = action_popover([
            ("Restore note", lambda: None),
            ("Delete permanently…", lambda: None),
            ("Move to Recently Deleted", lambda: None),
        ])
        buttons = []
        child = pop.get_child().get_child().get_child().get_first_child()
        while child:
            buttons.append(child)
            child = child.get_next_sibling()
        self.assertFalse(buttons[0].has_css_class("destructive-action"))
        self.assertTrue(buttons[1].has_css_class("destructive-action"))
        self.assertTrue(buttons[2].has_css_class("destructive-action"))

        w = self.w
        w.new()
        self.e.b.insert_at_cursor("Disposable")
        w.flush()
        self.assertFalse(w.delete.has_css_class("permanent"))
        self.assertFalse(w.state_pill.has_css_class("danger"))
        w.trash()
        w.select_scope("trash")
        self.assertTrue(w.delete.has_css_class("permanent"))
        self.assertTrue(w.state_pill.has_css_class("danger"))

        settings = app.Gtk.Settings.get_default()
        original_dpi = settings.get_property("gtk-xft-dpi")
        self.addCleanup(settings.set_property, "gtk-xft-dpi", original_dpi)
        settings.set_property("gtk-xft-dpi", int(96 * 1.25 * 1024))
        side_w, list_w = w._pane_widths()
        self.assertGreater(side_w, 220)
        self.assertGreater(list_w, 278)
