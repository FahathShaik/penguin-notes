import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import penguin as app
from widgets import LibraryEntry, action_popover


class RecentLibraryTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name).resolve()
        self.enterContext(patch.object(app, "CONFIG", root / "config" / "folder"))
        self.home = root / "Personal" / "Notes"
        self.work = root / "Work" / "Notes"
        self.third = root / "Other"
        self.w = app.Window(None)
        self.addCleanup(self.w.destroy)
        for path in (self.home, self.work, self.third):
            path.mkdir(parents=True)
            self.w.open_library(path)

    def recent(self):
        items = self.w.library_items()
        self.assertIn(("Choose another folder…", self.w.choose), items)
        return [item for item in items if isinstance(item, LibraryEntry) and item.forget]

    def test_reopen_and_restart(self):
        work, home = self.recent()
        self.assertEqual([work.path, home.path], [self.work, self.home])
        self.w.new()
        self.w.editor.b.insert_at_cursor("Draft")
        home.activate()
        self.assertEqual(self.w.lib.root, self.home)
        self.assertEqual((self.third / "Draft.md").read_text(), "Draft")
        reopened = app.Window(None)
        self.addCleanup(reopened.destroy)
        self.assertEqual(reopened.lib.root, self.home)
        self.assertEqual(reopened.recent_libraries, [self.home, self.third, self.work])

    def test_missing_folder_keeps_current_library(self):
        self.work.rename(self.work.with_name("offline"))
        current = self.w.lib
        with patch.object(self.w, "error") as error:
            self.recent()[0].activate()
        self.assertIs(self.w.lib, current)
        self.assertEqual(Path(app.CONFIG.read_text()), self.third)
        self.assertFalse(self.work.exists())
        self.assertIn(str(self.work), str(error.call_args.args[0]))

    def test_failed_save_blocks_switch(self):
        self.w.new()
        self.w.editor.b.insert_at_cursor("Pending")
        with patch.object(self.w.lib, "save", side_effect=OSError("Disk full")):
            self.recent()[0].activate()
        self.assertEqual(self.w.lib.root, self.third)
        self.assertEqual(self.w.editor.text(), "Pending")
        self.assertEqual(self.w.recent_libraries, [self.third, self.work, self.home])
        self.assertTrue(self.w.flush())

    def test_menu_scales_and_fits_compact_windows(self):
        with patch("widgets.text_scale", return_value=1.25):
            pop = action_popover(self.w.library_items())
            self.assertEqual(pop.get_child().get_size_request()[0], 385)
            with patch.object(self.w, "get_width", return_value=340):
                compact = action_popover(self.w.library_items(), self.w)
            self.assertLessEqual(compact.get_child().get_size_request()[0], 300)

    def test_switcher_and_settings(self):
        pop = action_popover(self.w.library_items())
        pages = pop.get_child()
        main = pages.get_visible_child()
        area = main.get_first_child().get_next_sibling().get_next_sibling()
        recent = area.get_child().get_child()
        names = [row.get_first_child().get_child().get_last_child().get_text()
                 for row in recent]
        self.assertEqual(names, ["Work  /  Notes", "Personal  /  Notes"])
        main.get_last_child().get_last_child().emit("clicked")
        self.assertEqual(pages.get_visible_child_name(), "tools")
        pages.get_visible_child().get_first_child().emit("clicked")
        self.assertEqual(pages.get_visible_child_name(), "libraries")

    def test_forget_only_removes_history(self):
        note = self.home / "keep.md"
        note.write_text("Keep me")
        pop = action_popover(self.w.library_items())
        main = pop.get_child().get_visible_child()
        area = main.get_first_child().get_next_sibling().get_next_sibling()
        recent = area.get_child().get_child()
        row = recent.get_last_child()
        self.assertEqual(row.get_first_child().get_tooltip_text(), str(self.home))
        row.get_last_child().emit("clicked")
        self.assertEqual(self.w.load_state()["recent_libraries"],
                         [str(self.third), str(self.work)])
        self.assertEqual(note.read_text(), "Keep me")
