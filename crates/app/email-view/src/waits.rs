//! The keys of a mailbox that mail here is under and this device does not have yet.
use std::collections::BTreeSet;

use email_contract::Sealed;
use email_sealed::{Contents, Unopened};

pub(crate) fn lacked<'a>(
    mails: impl IntoIterator<Item = (&'a Sealed, &'a Contents)>,
) -> BTreeSet<u32> {
    let is_lacked = |contents: &Contents, mail: &Sealed| {
        matches!(contents.get(&mail.id), Some(Err(Unopened::NoKey)))
    };
    let lacked = mails.into_iter();
    let lacked = lacked.filter(|(mail, contents)| is_lacked(contents, mail));
    lacked.map(|(mail, _)| mail.key).collect()
}
