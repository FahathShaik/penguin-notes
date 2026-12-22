"""Markdown blocks, local attachments and recovery for Penguin Notes."""

import base64
import hashlib
import html
import os
import re
import tempfile
import time
import zipfile
from datetime import date
from pathlib import Path

TASK = re.compile(r"^(\s*)[-*] \[([ xX])\] ")
WIKI = re.compile(r"\[\[([^\]\n]+)\]\]")
CODE_SPAN = re.compile(r"(?<!`)(`+)(?!`).*?(?<!`)\1(?!`)")
# Older Windows notes used backslashes, sometimes mixed with forward slashes.
IMAGE = re.compile(
    r"!\[([^\]]*)\]\((?:\.{1,2}[/\\])*\.penguin[/\\]images[/\\]([a-f0-9]{64}\.png)\)"
)
TEMPLATES = {
    "Daily plan": "# {date} — Plan\n\n## Priorities\n- [ ] \n\n## Notes\n\n## Review\n",
    "Meeting": "# Meeting — {date}\n\n## Attendees\n\n## Decisions\n\n## Actions\n- [ ] ",
    "Project": "# Project\n\n## Goal\n\n## Milestones\n- [ ] \n\n## Resources\n",
}


def tasks(text):
    fenced = False
    for i, line in enumerate(text.splitlines()):
        if line.startswith("```"):
            fenced = not fenced
        elif not fenced and (match := TASK.match(line)):
            yield i, match[2] != " ", line[match.end():]


def excerpt(text, query):
    """Return original string offsets even if folding expands a character."""
    if not query:
        return None
    for line in text.splitlines():
        folded = line.casefold()
        start = folded.find(query)
        if start < 0:
            continue
        end = start + len(query)
        if len(folded) != len(line):
            offsets = [i for i, c in enumerate(line) for _ in c.casefold()]
            start, end = offsets[start], offsets[end - 1] + 1
        left = max(0, start - 9)
        prefix = ("…" if left else "") + line[left:start]
        return prefix, line[start:end], line[end:end + 90]
    return None


def blocks(text):
    """Parse standalone images and pipe tables outside fenced code."""
    lines = text.splitlines()
    i = 0
    fenced = False
    while i < len(lines):
        line = lines[i]
        i += 1
        if line.startswith("```"):
            fenced = not fenced
            yield "text", line
        elif not fenced and (image := IMAGE.fullmatch(line.strip())):
            yield "image", image.groups()
        elif (not fenced and line.strip().startswith("|") and i < len(lines)
              and re.fullmatch(r"\s*\|(?:\s*:?-{3,}:?\s*\|)+\s*", lines[i])):
            rows = [cells(line)]
            if len(rows[0]) != len(cells(lines[i])):
                yield "text", line
                continue
            i += 1
            while i < len(lines) and lines[i].strip().startswith("|"):
                rows.append(cells(lines[i]))
                i += 1
            yield "table", rows
        else:
            yield "text", line


def cells(line):
    return [c.strip().replace(r"\|", "|") for c in
            re.split(r"(?<!\\)\|", line.strip().removeprefix("|").removesuffix("|"))]


def table_at(text, cursor):
    """Return only rectangular builder-compatible tables, never fenced examples."""
    start = text.rfind("\n", 0, cursor) + 1
    if not text.startswith("|", start):
        return None
    while start > 0:
        previous = text.rfind("\n", 0, start - 1) + 1
        if not text.startswith("|", previous):
            break
        start = previous
    if sum(line.startswith("```") for line in text[:start].splitlines()) % 2:
        return None
    end = start
    while text.startswith("|", end):
        newline = text.find("\n", end)
        end = len(text) if newline == -1 else newline + 1
    end -= int(text[end-1] == "\n")
    parsed = list(blocks(text[start:end]))
    if len(parsed) != 1 or parsed[0][0] != "table":
        return None
    rows = parsed[0][1]
    if (2 <= len(rows) <= 51 and 1 <= len(rows[0]) <= 12
            and all(len(row) == len(rows[0]) for row in rows)):
        return start, end, rows
    return None


def table_markdown(rows):
    escaped = [[v.replace("|", r"\|") for v in row] for row in rows]
    widths = [max(3, *(len(v) for v in column)) for column in zip(*escaped)]
    escaped.insert(1, ["-" * width for width in widths])
    return "\n".join(
        "| " + " | ".join(cell.ljust(width) for cell, width in zip(row, widths)) + " |"
        for row in escaped
    )


def portable_key(key):
    """Read native Windows keys without changing literal backslashes on Linux."""
    return key.replace(os.sep, "/")


