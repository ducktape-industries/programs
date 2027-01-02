//! The `ducktape-industries/pages` program: each page as rows of blocks, every edit a small op on
//! one block id, and a text edit read at an older revision carried over what landed since.
mod by_trait;
pub mod discussed;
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
mod tests_discussed;
#[cfg(test)]
mod tests_filed;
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
mod tests_shelved;
#[cfg(test)]
mod tests_translations;
#[cfg(test)]
mod tests_workspace;
pub mod text;
mod things;
mod translations;
#[cfg(test)]
mod two_writers;
mod upgrade;
mod workspace;
mod written;

pub use notes::mentioned_in_order;
pub use pages_contract::*;
pub use program::Pages;

#[allow(deprecated)]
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
        Op::Handed { .. } => ("Change nothing".to_owned(), Vec::new()),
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
        Op::AskTranslation { page, language } => (
            "Ask for a page in another language".to_owned(),
            vec![page_field(page), field("language", Value::text(language))],
        ),
        Op::Translate {
            page,
            language,
            parts,
        } => (
            format!("Put {} blocks into another language", parts.len()),
            vec![page_field(page), field("language", Value::text(language))],
        ),
    };
    describe::Description { title, fields }
}
