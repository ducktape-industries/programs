//! What a program shows of one of its own links when a reader previews it: the destination says,
//! by the link's address, so a reader previews any program's link without knowing its kinds.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const LINK_ACTIONS: &str = "link_actions";

pub const LINK_STATUS: &str = "link_status";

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
    /// One op of a program, borsh, which the reader describes by that program's own schema.
    Op { program: String, payload: Vec<u8> },
}

/// One thing a reader may do from a link: its label and the ops it sends as the reader, in order,
/// each once the one before it applied.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LinkAction {
    pub label: String,
    pub sends: Vec<LinkOp>,
}

/// One op a link action sends: the program it goes to and the op, borsh.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LinkOp {
    pub program: String,
    pub op: Vec<u8>,
}

/// How a link's resource stands now: a word and the tone a reader shows it in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LinkStatus {
    pub word: String,
    pub tone: Tone,
}

/// The tone a status is shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Tone {
    Quiet,
    Good,
    Warning,
    Danger,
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

    #[test]
    fn a_preview_body_only_appends() {
        let page = borsh::to_vec(&PreviewBody::Page).unwrap();
        assert_eq!(page, [3]);
        let op = PreviewBody::Op {
            program: "p".into(),
            payload: vec![1],
        };
        assert_eq!(borsh::to_vec(&op).unwrap()[0], 4);
    }
}
