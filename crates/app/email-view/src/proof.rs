//! What the network holds of one mail and of the key that opens it, read while its card is open: the
//! message of the address's conversation that carried the key, and who is in that conversation.
use conversations_contract::{Address, ask};
use email_contract::{Mail, MailId, MailboxId, PROGRAM};
use proof_view::Held;
use view::prelude::*;

use crate::Email;

pub(crate) struct Proof {
    mail: MailId,
    pub(crate) key: Loadable<Key>,
}

/// The message a mailbox's key came in, and the block that carried it.
pub(crate) struct Key {
    pub(crate) held: Held,
    pub(crate) height: Option<u64>,
}

impl Email {
    pub(crate) fn show_proof(&mut self, mail: MailId, cx: &mut Context<Self>) {
        let talk = self.talk.as_ref().map(|talk| talk.get().mailbox);
        let Some(mailbox) = talk.and_then(|mailbox| self.mailbox(mailbox)) else {
            return;
        };
        let key = match &mailbox.key {
            None => Loadable::Idle,
            Some(key) => {
                let read = key_message(cx.host(), mailbox.home(), key.post);
                Loadable::Loading(cx.land(read, move |view, read, cx| {
                    if let Some(proof) = view.proof.as_mut().filter(|proof| proof.mail == mail) {
                        proof.key = read.into();
                    }
                    cx.notify();
                }))
            }
        };
        self.proof = Some(Proof { mail, key });
        cx.notify();
    }

    pub(crate) fn close_proof(&mut self, cx: &mut Context<Self>) {
        self.proof = None;
        cx.notify();
    }

    /// The mail whose card is open, while its thread still has it.
    pub(crate) fn proven(&self) -> Option<(&Proof, Mail)> {
        let proof = self.proof.as_ref()?;
        let talk = self.talk.as_ref()?.get();
        let mut mails = talk.thread()?.mails.iter();
        let mail = mails.find(|mail| mail.id == proof.mail)?.clone();
        Some((proof, mail))
    }
}

async fn key_message(host: Host, mailbox: MailboxId, post: u64) -> Result<Key, Error> {
    let resource = email_contract::resource(PROGRAM, mailbox);
    let row = ask::RootsBetween {
        at: Address::of(resource.clone()),
        viewer: Vec::new(),
        from: post,
        before: Some(post + 1),
        limit: 1,
    };
    let held = proof_view::held(host.clone(), resource, post);
    let (held, rows) = futures::future::try_join(held, host.query(row)).await?;
    let height = rows.items.first().map(|row| row.height);
    Ok(Key { held, height })
}
