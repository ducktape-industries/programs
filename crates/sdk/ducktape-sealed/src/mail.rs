//! A person's mail at the network's own addresses: the addresses they read, what came to one, a thread
//! read, and a letter sealed on this computer before anything of it leaves.
use std::collections::BTreeSet;

use conversations_sealed::{Ended, keep_account};
use email_contract::{
    Appeared, Envelope, File, Filling, Letter, Mail, MailId, Mailbox, MailboxId, Op, PROGRAM,
    PageRequest, Sealed, SealedWith, Slip, Standing, Thread, ThreadId, Way, ask, ending,
};
use email_sealed::{
    Answered, Asks, Held, Keys, Mailboxes, Opens, Unread, people, says_nothing, thing,
};
use encryption_client::Usable;
use encryption_role::Ask;
use error::Error;
use mail::reading::Read;
use mls_view::{Device as _, Entry, Store as _, entry, ready};

use crate::cli::key::advice;
use crate::hand::{ByHand, InMail};
use crate::net::{Landed, Net};
use crate::person::Person;
use crate::rooms::named_by;
use crate::stop::Stop;

/// Which threads of an address, under an ending those of every address that has it: the newest `limit`
/// of its inbox or of its archive.
pub struct Asked {
    pub archived: bool,
    pub limit: u64,
}

/// A thread in the list of its address, with what this computer opened of its newest mail.
pub struct Listed {
    pub thread: Thread,
    pub envelope: Option<Envelope>,
}

/// One mail of a thread as this computer opened it.
pub struct Opened {
    pub mail: Mail,
    pub envelope: Option<Envelope>,
    pub read: Result<Read, Unread>,
    pub by: Option<String>,
    pub why: Option<String>,
}

pub struct Talk {
    pub address: String,
    pub thread: Thread,
    pub mails: Vec<Opened>,
}

/// A letter that begins a thread, whom it goes to as the person wrote them.
pub struct New {
    pub to: Vec<String>,
    pub subject: String,
    pub text: String,
    pub files: Vec<File>,
}

/// How a command comes to the mail of its account. One that acts is its person's press on a network where
/// email keeps the keys itself.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Comes {
    Looking,
    Acting,
}

/// An address as it stands once this computer did what it owes those who read it.
pub struct Address {
    pub mailbox: Mailbox,
    pub key: Usable,
    opens: Opens,
}

impl<N: Net> Asks for &Person<N> {
    async fn ask(&self, ask: Ask) -> Result<Vec<u8>, Error> {
        if matches!(ask, Ask::Wait { .. }) {
            self.looks_after_its_keys().await?;
        }
        self.encryption.answer(PROGRAM, ask).await
    }
}

impl<N: Net> Person<N> {
    fn keys(&self) -> Keys<&Self> {
        Keys(self)
    }

    pub(crate) async fn has_encryption(&self) -> Result<bool, Stop> {
        let encryption = self.mail.filling(encryption_role::ROLE).await?;
        Ok(encryption.is_some())
    }

    async fn does_what_it_owes(&self) -> Result<(), Error> {
        for why in self.encryption.pay(self.account).await? {
            self.hand.log(&format!("a key is still owed: {why}"));
        }
        Ok(())
    }

    async fn looks_after_its_keys(&self) -> Result<(), Error> {
        for why in self.encryption.newest().await?.unsaid {
            self.hand.log(&format!("a key does not open here: {why}"));
        }
        self.does_what_it_owes().await
    }

    async fn enters_its_mail(&self, comes: Comes) -> Result<(), Stop> {
        if !self.has_encryption().await? {
            let ended = self.enters_its_older_mail(comes == Comes::Acting).await?;
            self.says_who_lets_it_in(ended);
            return Ok(());
        }
        let stands = self.enters_for_its_key().await?;
        if let Some(advice) = advice(stands) {
            self.hand.log(advice);
        }
        Ok(self.does_what_it_owes().await?)
    }

