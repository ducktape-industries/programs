//! What a program shows of one of its own links when a reader previews it: the destination says,
//! by the link's address, so a reader previews any program's link without knowing its kinds.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// A link's preview: what it is, a line about it, and what of it to show.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Preview {
    pub title: String,
    pub caption: String,
    pub body: PreviewBody,
}

/// What a preview shows under its title and caption.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum PreviewBody {
    /// Nothing more.
    Nothing,
    /// Prose, as its words.
    Words(String),
    /// Lines of a text, the first of them numbered `first`.
    Lines { first: u64, lines: Vec<String> },
    /// A page: the reader draws the link itself as the page it is.
    Page,
}

pub fn first_lines(text: &str, lines: u64) -> Vec<String> {
    let wanted = usize::try_from(lines).unwrap_or(usize::MAX);
    text.lines().take(wanted).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_lines_takes_as_many_as_the_reader_has_room_for() {
        assert_eq!(first_lines("a\nb\nc", 2), vec!["a", "b"]);
        assert_eq!(first_lines("a", 5), vec!["a"]);
        assert!(first_lines("a", 0).is_empty());
    }
}
