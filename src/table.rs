//! Tables in a note. One is always drawn as a grid, and the cell being written in is a field of
//! its own; what is typed there goes into the note's Markdown at once.

use crate::editor::{self, FIELD};
use crate::picture;
use crate::state::State;
use crate::theme::{self, Theme, style};
use penguin_core::grid::{self, Edit};
use penguin_core::md::{self, Bytes, Table};
use rune::{Align, ClipboardContent, Cursor, El, Key, KeyEvent, Link, Side, Span, TextEdit, TextStyle, Tx, col, el, icon, row, text, text_input};

/// The space above a table.
const GAP: f32 = 10.0;
/// The space beside and above a cell's words.
const PAD: (f32, f32) = (13.0, 9.0);
const LINE: f32 = 22.0;
const INPUT: &str = "cell-text";

/// The cell being written in.
pub struct Cell {
    /// Where its table starts. Nothing before that changes while a cell is open.
    pub table: usize,
    pub row: usize,
    pub column: usize,
    pub edit: TextEdit,
}

pub fn cell_key(table: usize, row: usize, column: usize) -> String {
    format!("cell-{table}-{row}-{column}")
}

fn grid_key(table: usize) -> String {
    format!("grid-{table}")
}

fn with_table<T>(s: &State, start: usize, f: impl FnOnce(&str, &Table) -> T) -> Option<T> {
    let source = s.doc.as_ref()?.edit.text.as_str();
    let parsed = s.cache.get(source);
    parsed.tables.iter().find(|g| g.range.start == start).map(|g| f(source, g))
}

/// The rows and columns of a table; none when it is gone.
fn size(s: &State, table: usize) -> (usize, usize) {
    with_table(s, table, |_, g| (g.rows.len(), g.rows.first().map_or(0, Vec::len))).unwrap_or((0, 0))
}

/// The key of the cell that a match in the note is in.
pub fn cell_of(s: &State, found: &Bytes) -> Option<String> {
    let parsed = s.cache.get(s.doc.as_ref()?.edit.text.as_str());
    let table = parsed.tables.iter().find(|g| g.range.start <= found.start && found.end <= g.range.end)?;
    let within = |c: &Bytes| found.start < c.end && c.start < found.end;
    let mut rows = table.rows.iter().enumerate();
    rows.find_map(|(r, cells)| cells.iter().position(within).map(|c| cell_key(table.range.start, r, c)))
}

/// Where the open cell is.
fn place(s: &State) -> Option<(usize, usize, usize)> {
    s.cell.as_ref().map(|c| (c.table, c.row, c.column))
}

/// Goes to a cell, with the caret at the end of its words.
pub fn go(s: &mut State, table: usize, row: usize, column: usize, tx: &mut Tx) {
    let (rows, columns) = size(s, table);
    if rows == 0 || columns == 0 || s.doc.as_ref().is_none_or(|d| d.deleted) {
        return;
    }
    let (row, column) = (row.min(rows - 1), column.min(columns - 1));
    let words = with_table(s, table, |source, g| g.rows[row].get(column).map(|c| grid::words(&source[c.clone()]))).flatten();
    let mut edit = TextEdit::new(words.unwrap_or_default());
    edit.set_caret(edit.text.len());
    s.cell = Some(Cell { table, row, column, edit });
    s.slash = None;
    if let Some(doc) = &mut s.doc {
        doc.edit.set_caret(table);
    }
    tx.focus(INPUT, false);
    tx.scroll_into_view(cell_key(table, row, column));
}

/// Moves a caret that got into a table's hidden source to a cell. `from` is where it was before.
pub fn enter(s: &mut State, from: Option<usize>, tx: &mut Tx) {
    let Some(doc) = s.doc.as_ref().filter(|d| s.cell.is_none() && d.edit.anchor == d.edit.focus) else { return };
    let (source, at) = (doc.edit.text.as_str(), doc.edit.focus);
    let parsed = s.cache.get(source);
    if let Some(g) = parsed.tables.iter().find(|g| g.range.start <= at && at <= g.range.end) {
        let last = from.map_or(at == g.range.end, |f| f > g.range.end);
        return if last { go(s, g.range.start, usize::MAX, usize::MAX, tx) } else { go(s, g.range.start, 0, 0, tx) };
    }
    // Up and Down pass over a grid, from the line above it to the line below.
    let Some(from) = from else { return };
    let (a, b) = (from.min(at), from.max(at));
    let beside =
        |g: &&Table| a < g.range.start && g.range.end < b && md::line_at(source, a).end + 1 == g.range.start && md::line_at(source, b).start == g.range.end + 1;
    let Some(start) = parsed.tables.iter().find(beside).map(|g| g.range.start) else { return };
    go(s, start, if from < at { 0 } else { usize::MAX }, if from < at { 0 } else { usize::MAX }, tx);
}

