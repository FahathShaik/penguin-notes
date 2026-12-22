import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from daily import library_id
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

    def test_tags_ignore_fenced_code(self):
        n = self.create("Title #a\n```c\n#include <x>\n```\n~~~\n#define\n~~~\n#b")
        self.assertEqual(n.tags, frozenset({"a", "b"}))

    def test_tags_ignore_inline_code(self):
        n = self.create("Title\nUse `#fff` or ``a ` #000`` with #css")
        self.assertEqual(n.tags, frozenset({"css"}))

    def test_tags_survive_unmatched_backtick_and_nested_lists(self):
        n = self.create("Title\nA stray ` before #one\n- item\n    - nested #two")
        self.assertEqual(n.tags, frozenset({"one", "two"}))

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

    def test_native_pins_links_and_snapshots_survive_rename_and_trash(self):
        work = self.lib.folder("Work")
        relative = Path("Work") / "Plan.md"
        (self.root / relative).write_text("# Plan")
        self.lib.pins.write_text(json.dumps([str(relative)]))
        history = self.lib.meta / "history" / library_id(str(relative))
        history.mkdir(parents=True)
        (history / "1.txt").write_text("First draft")
        lib = Library(self.root)
        note, = lib.notes
        self.assertEqual(lib.pinned, {"Work/Plan.md"})
        index = lib.new(self.root)
        index.text = f"# Index\n[[{relative}]]"
        lib.save(index)
        lib.rename_note(note, "Route")
        self.assertEqual(index.path.read_text(), "# Index\n[[Work/Route.md]]")
        self.assertEqual(json.loads(lib.pins.read_text()), ["Work/Route.md"])
        lib.move(note, lib.trash / "Work")
        self.assertTrue(lib.is_deleted(note))
        self.assertFalse(lib.pinned)
        lib.move(note, work)
        self.assertFalse(lib.is_deleted(note))
        self.assertEqual(lib.versions(note)[0].read_text(), "First draft")

    def test_restore_registers_nested_folders_once_without_reload(self):
        folder = self.root / "Work" / "Trips"
        folder.mkdir(parents=True)
        self.lib.scan()
        notes = [self.create(title) for title in ("Plan", "Budget")]
        for note in notes:
            self.lib.move(note, folder)
        self.lib.delete_folder(folder.parent)
        for note in notes:
            self.lib.move(note, folder)
            self.assertCountEqual(self.lib.folders, [self.root, folder.parent, folder])

    def test_title_suggestion_is_opt_in_and_preserves_pin_and_history(self):
        note = self.create("# Draft")
        self.lib.pin(note, True)
        note.text = "# Travel / Japan.md"
        self.lib.save(note)
        self.assertEqual(note.path.name, "Draft.md")
        self.assertEqual(note.suggested_filename(), "Travel - Japan.md")
        self.lib.rename_note(note, note.suggested_filename())
        self.assertEqual(note.path, self.root / "Travel - Japan.md")
        self.assertEqual(note.path.read_text(), note.text)
        self.assertIn(self.lib.key(note), self.lib.pinned)
        self.assertEqual(self.lib.versions(note)[0].read_text(), "# Draft")

    def test_suggested_name_cannot_replace_another_note(self):
        other = self.create("# Plan")
        note = self.create("# Draft")
        note.text = "# Plan"
        self.lib.save(note)
        with self.assertRaises(ValueError):
            self.lib.rename_note(note, note.suggested_filename())
        self.assertEqual(other.path.read_text(), "# Plan")
        self.assertTrue(note.path.exists())

    def test_first_save_uses_one_markdown_extension(self):
        note = self.create("# Travel.MD.md")
        self.assertEqual(note.path.name, "Travel.md")

    def test_empty_heading_suggests_current_filename(self):
        note = self.create("# Draft")
        note.text = "#  "
        self.assertEqual(note.suggested_filename(), "Draft.md")

    def test_nested_folder_survives_reload(self):
        work = self.lib.folder("Work")
        trips = self.lib.folder("Trips", work)
        self.lib.folder("Trips")
        note = self.lib.new(trips)
        note.text = "# Budget"
        self.lib.save(note)
        self.assertEqual(Library(self.root).notes[0].path, self.root / "Work/Trips/Budget.md")
        with self.assertRaises(FileExistsError):
            self.lib.folder("Trips", work)

    def test_subfolder_rejects_hidden_names_and_replaced_parent(self):
        work = self.lib.folder("Work")
        for name in ("..", ".hidden", "a/b", " "):
            with self.assertRaises(ValueError):
                self.lib.folder(name, work)
        work.rmdir()
        work.symlink_to(self.lib.meta)
        with self.assertRaises(ValueError):
            self.lib.folder("Trips", work)
        self.assertFalse((self.lib.meta / "Trips").exists())

    def test_move_rejects_cycles_reserved_paths_and_collisions(self):
        work = self.lib.folder("Work")
        child = self.lib.folder("Child", work)
        archive = self.lib.folder("Archive")
        self.lib.folder("Work", archive)
        for parent in (work, child, self.lib.trash, self.root.parent, archive):
            with self.assertRaises(ValueError):
                self.lib.move_folder(work, parent)
            self.assertTrue(child.is_dir())

    def test_folder_move_preserves_assets_history_and_pins(self):
        work = self.lib.folder("Work")
        child = self.lib.folder("Trips", work)
        archive = self.lib.folder("Archive")
        (child / "map.pdf").write_bytes(b"map")
        note = self.lib.new(child)
        note.text = "# Plan"
        self.lib.save(note)
        self.lib.pin(note, True)
        image = ".penguin/images/" + "a" * 64 + ".png"
        note.text += f"\n![Map](../../{image})"
        self.lib.save(note)
        index = self.create("# Index\n[[Work/Trips/Plan.md]]")
        self.lib.move_folder(work, archive)
        dest = archive / "Work/Trips"
        self.assertEqual(note.path, dest / "Plan.md")
        self.assertEqual((dest / "map.pdf").read_bytes(), b"map")
        self.assertIn(f"../../../{image}", note.path.read_text())
        self.assertIn("[[Archive/Work/Trips/Plan.md]]", index.path.read_text())
        self.assertIn("Archive/Work/Trips/Plan.md", Library(self.root).pinned)
        self.assertTrue(self.lib.versions(note))
        self.lib.move_folder(archive / "Work", self.root)
        self.assertIn(f"(../../{image})", note.path.read_text())

    def test_renames_update_only_exact_links_outside_code(self):
        work = self.lib.folder("Work")
        note = self.lib.new(work)
        note.text = "# Plan\n[[Work/Plan.md]]"
        self.lib.save(note)
        examples = (
            "[[Home/Plan.md]] [[Plan]] Work/Plan.md `[[Work/Plan.md]]`\n"
            "``a ` [[Work/Plan.md]]`` \\[[Work/Plan.md]]\n"
            "```md\n[[Work/Plan.md]]\n```\n"
        )
        index = self.create("# Index\n" + examples + "[[Work/Plan.md]]")
        self.lib.rename_note(note, "Route")
        self.lib.rename_folder(work, "Trips")
        self.assertEqual(index.path.read_text(), "# Index\n" + examples + "[[Trips/Route.md]]")
        self.assertEqual(note.path.read_text(), "# Plan\n[[Trips/Route.md]]")

    def test_external_link_edit_aborts_rename_before_moving_files(self):
        note = self.create("# Plan")
        index = self.create("# Index\n[[Plan.md]]")
        index.path.write_text("Edited elsewhere")
        with self.assertRaises(ValueError):
            self.lib.rename_note(note, "Route")
        self.assertEqual(index.path.read_text(), "Edited elsewhere")
        self.assertTrue((self.root / "Plan.md").exists())
        self.assertFalse((self.root / "Route.md").exists())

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