def fenced_lines(text):
    """Yield each line with its ending and whether it belongs to fenced code."""
    fence = None
    for line in text.splitlines(keepends=True):
        stripped = line.lstrip(" ")
        if fence:
            if re.fullmatch(fence + r"+\s*", stripped):
                fence = None
            yield line, True
        elif opening := re.match(r"`{3,}|~{3,}", stripped):
            fence = opening[0]
            yield line, True
        else:
            yield line, False


def without_code(text):
    """Drop fenced code and blank out inline code spans."""
    if "`" not in text and "~~~" not in text:
        return text
    return "".join(
        CODE_SPAN.sub(" ", line) for line, fenced in fenced_lines(text) if not fenced
    )


def rewrite_links(text, paths):
    """Only rewrite explicit library paths outside Markdown code examples."""
    if not paths or "[[" not in text:
        return text

    def replace(match):
        if match.start() and match.string[match.start() - 1] == "\\":
            return match[0]
        target = paths.get(portable_key(match[1]))
        return f"[[{target}]]" if target else match[0]

    lines = []
    for line, fenced in fenced_lines(text):
        if not fenced and "[[" in line and not line.startswith(("    ", "\t")):
            parts = []
            start = 0
            for code in CODE_SPAN.finditer(line):
                parts.append(WIKI.sub(replace, line[start:code.start()]))
                parts.append(code[0])
                start = code.end()
            parts.append(WIKI.sub(replace, line[start:]))
            line = "".join(parts)
        lines.append(line)
    return "".join(lines)


def rebase_images(text, root, folder):
    if ".penguin" not in text:
        return text
    prefix = portable_key(os.path.relpath(root / ".penguin" / "images", folder))
    return IMAGE.sub(lambda m: f"![{m[1]}]({prefix}/{m[2]})", text)


def attachment(root, filename):
    folder = root / ".penguin" / "images"
    path = folder / filename
    if (not re.fullmatch(r"[a-f0-9]{64}\.png", filename)
            or path.resolve() != path):
        raise ValueError("Invalid attachment path.")
    return path


def store_image(root, note, png):
    filename = hashlib.sha256(png).hexdigest() + ".png"
    path = attachment(root, filename)
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists():
        with path.open("xb") as file:
            file.write(png)
    return f"![Image]({portable_key(os.path.relpath(path, note.path.parent))})"


def block_html(kind, value, root):
    if kind == "table":
        rows = []
        for i, row in enumerate(value):
            tag = "td" if i else "th"
            cells = "".join(f"<{tag}>{html.escape(c)}</{tag}>" for c in row)
            rows.append(f"<tr>{cells}</tr>")
        return "<table>" + "".join(rows) + "</table>"
    alt, name = value
    if root:
        try:
            data = attachment(root, name).read_bytes()
            if hashlib.sha256(data).hexdigest() + ".png" == name:
                encoded = base64.b64encode(data).decode()
                return f'<img alt="{html.escape(alt)}" src="data:image/png;base64,{encoded}">'
        except (OSError, ValueError):
            pass
    return html.escape(alt or "Missing image")


def library_id(path):
    return hashlib.sha256(os.fsencode(path)).hexdigest()[:24]


def backup(root, destination, manual=False):
    """Publish complete ZIPs only. Never follow symlinks or include backup files."""
    destination.mkdir(mode=0o700, parents=True, exist_ok=True)
    name = time.strftime("manual-%Y%m%d-%H%M%S") if manual else date.today().isoformat()
    target = destination / (name + ".zip")
    if not manual and target.exists():
        return target

    def fail(error):
        raise error

    with tempfile.NamedTemporaryFile(dir=destination, delete=False) as tmp:
        try:
            with zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED, compresslevel=2) as archive:
                for folder, dirs, files in root.walk(on_error=fail):
                    dirs[:] = [d for d in dirs if not (folder / d).is_symlink()
                               and (folder / d) != destination
                               and (not d.startswith(".") or folder == root and d == ".penguin")]
                    for filename in files:
                        path = folder / filename
                        rel = path.relative_to(root)
                        if path.is_symlink() or not path.is_file():
                            continue
                        if (path.suffix.lower() == ".md" and not filename.startswith(".")
                                or rel.as_posix() == ".penguin/pins.json"
                                or rel.parts[:2] == (".penguin", "images")):
                            archive.write(path, rel)
            tmp.close()
            os.replace(tmp.name, target)
        finally:
            Path(tmp.name).unlink(missing_ok=True)
    for stale in sorted(destination.glob("????-??-??.zip"))[:-14]:
        stale.unlink(missing_ok=True)
    return target
