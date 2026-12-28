//! One mailbox's key as this view keeps it while it is open: read as the network moves on, and what
//! the mailbox is owed paid by itself (email-sealed tells what that is).
use email_contract::MailboxId;
use email_sealed::{Act, Stands};
use view::prelude::*;

use crate::member::Slot;

/// Keeps one mailbox's key: what it owes is done once, and again only where the network moved on.
pub(crate) struct Keeper {
    mailbox: MailboxId,
    me: u64,
    slot: Slot,
    pub(crate) stands: Option<Stands>,
    pub(crate) unread: Option<Error>,
    pub(crate) refused: Option<Error>,
    did: Option<Act>,
    doing: bool,
    following: Option<Task<()>>,
}

impl Keeper {
    pub(crate) fn of(mailbox: MailboxId, me: u64, slot: Slot, cx: &mut Context<Self>) -> Self {
        let mut keeper = Self {
            mailbox,
            me,
            slot,
            stands: None,
            unread: None,
            refused: None,
            did: None,
            doing: false,
            following: None,
        };
        keeper.follow(cx);
        keeper
    }

    /// Reads it from the start: this device entered its account, or its person asks again. What it read
    /// before that opened nothing says nothing of now.
    pub(crate) fn follow(&mut self, cx: &mut Context<Self>) {
        self.stands = self.stands.take().filter(|stands| stands.opens);
        self.did = self.did.take().filter(|_| self.doing);
        self.refused = None;
        let (slot, me, mailbox) = (self.slot.clone(), self.me, self.mailbox);
        self.following = Some(cx.keep(
            move |_, reading| {
                let (host, slot) = (reading.host(), slot.clone());
                async move { email_sealed::read(&host, &slot, me, mailbox).await }
            },
            |keeper, read, cx| keeper.heard(read, cx),
        ));
        cx.notify();
    }

    fn heard(&mut self, read: Result<Stands, Error>, cx: &mut Context<Self>) {
        match read {
            Ok(stands) => {
                self.stands = Some(stands);
                self.unread = None;
            }
            Err(refusal) => {
                cx.host()
                    .log(format!("a mailbox's key did not read: {refusal}"));
                self.unread = Some(refusal);
            }
        }
        self.go_on(cx);
        cx.notify();
    }

    fn go_on(&mut self, cx: &mut Context<Self>) {
        let Some(stands) = &self.stands else {
            return;
        };
        let is_new = |act: &&Act| self.did.as_ref() != Some(*act);
        let act = stands.owed.as_ref().filter(is_new).cloned();
        let (Some(act), false) = (act, self.doing) else {
            return;
        };
        self.doing = true;
        self.did = Some(act.clone());
        self.refused = None;
        let (host, slot, stands) = (cx.host(), self.slot.clone(), stands.clone());
        let (me, mailbox) = (self.me, self.mailbox);
        let work = async move { email_sealed::pay(&host, &slot, me, mailbox, stands, act).await };
        cx.land(work, |keeper, done, cx| {
            keeper.doing = false;
            if let Err(refusal) = done {
                cx.host()
                    .log(format!("a mailbox's key was not kept: {refusal}"));
                keeper.refused = Some(refusal);
            }
            keeper.go_on(cx);
            cx.notify();
        })
        .detach();
    }

    /// Whether something is being done for the mailbox's key now.
    pub(crate) fn is_at_it(&self) -> bool {
        self.doing
    }
}
