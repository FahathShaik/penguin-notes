"""A library is a directory of ordinary UTF-8 Markdown documents."""

import html
import json
import os
import re
import tempfile
import time
from dataclasses import dataclass, field
from datetime import date
from pathlib import Path

from daily import (
    block_html, blocks, library_id, portable_key, rebase_images, rewrite_links, without_code,
)

TAG_RE = re.compile(r"(?<![\w/])#([\w-]+)")
CHECKBOX_RE = re.compile(r"(?m)^[ \t]*[-*] \[[ xX]\] ?")
PREVIEW_PREFIX_RE = re.compile(r"(?m)^[ \t]*(?:#{1,6} |> ?|[-*] |\d+\. )")
PREVIEW_RULE_RE = re.compile(r"(?m)^[ \t]*(?:-{3,}|\*{3,}|_{3,})[ \t]*$")
PREVIEW_LINK_RE = re.compile(r"\[([^\]]+)\]\((https?://[^\s)]+)\)")
PREVIEW_INLINE_RE = re.compile(r"(\*\*|~~|`|\*)(?=\S)(.+?)(?<!\s)\1")
FILENAME_SAFE_RE = re.compile(r"[/\x00-\x1f]")
HTML_INLINE_RE = re.compile(
    r"(\*\*|~~|`|\*)(?=\S)(.+?)(?<!\s)\1|\[([^\]]+)\]\((https?://[^\s)]+)\)|(?<![(\w])(https?://[^\s<>)\]]+)"
)


def atomic_write(path, text):
    with tempfile.NamedTemporaryFile(
        dir=path.parent, mode="w", encoding="utf8", delete=False
    ) as f:
        try:
            f.write(text)
            f.flush()
            os.fsync(f.fileno())
            f.close()
            os.replace(f.name, path)
        finally:
            Path(f.name).unlink(missing_ok=True)


@dataclass
class Note:
    path: Path
    text: str
    modified: float
    original: str | None
    _meta_text: str | None = field(default=None, init=False, repr=False, compare=False)
    _meta_path: Path | None = field(default=None, init=False, repr=False, compare=False)
    _title: str | None = field(default=None, init=False, repr=False, compare=False)
    _preview: str | None = field(default=None, init=False, repr=False, compare=False)
    _tags: frozenset[str] | None = field(default=None, init=False, repr=False, compare=False)
    _search_text: str | None = field(default=None, init=False, repr=False, compare=False)
    _key_root: Path | None = field(default=None, init=False, repr=False, compare=False)
    _key_path: Path | None = field(default=None, init=False, repr=False, compare=False)
    _key: str = field(default="", init=False, repr=False, compare=False)
    _deleted: bool = field(default=False, init=False, repr=False, compare=False)

    def _sync_meta(self):
        if self._meta_text is not self.text:
            self._meta_text = self.text
            self._title = None
            self._preview = None
            self._tags = None
            self._search_text = None
        if self._meta_path is not self.path:
            self._meta_path = self.path
            self._title = None
            self._search_text = None

    @property
    def title(self):
        self._sync_meta()
        if self._title is None:
            self._title = (
                self.text.partition("\n")[0].lstrip("# ").strip() or self.path.stem
            )
        return self._title

    def suggested_filename(self):
        stem = FILENAME_SAFE_RE.sub("-", self.title).strip(" .")[:55].rstrip(" .")
        while stem.lower().endswith(".md"):
            stem = stem[:-3].rstrip(" .")
        return (stem or "New Note") + ".md"

    @property
    def preview(self):
        self._sync_meta()
        if self._preview is None:
            body = self.text.partition("\n")[2][:1024]
            body = CHECKBOX_RE.sub("", body)
            body = PREVIEW_RULE_RE.sub("", body)
            body = PREVIEW_PREFIX_RE.sub("", body)
            body = PREVIEW_LINK_RE.sub(r"\1", body)
            body = PREVIEW_INLINE_RE.sub(r"\2", body)
            self._preview = " ".join(body.split())[:140]
        return self._preview

    @property
    def tags(self):
        self._sync_meta()
        if self._tags is None:
            self._tags = frozenset(TAG_RE.findall(without_code(self.text).casefold()))
        return self._tags

    @property
    def search_text(self):
        self._sync_meta()
        if self._search_text is None:
            self._search_text = (self.path.stem + " " + self.text).casefold()
        return self._search_text


