//! Changing a table by its cells. Only the lines that change are written anew.

use crate::md::{Bytes, Change, Table};

/// What is done to a table. Rows are counted from its heading, which is 0.
pub enum Edit {
    /// Writes the words of the cell at a row and a column.
    Set(usize, usize, String),
    RowUnder(usize),
    ColumnAfter(usize),
    DropRow(usize),
    DropColumn(usize),
    Drop,
}

/// What a cell says, without the sign that keeps a `|` in it.
pub fn words(source: &str) -> String {
    source.replace("\\|", "|")
}

/// The words as they are written in a cell: on one line, with `|` marked as its own.
fn escaped(words: &str) -> String {
    words.split(['\n', '\r']).map(str::trim).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").replace('|', "\\|")
}

/// What is before a line's cells (a quote's or a list's signs), and the cells.
fn split(line: &str) -> (&str, Vec<String>) {
    let lead = line.len() - line.trim_start_matches([' ', '\t', '>']).len();
    let mut cells = vec![String::new()];
    let mut marked = false;
    let body = line[lead..].trim_end();
    for c in body.strip_prefix('|').unwrap_or(body).chars() {
        if c == '|' && !marked {
            cells.push(String::new());
        } else if let Some(cell) = cells.last_mut() {
            cell.push(c);
        }
        marked = c == '\\' && !marked;
    }
    // What is behind the last `|` is no cell.
    if cells.len() > 1 && cells.last().is_some_and(|c| c.trim().is_empty()) {
        cells.pop();
    }
    (&line[..lead], cells.iter().map(|c| c.trim().to_owned()).collect())
}

fn joined(lead: &str, cells: &[String]) -> String {
    let cells: String = cells.iter().map(|c| if c.is_empty() { "  |".to_owned() } else { format!(" {c} |") }).collect();
    format!("{lead}|{cells}")
}

/// The change of `text` that does `edit` to `table`. A table left without a row or a column goes.
pub fn change(text: &str, table: &Table, edit: Edit) -> Option<Change> {
    let mut lines: Vec<String> = text[table.range.clone()].split('\n').map(str::to_owned).collect();
    let columns = table.rows.first()?.len();
    // The line under the heading divides it from the others.
    let line = |row: usize| if row == 0 { 0 } else { row + 1 };
    let full = |line: &str| {
        let (lead, mut cells) = split(line);
        cells.resize(cells.len().max(columns), String::new());
        (lead.to_owned(), cells)
    };
    let gone = |text: &str, r: &Bytes| Change { range: r.start..r.end + usize::from(text[r.end..].starts_with('\n')), text: String::new() };
    match edit {
        Edit::Set(row, column, words) => {
            let slot = lines.get_mut(line(row))?;
            let (lead, mut cells) = full(slot);
            *cells.get_mut(column)? = escaped(&words);
            *slot = joined(&lead, &cells);
        }
        Edit::RowUnder(row) => {
            let at = line(row).max(1) + 1;
            let lead = split(lines.get(1)?).0.to_owned();
            lines.insert(at.min(lines.len()), joined(&lead, &vec![String::new(); columns]));
        }
        Edit::Drop => return Some(gone(text, &table.range)),
        Edit::DropRow(0) if lines.len() < 3 => return Some(gone(text, &table.range)),
        Edit::DropRow(0) => {
            // The next row is the heading now.
            let (_, cells) = full(&lines.remove(2));
            lines[0] = joined("", &cells);
        }
        Edit::DropRow(row) => {
            (line(row) < lines.len()).then(|| lines.remove(line(row)))?;
        }
        Edit::DropColumn(_) if columns < 2 => return Some(gone(text, &table.range)),
        Edit::ColumnAfter(column) | Edit::DropColumn(column) => {
            for (i, line) in lines.iter_mut().enumerate() {
                let (lead, mut cells) = full(line);
                if matches!(edit, Edit::DropColumn(_)) {
                    cells.remove(column.min(columns - 1));
                } else {
                    cells.insert(column + 1, if i == 1 { "---".into() } else { String::new() });
                }
                *line = joined(&lead, &cells);
            }
        }
    }
    Some(Change { range: table.range.clone(), text: lines.join("\n") })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::md::parse;

    const TABLE: &str = "a\n\n| x | y |\n|---|:-:|\n| 1 | 2 |\n\nb";

    fn after(text: &str, edit: Edit) -> String {
        let change = change(text, &parse(text).tables[0], edit).unwrap();
        let mut text = text.to_owned();
        text.replace_range(change.range, &change.text);
        text
    }

    #[test]
    fn a_cell_is_written_in_place_and_other_rows_stay_as_they_were() {
        assert_eq!(after(TABLE, Edit::Set(1, 1, "two".into())), "a\n\n| x | y |\n|---|:-:|\n| 1 | two |\n\nb");
        assert_eq!(after(TABLE, Edit::Set(1, 0, String::new())), "a\n\n| x | y |\n|---|:-:|\n|  | 2 |\n\nb");
    }

    #[test]
    fn a_cell_cannot_break_its_table() {
        let text = after(TABLE, Edit::Set(1, 1, "a | b\nc".into()));
        let table = &parse(&text).tables[0];
        assert_eq!((table.rows.len(), table.rows[1].len()), (2, 2));
        assert_eq!(words(&text[table.rows[1][1].clone()]), "a | b c");
        // Writing another cell of the row keeps it.
        assert!(after(&text, Edit::Set(1, 0, "z".into())).contains("| z | a \\| b c |"));
    }

    #[test]
    fn rows_without_outer_lines_or_with_too_few_cells_can_be_written() {
        assert_eq!(after("x | y\n--|--\n1", Edit::Set(1, 1, "2".into())), "x | y\n--|--\n| 1 | 2 |");
        assert_eq!(after("x | y\n--|--", Edit::Set(0, 0, String::new())), "|  | y |\n--|--");
    }

    #[test]
    fn rows_and_columns_come_and_go() {
        assert_eq!(after(TABLE, Edit::RowUnder(0)), "a\n\n| x | y |\n|---|:-:|\n|  |  |\n| 1 | 2 |\n\nb");
        assert_eq!(after(TABLE, Edit::RowUnder(1)), "a\n\n| x | y |\n|---|:-:|\n| 1 | 2 |\n|  |  |\n\nb");
        assert_eq!(after(TABLE, Edit::ColumnAfter(0)), "a\n\n| x |  | y |\n| --- | --- | :-: |\n| 1 |  | 2 |\n\nb");
        assert_eq!(after(TABLE, Edit::DropColumn(0)), "a\n\n| y |\n| :-: |\n| 2 |\n\nb");
        assert_eq!(after(TABLE, Edit::DropRow(1)), "a\n\n| x | y |\n|---|:-:|\n\nb");
        assert_eq!(after(TABLE, Edit::DropRow(0)), "a\n\n| 1 | 2 |\n|---|:-:|\n\nb");
    }

    #[test]
    fn a_table_goes_with_its_last_row_or_column() {
        assert_eq!(after("a\n\n| x |\n|---|\n\nb", Edit::DropRow(0)), "a\n\n\nb");
        assert_eq!(after("| x |\n|---|", Edit::DropColumn(0)), "");
    }

    #[test]
    fn a_table_in_a_quote_stays_in_it() {
        assert_eq!(after("> | x |\n> |---|\n> | 1 |", Edit::Set(1, 0, "2".into())), "> | x |\n> |---|\n> | 2 |");
        assert_eq!(after("> | x |\n> |---|", Edit::RowUnder(0)), "> | x |\n> |---|\n> |  |");
    }
}
