# Penguin Notes user guide

[Back to the README](../README.md)

## Libraries and folders

The **Library** menu lists other recently opened folders, newest first. Folders with the same name include their parent folders. Hover over a library to see its full path. The **×** button forgets a library on this device and leaves its files untouched. Open **Tools and settings** for backups and appearance options. **Choose another folder…** always opens the folder picker.

Choose a folder on first launch. Use **Library** at the bottom of the sidebar to switch folders. The first line is the title. The app names new files from the first line at first save. Editing a title later keeps the filename stable. To match it to the new title, choose **Rename file → Use note title**, edit the suggested filename if needed, then choose **Rename**.

Right-click a folder in the sidebar or focus it and press **Shift+F10** to create a subfolder, rename the folder or delete it. Drag a folder onto another folder to move it, or onto **Notes** to return it to the library root. Deleting a folder moves its notes to **Recently Deleted**. Restoring a note recreates any missing parent folders.

Reload external edits before reorganizing your library.

## Writing and shortcuts

Select text and use the toolbar for bold, italic, headings, strikethrough, inline code, lists or tasks. Click a task circle to check it off. Enter continues a list and a second Enter on an empty item ends it. Add tags such as `#ideas` anywhere outside code. Search filters notes in the current folder or tag. Select **All Notes** to search across the library.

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

- **Quick capture** also works from another app. Choose **Library → Tools and settings → Set up global capture** to register Super+Shift+N on GNOME. On another desktop assign the displayed command to a shortcut. Running `./penguin.py --capture` starts the app if necessary. Choose a library before using capture.
- **Tasks** collects Markdown checkboxes outside triple-backtick code fences. Check a task to update its note or click its text to jump to the source. The Hide completed option applies to Tasks and reading view. The editable document always retains all items.
- **Templates** includes daily, project and meeting layouts. Add your own Markdown files under the library's Templates folder. Use the command palette or the note list menu to start from a template.
- **Navigation** supports dragging notes onto folders and right-clicking a note for actions. Drag the right edge of either left pane to resize it. The app remembers pane widths and up to 300 cursor and scroll positions by file path.
- **Library → Tools and settings → Writing preferences** controls the editor font, size and line spacing. A short save notification shows the file name and word count.

## Images, tables and links

Choose **Aa → Insert image** or paste an image. The app stores PNG copies under the library's hidden `.penguin/images` folder and inserts relative Markdown links. Keep that folder with your notes. Identical PNGs share a file. Deleting a note leaves its images in place because other notes or older versions may reference them. The editor shows thumbnails of managed images on their own lines. Reading view displays larger images. Remote images are not fetched.

Use **Aa → Insert or edit table** to create a pipe table. Place the cursor on a table line and choose the same action to edit a rectangular table with up to 12 columns and 50 data rows. These tables render as grids in the editor. Click a cell to open the table editor at that field. Press Ctrl+M to edit the raw Markdown. Reading view also shows a grid. HTML export includes tables and embeds managed images.

Use **Aa → Link to note** or type `[[Title]]`. Ctrl-click to follow a title, file stem or library-relative Markdown path. If a name is ambiguous, choose the destination. When you rename a file or folder or move a folder in Penguin Notes, exact path links such as `[[Work/Plan.md]]` in active notes are updated. Title-only links stay as written.

## Storage and autosave

- Autosave runs after 450 ms of inactivity and before switching notes or closing. External edits detected at save time cause a separate local copy. Reload to see both versions.
- The selected folder path is stored under `$XDG_CONFIG_HOME/penguin-notes/folder` (usually under `~/.config`).
- Pins and deleted notes live in the library's hidden `.penguin` directory. Use **Recently Deleted → ••• → Restore note** to recover a note. There is no automatic purge.
- Back up the entire folder including hidden files. This version has no built-in cloud sync or encryption.
- The app loads the library into memory. Choose a dedicated notes folder, especially if you have a large collection.

## Backups and recovery

- **Version history** in the note menu opens a previous version as a new note. On edits to an existing file, Penguin Notes keeps up to 50 checkpoints in `.penguin/history`, at most once a minute during a session. Permanently deleting a note removes its local history.
- **Backups** are local, unencrypted ZIP archives. The desktop app checks on library open and hourly while running. It makes one archive per calendar day and keeps the last 14 daily archives. Use **Back up now** for a separate manual archive. Manual archives are kept until you remove them.
- Choose **Library → Tools and settings → Open backups** to find the current library's archives. They live under `$XDG_CONFIG_HOME/penguin-notes/backups` (normally `~/.config/penguin-notes/backups`). They include Markdown notes, trash, pins and managed images. They exclude symlinks, version history and unrelated files. Archived copies may still contain notes later deleted from the library.
- To restore, extract the ZIP into a **new empty folder**. Use **Choose another folder** to open it and check the notes before replacing anything. Keep an additional copy on a separate device for protection against disk failure.
