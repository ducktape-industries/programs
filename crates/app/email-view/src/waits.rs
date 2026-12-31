//! The keys of a mailbox that something here is under and this device does not have yet. Another device of
//! the reader's, or of somebody else who reads the mailbox, hands them over, which no row says: whoever
//! waits reads again as each is here.
use std::collections::{BTreeMap, BTreeSet};

use email_contract::{MailboxId, Sealed};
use email_sealed::{Contents, Keys, Unopened};
use view::prelude::*;

/// The versions of mailboxes' keys that were waited for. One that came stays, since it opens from then on.
#[derive(Default)]
pub(crate) struct Waits(BTreeMap<(MailboxId, u32), Task<()>>);

type Of<V> = fn(&mut V) -> &mut Waits;
type Again<V> = fn(&mut V, &mut Context<V>);

impl Waits {
    pub(crate) fn wait<V: 'static>(
        &mut self,
        mailbox: MailboxId,
        lacked: &BTreeSet<u32>,
        of: Of<V>,
        again: Again<V>,
        cx: &mut Context<V>,
    ) {
        for version in lacked.iter().copied() {
            if self.0.contains_key(&(mailbox, version)) {
                continue;
            }
            let (keys, thing) = (Keys(cx.host()), email_sealed::thing(mailbox));
            let opens = async move { keys.wait_to_open(&thing, version).await };
            let waiting = cx.hear(opens, move |view, came, cx| match came {
                Ok(()) => again(view, cx),
                Err(why) => {
                    of(view).0.remove(&(mailbox, version));
                    cx.host().log(format!(
                        "key {version} of mailbox {mailbox} did not come: {why}"
                    ));
                }
            });
            self.0.insert((mailbox, version), waiting);
        }
    }
}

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
