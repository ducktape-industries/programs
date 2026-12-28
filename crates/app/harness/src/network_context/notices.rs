//! The network's context as a notice for a conversation: whole, with the entries the agent has
//! not written yet, or what changed since it was told.
use identity_contract::AccountNumber;

use super::{ContextPiece as Piece, ContextTold as Told};
use crate::{HarnessNotice, MissingEntry};

/// All a context says, with the entries `writer` is asked to write where it has none.
pub(super) fn whole(now: &Told, writer: Option<AccountNumber>) -> Option<HarnessNotice> {
    let missing = writer.map(|agent| lacks(now, agent)).unwrap_or_default();
    let says_nothing = now.pieces.is_empty() && missing.is_empty();
    (!says_nothing).then(|| HarnessNotice::Context {
        root: now.root.clone(),
        pieces: now.pieces.clone(),
        missing,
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

pub(super) fn changes(told: &Told, now: &Told) -> Option<HarnessNotice> {
    let changed: Vec<Piece> = (now.pieces.iter())
        .filter(|piece| !told.pieces.contains(piece))
        .cloned()
        .collect();
    let still_there = |piece: &Piece| {
        now.pieces
            .iter()
            .any(|now| now.section == piece.section && now.key == piece.key)
    };
    let removed: Vec<Piece> = (told.pieces.iter())
        .filter(|piece| !still_there(piece))
        .cloned()
        .collect();
    let unchanged = changed.is_empty() && removed.is_empty();
    if unchanged {
        return None;
    }
    Some(HarnessNotice::ContextChanged {
        root: now.root.clone(),
        changed,
        removed,
    })
}
