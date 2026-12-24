# Penguin Notes user guide

[Back to the README](../README.md)

## Your notes and folders

Choose a folder on first launch. Every note is a plain Markdown file (`.md`) in it, and every folder in the app is a folder on disk. The first line of a note is its title, and a new file is named after it. Changing the title later keeps the file name.

Press **All notes**, at the top left, to see every note. The sidebar beside them goes to your tasks, the calendar, folders, tags and the Trash. Press a folder to look into it, and the **+** beside **Folders** to make one. In a narrow window the sidebar is a menu under the title. The **…** button of a folder, or a right click on it in the sidebar, lets you make a folder in it, rename it or delete it. The notes of a deleted folder move to the **Trash**. If the folder holds other kinds of files, they and the folder stay. Right-click a note in the list to pin, move, duplicate or delete it. To move an open note, press the folder's name under the title. Typing a new name there makes the folder.

A **workspace** is a separate notes folder, such as one for work and one for home. The name at the top of the sidebar switches between those you have and adds one. **Settings** can also make the app forget one. Its files stay.

Changes made to the files by other apps show up when you come back to the window. If a note was changed elsewhere while you were editing it, your text is saved as a separate "(local copy)" and nothing is overwritten. The list marks it with **Local copy**.

## Today and tasks

**Today** opens first. It gathers the open tasks of all your notes, the note you wrote last and other recent ones. At the top right is this week: a dot marks the days that have a note, and a press on a day opens its note, or starts one that is kept once you write in it. The buttons beside those of the window change between the light and the dark theme, and open the settings.

- Any `- [ ]` line in a note is a task. Tick it on Today or in its note.
- A task with a day waits for it. Write `call Bo @friday`, and it moves to **Today** on Friday. One that is late says so in red until it is done. The note keeps the date itself, such as "Fri, 25 Dec 2026", and a day you type as `2026-12-25` or `25 Dec 2026` counts too. Dates that a task is about, as in "review 1 Nov 2026 to 30 Nov 2026", are left alone.
- Add a time to be reminded: `call Bo at 3pm`, `call Bo tomorrow at 3pm`, `call Bo @friday 15:30`. While you type, the app says how it reads the day and time, and a bell means a reminder will come. It says **No reminder** when a time is not clear: `3:15` alone could be a score, so write `3:15pm`. A task about several days, or one for "next week", gets no day by itself.
- Point at a task and press the hourglass to leave it for **Later**, or the star to do it **Today**. With the keyboard, move with Up and Down, tick with Enter, press **T** to move it and **O** to open its note.
- The hourglass beside a task that is due writes tomorrow's date in its note. **Undo** puts the old one back.
- **Add a task for today** writes the task into today's note. With a later day in it, the task waits under **Later**.
- **Tasks**, in the sidebar beside your notes, lists every open task: late ones first, then today's, those coming up by their day, and those without a date. Tick them there, search them, or press the name of a note to open it. The search also finds what is said of a day, such as `late` or `tomorrow`.
- **Calendar**, under **Tasks** in the sidebar, shows a month. A dot is a task, a red bar a late one, and a ring a day that has a note. Press a day to see its tasks, add one for it, or open its note. Press **Calendar** again to come back to today. With the keyboard, the arrows go through the days, Page Up and Page Down through the months, and Home goes to today.
- **Reminders** are notifications on your desktop when the time of a task comes. Press one to open the note, or **Mark as done** on it. They come only while Penguin Notes is open, and **Settings** turns them off.
- **Today's note** is a file named after the date, such as `2026-12-23.md`. Start typing on Today to write in it, or press **Ctrl+D**. The app calls it "Today's note" everywhere, and notes of other days by their day, such as "Yesterday". You can find them by either name.

## Writing

Formatting shows as you type, and the Markdown signs stay out of sight. The file keeps plain Markdown.

- Type `/` on a line, or press the **+** beside it, to add a task, list, heading, quote, table, code block or divider.
- Paste a screenshot or a copied picture with **Ctrl+V**, drop picture files on the note, or choose **Picture** in the **+** menu. PNG, JPEG, GIF and WebP can be shown, and a GIF stands still. Press a picture to open it in your picture viewer or to take it out. **Backspace** takes it out too.
- The app keeps its own copy of each picture in `.penguin/images` in your notes folder, and the note has a normal Markdown link to it. Pictures you linked yourself are shown when they are inside the notes folder. Pictures on the web are not loaded.
- Select words to format them. A bar appears above them.
- Enter continues a list, and Enter on an empty item ends it. Tab nests an item and Shift+Tab brings it back.
- Type `@` for a date: `@today`, `@tomorrow`, `@friday`, `@now`, or a number for a day of the month.
- Write tags such as `#ideas` anywhere outside code. Press one to see every note with it; **Esc** goes back to your note.
- Write or paste a web address, and press it to open it in your browser. To change an address or a tag, click beside it and use the arrow keys.

**Tables** are edited in place. Click a cell and type. Tab, Enter and the arrow keys move between cells, and Tab in the last cell adds a row. The menu beside the table adds and removes rows and columns.

## Finding notes

The bar at the bottom of every screen searches your notes and runs commands. Click it, or press **Ctrl+K**, and type. It finds commands, note names and words inside notes. Words can be in any order. Each result shows the line that holds them, and the note opens there. In the list of notes, the search field does the same for the notes that are listed.

In an open note, the button at the start of the bar goes back to where you came from. The Back button on the side of a mouse and **Alt+Left** do the same.

**Ctrl+F** in an open note finds words in that note. Enter goes to the next match and Shift+Enter to the one before.

## Shortcuts

On a Mac, press **⌘** instead of Ctrl.

| Shortcut | Action |
| --- | --- |
| Ctrl+K | Search notes or do anything |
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
| Alt+Left | Go back (⌘[ on a Mac) |

## Backups and recovery

- **Saving** happens by itself shortly after you stop typing, and when you leave a note or close the app.
- The **Trash** keeps deleted notes until you remove them for good. It never empties itself. **Undo** appears right after a note is deleted. Later, open **Trash** at the foot of the sidebar: the arrow beside a note restores it to its folder, and the bin removes it for good. **Empty the Trash** removes all of them.
- **Version history** in the note menu lists up to 50 earlier versions, kept at most once a minute while you edit. Choosing one opens it as a new note.
- **Daily backups** are ZIP archives of your notes, pins, the tasks you chose for Today, images and deleted notes. The last 14 are kept. They leave out version history, linked files and other kinds of files. Open their folder from **Settings**.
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

- opening `[[note links]]`
- find and replace
- the Markdown source view
- choosing how notes are sorted, and renaming a note's file
- dragging notes and folders
- capturing a note from other apps

Note links already in your notes stay in the files.
