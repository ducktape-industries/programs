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

impl Preview {
    pub fn answered(mut answer: &[u8]) -> Option<Preview> {
        let previewed = bool::deserialize(&mut answer).ok()?;
        if !previewed {
            return None;
        }
        Some(Preview {
            title: String::deserialize(&mut answer).ok()?,
            caption: String::deserialize(&mut answer).ok()?,
            body: PreviewBody::deserialize(&mut answer).unwrap_or(PreviewBody::Other),
        })
    }
}

/// What a preview shows under its title and caption. It stands last in the answer and may gain
/// kinds: a reader shows the title and caption whatever follows them ([`Preview::answered`]).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum PreviewBody {
    /// Nothing more.
    Nothing = 0,
    /// Prose, as its words.
    Words(String) = 1,
    /// Lines of a text, the first of them numbered `first`.
    Lines { first: u64, lines: Vec<String> } = 2,
    /// A page: the reader draws the link itself as the page it is.
    Page = 3,
    /// One op of a program, borsh, which the reader describes by that program's own schema.
    Op { program: String, payload: Vec<u8> } = 4,
    /// One of a kind this reader does not know, shown as nothing.
    Other = 255,
}

/// One thing a reader may do from a link: its label and the ops it sends as the reader, in order,
/// all of them or none: a reader sends more than one as one bulk.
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

const LONGEST_LINE: usize = 512;

pub fn first_lines(text: &str, lines: u64) -> Vec<String> {
    let wanted = usize::try_from(lines).unwrap_or(usize::MAX);
    text.lines().take(wanted).map(cut_short).collect()
}

fn cut_short(line: &str) -> String {
    match line.char_indices().nth(LONGEST_LINE) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}

pub fn byte_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    let in_tenths = |unit: u64| {
        let tenths = bytes.saturating_mul(10).saturating_add(unit / 2) / unit;
        format!("{}.{}", tenths / 10, tenths % 10)
    };
    match bytes {
        1 => "1 byte".to_owned(),
        bytes if bytes < KB => format!("{bytes} bytes"),
        bytes if bytes < MB => format!("{} KB", in_tenths(KB)),
        _ => format!("{} MB", in_tenths(MB)),
    }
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
    fn a_line_past_what_a_reader_has_room_for_is_cut_between_two_characters() {
        let whole = "가".repeat(512);
        let one_more = format!("{whole}나");
        let cut = format!("{whole}…");
        assert_eq!(first_lines(&whole, 1), vec![whole]);
        assert_eq!(first_lines(&one_more, 1), vec![cut]);
    }

    #[test]
    fn a_size_is_said_in_the_unit_a_person_reads() {
        assert_eq!(byte_size(0), "0 bytes");
        assert_eq!(byte_size(1), "1 byte");
        assert_eq!(byte_size(1023), "1023 bytes");
        assert_eq!(byte_size(1536), "1.5 KB");
        assert_eq!(byte_size(35_104), "34.3 KB");
        assert_eq!(byte_size(5_557_452), "5.3 MB");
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

    #[test]
    fn a_body_of_a_later_kind_keeps_the_title_and_caption() {
        let known = Preview {
            title: "Plan".into(),
            caption: "Page · 3 days ago".into(),
            body: PreviewBody::Words("ship it".into()),
        };
        let answer = borsh::to_vec(&Some(known.clone())).unwrap();
        assert_eq!(Preview::answered(&answer), Some(known.clone()));
        let words = borsh::to_vec(&known.body).unwrap().len();
        let mut later = answer[..answer.len() - words].to_vec();
        later.extend([5, 9, 9]);
        let read = Preview {
            body: PreviewBody::Other,
            ..known
        };
        assert_eq!(Preview::answered(&later), Some(read));
        assert_eq!(Preview::answered(&[0]), None);
        assert_eq!(Preview::answered(&answer[..3]), None);
    }
}
