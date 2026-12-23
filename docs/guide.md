# Penguin Notes user guide

[Back to the README](../README.md)

## Your notes and folders

Choose a folder on first launch. Every note is a plain Markdown file (`.md`) in it, and every folder in the app is a folder on disk. The first line of a note is its title, and a new file is named after it. Changing the title later keeps the file name.

Open **All notes** and use the row of names above the list to look into a folder. Inside a folder, the **…** button makes a folder in it, renames it or deletes it. The notes of a deleted folder move to **Recently Deleted**. If the folder holds other kinds of files, they and the folder stay. Right-click a note in the list to pin, move, duplicate or delete it. To move an open note, press the folder's name under the title. Typing a new name there makes the folder.

A **workspace** is a separate notes folder, such as one for work and one for home. Press **Ctrl+K** and choose **Add a workspace**, or switch between those you have. **Settings** can also make the app forget one. Its files stay.

Changes made to the files by other apps show up when you come back to the window. If a note was changed elsewhere while you were editing it, your text is saved as a separate "(local copy)" and nothing is overwritten.

## Today and tasks

**Today** opens first. It gathers the open tasks of all your notes, the note you wrote last and other recent ones.

- Any `- [ ]` line in a note is a task. Tick it on Today or in its note.
- Point at a task and press the moon to leave it for **Later**, or the sun to do it **Today**. With the keyboard, move with Up and Down, tick with Enter and press **T** to move it.
- **Add a task for today** writes the task into today's note.
- **Today's note** is a file named after the date, such as `2026-12-23.md`. Start typing on Today to write in it, or press **Ctrl+D**. The app calls it "Today's note" everywhere, and notes of other days by their day, such as "Yesterday". You can find them by either name.

## Writing

Formatting shows as you type, and the Markdown signs stay out of sight. The file keeps plain Markdown.

- Type `/` on a line, or press the **+** beside it, to add a task, list, heading, quote, table, code block or divider.
- Select words to format them. A bar appears above them.
- Enter continues a list, and Enter on an empty item ends it. Tab nests an item and Shift+Tab brings it back.
- Type `@` for a date: `@today`, `@tomorrow`, `@friday`, `@now`, or a number for a day of the month.
- Write tags such as `#ideas` anywhere outside code.

**Tables** are edited in place. Click a cell and type. Tab, Enter and the arrow keys move between cells, and Tab in the last cell adds a row. The menu beside the table adds and removes rows and columns.

## Finding notes

Press **Ctrl+K** and type. It finds commands, note names and words inside notes. Words can be in any order. Each result shows the line that holds them, and the note opens there. In the list of notes, the search field does the same for the notes that are listed.

**Ctrl+F** in an open note finds words in that note. Enter goes to the next match and Shift+Enter to the one before.

## Shortcuts

On a Mac, press **⌘** instead of Ctrl.

| Shortcut | Action |
| --- | --- |
| Ctrl+K | Find a note or a command |
| Ctrl+N | New note |
| Ctrl+D | Today's note |
| Ctrl+F | Find in the open note, or search the list |
| Ctrl+Shift+F | Search all notes |
| Ctrl+B / Ctrl+I / Ctrl+E | Bold / italic / code |
| Ctrl+Shift+X / Ctrl+Shift+H / Ctrl+Shift+K | Strikethrough / highlight / link |
| Ctrl+L | Make lines into tasks |
| Ctrl+/ | Format menu |
| Ctrl+Z / Ctrl+Shift+Z | Undo / redo |
| Ctrl+Plus / Ctrl+Minus / Ctrl+0 | Larger / smaller / normal text |
| Ctrl+, | Settings |
| Ctrl+S | Save now |
| Esc | Close what is open, then go back |

## Backups and recovery

- **Saving** happens by itself shortly after you stop typing, and when you leave a note or close the app.
- **Recently Deleted** keeps deleted notes until you remove them for good. **Undo** appears right after a note is deleted. Later, open **Recently Deleted** from Ctrl+K and restore a note from there.
- **Version history** in the note menu lists up to 50 earlier versions, kept at most once a minute while you edit. Choosing one opens it as a new note.
- **Daily backups** are ZIP archives of your notes, pins, images and deleted notes. The last 14 are kept. They leave out version history, linked files and other kinds of files. Open their folder from **Settings**.
- To restore a backup, extract the ZIP into a **new empty folder** and add that folder as a workspace. Check the notes there before you replace anything.

Backups are on the same computer and are not encrypted. Keep another copy on a separate device.

## Where things are stored

- Pins, tasks chosen for today, deleted notes, images and version history are in the hidden `.penguin` folder inside your notes folder. Copy it along with your notes.
- Settings and daily backups are in a `penguin-notes` folder: in `~/.config` on Linux (or under `$XDG_CONFIG_HOME`), in `%APPDATA%` on Windows and in `~/Library/Application Support` on macOS.

## Updates

When a newer version is out, a download arrow appears beside the window's buttons on Today and over the list of notes. Press it to update: the app downloads the new version, puts it in place and opens again. Your open note is saved first. On Ubuntu and Debian you are asked for your password.

The app looks when it opens and then once a day. In **Settings → About** you can look at once, see what is new, or turn the daily look off. The app asks GitHub for the newest version and sends nothing about your notes. It installs an update only if the maker of Penguin Notes signed it.

The Windows `.zip`, and a copy in a folder you may not change, offer **Download** instead.

## Uninstalling

Removing the app leaves your notes, settings and backups where they are.

- **Ubuntu and Debian:** `sudo apt remove penguin-notes`
- **Linux, from the `.tar.gz`:** delete `~/.local/bin/penguin-notes`, the folder `~/.local/share/doc/penguin-notes`, and the files named `io.github.fahathshaik.penguin-notes` in `~/.local/share/applications`, `~/.local/share/metainfo` and `~/.local/share/icons/hicolor/scalable/apps`.
- **Windows:** remove Penguin Notes in **Settings → Apps**.
- **macOS:** move Penguin Notes from Applications to the Bin.

To remove the settings and backups too, delete the `penguin-notes` settings folder named above.

## Not available yet

- showing, pasting and inserting images
- opening `[[note links]]`
- find and replace
- the Markdown source view
- choosing how notes are sorted, and renaming a note's file
- dragging notes and folders
- capturing a note from other apps

Images and note links already in your notes stay in the files.
