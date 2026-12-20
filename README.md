# Penguin Notes

[![CI](https://github.com/FahathShaik/penguin-notes/actions/workflows/ci.yml/badge.svg)](https://github.com/FahathShaik/penguin-notes/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/FahathShaik/penguin-notes)](https://github.com/FahathShaik/penguin-notes/releases/latest)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

A native GTK 4 notes app for Linux. Capture ideas, track tasks across notes, and edit tables and images. Your notes stay in a folder you choose as ordinary Markdown files. No account or cloud service required.

![Penguin Notes showing a trip plan with a checklist and an editable table](docs/penguin-notes.png)

## Install

Download a package from the [latest release](https://github.com/FahathShaik/penguin-notes/releases/latest). For Ubuntu 24.04 or newer, run this command from the download folder, then open **Penguin Notes** from the app menu.

```sh
sudo apt install ./penguin-notes_0.1.0_all.deb
```

For other Linux distributions, extract the portable tar.gz archive. Install Python 3.12+, PyGObject, GTK 4.12+ and SVG support using the distribution package manager. The archive uses system libraries.

## Run from the archive or source

On Ubuntu, install the dependencies and launch from the extracted folder.

```sh
sudo apt install python3 python3-gi gir1.2-gtk-4.0 librsvg2-common
./penguin.py
```

Run `./install-launcher.sh` for an optional desktop shortcut. Run it again if you move the folder.

## Writing

Choose a folder on first launch. Use **Library** at the bottom of the sidebar to switch folders. The first line is the title. The app names new files from the first line at first save. Editing a title later keeps the filename stable.

### Folders, titles and filenames

Example with a note `Work/Plan.md` in a folder named `Work`:

1. **First save.** A new note is not written to disk until its first save. On that save the app names the file from the note's first line, so a note whose first line is `# Plan`, saved in `Work`, becomes `Work/Plan.md`.
2. **Editing the heading keeps the filename.** Changing the first line later, for example to `# Roadmap`, changes the title shown in the app but leaves the file as `Work/Plan.md`. To change the filename itself, right-click the note in the note list (or open **Note actions**, the **•••** button in the editor toolbar) and choose **Rename file…**.
3. **Folder actions.** Select a folder in the sidebar, then open the note list menu (**•••**, “Sort and folder actions”) and choose **Rename folder…** or **Delete folder…**. Renaming a folder renames it on disk and keeps the notes inside. Deleting a folder moves the notes inside it to **Recently Deleted** (under `.penguin/trash`, keeping their folder path) and then removes the folder. If the folder contains files the app does not track, such as a spreadsheet or an image you put there yourself, deleting stops with “Folder contains untracked files. Move or remove them first.” Move or remove those files and try again.
4. **Restoring a note.** Open **Recently Deleted**, select the note, and use **Restore note** from its menu (or the **Restore note** button). The note goes back to the folder it came from, which is recreated if it was deleted.
5. **Changes made in a file manager.** If you add, rename or move Markdown files outside the app, use **Reload from disk** (Ctrl+R, also in the menus) to see them. If a file you are editing changed on disk, saving writes a separate local copy instead of overwriting it; reload to see both.

Select text and use the toolbar for bold, italic, headings, strikethrough, inline code, lists or tasks. Click a task circle to check it off. Enter continues a list and a second Enter on an empty item ends it. Add tags such as `#ideas` anywhere. Search filters notes in the current folder or tag. Select **All Notes** to search across the library.

| Shortcut | Action |
| --- | --- |
| Ctrl+N | Create a note |
| Ctrl+D | Open or create today's YYYY-MM-DD.md in the library root |
| Ctrl+F | Search notes |
| Ctrl+B / Ctrl+I | Bold / italic |
| Ctrl+Shift+C | Checklist |
| Ctrl+M | Toggle Markdown source |
| Ctrl+S | Save immediately |
| Ctrl+R | Reload files from disk |

The editor supports a subset of Markdown. Complex nesting and unsupported table layouts may show raw syntax. Use source mode for precise editing.

## Storage and recovery

- Autosave runs after 450 ms of inactivity and before switching notes or closing. External edits detected at save time cause a separate local copy. Reload to see both versions.
- The selected folder path is stored under `$XDG_CONFIG_HOME/penguin-notes/folder` (usually under `~/.config`).
- Pins and deleted notes live in the library's hidden `.penguin` directory. Use **Recently Deleted → ••• → Restore note** to recover a note. There is no automatic purge.
- Back up the entire folder including hidden files. This version has no built-in cloud sync or encryption.
- The app loads the library into memory. Choose a dedicated notes folder, especially if you have a large collection.

## Tests

Run `python3 -m unittest discover -s tests -v` from a graphical session. Run `python3 benchmark.py` for local GTK handler timings. Tests use temporary folders. Toolbar icons are from Lucide under the license in [icons/LICENSE](icons/LICENSE).

## Performance check

Run `python3 benchmark.py` in a graphical session. It opens a temporary library of 200 notes and reports median handler times after two warm-ups. The typing case inserts characters near the start of a 500-item formatted checklist. The save case includes the file write and filesystem sync. These timings exclude deferred painting and the intentional autosave delay. The benchmark does not use your notes or change your configured folder.

## Daily workflows

Press **Ctrl+K** to search commands and notes. Type part of a name, use the arrow keys and press Enter. The palette shows the first 100 matches. Narrow the query to find more. Search in the note list highlights matching text and initially shows 24 results. Choose **Show more results** to load more.

| Shortcut | Action |
| --- | --- |
| Ctrl+Shift+N | Capture a new note at the library root |
| Ctrl+Shift+T | Show tasks grouped by note |
| Ctrl+Shift+P | Open reading view with images and tables |
| F11 | Enter or exit focus mode |
| Alt+Up / Alt+Down | Select the previous or next note |
| Ctrl+H | Find and replace in the current note |
| Ctrl+Plus / Ctrl+Minus / Ctrl+0 | Increase, decrease or reset the editor text size |

- **Quick capture** also works from another app. Choose **Set up global capture** in the library menu to register Super+Shift+N on GNOME. On another desktop assign the displayed command to a shortcut. Running `./penguin.py --capture` starts the app if necessary. Choose a library before using capture.
- **Tasks** collects Markdown checkboxes outside triple-backtick code fences. Check a task to update its note or click its text to jump to the source. The Hide completed option applies to Tasks and reading view. The editable document always retains all items.
- **Templates** includes daily, project and meeting layouts. Add your own Markdown files under the library's Templates folder. Use the command palette or the note list menu to start from a template.
- **Navigation** supports dragging notes onto folders and right-clicking a note for actions. Drag the right edge of either left pane to resize it. The app remembers pane widths and up to 300 cursor and scroll positions by file path.
- **Writing preferences** in the library menu controls the editor font, size and line spacing. A short save notification shows the file name and word count.

## Images, tables and links

Choose **Aa → Insert image** or paste an image. The app stores PNG copies under the library's hidden `.penguin/images` folder and inserts relative Markdown links. Keep that folder with your notes. Identical PNGs share a file. Deleting a note leaves its images in place because other notes or older versions may reference them. The editor shows thumbnails of managed images on their own lines. Reading view displays larger images. Remote images are not fetched.

Use **Aa → Insert or edit table** to create a pipe table. Place the cursor on a table line and choose the same action to edit a rectangular table with up to 12 columns and 50 data rows. These tables render as grids in the editor. Click a cell to open the table editor at that field. Press Ctrl+M to edit the raw Markdown. Reading view also shows a grid. HTML export includes tables and embeds managed images.

Use **Aa → Link to note** or type `[[Title]]`. Ctrl-click to follow a title, file stem or library-relative Markdown path. If a name is ambiguous, choose the destination. Links are plain text and do not automatically change after a rename or move.

## Recovery

- **Version history** in the note menu opens a previous version as a new note. On edits to an existing file, Penguin Notes keeps up to 50 checkpoints in `.penguin/history`, at most once a minute during a session. Permanently deleting a note removes its local history.
- **Backups** are local, unencrypted ZIP archives. The desktop app checks on library open and hourly while running. It makes one archive per calendar day and keeps the last 14 daily archives. Use **Back up now** for a separate manual archive. Manual archives are kept until you remove them.
- Choose **Open backups** in the library menu to find the current library's archives. They live under `$XDG_CONFIG_HOME/penguin-notes/backups` (normally `~/.config/penguin-notes/backups`). They include Markdown notes, trash, pins and managed images. They exclude symlinks, version history and unrelated files. Archived copies may still contain notes later deleted from the library.
- To restore, extract the ZIP into a **new empty folder**. Use **Choose another folder** to open it and check the notes before replacing anything. Keep an additional copy on a separate device for protection against disk failure.

## Contribute

[Join Discussions](https://github.com/FahathShaik/penguin-notes/discussions) to ask questions or suggest ideas. For a first contribution, browse [good first issues](https://github.com/FahathShaik/penguin-notes/contribute) and [open requests for help](https://github.com/FahathShaik/penguin-notes/issues?q=is%3Aopen+label%3A%22help+wanted%22). Documentation, accessibility feedback, and bug reports are welcome too.

## Contributors

Thanks to everyone who helps build Penguin Notes. Click the contributor list to see the people behind the project.

[![Penguin Notes contributors](https://contrib.rocks/image?repo=FahathShaik/penguin-notes)](https://github.com/FahathShaik/penguin-notes/graphs/contributors)

## License and project policies

See the [contribution guide](https://github.com/FahathShaik/penguin-notes/blob/main/CONTRIBUTING.md) and [security policy](https://github.com/FahathShaik/penguin-notes/blob/main/SECURITY.md). The app is available under the [MIT license](LICENSE). Bundled third-party icons retain their [Lucide and Feather notices](icons/LICENSE).
