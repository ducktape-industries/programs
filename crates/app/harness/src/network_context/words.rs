//! The network's context in words, with the entries an agent has not written yet.
use harness_contract::context_words;
use identity_role::AccountNumber;

use super::ContextTold as Told;
use crate::MissingEntry;

/// All a context says, with the entries `writer` is asked to write where it has none.
pub(super) fn of(now: &Told, writer: Option<AccountNumber>) -> Option<String> {
    let missing = writer.map(|agent| lacks(now, agent)).unwrap_or_default();
    let says_nothing = now.pieces.is_empty() && missing.is_empty();
    (!says_nothing).then(|| {
        format!(
            "ducktape network context: what this network tells every agent, as the files in {root} \
             have it.\n{words}",
            root = now.root,
            words = context_words(&now.pieces, &missing),
        )
    })
}

fn lacks(now: &Told, agent: AccountNumber) -> Vec<MissingEntry> {
    let key = agent.to_string();
    let has_own = |section: &str| {
        now.pieces
            .iter()
            .any(|piece| piece.section == section && piece.key == key)
    };
    now.entry_folders
        .iter()
        .filter(|(section, _)| !has_own(section))
        .map(|(section, folder)| MissingEntry {
            section: section.clone(),
            file: format!("{folder}/{agent}.md"),
        })
        .collect()
}