/// Puts the caret on the line under the table, or at the end of the one above it.
fn leave(s: &mut State, above: bool, tx: &mut Tx) {
    let Some(cell) = s.cell.take() else { return };
    let range = with_table(s, cell.table, |_, g| g.range.clone());
    if let Some((range, doc)) = range.zip(s.doc.as_mut()) {
        if above {
            doc.edit.set_caret(range.start.saturating_sub(1));
        } else if range.end < doc.edit.text.len() {
            doc.edit.set_caret(range.end + 1);
        } else {
            under_last(s, tx);
        }
    }
    tx.focus(FIELD, false);
}

/// Starts a line under the table that ends the note. Returns false when none does.
pub fn under_last(s: &mut State, tx: &mut Tx) -> bool {
    let Some(doc) = &mut s.doc else { return false };
    let end = doc.edit.text.len();
    let ends = s.cache.get(&doc.edit.text).tables.iter().any(|g| g.range.end == end);
    if ends {
        doc.edit.set_caret(end);
        doc.edit.insert("\n");
        s.edited(tx);
    }
    ends
}

/// Goes on under the table from the cell being written in. Returns false when there is none.
pub fn close(s: &mut State, tx: &mut Tx) -> bool {
    let open = s.cell.is_some();
    if open {
        leave(s, false, tx);
    }
    open
}

/// Changes the table of the open cell.
fn change(s: &mut State, edit: Edit, tx: &mut Tx) -> bool {
    let Some((table, ..)) = place(s) else { return false };
    let Some(change) = with_table(s, table, |source, g| grid::change(source, g, edit)).flatten() else { return false };
    let Some(doc) = s.doc.as_mut().filter(|d| !d.deleted) else { return false };
    doc.edit.set_selection(change.range.start, change.range.end);
    doc.edit.insert(&change.text);
    doc.edit.set_caret(table);
    s.edited(tx);
    true
}

fn typed(s: &mut State, tx: &mut Tx) {
    let Some(cell) = &mut s.cell else { return };
    if cell.edit.text.contains('\n') {
        // A cell is on one line of the note.
        let (words, at) = (cell.edit.text.replace('\n', " "), cell.edit.focus);
        cell.edit.replace_text(words);
        cell.edit.set_caret(at);
    }
    let edit = Edit::Set(cell.row, cell.column, cell.edit.text.clone());
    change(s, edit, tx);
}

fn add_row(s: &mut State, column: Option<usize>, tx: &mut Tx) {
    let Some((table, row, now)) = place(s) else { return };
    if change(s, Edit::RowUnder(row), tx) {
        go(s, table, row + 1, column.unwrap_or(now), tx);
    }
}

fn add_column(s: &mut State, tx: &mut Tx) {
    let Some((table, row, column)) = place(s) else { return };
    if change(s, Edit::ColumnAfter(column), tx) {
        go(s, table, row, column + 1, tx);
    }
}

fn remove(s: &mut State, whole_row: bool, tx: &mut Tx) {
    let Some((table, row, column)) = place(s) else { return };
    if change(s, if whole_row { Edit::DropRow(row) } else { Edit::DropColumn(column) }, tx) {
        again(s, (table, row, column), tx);
    }
}

fn remove_table(s: &mut State, tx: &mut Tx) {
    change(s, Edit::Drop, tx);
    s.cell = None;
    tx.focus(FIELD, false);
}

/// Opens the cell at `at` once more after its table changed, or the note when the table is gone.
fn again(s: &mut State, at: (usize, usize, usize), tx: &mut Tx) {
    s.cell = None;
    if size(s, at.0).0 > 0 {
        go(s, at.0, at.1, at.2, tx);
    } else {
        tx.focus(FIELD, false);
    }
}

fn step_back(s: &mut State, redo: bool, tx: &mut Tx) {
    let (Some(at), Some(doc)) = (place(s), s.doc.as_mut()) else { return };
    if redo {
        doc.edit.redo();
    } else {
        doc.edit.undo();
    }
    s.edited(tx);
    again(s, at, tx);
}

