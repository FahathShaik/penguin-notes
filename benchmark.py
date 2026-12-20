"""Time synchronous GTK handlers with temporary data. Run in a graphical session."""

from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from time import perf_counter
from unittest.mock import patch

import penguin


def measure(name, action, count=15):
    times = []
    for i in range(count + 2):
        while penguin.GLib.MainContext.default().iteration(False):
            pass
        start = perf_counter()
        action(i)
        times.append((perf_counter() - start) * 1000)
    print(f"{name}: {median(times[2:]):.3f} ms", flush=True)


def main():
    with (
        TemporaryDirectory() as folder,
        patch.object(penguin, "CONFIG", Path(folder) / "config"),
    ):
        root = Path(folder)
        for i in range(200):
            (root / f"{i}.md").write_text(
                f"# Note {i}\n- [ ] Review **draft** #work\nTopic {i % 2}"
            )
        win = penguin.Window(None)
        win.open_library(root)
        win.present()
        notes = win.lib.notes
        measure("Switch note", lambda i: win.select(notes[i % 2]))

        def search(i):
            win.search.set_text("topic" if i % 2 else "topic 1")
            win.search_changed(win.search)

        measure("Search", search)
        win.select_scope(None)

        def save(i):
            win.editor.b.insert(win.editor.b.get_end_iter(), "a")
            assert win.flush()

        measure("Edit and save", save)
        win.new()
        win.editor.b.set_text("# Journal\n" + "- [ ] Review **draft** #work\n" * 500)
        measure(
            "Type in 500-line note",
            lambda i: win.editor.b.insert(win.editor.at(20), "a"),
            30,
        )
        assert win.flush()
        win.destroy()


if __name__ == "__main__":
    main()
