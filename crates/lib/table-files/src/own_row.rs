//! A spreadsheet's formula as one of a row's own columns: `=C7/B7` in row 7 as `{#3}/{#2}`. One that
//! reads another row, a range, another sheet or a name has none.

/// The number of the column `letters` name, `A` being 1.
pub(crate) fn column(letters: &str) -> Option<u32> {
    let is_one = !letters.is_empty() & (letters.len() <= 3);
    if !is_one {
        return None;
    }
    letters.bytes().try_fold(0, |number, letter| {
        let letter = letter.to_ascii_uppercase();
        letter
            .is_ascii_uppercase()
            .then(|| number * 26 + u32::from(letter - b'A') + 1)
    })
}

/// A cell's column and row, by its name: `(3, 7)` for `C7` and for `$C$7`.
pub(crate) fn place(name: &str) -> Option<(u32, u32)> {
    let name = name.strip_prefix('$').unwrap_or(name);
    let digits = name.find(|letter: char| !letter.is_ascii_alphabetic())?;
    let (letters, row) = name.split_at(digits);
    let row = row.strip_prefix('$').unwrap_or(row);
    let is_a_number = row.bytes().all(|byte| byte.is_ascii_digit());
    let row = row.parse().ok().filter(|_| is_a_number)?;
    Some((column(letters)?, row))
}

pub(crate) fn of(formula: &str, row: u32) -> Option<String> {
    let mut out = String::new();
    let mut rest = formula.trim();
    while let Some(letter) = rest.chars().next() {
        if letter == '"' {
            let mut end = 1;
            loop {
                end += rest.get(end..)?.find('"')? + 1;
                match rest[end..].starts_with('"') {
                    true => end += 1,
                    false => break,
                }
            }
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        let reads_elsewhere = matches!(letter, ':' | '!' | '[' | '\'' | '{' | '@');
        if reads_elsewhere {
            return None;
        }
        let is_of_a_word =
            |letter: char| letter.is_alphanumeric() | matches!(letter, '$' | '_' | '.');
        let end = rest
            .find(|letter| !is_of_a_word(letter))
            .unwrap_or(rest.len());
        if end == 0 {
            out.push(letter);
            rest = &rest[letter.len_utf8()..];
            continue;
        }
        let (word, after) = rest.split_at(end);
        rest = after;
        let is_called = after.trim_start().starts_with('(');
        let is_a_value = letter.is_ascii_digit() | (letter == '.');
        let is_yes_or_no = matches!(word.to_ascii_uppercase().as_str(), "TRUE" | "FALSE");
        if is_called | is_a_value | is_yes_or_no {
            out.push_str(word.strip_prefix("_xlfn.").unwrap_or(word));
            continue;
        }
        let (column, of_row) = place(word)?;
        if of_row != row {
            return None;
        }
        out.push_str(&format!("{{#{column}}}"));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_over_its_own_row_reads_its_columns() {
        for (formula, is) in [
            ("E7/D7", Some("{#5}/{#4}")),
            ("$E7/D$7", Some("{#5}/{#4}")),
            (
                "IF(D7=0,\"none in D7, \"\"yet\"\"\",ROUND(E7/D7,2))",
                Some("IF({#4}=0,\"none in D7, \"\"yet\"\"\",ROUND({#5}/{#4},2))"),
            ),
            ("AA7*1.5e3", Some("{#27}*1.5e3")),
            ("_xlfn.IFS(A7>1,TRUE)", Some("IFS({#1}>1,TRUE)")),
            ("E6+D7", None),
            ("SUM(A7:D7)", None),
            ("Rates!B7*D7", None),
            ("'My rates'!B7", None),
            ("Table1[[#This Row],[Spent]]", None),
            ("D7*rate", None),
        ] {
            assert_eq!(of(formula, 7).as_deref(), is, "{formula}");
        }
    }

    #[test]
    fn a_cell_is_found_by_its_name() {
        assert_eq!(place("A1"), Some((1, 1)));
        assert_eq!(place("$XFD$1048576"), Some((16384, 1_048_576)));
        assert_eq!(place("A"), None);
        assert_eq!(place("7"), None);
        assert_eq!(place("rate2x"), None);
    }
}