fn on_key(s: &mut State, key: &KeyEvent, tx: &mut Tx) -> bool {
    let Some((table, row, column)) = place(s) else { return false };
    let (rows, columns) = size(s, table);
    if key.is_command('z') || key.is_command('y') {
        step_back(s, key.mods.shift || key.is_command('y'), tx);
        return true;
    }
    let Some(edit) = s.cell.as_mut().map(|c| &mut c.edit) else { return false };
    if let Some(look) = editor::look_of(key) {
        editor::style_words(edit, look);
        typed(s, tx);
        return true;
    }
    if key.mods.cmd || key.mods.alt {
        return false;
    }
    let caret = (edit.anchor == edit.focus).then_some(edit.focus);
    let (first, last) = (caret == Some(0), caret == Some(edit.text.len()));
    let back = |s: &mut State, tx: &mut Tx| match (row, column) {
        (0, 0) => leave(s, true, tx),
        (_, 0) => go(s, table, row - 1, usize::MAX, tx),
        _ => go(s, table, row, column - 1, tx),
    };
    match key.key {
        Key::Tab if key.mods.shift => back(s, tx),
        Key::Tab if column + 1 < columns => go(s, table, row, column + 1, tx),
        Key::Tab if row + 1 < rows => go(s, table, row + 1, 0, tx),
        Key::Tab => add_row(s, Some(0), tx),
        Key::Enter if row + 1 < rows => go(s, table, row + 1, column, tx),
        Key::Enter => {
            // As in a list: Enter in an empty last row ends the table.
            let empty = with_table(s, table, |_, g| g.rows[row].iter().all(|c| c.is_empty())).unwrap_or(false);
            if row > 0 && empty {
                change(s, Edit::DropRow(row), tx);
                leave(s, false, tx);
            } else {
                add_row(s, Some(0), tx);
            }
        }
        _ if key.mods.shift => return false,
        Key::Up if row > 0 => go(s, table, row - 1, column, tx),
        Key::Up => leave(s, true, tx),
        Key::Down if row + 1 < rows => go(s, table, row + 1, column, tx),
        Key::Down => leave(s, false, tx),
        Key::Left if first => back(s, tx),
        Key::Right if last && column + 1 < columns => go(s, table, row, column + 1, tx),
        Key::Right if last && row + 1 < rows => go(s, table, row + 1, 0, tx),
        Key::Right if last => leave(s, false, tx),
        _ => return false,
    }
    true
}

fn font(row: usize) -> TextStyle {
    if row == 0 { style(14.0, 620.0, LINE) } else { style(15.0, 400.0, LINE) }
}

/// The words of a cell, with the addresses in them to press.
fn addressed(words: String, t: &Theme) -> El {
    let found = md::addresses(&words);
    if found.is_empty() {
        return text(words);
    }
    let spans: Vec<Span> = found.iter().map(|(r, _)| Span::new(r.start, r.end).color(t.accent).underline(t.accent.alpha(0.45))).collect();
    let words = found.into_iter().fold(text(words).spans(spans), |words, (r, url)| words.link(Link::new(r, url)));
    words.on_link(|s: &mut State, url: &str, tx: &mut Tx| {
        if tx.open_url(url).is_err() {
            s.notice = Some("Could not open the link".into());
        }
    })
}

