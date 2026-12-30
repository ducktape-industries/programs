//! The `ducktape-industries/pages` program: each page as rows of blocks, every edit a small op on
//! one block id, and a text edit read at an older revision carried over what landed since.
mod by_trait;
pub mod discussed;
mod held;
mod history;
mod kept;
pub mod markdown;
mod notes;
mod people;
mod program;
mod reword;
mod rules;
mod search;
mod seen;
mod shareable;
mod state;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_filed;
#[cfg(test)]
mod tests_held;
#[cfg(test)]
mod tests_history;
#[cfg(test)]
mod tests_kept;
#[cfg(test)]
mod tests_labels;
#[cfg(test)]
mod tests_links_found;
#[cfg(test)]
mod tests_markdown;
#[cfg(test)]
mod tests_presence;
#[cfg(test)]
mod tests_removed;
#[cfg(test)]
mod tests_reword;
#[cfg(test)]
mod tests_search;
#[cfg(test)]
mod tests_shareable;
#[cfg(test)]
mod tests_workspace;
pub mod text;
mod things;
#[cfg(test)]
mod two_writers;
mod upgrade;
mod workspace;
mod written;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use notes::mentioned_in_order;
pub use pages_contract::*;
pub use program::Pages;

/// A comment thread on one block: who opened it and how many notes it holds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Thread {
    pub thread: u64,
    pub block: BlockId,
    pub by: AccountNumber,
    pub height: u64,
    pub notes: u64,
}

/// One note of a thread, its text and marks as a block's (a mention is `<@N>`), and its block's time once notes kept it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Note {
    pub n: u64,
    pub by: AccountNumber,
    pub height: u64,
    pub time: Option<u64>,
    pub text: String,
    pub marks: Vec<Marked>,
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let page_field = |page: &PageId| field("page", Value::text(page.to_string()));
    let (title, fields) = match op {
        Op::CreatePage {
            page, place, title, ..
        } => {
            let place = match place {
                Place::Shared => Value::text("shared"),
                Place::Home(account) => Value::Account(*account),
            };
            (
                format!("Make page {title}"),
                vec![
                    field("page", Value::text(page.to_string())),
                    field("place", place),
                ],
            )
        }
        Op::Edit { page, edits, .. } => (
            format!("Edit {} blocks", edits.len()),
            vec![page_field(page)],
        ),
        Op::Reword { page, changes, .. } => {
            let replaced = |change: &Rewording| field(&change.find, Value::text(&change.with));
            let words = changes.iter().map(replaced);
            (
                "Change words".to_owned(),
                std::iter::once(page_field(page)).chain(words).collect(),
            )
        }
        Op::Freeze { page, note, .. } => (format!("Freeze: {note}"), vec![page_field(page)]),
        Op::Seen { page, seq } => (format!("Read through edit {seq}"), vec![page_field(page)]),
        Op::RemovePage { page } => ("Remove a page".to_owned(), vec![page_field(page)]),
        Op::BringBack { page } => (
            "Bring back a removed page".to_owned(),
            vec![page_field(page)],
        ),
        Op::Handed { .. } => (
            "Let go of the notes conversations took".to_owned(),
            Vec::new(),
        ),
        Op::WriteMarkdown { page, .. } => ("Write markdown".to_owned(), vec![page_field(page)]),
        Op::Kept { rest } => (
            "Read again who reads a page".to_owned(),
            vec![field("page", Value::text(rest.clone()))],
        ),
        Op::CarryOn => ("Move pages' older rows on by a page".to_owned(), Vec::new()),
        Op::PrepareLive { page } => ("Open who is on a page".to_owned(), vec![page_field(page)]),
        Op::ShowPlace { shown: true } => (
            "Let others see where you are on a page".to_owned(),
            Vec::new(),
        ),
        Op::ShowPlace { shown: false } => (
            "Keep where you are on a page to yourself".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
