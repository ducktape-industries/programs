//! A Rust item read by its name for forge_read's `symbol` and `symbols`: the scan is the `symbols`
//! crate's, and this turns its lookup into the lines a read answers or the refusal naming what the
//! file holds.
use ::program::{Error, invalid, not_found};
use ::symbols::{Item, Lookup};

use super::lines::{Picked, range};

pub(crate) use ::symbols::items;

fn at_lines(item: &Item) -> String {
    format!("lines {}-{}", item.first, item.last)
}

pub(crate) fn item(text: &str, name: &str) -> Result<Picked, Error> {
    let wanted = ::symbols::spelled(name);
    let all = items(text);
    match ::symbols::lookup(&all, name) {
        Lookup::Unnamed => Err(invalid(
            "symbol names an item, like main, Config::new or impl Config",
        )),
        Lookup::Named(found) => match found.as_slice() {
            [item] => range(text, item.first, item.last),
            many => {
                let at: Vec<String> = many.iter().copied().map(at_lines).collect();
                Err(invalid(format!(
                    "{wanted} names {} items, at {}; read one by its lines",
                    many.len(),
                    at.join(" and ")
                )))
            }
        },
        Lookup::Ending(near) => {
            let near: Vec<String> = near
                .iter()
                .map(|item| format!("{} ({})", item.name, at_lines(item)))
                .collect();
            Err(not_found(match near.is_empty() {
                true => format!("no item of the file is named {wanted}; symbols: true lists them"),
                false => format!(
                    "no item of the file is named {wanted}; it holds {}",
                    near.join(", ")
                ),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "pub struct Config {\n    name: String,\n}\n\nimpl Config {\n    pub fn new(name: &str) -> Config {\n        Config { name: name.into() }\n    }\n}\n\nimpl<T: fmt::Debug> fmt::Display for Wrap<T> {\n    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {\n        Ok(())\n    }\n}\n\nmod tests {\n    fn new() {}\n}\n\n#[cfg(unix)]\nfn native() {}\n#[cfg(not(unix))]\nfn native() {}\n";

    #[test]
    fn an_item_is_read_by_its_name_with_generics_left_out() {
        let new = item(FIXTURE, "Config::new").unwrap();
        assert_eq!((new.first, new.last, new.total), (6, 8, 24));
        assert!(new.text.starts_with("    pub fn new(") && new.text.ends_with("    }\n"));
        assert_eq!(item(FIXTURE, "impl Config").unwrap().last, 9);
        let display = item(FIXTURE, " impl  fmt::Display for Wrap<T> ").unwrap();
        assert_eq!((display.first, display.last), (11, 15));
    }

    #[test]
    fn a_name_of_several_items_or_of_none_is_refused_naming_what_the_file_holds() {
        let twice = item(FIXTURE, "native").unwrap_err();
        assert!(
            twice
                .message
                .contains("2 items, at lines 21-22 and lines 23-24"),
            "{twice:?}"
        );
        let near = item(FIXTURE, "new").unwrap_err();
        assert!(
            near.message
                .contains("Config::new (lines 6-8), tests::new (lines 18-18)"),
            "{near:?}"
        );
        let none = item(FIXTURE, "missing").unwrap_err();
        assert!(
            none.message.contains("symbols: true lists them"),
            "{none:?}"
        );
        assert!(item(FIXTURE, "<T>").is_err());
    }
}
