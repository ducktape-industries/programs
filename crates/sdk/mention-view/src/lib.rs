//! The @ picker every view shares: the names a field may mention and which a name being typed
//! matches, the menu drawn at the field and its picked row, and the token a pick puts in the field.

#[macro_use(say)]
extern crate view as _;

mod highlight;
mod menu;
pub mod roster;
#[cfg(test)]
mod tests;

use std::ops::Range;

use serde::{Deserialize, Serialize};
use view::{ElementId, TextField, design, wire};

pub use highlight::{Highlight, Step};
pub use menu::{
    Head, Item, MENU_ROWS, MenuRow, Pick, drawn, height, list, mention_style, menu, menu_claims,
    menu_row_of, menu_rows, offered, picture, popup,
};
pub use roster::{mention_token, mentioned};

/// A name a field may mention: its token, how it reads, and whether the menu offers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionChoice {
    pub token: String,
    pub label: String,
    pub hint: Option<String>,
    #[serde(default)]
    pub picture: Option<String>,
    pub offered: bool,
    pub sigil: char,
    #[serde(default)]
    pub typed: bool,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub network: Option<String>,
    #[serde(default)]
    pub logo: Option<String>,
}

impl MentionChoice {
    pub fn home(&self) -> Option<design::Network<'_>> {
        let logo = self.logo.as_deref();
        (self.network.as_deref()).map(|name| design::Network { name, logo })
    }

    pub fn shown(&self) -> String {
        match self.sigil {
            ':' => self.token.clone(),
            sigil => format!("{sigil}{}", self.label),
        }
    }

    pub fn stands_for(&self, token: &str) -> bool {
        let same_room = room_link(&self.token).is_some_and(|link| room_link(token) == Some(link));
        (self.token == token) | same_room
    }
}

fn room_link(token: &str) -> Option<&str> {
    let (_, link) = token.strip_prefix("[#")?.split_once("](")?;
    link.strip_suffix(')')
}

pub fn matching_choices<'a>(
    choices: &'a [MentionChoice],
    sigil: char,
    partial: &str,
) -> Vec<&'a MentionChoice> {
    let needle = partial.to_lowercase();
    choices
        .iter()
        .filter(|choice| {
            let waits_for_a_letter = choice.typed & needle.is_empty();
            (choice.sigil == sigil) & choice.offered & !waits_for_a_letter
        })
        .filter(|choice| words_start(&choice.label.to_lowercase(), &needle))
        .collect()
}

fn words_start(name: &str, needle: &str) -> bool {
    let after_break = name
        .char_indices()
        .filter(|(_, c)| matches!(c, ' ' | '-' | '_' | '.' | '/'))
        .map(|(at, c)| at + c.len_utf8());
    std::iter::once(0)
        .chain(after_break)
        .any(|at| name[at..].starts_with(needle))
}

fn names_a_handle(c: char) -> bool {
    c.is_alphanumeric() | matches!(c, '-' | '_' | '.')
}

pub fn query(field: &TextField) -> Option<(Range<usize>, String)> {
    let cursor = field.selection();
    if cursor.start != cursor.end {
        return None;
    }
    let text = field.text();
    let at = cursor.start;
    let before = text.get(..at)?;
    let after = text.get(at..)?;
    if after.chars().next().is_some_and(names_a_handle) {
        return None;
    }
    let line = before.rsplit('\n').next()?;
    let start = line.rfind(['@', '#', ':'])?;
    let partial = &line[start + 1..];
    let names_a_room = line[start..].starts_with('#');
    let names_an_emoji = line[start..].starts_with(':');
    let in_name = |c: char| {
        let room_folder = names_a_room & (c == '/');
        let emoji_plus = names_an_emoji & (c == '+');
        names_a_handle(c) | (c == ' ') | room_folder | emoji_plus
    };
    let after_a_space = line[..start]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace);
    let valid = partial.chars().all(in_name) & after_a_space;
    if !valid {
        return None;
    }
    let range = before.len() - line.len() + start..at;
    let overlaps = field.tokens().iter().any(|token| {
        (range.start < token.range.end as usize) & (range.end > token.range.start as usize)
    });
    if overlaps {
        return None;
    }
    Some((range, partial.into()))
}

pub fn typed(field: &TextField) -> Option<(char, String)> {
    let (range, partial) = query(field)?;
    let sigil = field.text()[range.start..].chars().next()?;
    Some((sigil, partial))
}

pub fn pick(
    field: &TextField,
    target: &ElementId,
    choice: &MentionChoice,
) -> Vec<wire::WidgetCommand> {
    let Some((range, _)) = query(field) else {
        return Vec::new();
    };
    let label = choice.shown();
    let end = range.start + label.len();
    vec![
        field.replace(
            target.clone(),
            range.clone(),
            label,
            Some(choice.token.clone()),
            end,
        ),
        field.replace(
            target.clone(),
            range.end..range.end,
            " ",
            None,
            range.end + 1,
        ),
    ]
}

view::sentences!();