    pub(crate) async fn enters_its_older_mail(&self, presses: bool) -> Result<Ended, Stop> {
        let hand = &self.mail;
        let held = ready(hand, &self.mailboxes, self.account).await?;
        self.takes_its_place(hand, &held).await?;
        Ok(keep_account::<Mailboxes<ByHand<N, InMail>>>(hand, &held, &hand.key, presses).await?)
    }

    fn says_who_lets_it_in(&self, ended: Ended) {
        match ended {
            Ended::Within => {}
            Ended::Waits => self.mail.log(
                "this computer is not among your devices in email yet. Open Email in the app on \
                 another device of yours, or run `ducktape-sealed mail keys` there, and your mail \
                 opens here. Where none is left, run `ducktape-sealed mail keys` here: what comes \
                 from then on opens",
            ),
            Ended::Taken => self.mail.log(
                "your mail was last opened by another app on this computer's key, as where this \
                 computer was copied or restored from a backup, so it opens there alone. Run \
                 `ducktape-sealed mail keys` here, and it opens here instead",
            ),
        }
    }

    async fn leaves_its_older_mail_to_an_app(&self) -> Result<bool, Stop> {
        let hand = &self.mail;
        let held = ready(hand, &self.mailboxes, self.account).await?;
        Ok(entry(hand, &held, &hand.key).await? == Entry::AnotherApps)
    }

    async fn brings_older_keys(&self) -> Result<(), Stop> {
        let (hand, slot, keys, me) = (&self.mail, &self.mailboxes, self.keys(), self.account);
        let older = email_sealed::lacking(hand, slot, &keys, me).await?;
        let Some(older) = older else {
            return Ok(());
        };
        if self.leaves_its_older_mail_to_an_app().await? {
            return Ok(());
        }
        self.enters_its_older_mail(false).await?;
        let signed = (me, hand.key.as_slice());
        Ok(email_sealed::bring_older(hand, slot, &keys, signed, &older).await?)
    }

    pub(crate) async fn keeps_all_keys(&self) -> Result<(), Stop> {
        if self.has_encryption().await? {
            self.looks_after_its_keys().await?;
            self.brings_older_keys().await?;
        }
        Ok(())
    }

    pub async fn addresses(&self) -> Result<Vec<Mailbox>, Stop> {
        Ok(email_sealed::mailboxes(&self.mail, Some(self.account)).await?)
    }

    /// The addresses that appeared under one of theirs, where that one is an ending.
    pub async fn under(&self, of: &Mailbox) -> Result<Vec<Appeared>, Stop> {
        match ending(&of.address) == Some(of.address.as_str()) {
            true => Ok(email_sealed::names(&self.mail, of.id).await?),
            false => Ok(Vec::new()),
        }
    }

    fn as_mine(&self, mailbox: Mailbox) -> Result<Mailbox, Stop> {
        match mailbox.readers.contains(&self.account) {
            true => Ok(mailbox),
            false => Err(Stop::NotYourAddress(mailbox.address)),
        }
    }

    async fn at(&self, address: &str) -> Result<Mailbox, Stop> {
        let asked = ask::AtAddress {
            address: address.to_owned(),
        };
        let mailbox = self.mail.query(asked).await?;
        let mailbox = mailbox.ok_or_else(|| Stop::NoSuchAddress(address.to_owned()))?;
        self.as_mine(mailbox.read().ok_or(Stop::Newer)?)
    }

    async fn numbered(&self, mailbox: MailboxId) -> Result<Mailbox, Stop> {
        let mailbox = self.mail.query(ask::Mailbox { mailbox }).await?;
        let mailbox = mailbox.and_then(|mailbox| mailbox.read());
        self.as_mine(mailbox.ok_or(Stop::Newer)?)
    }

    async fn usable(&self, mailbox: &Mailbox, opens: &Opens) -> Result<Usable, Stop> {
        if mailbox.under.0.is_some() {
            return Ok(self.encryption.usable(&thing(mailbox.home())).await?);
        }
        let last = mailbox.key.as_ref().map(|last| last.n);
        let last = last.filter(|last| opens.secrets.iter().any(|(n, _)| n == last));
        Ok(last.map_or(Usable::Later, Usable::Now))
    }

