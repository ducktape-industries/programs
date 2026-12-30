//! Cells copied from a sheet, written as the table a message draws.
use table_files::copied;

/// `text` as a table with its first row for a header, where it is two rows or more of as many
/// cells, two or more. Lines that all begin with a tab are indented words.
pub(crate) fn table(text: &str) -> Option<String> {
    let rows: Vec<Vec<String>> = (copied(text).iter())
        .map(|row| row.iter().map(|cell| on_one_line(cell)).collect())
        .collect();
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

/// The words of a cell on one line, as a cell of a written table has them.
fn on_one_line(cell: &str) -> String {
    let words: Vec<&str> = cell.lines().map(str::trim).collect();
    words.join(" ").trim().replace('|', "\\|")
}

#[cfg(test)]
mod tests {
    use super::table;
    use conversation::document::{self, Mentions};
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
        let blocks = messaging_trait::parse_message(&written);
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
