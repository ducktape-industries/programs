//! A page in another language: what of it is put into one, what a translation keeps of the words it
//! stands for, and what the ops and queries over it say. The page itself stays as it was written.
use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::markdown::bare_links;
use crate::{AccountNumber, BlockId, Hash, Kind, Marked, PageId, Style};

pub const TRANSLATION: &str = "translation";

pub const IN: &str = "in";

const SHOWN_OF_A_HASH: usize = 4;

pub fn translation_path(page: PageId, language: &str) -> Vec<String> {
    vec![page.to_string(), IN.to_owned(), language.to_owned()]
}

pub fn translation_named(tail: &[String]) -> Option<(PageId, &str)> {
    let [page, between, language] = tail else {
        return None;
    };
    let names_a_language = between == IN;
    let page = page.parse().ok().filter(|_| names_a_language)?;
    Some((page, language))
}

pub fn is_put_into_languages(kind: &Kind, text: &str, marks: &[Marked]) -> bool {
    let holds_words = match kind {
        Kind::Title
        | Kind::Paragraph
        | Kind::Heading(_)
        | Kind::Bullet { .. }
        | Kind::Numbered { .. }
        | Kind::Todo { .. }
        | Kind::Quote
        | Kind::Callout(_)
        | Kind::Toggle { .. }
        | Kind::Cell => true,
        Kind::Code { .. }
        | Kind::Divider
        | Kind::Table { .. }
        | Kind::SizedTable { .. }
        | Kind::Row
        | Kind::Image { .. }
        | Kind::Raw
        | Kind::Embed { .. } => false,
    };
    if !holds_words {
        return false;
    }
    let whole = marks
        .iter()
        .filter(|mark| matches!(mark.style, Style::Code | Style::Mention(_)))
        .map(|mark| mark.start as usize..mark.end as usize);
    let kept: Vec<_> = whole.chain(bare_links(text)).collect();
    text.char_indices()
        .any(|(at, letter)| letter.is_alphabetic() && !kept.iter().any(|kept| kept.contains(&at)))
}

pub fn words_hash(text: &str, marks: &[Marked]) -> Hash {
    use sha2::Digest;
    sha2::Sha256::digest(abi::encode(&(text, marks))).into()
}

pub fn hash_shown(hash: &Hash) -> String {
    let shown = hash[..SHOWN_OF_A_HASH].iter();
    shown.map(|byte| format!("{byte:02x}")).collect()
}

pub fn taken_over(text: &str, marks: &[Marked]) -> BTreeSet<String> {
    let taken = |mark: &Marked| match &mark.style {
        Style::Mention(id) => Some(id.clone()),
        Style::Link(to) => Some(to.clone()),
        Style::Code => text
            .get(mark.start as usize..mark.end as usize)
            .map(|code| format!("`{code}`")),
        Style::Strong | Style::Emphasis | Style::Strikethrough => None,
    };
    let addresses = bare_links(text).into_iter();
    let addresses = addresses.map(|address| text[address].to_owned());
    marks.iter().filter_map(taken).chain(addresses).collect()
}

/// A block whose words are yet to be put into a language. `of` names the words it was read at, and
/// `before` is how it read in the language until they changed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PartToTranslate {
    pub block: BlockId,
    pub kind: Kind,
    pub of: String,
    pub text: String,
    pub before: Option<String>,
}

/// The next blocks to put into a language, in the order they stand on the page, and how many are left
/// with them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToTranslate {
    pub parts: Vec<PartToTranslate>,
    pub left: u64,
}

/// A block's words in another language, as markdown within a line; null where they read the same there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TranslatedPart {
    pub block: BlockId,
    pub of: String,
    pub text: Option<String>,
}

/// A part that was not kept, and what to do about it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NotTaken {
    pub block: BlockId,
    pub why: String,
}

/// What came of parts sent in: those not kept, and how many blocks are left to put into the language.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Translated {
    pub not_taken: Vec<NotTaken>,
    pub left: u64,
}

/// A block that was put into a language, and by whom: its words there, or null where the block's own
/// words changed since. `of` names the words the block has now, to send with others for it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TranslatedBlock {
    pub block: BlockId,
    pub by: AccountNumber,
    pub of: String,
    pub words: Option<TranslatedWords>,
}

/// Words and what is drawn over them, in UTF-8 bytes of the words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TranslatedWords {
    pub text: String,
    pub marks: Vec<Marked>,
}

/// An agent asked to put a page into a language, who asked, and when, in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TranslationAsked {
    pub agent: AccountNumber,
    pub by: AccountNumber,
    pub time: u64,
}

/// A language a page was put into, or is being: how many blocks are left to put into it, when it last
/// had them all, in milliseconds, and the last time an agent was asked for it, null where somebody did
/// it unasked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PageLanguage {
    pub language: String,
    pub left: u64,
    pub whole: Option<u64>,
    pub asked: Option<TranslationAsked>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::{Names, read_inline};

    fn is_put(kind: Kind, words: &str) -> bool {
        let (text, marks) = read_inline(words, &Names::new());
        is_put_into_languages(&kind, &text, &marks)
    }

    #[test]
    fn what_reads_the_same_in_every_language_is_left_alone() {
        for same in [
            "",
            "42 · 3.5",
            "<@3>",
            "`cargo test`",
            "https://example.org/a",
            "<@3>: `x`, 12",
        ] {
            assert!(!is_put(Kind::Paragraph, same), "{same}");
        }
        for words in [
            "The van",
            "<@3> drives",
            "[the plan](https://example.org/a)",
            "집",
        ] {
            assert!(is_put(Kind::Paragraph, words), "{words}");
        }
        let code = Kind::Code {
            lang: "rust".into(),
        };
        assert!(!is_put(code, "The van"));
        assert!(!is_put(Kind::Raw, "The van"));
        assert!(is_put(Kind::Cell, "The van"));
    }

    #[test]
    fn a_link_names_a_page_in_a_language_and_reads_back() {
        let path = translation_path(7, "ko");
        assert_eq!(translation_named(&path), Some((7, "ko")));
        for other in [["7", "v", "1"], ["x", "in", "ko"]] {
            let other = other.map(str::to_owned);
            assert_eq!(translation_named(&other), None, "{other:?}");
        }
    }

    #[test]
    fn words_are_the_same_words_only_with_what_is_drawn_over_them() {
        let (text, marks) = read_inline("the **van**", &Names::new());
        assert_ne!(words_hash(&text, &marks), words_hash(&text, &[]));
        assert_eq!(hash_shown(&words_hash(&text, &marks)).len(), 8);
    }
}
