//! The words of a notice said sealed (`notifier_trait::Sealed`), opened with what the program's
//! view lent this device for it: a reader of the group it was said in (mls-keys' `Lend`), or the
//! program's own keys (`LendKeys`).
mod mailed;
#[cfg(test)]
mod tests;

use conversations_contract::{SealedPost, credential, text_without_its_code};
use email_contract::Noted;
use mls_member::{Heard, Past};
use notifier_trait::Sealed;

/// Who said what a notice tells and what it tells of, as the notice names both: nobody where it came from
/// outside the network.
pub struct Said<'a> {
    pub network: &'a [u8],
    pub by: Option<u64>,
    pub item: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// Who said it, where the network does not know them.
    pub by: Option<String>,
    pub text: String,
}

/// What opens it, by the name it was lent under.
pub fn lent_as(sealed: &Sealed) -> Option<Vec<u8>> {
    match sealed.form.as_str() {
        Noted::FORM => Some(mailed::lent_as()),
        _ => Some(mls_check::application(&sealed.message).ok()?.group_id),
    }
}

/// None where what was `lent` does not open it, where it was not `said` so, where its form is one this
/// build does not know, and where it holds no words.
pub fn opened(lent: &[u8], sealed: &Sealed, said: &Said) -> Option<Opened> {
    let opened = match sealed.form.as_str() {
        SealedPost::FORM => posted(lent, sealed, said),
        Noted::FORM => mailed::opened(lent, sealed, said.network),
        _ => None,
    };
    opened.filter(|opened| !opened.text.is_empty())
}

fn posted(reader: &[u8], sealed: &Sealed, said: &Said) -> Option<Opened> {
    let mut reader = Past::open(reader).ok()?;
    let Ok(Heard::Said(plain, sender)) = reader.hear(&sealed.message) else {
        return None;
    };
    let author = credential(said.network, said.by?);
    let post = SealedPost::opened(&plain, &sender, &author, said.item)?;
    Some(Opened {
        by: None,
        text: text_without_its_code(&post.blocks),
    })
}
