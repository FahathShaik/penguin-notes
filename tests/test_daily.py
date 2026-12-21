import hashlib
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import daily
from library import Library, export_html


class MarkdownTests(unittest.TestCase):
    def test_tasks_keep_line_numbers_and_skip_code(self):
        text = "# Plan\n```\n- [ ] example\n```\n  * [X] done\n- [ ] next"
        self.assertEqual(list(daily.tasks(text)), [(4, True, "done"), (5, False, "next")])

    def test_tables_round_trip_escaped_pipes_empty_cells_and_unicode(self):
        rows = [["Item", "Status"], ["A | B", ""], ["🐧", "OK"]]
        self.assertEqual(list(daily.blocks(daily.table_markdown(rows))), [("table", rows)])

    def test_code_fences_keep_tables_literal(self):
        text = "```\n| A |\n| --- |\n```"
        self.assertEqual([value for kind, value in daily.blocks(text) if kind == "text"],
                         text.splitlines())

    def test_casefolded_excerpt_preserves_display_characters(self):
        self.assertEqual(daily.excerpt("Test\nStraße <b>", "strasse"), ("", "Straße", " <b>"))


class RecoveryTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "notes"
        self.lib = Library(self.root)
        self.note = self.lib.new(self.root)
        self.note.text = "Plan\nFirst draft"
        self.lib.save(self.note)

    def test_history_survives_repeated_saves_and_rename(self):
        for value in ("second", "third"):
            self.note.text = value
            self.lib.save(self.note)
        self.lib.rename_note(self.note, "Roadmap")
        self.assertEqual([v.read_text() for v in self.lib.versions(self.note)], ["Plan\nFirst draft"])

    def test_external_edits_never_become_an_overwritten_version(self):
        self.note.path.write_text("external")
        self.note.text = "local"
        self.assertTrue(self.lib.save(self.note))
        self.assertEqual((self.root / "Plan.md").read_text(), "external")
        self.assertEqual(self.lib.versions(self.note), [])

    def test_backup_contains_markdown_images_and_pins_but_not_symlinks(self):
        self.lib.pin(self.note, True)
        daily.store_image(self.root, self.note, b"picture")
        (self.root / "alias.md").symlink_to(self.note.path)
        destination = self.root.parent / "backups"
        archive = daily.backup(self.root, destination)
        with ZipFile(archive) as stored:
            self.assertEqual(stored.read("Plan.md").decode(), self.note.text)
            self.assertNotIn("alias.md", stored.namelist())
            self.assertIn(".penguin/pins.json", stored.namelist())
            self.assertIn(".penguin/images/" + hashlib.sha256(b"picture").hexdigest() + ".png",
                          stored.namelist())

    def test_attachment_link_stays_relative_after_move(self):
        self.note.text += "\n" + daily.store_image(self.root, self.note, b"picture")
        self.lib.save(self.note)
        self.lib.move(self.note, self.lib.folder("Work"))
        self.assertIn("(../.penguin/images/", self.note.path.read_text())
        self.assertEqual(self.note.original, self.note.path.read_text())

    def test_legacy_windows_image_exports_and_moves_with_forward_slashes(self):
        link = daily.store_image(self.root, self.note, b"picture")
        self.assertIn("(.penguin/images/", link)
        self.note.text += "\n" + link.replace("/", "\\")
        self.lib.save(self.note)
        self.assertIn("data:image/png;base64,", export_html(self.note, self.root))
        self.lib.move(self.note, self.lib.folder("Work"))
        self.assertIn(link.replace("](", "](../"), self.note.path.read_text())
        self.assertIn("data:image/png;base64,", export_html(self.note, self.root))

    def test_html_embeds_managed_images_and_escapes_cells(self):
        self.note.text += "\n" + daily.store_image(self.root, self.note, b"picture")
        self.note.text += "\n| A |\n| --- |\n| <script> |"
        output = export_html(self.note, self.root)
        self.assertIn("data:image/png;base64,", output)
        self.assertIn("<td>&lt;script&gt;</td>", output)

    def test_attachments_cannot_follow_symlinks_outside_library(self):
        (self.lib.meta / "images").symlink_to(self.root.parent, target_is_directory=True)
        with self.assertRaises(ValueError):
            daily.store_image(self.root, self.note, b"picture")


class TableEditingTests(unittest.TestCase):
    def test_cursor_in_table_replaces_only_table(self):
        table = daily.table_markdown([["Plan", "Owner"], ["Draft", "Sam"]])
        text = "Title\n" + table + "\nAfter"
        start, end, rows = daily.table_at(text, text.index("Sam"))
        self.assertEqual(text[start:end], table)
        self.assertEqual(rows[1], ["Draft", "Sam"])

    def test_fenced_example_is_not_an_editable_table(self):
        text = "```\n| A |\n| --- |\n| B |\n```"
        self.assertIsNone(daily.table_at(text, text.index("B")))


class BackupRestoreTests(unittest.TestCase):
    def test_extracted_archive_reopens_as_a_library(self):
        with TemporaryDirectory() as tmp:
            base = Path(tmp)
            lib = Library(base / "original")
            note = lib.new(lib.folder("Work"))
            note.text = "Project\n" + daily.store_image(lib.root, note, b"photo")
            lib.save(note)
            lib.pin(note, True)
            with ZipFile(daily.backup(lib.root, base / "backups")) as archive:
                archive.extractall(base / "restored")
            restored = Library(base / "restored")
            self.assertEqual(restored.notes[0].text, note.text)
            self.assertEqual(restored.pinned, lib.pinned)
            self.assertIn("data:image/png", export_html(restored.notes[0], restored.root))