    async fn opened_at(&self, mailbox: MailboxId) -> Result<Address, Stop> {
        let mailbox = self.numbered(mailbox).await?;
        let (hand, slot, home) = (&self.mail, &self.mailboxes, mailbox.home());
        let has_encryption = self.has_encryption().await?;
        let read = async || match has_encryption {
            true => email_sealed::read(hand, slot, &self.keys(), self.account, home).await,
            false => email_sealed::read_its_own(hand, slot, self.account, home).await,
        };
        let mut stands = read().await?;
        let asks_for_more = has_encryption & stands.lacks_older;
        let leaves_it = !asks_for_more || self.leaves_its_older_mail_to_an_app().await?;
        if !leaves_it {
            self.enters_its_older_mail(false).await?;
            stands = read().await?;
        }
        let opens = Opens::of(hand.shelf.chain(), &mailbox.address, stands.secrets);
        Ok(Address {
            key: self.usable(&mailbox, &opens).await?,
            mailbox,
            opens,
        })
    }

    pub async fn keeps_keys(&self) -> Result<Vec<Address>, Stop> {
        let mailboxes = self.addresses().await?;
        if mailboxes.is_empty() {
            return Ok(Vec::new());
        }
        self.enters_its_mail(Comes::Acting).await?;
        self.keeps_all_keys().await?;
        self.opens_each(mailboxes).await
    }

    pub(crate) async fn opens_each(&self, mailboxes: Vec<Mailbox>) -> Result<Vec<Address>, Stop> {
        let mut opened = Vec::new();
        for mailbox in mailboxes {
            opened.push(self.opened_at(mailbox.id).await?);
        }
        Ok(opened)
    }

    async fn opens_of(&self, at: &Address, mails: impl IntoIterator<Item = &Sealed>) -> Opens {
        let contents = email_sealed::contents(&self.keys(), at.mailbox.home(), mails).await;
        at.opens.clone().with(contents)
    }

    pub async fn threads(&self, address: &str, asked: &Asked) -> Result<Vec<Listed>, Stop> {
        let mailbox = self.at(address).await?.id;
        self.enters_its_mail(Comes::Looking).await?;
        let at = self.opened_at(mailbox).await?;
        let mut threads = Vec::new();
        let mut after = None;
        loop {
            let more = asked.limit - threads.len() as u64;
            let page = PageRequest::resume(after, more);
            let (rows, next) = self.page(mailbox, asked.archived, page).await?;
            threads.extend(rows);
            after = next;
            let is_all = after.is_none() | (threads.len() as u64 >= asked.limit);
            if is_all {
                break;
            }
        }
        let newest = threads.iter().map(|thread| &thread.newest.sealed);
        let opens = self.opens_of(&at, newest).await;
        let listed = threads.into_iter().map(|thread| {
            let opens = opens.at(&thread.address.0);
            Listed {
                envelope: opens.envelope(&thread.newest.sealed),
                thread,
            }
        });
        Ok(listed.collect())
    }

    async fn page(
        &self,
        mailbox: MailboxId,
        archived: bool,
        page: PageRequest,
    ) -> Result<store::Rows<Thread>, Stop> {
        let asked = ask::Threads {
            mailbox,
            archived,
            reader: self.account,
            page,
        };
        let page = self.mail.query(asked).await?;
        let threads = page.items.into_iter().filter_map(|thread| thread.read());
        Ok((threads.collect(), page.next))
    }

    async fn in_mailbox(&self, mailbox: MailboxId, comes: Comes) -> Result<Address, Stop> {
        self.numbered(mailbox).await?;
        self.enters_its_mail(comes).await?;
        self.opened_at(mailbox).await
    }

    async fn body(&self, opens: &Opens, mail: &Mail) -> Result<Read, Unread> {
        opens.body::<ByHand<N, InMail>>(&self.mail, mail).await
    }

