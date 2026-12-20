import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from library import Library, export_html


class LibraryTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.lib = Library(self.root)

    def create(self, text):
        n = self.lib.new(self.root)
        n.text = text
        self.lib.save(n)
        return n

    def test_round_trip_and_tags(self):
        n = self.create("# Hello 🐧\n\n- [x] **Read** #Books #പഠനം")
        self.assertEqual(n.path.name, "Hello 🐧.md")
        self.assertIn("books", n.tags)
        self.assertEqual(Library(self.root).notes[0].text, n.text)

    def test_conflict(self):
        n = self.create("Initial")
        path = n.path
        path.write_text("External")
        n.text = "Local"
        self.lib.save(n)
        self.assertEqual(path.read_text(), "External")
        self.assertEqual(n.path.read_text(), "Local")
        self.assertEqual(len(Library(self.root).notes), 2)

    def test_daily(self):
        note = self.lib.new(self.root, True)
        self.lib.save(note)
        self.assertIs(note, self.lib.new(self.root, True))
        self.assertEqual(Library(self.root).new(self.root, True).path, note.path)

    def test_duplicate_and_move(self):
        a = self.create("Title")
        b = self.create("Title")
        self.assertNotEqual(a.path, b.path)
        self.lib.pin(a, True)
        dest = self.lib.folder("Personal")
        self.lib.move(a, dest)
        self.assertIn("Personal/Title.md", Library(self.root).pinned)
        self.lib.move(a, self.lib.trash / "Personal")
        self.assertEqual(len(Library(self.root).notes), 2)
        self.lib.move(a, dest)
        self.assertEqual(a.path.read_text(), "Title")

    def test_skip_bad_files(self):
        (self.root / "bad.md").write_bytes(b"\xff")
        (self.root / "link.md").symlink_to(self.root / "bad.md")
        self.lib.scan()
        self.assertEqual(len(self.lib.errors), 1)
        self.assertFalse(self.lib.notes)

    def test_corrupt_pins_and_cache_invalidation(self):
        self.lib.pins.write_text("{bad json")
        reloaded = Library(self.root)
        self.assertEqual(reloaded.pinned, set())
        self.assertEqual(len(reloaded.errors), 1)

        n = self.create("First title\n- [ ] task #one")
        self.assertEqual(n.title, "First title")
        self.assertEqual(n.preview, "task #one")
        self.assertEqual(n.tags, frozenset({"one"}))
        self.assertIn("first title", n.search_text)

        n.text = "# Second title\nUpdated #two"
        self.assertEqual(n.title, "Second title")
        self.assertEqual(n.preview, "Updated #two")
        self.assertEqual(n.tags, frozenset({"two"}))
        self.assertIn("second title", n.search_text)
        self.assertFalse(self.lib.save(n))

    def test_trash_permanent_delete_and_empty_trash(self):
        folder = self.lib.folder("Work")
        a = self.lib.new(folder)
        a.text = "Alpha"
        self.lib.save(a)
        b = self.create("Bravo")
        c = self.create("Keep me")

        with self.assertRaises(ValueError):
            self.lib.delete_permanently(a)

        self.lib.move(a, self.lib.trash / "Work")
        self.lib.move(b, self.lib.trash)
        self.lib.delete_permanently(a)
        self.assertFalse(a.path.exists())
        self.assertFalse((self.lib.trash / "Work").exists())
        self.assertNotIn(a, self.lib.notes)

        count = self.lib.empty_trash()
        self.assertEqual(count, 1)
        self.assertFalse(b.path.exists())
        self.assertEqual(self.lib.notes, [c])

    def test_rename_duplicate_folder_ops_and_export(self):
        folder = self.lib.folder("Projects")
        n = self.lib.new(folder)
        n.text = "# Plan\n> Quote\n- [x] Done [site](https://example.com) <script>"
        self.lib.save(n)
        self.lib.pin(n, True)

        self.lib.rename_note(n, "Roadmap.md")
        self.assertEqual(n.path.name, "Roadmap.md")
        self.assertIn("Projects/Roadmap.md", self.lib.pinned)

        copy = self.lib.duplicate(n)
        self.assertEqual(copy.path.name, "Roadmap copy.md")
        self.assertEqual(copy.text, n.text)

        renamed = self.lib.rename_folder(folder, "Active")
        self.assertEqual(renamed.name, "Active")
        self.assertIn("Active/Roadmap.md", self.lib.pinned)

        html_out = export_html(n)
        self.assertIn("<h1>Plan</h1>", html_out)
        self.assertIn("<blockquote>Quote</blockquote>", html_out)
        self.assertIn('<a href="https://example.com">site</a>', html_out)
        self.assertIn("&lt;script&gt;", html_out)

        (renamed / "extra.txt").write_text("keep")
        with self.assertRaises(ValueError):
            self.lib.delete_folder(renamed)
        (renamed / "extra.txt").unlink()

        self.lib.delete_folder(renamed)
        self.assertFalse(renamed.exists())
        self.assertTrue(all(self.lib.is_deleted(x) for x in self.lib.notes))
