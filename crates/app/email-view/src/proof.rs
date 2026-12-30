//! What the network holds of one mail and of the key that opens it, read while its card is open, and the
//! public keys of who reads its address now.
use conversations_contract::{Address, ask};
use email_contract::{Mail, MailId, Mailbox};
use view::prelude::*;

use crate::Email;

pub(crate) struct Proof {
    mail: MailId,
    pub(crate) key: Loadable<Key>,
}

pub(crate) struct Key {
    pub(crate) sealed: Option<(Vec<u8>, u64)>,
    pub(crate) readers: Vec<(u64, Vec<u8>)>,
}

impl Email {
    pub(crate) fn show_proof(&mut self, mail: MailId, cx: &mut Context<Self>) {
        let Some((mailbox, of)) = self.opened_mail(mail) else {
            return;
        };
        let read = key_of(cx.host(), mailbox, of);
        let key = Loadable::Loading(cx.land(read, move |view, read, cx| {
            if let Some(proof) = view.proof.as_mut().filter(|proof| proof.mail == mail) {
                proof.key = read.into();
            }
            cx.notify();
        }));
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
        let (_, mail) = self.opened_mail(proof.mail)?;
        Some((proof, mail))
    }

    fn opened_mail(&self, mail: MailId) -> Option<(Mailbox, Mail)> {
        let talk = self.talk.as_ref()?.get();
        let mut mails = talk.thread()?.mails.iter();
        let mail = mails.find(|held| held.id == mail)?.clone();
        Some((self.mailbox(talk.mailbox)?.clone(), mail))
    }
}

async fn key_of(host: Host, mailbox: Mailbox, mail: Mail) -> Result<Key, Error> {
    let accounts = mailbox.readers.clone();
    let readers = host.query(mls_contract::ask::Keys {
        accounts: accounts.clone(),
    });
    let sealed = async {
        match (mail.sealed.under_a_key(), &mailbox.key) {
            (Some(key), _) => Ok(Some((key.bytes, mail.kept.height))),
            (_, Some(own)) => key_message(&host, &mailbox, own.post).await,
            (_, None) => Ok(None),
        }
    };
    let (sealed, readers) = futures::future::try_join(sealed, readers).await?;
    let readers = accounts.into_iter().zip(readers);
    let readers = readers.filter_map(|(account, key)| Some((account, key?.public)));
    Ok(Key {
        sealed,
        readers: readers.collect(),
    })
}

async fn key_message(
    host: &Host,
    mailbox: &Mailbox,
    post: u64,
) -> Result<Option<(Vec<u8>, u64)>, Error> {
    let resource = email_sealed::thing(mailbox.home());
    let message = ask::MlsSealed {
        resource: resource.clone(),
        after: post.saturating_sub(1),
        limit: 1,
    };
    let row = ask::RootsBetween {
        at: Address::of(resource),
        viewer: Vec::new(),
        from: post,
        before: Some(post + 1),
        limit: 1,
    };
    let (message, row) = futures::future::try_join(host.query(message), host.query(row)).await?;
    let message = message.into_iter().find(|message| message.seq == post);
    Ok(message
        .zip(row.items.first())
        .map(|(message, row)| (message.message, row.height)))
}