class Library:
    def __init__(self, root):
        self.root = Path(root).expanduser().resolve()
        self.meta = self.root / ".penguin"
        self.trash = self.meta / "trash"
        self.trash.mkdir(parents=True, exist_ok=True)
        self.pins = self.meta / "pins.json"
        self.pinned = set()
        self.notes = []
        self.errors = []
        self.folders = []
        self.scan()
        self._load_pins()

    def _load_pins(self):
        if not self.pins.exists():
            return
        try:
            data = json.loads(self.pins.read_text(encoding="utf8"))
            if isinstance(data, list):
                self.pinned = {portable_key(item) for item in data if isinstance(item, str)}
            else:
                self.errors.append(ValueError("Invalid pins.json format."))
        except (OSError, UnicodeError, json.JSONDecodeError) as error:
            self.errors.append(error)

    def scan(self):
        self.notes.clear()
        self.errors.clear()
        self.folders.clear()
        for base in (self.root, self.trash):
            for folder, dirs, files in base.walk(on_error=self.errors.append):
                dirs[:] = sorted(
                    d
                    for d in dirs
                    if not d.startswith(".") and not (folder / d).is_symlink()
                )
                if base == self.root:
                    self.folders.append(folder)
                for name in files:
                    path = folder / name
                    if (
                        path.suffix.lower() != ".md"
                        or name.startswith(".")
                        or path.is_symlink()
                    ):
                        continue
                    try:
                        text = path.read_text(encoding="utf8")
                        self.notes.append(Note(path, text, path.stat().st_mtime, text))
                    except (OSError, UnicodeError) as error:
                        self.errors.append(error)

    def check_folder(self, folder):
        if (folder not in self.folders or folder.resolve() != folder
                or not folder.is_relative_to(self.root) or not folder.is_dir()):
            raise ValueError("Choose an existing folder in this library.")

    def folder(self, name, parent=None):
        parent = self.root if parent is None else parent
        self.check_folder(parent)
        name = name.strip()
        if not name or name.startswith(".") or "/" in name:
            raise ValueError("Enter a folder name without slashes or a leading dot.")
        path = parent / name
        path.mkdir()
        self.folders.append(path)
        return path

    def unique(self, path):
        candidate = path
        i = 1
        while candidate.exists() or candidate.is_symlink():
            i += 1
            candidate = path.with_stem(f"{path.stem} {i}")
        return candidate

    def new(self, folder, daily=False):
        name = date.today().isoformat() if daily else "New Note"
        path = folder / (name + ".md")
        if daily:
            for note in self.notes:
                if note.path == path:
                    return note
            if path.exists():
                raise ValueError(
                    "Daily note already exists on disk. Reload the library."
                )
        note = Note(
            self.unique(path), f"# {name}\n\n" if daily else "", time.time(), None
        )
        self.notes.append(note)
        return note

    def save(self, note):
        if not note.path.parent.resolve().is_relative_to(self.root):
            raise ValueError("Destination outside the library.")
        if note.original == note.text:
            return False
        conflict = False
        if note.original is None and note.path.stem.startswith("New Note"):
            note.path = self.unique(note.path.with_name(note.suggested_filename()))
        elif (
            note.path.is_symlink()
            or (note.original is None and note.path.exists())
            or (
                note.original is not None
                and (
                    not note.path.exists()
                    or note.path.read_text(encoding="utf8") != note.original
                )
            )
        ):
            note.path = self.unique(
                note.path.with_stem(note.path.stem + " (local copy)")
            )
            note.original = None
            conflict = True
        if note.original is not None:
            self.snapshot(note)
        atomic_write(note.path, note.text)
        note.original = note.text
        note.modified = note.path.stat().st_mtime
        return conflict

    def history_dir(self, note):
        # Local snapshots have always been indexed by the native relative path.
        return self.meta / "history" / library_id(note.path.relative_to(self.root))

    def versions(self, note):
        folder = self.history_dir(note)
        if folder.resolve() != folder:
            raise ValueError("Invalid history folder.")
        return sorted(folder.glob("*.txt"), reverse=True)

    def snapshot(self, note):
        # Atomic saves replace the file, so the previous inode can be retained
        # without rewriting the document on every autosave.
        if time.monotonic() < getattr(note, "_next_snapshot", 0):
            return
        versions = self.versions(note)
        folder = self.history_dir(note)
        folder.mkdir(parents=True, exist_ok=True)
        version = folder / f"{time.time_ns()}.txt"
        try:
            os.link(note.path, version, follow_symlinks=False)
        except OSError:
            atomic_write(version, note.original)
        note._next_snapshot = time.monotonic() + 60
        for old in versions[49:]:
            old.unlink(missing_ok=True)

    def relocate(self, note, target):
        old = self.history_dir(note)
        note.path = target
        new = self.history_dir(note)
        if old.is_dir() and old.resolve() == old and not new.exists():
            try:
                old.rename(new)
            except OSError as error:
                self.errors.append(error)

    def key(self, note):
        if note._key_path is not note.path or note._key_root is not self.root:
            note._key = note.path.relative_to(self.root).as_posix()
            note._key_path = note.path
            note._key_root = self.root
            note._deleted = note._key.startswith(".penguin/trash/")
        return note._key

    def is_deleted(self, note):
        if note._key_path is not note.path or note._key_root is not self.root:
            self.key(note)
        return note._deleted

    def pin(self, note, enabled):
        pins = self.pinned.copy()
        (pins.add if enabled else pins.discard)(self.key(note))
        atomic_write(self.pins, json.dumps(sorted(pins)))
        self.pinned = pins

    def move(self, note, folder):
        if note.path.parent == folder:
            return
        if note.original is not None and (
            note.path.is_symlink()
            or note.path.read_text(encoding="utf8") != note.original
        ):
            raise ValueError("This file changed on disk. Reload before moving it.")
        folder.mkdir(parents=True, exist_ok=True)
        if not folder.resolve().is_relative_to(self.root):
            raise ValueError("Destination outside the library.")
        target = self.unique(folder / note.path.name)
        pinned = self.key(note) in self.pinned
        if pinned:
            self.pin(note, False)
        updated = rebase_images(note.text, self.root, folder)
        if updated != note.text and note.path.exists():
            atomic_write(target, updated)
            try:
                note.path.unlink()
            except OSError:
                target.unlink(missing_ok=True)
                raise
            note.original = updated
        elif note.path.exists():
            note.path.rename(target)
        note.text = updated
        self.relocate(note, target)
        if not self.is_deleted(note) and folder not in self.folders:
            parent = self.root
            for part in folder.relative_to(self.root).parts:
                parent /= part
                if parent not in self.folders:
                    self.folders.append(parent)
            self.folders.sort()
        if pinned and not target.is_relative_to(self.trash):
            self.pin(note, True)

    def delete_permanently(self, note):
        if not self.is_deleted(note):
            raise ValueError("Only trashed notes can be deleted permanently.")
        key = self.key(note)
        for version in self.versions(note):
            version.unlink(missing_ok=True)
        note.path.unlink(missing_ok=True)
        parent = note.path.parent
        while parent != self.trash and parent.is_relative_to(self.trash):
            try:
                parent.rmdir()
            except OSError:
                break
            parent = parent.parent
        if note in self.notes:
            self.notes.remove(note)
        if key in self.pinned:
            pins = self.pinned.copy()
            pins.discard(key)
            atomic_write(self.pins, json.dumps(sorted(pins)))
            self.pinned = pins

    def empty_trash(self):
        trashed = [n for n in self.notes if self.is_deleted(n)]
        for note in trashed:
            self.delete_permanently(note)
        return len(trashed)

    def plan_rewrites(self, moves):
        paths = {self.key(n): dest.relative_to(self.root).as_posix() for n, dest in moves}
        destinations = {n.path: dest for n, dest in moves}
        changes = []
        for note in self.notes:
            if self.is_deleted(note):
                continue
            dest = destinations.get(note.path, note.path)
            text = rewrite_links(note.text, paths)
            if dest.parent != note.path.parent:
                text = rebase_images(text, self.root, dest.parent)
            if text != note.text:
                self.check_rewrite(note)
                changes.append((note, text))
        return changes

    def check_rewrite(self, note):
        if note.original is not None and (
            note.path.resolve() != note.path
            or note.path.read_text(encoding="utf8") != note.original
        ):
            raise ValueError(f"{self.key(note)} changed on disk. Reload before updating links.")

    def apply_rewrites(self, changes):
        for note, text in changes:
            try:
                self.check_rewrite(note)
                if note.original is not None:
                    self.snapshot(note)
                    atomic_write(note.path, text)
                    note.original = text
                note.text = text
            except (OSError, ValueError) as error:
                self.errors.append(ValueError(f"Could not update links in {self.key(note)}: {error}"))

    def rename_note(self, note, new_name):
        clean = new_name.strip()
        if clean.lower().endswith(".md"):
            clean = clean[:-3].strip()
        clean = FILENAME_SAFE_RE.sub("-", clean).strip(" .")
        if not clean or clean in (".", ".."):
            raise ValueError("Enter a valid note name.")
        target = note.path.with_name(clean + ".md")
        if target == note.path:
            return
        if target.exists() or target.is_symlink():
            raise ValueError("A note with that name already exists.")
        if note.original is not None and (
            note.path.is_symlink()
            or note.path.read_text(encoding="utf8") != note.original
        ):
            raise ValueError("This file changed on disk. Reload before renaming it.")
        changes = self.plan_rewrites([(note, target)])
        pinned = self.key(note) in self.pinned
        if pinned:
            self.pin(note, False)
        if note.path.exists():
            note.path.rename(target)
        self.relocate(note, target)
        if pinned:
            self.pin(note, True)
        self.apply_rewrites(changes)

    def duplicate(self, note):
        folder = self.root if self.is_deleted(note) else note.path.parent
        target = self.unique(folder / f"{note.path.stem} copy.md")
        copy = Note(target, note.text, time.time(), None)
        self.save(copy)
        self.notes.append(copy)
        return copy

    def rename_folder(self, folder, new_name):
        return self.move_folder(folder, folder.parent, new_name)

    def move_folder(self, folder, parent, new_name=None):
        self.check_folder(folder)
        self.check_folder(parent)
        if folder == self.root or parent.is_relative_to(folder):
            raise ValueError("Cannot move the library root or move a folder into itself.")
        name = folder.name if new_name is None else new_name.strip()
        if not name or name.startswith(".") or "/" in name:
            raise ValueError("Enter a folder name without slashes or a leading dot.")
        target = parent / name
        if target == folder:
            return folder
        if target.exists() or target.is_symlink():
            raise ValueError("A folder with that name already exists.")
        moves = [
            (note, target / note.path.relative_to(folder))
            for note in self.notes if note.path.is_relative_to(folder)
        ]
        changes = self.plan_rewrites(moves)
        folder.rename(target)
        self.folders = sorted(
            target / f.relative_to(folder)
            if f == folder or f.is_relative_to(folder)
            else f
            for f in self.folders
        )
        pins = self.pinned.copy()
        pins_changed = False
        for note, dest in moves:
            old_key = self.key(note)
            self.relocate(note, dest)
            if old_key in pins:
                pins.discard(old_key)
                pins.add(self.key(note))
                pins_changed = True
        self.apply_rewrites(changes)
        if pins_changed:
            atomic_write(self.pins, json.dumps(sorted(pins)))
            self.pinned = pins
        return target

    def delete_folder(self, folder):
        if (
            folder == self.root
            or not folder.resolve().is_relative_to(self.root)
            or folder.is_relative_to(self.trash)
        ):
            raise ValueError("This folder cannot be deleted.")
        tracked = {n.path for n in self.notes if not self.is_deleted(n)}
        for cur, _, files in folder.walk():
            for name in files:
                p = cur / name
                if p not in tracked:
                    raise ValueError(
                        "Folder contains untracked files. Move or remove them first."
                    )
        for note in [
            n for n in self.notes if not self.is_deleted(n) and n.path.is_relative_to(folder)
        ]:
            self.move(note, self.trash / note.path.parent.relative_to(self.root))
        for cur, dirs, _ in sorted(folder.walk(top_down=False), key=lambda x: len(x[0].parts), reverse=True):
            cur.rmdir()
        self.folders = [
            f for f in self.folders if f != folder and not f.is_relative_to(folder)
        ]


