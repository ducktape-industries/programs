//! Cells copied from a sheet, written as the table a message draws.
//!
//! A sheet copies its cells as words, a line for each row and a tab between two cells, and puts a
//! cell that holds a line break, a tab or a quote in quotes, each of its own doubled.

/// `text` as a table with its first row for a header, where it is two rows or more of as many
/// cells, two or more. Lines that all begin with a tab are indented words.
pub(crate) fn table(text: &str) -> Option<String> {
    let rows = rows(text.strip_suffix('\n').unwrap_or(text));
    let columns = rows[0].len();
    let are_cells = (rows.len() > 1) & (columns > 1) & rows.iter().all(|row| row.len() == columns);
    let is_indented = rows.iter().all(|row| row[0].is_empty());
    if !are_cells | is_indented {
        return None;
    }
    let mut lines = rows.iter().map(|row| line(row));
    let header = lines.next()?;
    let rule = line(&vec!["---".to_owned(); columns]);
    let table: Vec<String> = [header, rule].into_iter().chain(lines).collect();
    Some(table.join("\n"))
}

fn line(cells: &[String]) -> String {
    format!("| {} |", cells.join(" | "))
}

fn rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![Vec::new()];
    let mut rest = text;
    loop {
        let (cell, after) = quoted(rest).unwrap_or_else(|| {
            let end = rest.find(['\t', '\n']).unwrap_or(rest.len());
            (rest[..end].to_owned(), &rest[end..])
        });
        let words: Vec<&str> = cell.lines().map(str::trim).collect();
        let cell = words.join(" ").trim().replace('|', "\\|");
        if let Some(row) = rows.last_mut() {
            row.push(cell);
        }
        rest = match after.strip_prefix('\n') {
            Some(next) => {
                rows.push(Vec::new());
                next
            }
            None => match after.strip_prefix('\t') {
                Some(next) => next,
                None => return rows,
            },
        };
    }
}

// The cell in quotes that `text` begins with, and what comes after it. Quotes round words that needed
// none are the cell's own.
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
    use super::table;
    use conversations_contract::document::{self, Mentions};
    use view::accounts::Names;

    #[test]
    fn rows_of_as_many_cells_are_a_table_with_the_first_for_its_header() {
        let cells = table("Item\tPrice\nTape\t3\n\t12\n");
        let written = "| Item | Price |\n| --- | --- |\n| Tape | 3 |\n|  | 12 |";
        assert_eq!(cells.as_deref(), Some(written));
    }

    #[test]
    fn a_cell_in_quotes_is_one_cell_and_what_ends_a_cell_in_a_table_is_escaped() {
        let cells = table("Size\tNote\n\"5\"\" x 7\"\"\"\t\"two\nlines\"\na|b\t\"so\"\n\"\t-");
        let written = "| Size | Note |\n| --- | --- |\n| 5\" x 7\" | two lines |\n| a\\|b | \"so\" |\n| \" | - |";
        assert_eq!(cells.as_deref(), Some(written));
    }

    #[test]
    fn a_message_draws_the_cells_that_were_copied_and_two_pastes_as_two_tables() {
        let first = [
            vec!["Item", "Find"],
            vec!["tape | glue", r"a\|b"],
            vec!["", r"C:\"],
        ];
        let second = [vec!["Day", "From", "To"], vec!["Mon", "9", "17"]];
        let copied = |rows: &[Vec<&str>]| {
            let lines: Vec<String> = rows.iter().map(|row| row.join("\t")).collect();
            table(&lines.join("\n")).expect("cells")
        };
        let written = format!("{}\n{}\n", copied(&first), copied(&second));
        let blocks = conversations_contract::parse_message(&written);
        let drawn = document::read(&blocks, &Names::empty(), Mentions::PressThroughToAccount);
        let drawn: Vec<Vec<Vec<&str>>> = (drawn.iter())
            .map(|block| match block {
                markdown::Block::Table(rows) => (rows.iter())
                    .map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
                    .collect(),
                other => panic!("not a table: {other:?}"),
            })
            .collect();
        assert_eq!(drawn, [first.to_vec(), second.to_vec()]);
    }

    #[test]
    fn one_row_uneven_rows_and_indented_lines_are_the_words_they_are() {
        for words in [
            "",
            "words",
            "a\tb",
            "a\nb",
            "a\tb\nc",
            "\tlet a = 1;\n\tlet b = 2;",
            "a\t\"b\nc\"\td",
        ] {
            assert_eq!(table(words), None, "{words:?}");
        }
    }
}
