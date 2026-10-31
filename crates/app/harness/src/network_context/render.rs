//! The network's context as words for a conversation: whole, or what changed since it was told.
use abi::role::identity::AccountNumber;

use super::{ContextPiece as Piece, ContextTold as Told};

pub(super) fn whole(now: &Told, agent: AccountNumber) -> String {
    let mut said = vec![format!(
        "The network's context, from files {}. It reaches you whole when a conversation starts \
         or after a summary, and as what changed when it changes.",
        now.root
    )];
    for section in sections(now) {
        said.push(format!("\n## {section}"));
        let pieces = now.pieces.iter().filter(|piece| piece.section == section);
        for piece in pieces {
            said.push(line(piece));
        }
        let folder = now.entry_folders.iter().find(|(name, _)| *name == section);
        let Some((_, folder)) = folder else {
            continue;
        };
        let key = agent.to_string();
        let has_own = now
            .pieces
            .iter()
            .any(|piece| piece.section == section && piece.key == key);
        if !has_own {
            said.push(format!(
                "- Your own entry is missing: write {folder}/{agent}.md, what you do and when to tag you."
            ));
        }
    }
    said.join("\n")
}

pub(super) fn changes(told: &Told, now: &Told) -> Option<String> {
    let mut said = Vec::new();
    for piece in &now.pieces {
        let same = told.pieces.contains(piece);
        if same {
            continue;
        }
        said.push(match piece.key.is_empty() {
            true => format!("## {} now reads:\n{}", piece.section, piece.text),
            false => format!("- {}: {}", piece.section, piece.text),
        });
    }
    for piece in &told.pieces {
        let kept = now
            .pieces
            .iter()
            .any(|now| now.section == piece.section && now.key == piece.key);
        if kept {
            continue;
        }
        said.push(match piece.key.is_empty() {
            true => format!("## {} was removed.", piece.section),
            false => format!("- removed from {}: {}", piece.section, piece.text),
        });
    }
    if said.is_empty() {
        return None;
    }
    Some(format!(
        "The network's context in files {} changed:\n{}",
        now.root,
        said.join("\n")
    ))
}

fn line(piece: &Piece) -> String {
    match piece.key.is_empty() {
        true => piece.text.clone(),
        false => format!("- {}", piece.text),
    }
}

fn sections(now: &Told) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let named = now.pieces.iter().map(|piece| &piece.section);
    let folders = now.entry_folders.iter().map(|(name, _)| name);
    for name in named.chain(folders) {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}