def _render_inline_html(text):
    out = []
    pos = 0
    for m in HTML_INLINE_RE.finditer(text):
        out.append(html.escape(text[pos : m.start()]))
        if m[1]:
            tag = {"**": "strong", "*": "em", "~~": "del", "`": "code"}[m[1]]
            out.append(f"<{tag}>{_render_inline_html(m[2]) if tag != 'code' else html.escape(m[2])}</{tag}>")
        elif m[3]:
            out.append(
                f'<a href="{html.escape(m[4], quote=True)}">{html.escape(m[3])}</a>'
            )
        else:
            url = html.escape(m[5], quote=True)
            out.append(f'<a href="{url}">{html.escape(m[5])}</a>')
        pos = m.end()
    out.append(html.escape(text[pos:]))
    return "".join(out)


def export_html(note, root=None):
    parts = []
    in_code = False
    code_buf = []
    list_tag = None

    def close_list():
        nonlocal list_tag
        if list_tag:
            parts.append(f"</{list_tag}>")
            list_tag = None

    for i, (kind, line) in enumerate(blocks(note.text)):
        if kind != "text":
            close_list()
            parts.append(block_html(kind, line, root))
            continue
        if line.startswith("```"):
            close_list()
            if in_code:
                parts.append(f"<pre><code>{html.escape(chr(10).join(code_buf))}</code></pre>")
                code_buf.clear()
                in_code = False
            else:
                in_code = True
            continue
        if in_code:
            code_buf.append(line)
            continue
        if not line.strip():
            close_list()
            continue
        if m := re.match(r"^(#{1,6}) (.*)$", line):
            close_list()
            lvl = len(m[1])
            parts.append(f"<h{lvl}>{_render_inline_html(m[2])}</h{lvl}>")
        elif re.fullmatch(r"(?:-{3,}|\*{3,}|_{3,})\s*", line):
            close_list()
            parts.append("<hr>")
        elif m := re.match(r"^>\s?(.*)$", line):
            close_list()
            parts.append(f"<blockquote>{_render_inline_html(m[1])}</blockquote>")
        elif m := re.match(r"^\s*[-*] \[([ xX])\] (.*)$", line):
            if list_tag != "ul":
                close_list()
                list_tag = "ul"
                parts.append('<ul class="tasks">')
            checked = " checked" if m[1] != " " else ""
            parts.append(
                f'<li><input type="checkbox" disabled{checked}> {_render_inline_html(m[2])}</li>'
            )
        elif m := re.match(r"^\s*[-*] (.*)$", line):
            if list_tag != "ul":
                close_list()
                list_tag = "ul"
                parts.append("<ul>")
            parts.append(f"<li>{_render_inline_html(m[1])}</li>")
        elif m := re.match(r"^\s*\d+\. (.*)$", line):
            if list_tag != "ol":
                close_list()
                list_tag = "ol"
                parts.append("<ol>")
            parts.append(f"<li>{_render_inline_html(m[1])}</li>")
        elif i == 0:
            close_list()
            parts.append(f"<h1>{_render_inline_html(line)}</h1>")
        else:
            close_list()
            parts.append(f"<p>{_render_inline_html(line)}</p>")

    if in_code:
        parts.append(f"<pre><code>{html.escape(chr(10).join(code_buf))}</code></pre>")
    close_list()
    title = html.escape(note.title)
    body = "\n".join(parts)
    return (
        "<!doctype html>\n"
        '<html lang="en">\n<head>\n<meta charset="utf-8">\n'
        f"<title>{title}</title>\n"
        "<style>"
        "body{font-family:system-ui,-apple-system,sans-serif;max-width:740px;margin:48px auto;padding:0 24px;line-height:1.6;color:#242427;}"
        "pre,code{font-family:ui-monospace,monospace;background:#f3f1ed;border-radius:4px;}"
        "code{padding:1px 5px;}pre{padding:12px 16px;overflow-x:auto;}pre code{padding:0;background:none;}"
        "blockquote{margin:12px 0;padding:4px 16px;border-left:3px solid #e7ad29;color:#5c5c64;}"
        "ul.tasks{list-style:none;padding-left:4px;}a{color:#1a66cc;}"
        "img{max-width:100%}table{border-collapse:collapse}td,th{padding:8px;border:1px solid #ccd2dc}"
        "hr{border:none;border-top:1px solid #dedee0;margin:24px 0;}"
        "</style>\n</head>\n<body>\n"
        f"{body}\n</body>\n</html>\n"
    )
