//! Which of the places the reader takes part in go with a row on the screen by their names, which saves a
//! question: a row that none goes with has its program asked where its link leads (`involved.rs`).
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use messaging_trait::Address;

use crate::model::names_an_app;
use crate::titles::Id;

/// The rows on the screen, by the program that runs each now and by each word of what it names.
#[derive(Default, PartialEq, Eq)]
pub(crate) struct RowsShown {
    now: BTreeMap<String, String>,
    pub(crate) rows: BTreeSet<Id>,
    by_word: BTreeMap<String, BTreeMap<String, BTreeSet<Rc<Row>>>>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Row {
    row: Id,
    words: Words,
}

impl RowsShown {
    /// `now` is the id each program renamed since runs under.
    pub(crate) fn of(rows: impl Iterator<Item = Id>, now: &BTreeMap<String, String>) -> RowsShown {
        let mut shown = RowsShown {
            now: now.clone(),
            ..RowsShown::default()
        };
        for (program, item) in rows.filter(|(_, item)| !names_an_app(item)) {
            let program = shown.runs_as(&program).to_owned();
            let words = Words::of(&item);
            let row = Rc::new(Row {
                row: (program.clone(), item),
                words,
            });
            shown.rows.insert(row.row.clone());
            let of_program = shown.by_word.entry(program).or_default();
            for word in &row.words.0 {
                let sharing_it = of_program.entry(word.clone()).or_default();
                sharing_it.insert(row.clone());
            }
        }
        shown
    }

    pub(crate) fn runs_as<'a>(&'a self, program: &'a str) -> &'a str {
        self.now.get(program).map_or(program, String::as_str)
    }

    /// The rows a place goes with by its name. Which row it lights its program alone says, and is asked
    /// it once something is unread there, so a row it goes with by chance costs a question and no dot.
    pub(crate) fn named_by(&self, at: &Address, words: &Words) -> impl Iterator<Item = &Id> {
        let rows = self.by_word.get(self.runs_as(&at.resource.program));
        (words.0.iter())
            .filter_map(move |word| rows?.get(word))
            .flatten()
            .filter(move |row| row.words.may_name_what(words))
            .map(|row| &row.row)
    }
}

/// The words of the id a place goes by, or of the link a row goes by. They may name one thing where
/// every word of one stands in the other: a program writes an id as it likes, `acme:12` for what its
/// link calls `acme/change/12`, `12-0-3` for a part of `12`, or a path with `%2F` for each `/`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Words(BTreeSet<String>);

impl Words {
    pub(crate) fn of(name: &str) -> Words {
        let mut parts = name.split('%');
        let first = parts.next().unwrap_or_default();
        let words: BTreeSet<String> = std::iter::once(first)
            .chain(parts.map(after_its_escape))
            .flat_map(|part| part.split(|letter: char| !letter.is_alphanumeric()))
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();
        match words.is_empty() {
            true => Words(BTreeSet::from([name.to_owned()])),
            false => Words(words),
        }
    }

    fn may_name_what(&self, other: &Words) -> bool {
        self.0.is_subset(&other.0) | other.0.is_subset(&self.0)
    }
}

fn after_its_escape(part: &str) -> &str {
    match part.split_at_checked(2) {
        Some((code, rest)) if code.bytes().all(|byte| byte.is_ascii_hexdigit()) => rest,
        _ => part,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_goes_with_the_row_whose_link_says_its_id_in_its_programs_own_way() {
        let pairs = [
            ("channel-4f2a", "channel-4f2a", true),
            ("channel-4f2a", "channel-4f2b", false),
            ("acme:12", "acme/change/12", true),
            ("acme:12", "acme/change/13", false),
            ("12-0-3", "12", true),
            ("112-0-3", "12", false),
            (
                "shared%2Fdesign%2Fa b.grida",
                "shared/design/a b.grida",
                true,
            ),
            (
                "shared%2Fdesign%2Fa b.grida",
                "shared/design/c.grida",
                false,
            ),
            ("77", "room/77", true),
            ("회의-1", "회의-1", true),
            ("회의-1", "회의-2", false),
            ("🎉", "🎉", true),
            ("🎉", "🦆", false),
        ];
        for (id, item, goes_with_it) in pairs {
            let rows = [("app".to_owned(), item.to_owned())].into_iter();
            let rows = RowsShown::of(rows, &BTreeMap::new());
            let held = |program: &str| {
                let at = Address::of(messaging_trait::Resource::new(program, "talk", id));
                rows.named_by(&at, &Words::of(id)).next().is_some()
            };
            assert_eq!(held("app"), goes_with_it, "{id} and {item}");
            assert!(!held("other"), "{id} is another program's");
        }
    }
}