    pub async fn talk(&self, thread: ThreadId) -> Result<Talk, Stop> {
        self.enters_its_mail(Comes::Looking).await?;
        let held = email_sealed::thread(&self.mail, &self.keys(), thread, self.account).await?;
        let Held {
            thread,
            mails,
            contents,
        } = held.ok_or(Stop::NoSuchThread(thread))?;
        let at = self.opened_at(thread.mailbox).await?;
        let opens = at.opens.clone().with(contents);
        let writers = mails.iter().filter_map(|mail| match mail.way {
            Way::Out { by, .. } => Some(by),
            Way::In => None,
        });
        let names = self.names(writers.collect::<BTreeSet<u64>>()).await?;
        let mut opened = Vec::new();
        for mail in mails {
            let (by, why) = match &mail.way {
                Way::In => (None, None),
                Way::Out {
                    by,
                    attempt,
                    standing,
                    ..
                } => {
                    let why = match standing {
                        Standing::Refused { why } => opens.why(&mail.sealed, *attempt, why),
                        _ => None,
                    };
                    (Some(named_by(&names, *by)), why)
                }
            };
            opened.push(Opened {
                envelope: opens.envelope(&mail.sealed),
                read: self.body(&opens, &mail).await,
                by,
                why,
                mail,
            });
        }
        Ok(Talk {
            address: at.mailbox.address,
            thread,
            mails: opened,
        })
    }

    pub async fn saw(&self, talk: &Talk) {
        let newest = talk.thread.newest_in.filter(|_| talk.thread.unread());
        let is_shown = |of: MailId| {
            let mut mails = talk.mails.iter();
            mails.any(|opened| (opened.mail.id == of) & opened.read.is_ok())
        };
        let Some(mail) = newest.filter(|mail| is_shown(*mail)) else {
            return;
        };
        let thread = talk.thread.id;
        let seen = abi::encode(&Op::Seen { thread, mail });
        let told = self.mail.net.send(PROGRAM, seen).await;
        if let Err(refusal) = told.applied() {
            let why = refusal.message;
            self.mail
                .log(&format!("that you read this was not told: {why}"));
        }
    }

    async fn one(&self, mail: MailId) -> Result<Mail, Stop> {
        let kept = self.mail.query(ask::Mail { mail }).await?;
        let kept = kept.ok_or(Stop::NoSuchMail(mail))?;
        kept.read().ok_or(Stop::Newer)
    }

    pub async fn file(&self, mail: MailId, number: usize) -> Result<Vec<u8>, Stop> {
        let mail = self.one(mail).await?;
        let at = self.in_mailbox(mail.mailbox, Comes::Looking).await?;
        let opens = self.opens_of(&at, [&mail.sealed]).await;
        let read = self.body(&opens, &mail).await.map_err(Stop::Unread)?;
        let file = number.checked_sub(1).and_then(|at| read.carried().nth(at));
        file.map(|file| file.bytes.clone()).ok_or(Stop::NoSuchFile {
            mail: mail.id,
            number,
        })
    }

    pub async fn answer(
        &self,
        mail: MailId,
        to_others: bool,
        text: String,
        files: Vec<File>,
    ) -> Result<ThreadId, Stop> {
        if says_nothing(&text, &files) {
            return Err(Stop::NothingToSay);
        }
        let mail = self.one(mail).await?;
        let at = self.in_mailbox(mail.mailbox, Comes::Acting).await?;
        let opens = self.opens_of(&at, [&mail.sealed]).await;
        let read = self.body(&opens, &mail).await.map_err(Stop::Unread)?;
        let ours = &at.mailbox.address;
        let letter = Answered::of(&mail, &read, ours).letter(ours, to_others, text, files);
        self.sends(&at, Some(mail.thread), &letter).await?;
        Ok(mail.thread)
    }

    pub async fn write(&self, address: &str, new: New) -> Result<ThreadId, Stop> {
        let New {
            to,
            subject,
            text,
            files,
        } = new;
        if says_nothing(&text, &files) {
            return Err(Stop::NothingToSay);
        }
        let to = people(&to.join(",")).map_err(Stop::NoAddress)?;
        if to.is_empty() {
            return Err(Stop::NoOneToWriteTo);
        }
        let mailbox = self.at(address).await?.id;
        self.enters_its_mail(Comes::Acting).await?;
        let at = self.opened_at(mailbox).await?;
        let letter = Letter {
            from: email_contract::Person {
                name: String::new(),
                address: at.mailbox.address.clone(),
            },
            to,
            cc: Vec::new(),
            subject: subject.trim().to_owned(),
            text,
            answers: None,
            refers: Vec::new(),
            files,
        };
        self.sends(&at, None, &letter).await
    }

