//! The words of a notice said sealed (`notifications_contract::Sealed`), opened with a reader of its
//! group that the program's view lent this device (mls-keys' `Lend`).
#[cfg(test)]
mod tests;

use conversations_contract::{SealedPost, credential, plain_text};
use mls_member::{Heard, Past};
use notifications_contract::Sealed;

/// Who said what a notice tells and what it tells of, as the notice names both.
pub struct Said<'a> {
    pub network: &'a [u8],
    pub by: u64,
    pub item: &'a str,
}

/// The group whose reader opens it, as `Lend` names it.
pub fn group(sealed: &Sealed) -> Option<Vec<u8>> {
    let read = mls_check::application(&sealed.message).ok()?;
    Some(read.group_id)
}

/// None where the reader does not open it, where it was not `said` so, where its form is one this build
/// does not know, and where it holds no words.
pub fn words(reader: &[u8], sealed: &Sealed, said: &Said) -> Option<String> {
    let mut reader = Past::open(reader).ok()?;
    let Ok(Heard::Said(plain, sender)) = reader.hear(&sealed.message) else {
        return None;
    };
    let words = match sealed.form.as_str() {
        SealedPost::FORM => {
            let author = credential(said.network, said.by);
            let post = SealedPost::opened(&plain, &sender, &author, said.item)?;
            plain_text(&post.blocks)
        }
        _ => return None,
    };
    (!words.is_empty()).then_some(words)
}
