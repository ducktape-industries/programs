//! A table as a list: its first row names the columns, and each row after it is an item that has a place
//! for each. The values of a row are parted by commas, or by tabs where its first row holds one, and a
//! value in quotes may hold either and run over lines.
use serde_json::{Map, Value};

/// The longest name of a column. Each row holds it again, so a longer one would cost more than its length.
const NAME_AT_MOST: usize = 200;

pub(super) fn read(page: &str) -> Value {
    let first = page.lines().next().unwrap_or_default();
    let parts = match first.contains('\t') {
        true => '\t',
        false => ',',
    };
    let mut rows = rows(page, parts).into_iter();
    let columns = rows.next().unwrap_or_default();
    let is_named = |column: &str| (1..=NAME_AT_MOST).contains(&column.len());
    let item = |row: Vec<String>| {
        let held = columns.iter().zip(row);
        let named = held.filter(|(column, _)| is_named(column));
        let places = named.map(|(column, value)| (column.clone(), Value::String(value)));
        Value::Object(places.collect::<Map<_, _>>())
    };
    Value::Array(rows.map(item).collect())
}

fn rows(page: &str, parts: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut value) = (Vec::new(), Vec::new(), String::new());
    let mut is_quoted = false;
    let mut letters = page.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if is_quoted && letters.peek() == Some(&'"') => {
                letters.next();
                value.push('"');
            }
            '"' if is_quoted || value.is_empty() => is_quoted = !is_quoted,
            letter if is_quoted => value.push(letter),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut value));
                rows.push(std::mem::take(&mut row));
            }
            letter if letter == parts => row.push(std::mem::take(&mut value)),
            letter => value.push(letter),
        }
    }
    if !value.is_empty() || !row.is_empty() {
        row.push(value);
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|value| !value.is_empty()));
    rows
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_row_has_a_place_for_each_named_column() {
        let page = "Order,Due,,Note\r\n7,2027-01-07,x,\"two \"\"kits\"\",\nblue\"\r\n\r\n8,,y,\n";
        let rows = json!([
            {"Order": "7", "Due": "2027-01-07", "Note": "two \"kits\",\nblue"},
            {"Order": "8", "Due": "", "Note": ""},
        ]);
        assert_eq!(read(page), rows);
        assert_eq!(
            read("Order\tDue\n7\ta, b"),
            json!([{"Order": "7", "Due": "a, b"}])
        );
        assert_eq!(read(""), json!([]));
    }
}
