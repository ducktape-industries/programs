//! Cells copied from a sheet, as they stand on the clipboard: a line for each row, a tab between two
//! cells, and quotes around a cell that holds a line break, a tab or a quote, each of its own doubled.

/// The rows of `text`, each with its cells as they were copied. Words alone are one row of one cell.
pub fn copied(text: &str) -> Vec<Vec<String>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut rest = text.strip_suffix('\n').unwrap_or(&text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    loop {
        let (cell, after) = quoted(rest).unwrap_or_else(|| {
            let end = rest.find(['\t', '\n']).unwrap_or(rest.len());
            (rest[..end].to_owned(), &rest[end..])
        });
        row.push(cell);
        if let Some(next) = after.strip_prefix('\t') {
            rest = next;
            continue;
        }
        rows.push(std::mem::take(&mut row));
        match after.strip_prefix('\n') {
            Some(next) => rest = next,
            None => return rows,
        }
    }
}

/// The cell in quotes that `text` begins with, and what comes after it. Quotes round words that needed
/// none are the cell's own.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut rest = text.strip_prefix('"')?;
    let mut cell = String::new();
    loop {
        let (words, after) = rest.split_once('"')?;
        cell.push_str(words);
        let Some(more) = after.strip_prefix('"') else {
            let is_whole = after.is_empty() | after.starts_with(['\t', '\n']);
            let is_needed = cell.contains(['\t', '\n', '"']);
            return (is_whole & is_needed).then_some((cell, after));
        };
        cell.push('"');
        rest = more;
    }
}

#[cfg(test)]
mod tests {
    use super::copied;

    #[test]
    fn a_line_is_a_row_and_a_tab_stands_between_two_cells() {
        let rows = [vec!["Tape", "3"], vec!["", "12"], vec!["Glue", ""]];
        assert_eq!(copied("Tape\t3\r\n\t12\r\nGlue\t\r\n"), rows);
        assert_eq!(copied("Tape\t3\n\t12\nGlue\t"), rows);
        assert_eq!(copied("words of one cell"), [["words of one cell"]]);
        assert_eq!(copied(""), [[""]]);
        assert_eq!(copied("a\n\nb"), [["a"], [""], ["b"]]);
    }

    #[test]
    fn quotes_hold_a_cell_together_only_where_it_needs_them() {
        let rows = copied("\"5\"\" x 7\"\"\"\t\"two\nlines\"\n\"so\"\t\"\n\"big\" one\t-");
        assert_eq!(
            rows,
            [
                vec!["5\" x 7\"", "two\nlines"],
                vec!["\"so\"", "\""],
                vec!["\"big\" one", "-"],
            ]
        );
    }
}
