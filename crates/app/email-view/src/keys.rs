//! One mailbox's key as this view keeps it while it is open: read as the network moves on, and what
//! the mailbox is owed paid by itself (email-sealed tells what that is).
use email_contract::{Mailbox, MailboxId};
use email_sealed::{Act, Secrets, Stands};
use view::prelude::*;

use crate::member::Slot;

/// Keeps one mailbox's key: what it owes is done once, and again only where the network moved on.
pub(crate) struct Keeper {
    mailbox: MailboxId,
    me: u64,
    slot: Slot,
    /// The secrets this device kept, which open the mail while what the network holds is read.
    kept: Secrets,
    pub(crate) stands: Option<Stands>,
    pub(crate) unread: Option<Error>,
    pub(crate) refused: Option<Error>,
    did: Option<Act>,
    doing: bool,
    /// The press that opened the mailbox, not used yet: it starts the group again once where only a
    /// person may ([`Stands::due`]).
    is_pressed: bool,
    following: Option<Task<()>>,
}

impl Keeper {
    pub(crate) fn of(mailbox: Mailbox, me: u64, slot: Slot, cx: &mut Context<Self>) -> Self {
        let mut keeper = Self {
            mailbox: mailbox.id,
            me,
            slot: slot.clone(),
            kept: Secrets::new(),
            stands: None,
            unread: None,
            refused: None,
            did: None,
            doing: false,
            is_pressed: true,
            following: None,
        };
        let host = cx.host();
        let kept = async move { email_sealed::kept(&host, &slot, me, &mailbox).await };
        cx.land(kept, |keeper, kept, cx| match kept {
            Ok(kept) => {
                keeper.kept = kept;
                cx.notify();
            }
            Err(refusal) => cx
                .host()
                .log(format!("a mailbox's kept key did not read: {refusal}")),
        })
        .detach();
        keeper.follow(cx);
        keeper
    }

    /// What opens the mailbox's mail here: what the network holds of it once that was read, and until
    /// then what this device kept.
    pub(crate) fn secrets(&self) -> Option<&Secrets> {
        let read = self.stands.as_ref().map(|stands| &stands.secrets);
        read.or(Some(&self.kept).filter(|kept| !kept.is_empty()))
    }

    /// Whether this device opens what comes under the key that stands.
    pub(crate) fn opens(&self) -> bool {
        match &self.stands {
            Some(stands) => stands.opens,
            None => !self.kept.is_empty(),
        }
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

    /// Its reader presses to open the mailbox here.
    pub(crate) fn press(&mut self, cx: &mut Context<Self>) {
        self.is_pressed = true;
        self.follow(cx);
    }

    fn heard(&mut self, read: Result<Stands, Error>, cx: &mut Context<Self>) {
        match read {
            Ok(stands) => {
                self.is_pressed &= !stands.is_in_its_group();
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
        let act = stands.due(self.is_pressed).filter(is_new).cloned();
        let (Some(act), false) = (act, self.doing) else {
            return;
        };
        self.is_pressed &= !stands.is_taken();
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