/// A table, under its line. `found` is the match in the note that is looked at.
pub fn view(s: &State, t: &Theme, source: &str, table: &Table, found: Option<&Bytes>, chosen: bool) -> El {
    let start = table.range.start;
    let columns = table.rows.first().map_or(1, Vec::len).max(1);
    let last = table.rows.len().saturating_sub(1);
    let open = s.cell.as_ref().filter(|c| c.table == start).map(|c| (c.row, c.column, &c.edit));
    let fixed = s.doc.as_ref().is_none_or(|d| d.deleted);
    let rows = table.rows.iter().enumerate().map(|(r, cells)| {
        let mut line = row().w_full().min_h(PAD.1 * 2.0 + LINE).items_stretch();
        if r == 0 {
            line = line.fill(t.code);
        }
        if r != last {
            line = line.border_sides([0.0, 0.0, 1.0, 0.0], t.line);
        }
        line.children((0..columns).map(|c| {
            let range = cells.get(c).cloned().unwrap_or(table.range.end..table.range.end);
            let mut cell = row().key(cell_key(start, r, c)).w(0.0).grow(1.0).min_w(0.0).px(PAD.0).py(PAD.1).items_start();
            if c + 1 < columns {
                cell = cell.border_sides([0.0, 1.0, 0.0, 0.0], t.line);
            }
            if found.is_some_and(|m| m.start < range.end && range.start < m.end) {
                cell = cell.fill(t.tint);
            }
            if let Some((_, _, edit)) = open.filter(|o| (o.0, o.1) == (r, c)) {
                let input = text_input(edit, font(r))
                    .key(INPUT)
                    .label(format!("Row {}, column {}", r + 1, c + 1))
                    .wrap_anywhere()
                    .grow(1.0)
                    .min_w(0.0)
                    .color(t.ink)
                    .caret(t.accent, t.accent.alpha(0.22))
                    .placeholder(if r == 0 { "Heading" } else { "" }, t.faint)
                    .on_edit(|s: &mut State| &mut s.cell.as_mut().expect("the field is drawn only in the open cell").edit)
                    .on_input_change(typed)
                    .on_input_key(on_key)
                    .on_input_paste(|s: &mut State, held: &ClipboardContent, _: &mut Tx| {
                        let picture = picture::is_held(held);
                        if picture {
                            s.notice = Some("A picture cannot go in a table".into());
                        }
                        picture
                    })
                    .on_focus_change(move |s: &mut State, on, _: &mut Tx| {
                        // The keyboard went to the note's text, not to another cell.
                        if !on && place(s) == Some((start, r, c)) && s.doc.as_ref().is_some_and(|d| d.edit.focused) {
                            s.cell = None;
                        }
                    });
                // In a corner of the grid it is as round as the grid.
                let round = |y, x| if r == y && c == x { 10.0 } else { 3.0 };
                let corners = [round(0, 0), round(0, columns - 1), round(last, columns - 1), round(last, 0)];
                let ring = el().absolute(0.0, 0.0).w_full().h_full().border(2.0, t.edge).corners(corners);
                return cell.child(ring).child(input);
            }
            let words = grid::words(&source[range]).replace("**", "").replace('`', "");
            let words = if words.is_empty() && r == 0 {
                text("Heading").color(t.faint.alpha(0.6))
            } else {
                addressed(words, t).color(if r == 0 { t.soft } else { t.ink })
            };
            let cell = cell.child(words.font(font(r)).wrap_anywhere().grow(1.0).min_w(0.0));
            if fixed { cell } else { cell.cursor(Cursor::Text).on_press(move |s: &mut State, tx: &mut Tx| go(s, start, r, c, tx)) }
        }))
    });
    let grid =
        col().key(grid_key(start)).w_full().padding(1.0).radius(11.0).clip_rounded(11.0).border(1.0, if chosen { t.edge } else { t.line }).children(rows);
    col().w_full().pt(GAP).pb(2.0).child(grid)
}

/// What can be done with the table being written in, above it.
pub fn bar(s: &State, t: &Theme) -> Option<El> {
    let cell = s.cell.as_ref().filter(|_| s.menu.is_none() && s.dialog.is_none() && s.palette.is_none())?;
    let button = |key: &'static str, label: &'static str| {
        let button = row().key(key).role("button").label(label).help(label).size(32.0, 32.0).center().radius(8.0);
        button.cursor(Cursor::Pointer).hover(t.hover)
    };
    let sign = |key, label, glyph| button(key, label).child(icon(glyph, 17.0).color(t.ink));
    let named = |glyph, name: &'static str| {
        let name = text(name).font(style(13.5, 550.0, 18.0)).color(t.soft);
        row().pl(8.0).pr(3.0).gap(7.0).items_center().child(icon(glyph, 17.0).color(t.soft)).child(name)
    };
    let line = || row().w(1.0).h(18.0).mx(4.0).fill(t.track);
    let bar = row()
        .key("table-bar")
        .role("toolbar")
        .label("Table")
        .padding(4.0)
        .gap(1.0)
        .items_center()
        .radius(12.0)
        .fill(t.pop)
        .border(1.0, t.line)
        .shadow(8.0, 26.0, t.shade.alpha((t.shade.a * 2.0).min(0.6)))
        .instant_changes()
        .anchored(grid_key(cell.table), Side::Top, Align::End, 8.0);
    let bar = bar
        .child(named(&theme::ROW, "Row"))
        .child(sign("row-drop", "Remove this row", &theme::MINIMIZE).on_press(|s: &mut State, tx: &mut Tx| remove(s, true, tx)))
        .child(sign("row-add", "Add a row below (Tab in the last cell)", &theme::PLUS).on_press(|s: &mut State, tx: &mut Tx| add_row(s, None, tx)))
        .child(line())
        .child(named(&theme::COLUMN, "Column"))
        .child(sign("column-drop", "Remove this column", &theme::MINIMIZE).on_press(|s: &mut State, tx: &mut Tx| remove(s, false, tx)))
        .child(sign("column-add", "Add a column to the right", &theme::PLUS).on_press(add_column))
        .child(line())
        .child(button("table-drop", "Delete the table").child(icon(&theme::TRASH, 17.0).color(t.danger)).on_press(remove_table));
    Some(bar)
}
