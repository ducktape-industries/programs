//! The keys of older mail that this device has of one mailbox while the view is open: those the mailbox had
//! of its own, which the notifier brings to its other readers (`notifier.rs`).
use email_contract::MailboxId;
use email_sealed::Stands;
use encryption_role::Waits;
use view::prelude::*;

use crate::member::{InApp, Slot};

pub(crate) struct Keys {
    mailbox: MailboxId,
    me: u64,
    slot: Slot,
    pub(crate) stands: Option<Stands>,
    pub(crate) unread: Option<Error>,
    waits: Waits,
    following: Option<Task<()>>,
}

impl Keys {
    pub(crate) fn of(mailbox: MailboxId, me: u64, slot: Slot, cx: &mut Context<Self>) -> Self {
        let mut keys = Self {
            mailbox,
            me,
            slot,
            stands: None,
            unread: None,
            waits: Waits::default(),
            following: None,
        };
        keys.follow(cx);
        keys
    }

    pub(crate) fn follow(&mut self, cx: &mut Context<Self>) {
        let (slot, me, mailbox) = (self.slot.clone(), self.me, self.mailbox);
        self.following = Some(cx.keep(
            move |_, reading| {
                let (host, slot) = (reading.host(), slot.clone());
                async move {
                    let keys = email_sealed::Keys(host.clone());
                    email_sealed::read::<InApp, _>(&host, &slot, &keys, me, mailbox).await
                }
            },
            |keys, read, cx| keys.heard(read, cx),
        ));
    }

    fn heard(&mut self, read: Result<Stands, Error>, cx: &mut Context<Self>) {
        self.unread = None;
        match read {
            Ok(stands) => {
                let (thing, lacked) = (email_sealed::thing(self.mailbox), &stands.waits_for);
                self.waits
                    .wait(&thing, lacked, |keys| &mut keys.waits, Self::follow, cx);
                self.stands = Some(stands);
            }
            Err(refusal) => {
                cx.host()
                    .log(format!("a mailbox's key did not read: {refusal}"));
                self.unread = Some(refusal);
            }
        }
        cx.notify();
    }

    pub(crate) fn is_coming(&self) -> bool {
        self.stands.is_none() && self.unread.is_none()
    }
}