    async fn sends(
        &self,
        at: &Address,
        thread: Option<ThreadId>,
        letter: &Letter,
    ) -> Result<MailId, Stop> {
        let id = email_sealed::letter_id(&self.mail).await?;
        let (hand, keys) = (&self.mail, self.keys());
        let mut mailbox = at.mailbox.clone();
        let sent = loop {
            let place = (&mailbox, thread);
            let op = email_sealed::letter::<ByHand<N, InMail>, _>(
                hand, &keys, &at.opens, place, id, letter,
            );
            let op = op.await.map_err(Stop::Unsealed)?;
            let sent = (self.mail.net).send(PROGRAM, abi::encode(&op)).await;
            let is_behind =
                matches!(&sent, Landed::Refused(why) if why.code == email_sealed::KEY_BEHIND);
            if !is_behind {
                break sent;
            }
            let rekeyed = email_sealed::once_rekeyed(hand, &keys, &op, &mailbox).await;
            mailbox = rekeyed.map_err(Stop::Unsealed)?;
        };
        let kept = match sent {
            Landed::Applied(sent) => abi::decode(&sent).map_err(program::kernel::error_from)?,
            Landed::Refused(refusal) => return Err(Stop::Failed(refusal)),
            Landed::Unknown(_) => {
                let kept = email_sealed::kept_as(&self.mail, at.mailbox.id, id).await;
                let kept = kept.ok().flatten();
                kept.ok_or_else(|| Stop::LetterMayHaveGone(at.mailbox.address.clone()))?
            }
        };
        self.mail.leaves_what_it_put().await;
        Ok(kept)
    }

    pub async fn sends_again(&self, mail: MailId) -> Result<ThreadId, Stop> {
        let mail = self.one(mail).await?;
        let at = self.in_mailbox(mail.mailbox, Comes::Acting).await?;
        let opens = self.opens_of(&at, [&mail.sealed]).await;
        let op = email_sealed::once_more::<ByHand<N, InMail>>(&self.mail, &opens, &mail).await;
        let op = op.map_err(Stop::Unsealed)?;
        let sent = self.mail.net.send(PROGRAM, abi::encode(&op)).await;
        sent.applied()?;
        Ok(mail.thread)
    }

    /// One letter for an app, sealed on this computer to go in words that stand approved for the app.
    pub async fn for_an_app(&self, from: &str, filling: Filling) -> Result<Slip, Stop> {
        let to = email_contract::address(&filling.to);
        let to = to.ok_or_else(|| Stop::NoAddress(filling.to.clone()))?;
        let hand = &self.mail;
        if hand.filling(email_trait::NAME).await?.is_none() {
            return Err(Stop::AppsSendNone);
        }
        let allowed = email_trait::ask::Allowed {
            program: filling.app.clone(),
            from: from.to_owned(),
            words: filling.words.clone(),
        };
        let allowed = hand.query(allowed).await?;
        let allowed = allowed.ok_or_else(|| Stop::NotApproved {
            app: filling.app.clone(),
            words: filling.words.clone(),
            from: from.to_owned(),
        })?;
        let filled = allowed.words.filled(&filling.blanks);
        filled.map_err(Stop::NotFilled)?;
        let from = from.to_owned();
        let sealing = email_trait::ask::Sealing { from: from.clone() };
        let sealing = hand.query(sealing).await?.ok_or(Stop::SendsNone(from))?;
        let with = SealedWith::of(&sealing).ok_or(Stop::Newer)?;
        let filling = Filling { to, ..filling };
        let sealed = email_sealed::for_an_app(hand, &with, &filling).await;
        sealed.map_err(Stop::Unsealed)
    }
}
