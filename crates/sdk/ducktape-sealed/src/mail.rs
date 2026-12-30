//! A person's mail at the network's own addresses: the addresses they read, what came to one, a thread
//! read, and a letter sealed on this computer before anything of it leaves.
use std::collections::BTreeSet;

use email_contract::{
    Envelope, File, Letter, Mail, MailId, Mailbox, MailboxId, Name, Op, PROGRAM, PageRequest,
    Standing, Thread, ThreadId, Way, ask, ending,
};
use email_sealed::{
    Answered, Ended, Held, Mailer as _, Opens, Unread, people, says_nothing, settled,
};
use mail::reading::Read;
use mls_view::{Device as _, Store as _, ready};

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

/// An address as it stands once what its key was owed is paid.
pub struct Address {
    pub mailbox: Mailbox,
    pub is_open: bool,
    opens: Opens,
}

impl<N: Net> Person<N> {
    pub async fn enters_its_mail(&self, presses: bool) -> Result<(), Stop> {
        let (hand, me) = (&self.mail, self.account);
        let held = ready(hand, &self.mailboxes, me).await?;
        self.takes_its_place(hand, &held).await?;
        match email_sealed::enter(hand, &self.mailboxes, me, &hand.key, presses).await? {
            Ended::Within => {}
            Ended::Waits => hand.log(
                "this computer is not among your devices in email yet. Open Email in the app on \
                 another device of yours, or run `ducktape-sealed mail keys` there, and your mail \
                 opens here. Where none is left, run `ducktape-sealed mail keys` here: what comes \
                 from then on opens",
            ),
            Ended::Taken => hand.log(
                "your mail was last opened by another app on this computer's key, as where this \
                 computer was copied or restored from a backup, so it opens there alone. Run \
                 `ducktape-sealed mail keys` here, and it opens here instead",
            ),
        }
        Ok(())
    }

    pub async fn addresses(&self) -> Result<Vec<Mailbox>, Stop> {
        Ok(email_sealed::mailboxes(&self.mail, Some(self.account)).await?)
    }

    /// The addresses that appeared under one of theirs, where that one is an ending.
    pub async fn under(&self, of: &Mailbox) -> Result<Vec<Name>, Stop> {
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

    async fn opened_at(&self, mailbox: MailboxId, presses: bool) -> Result<Address, Stop> {
        let home = self.numbered(mailbox).await?.home();
        let stands = settled(&self.mail, &self.mailboxes, self.account, home, presses).await?;
        let mailbox = self.numbered(mailbox).await?;
        let opens = Opens::of(self.mail.shelf.chain(), &mailbox.address, stands.secrets);
        Ok(Address {
            mailbox,
            is_open: stands.opens,
            opens,
        })
    }

    pub async fn keeps_keys(&self) -> Result<Vec<Address>, Stop> {
        let mailboxes = self.addresses().await?;
        if mailboxes.is_empty() {
            return Ok(Vec::new());
        }
        self.enters_its_mail(true).await?;
        let mut kept = Vec::new();
        for mailbox in mailboxes {
            kept.push(self.opened_at(mailbox.id, true).await?);
        }
        Ok(kept)
    }

    pub async fn threads(&self, address: &str, asked: &Asked) -> Result<Vec<Listed>, Stop> {
        let mailbox = self.at(address).await?.id;
        self.enters_its_mail(false).await?;
        let at = self.opened_at(mailbox, false).await?;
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
        let listed = threads.into_iter().map(|thread| {
            let opens = at.opens.at(&thread.address.0);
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

    async fn in_mailbox(&self, mailbox: MailboxId, presses: bool) -> Result<Address, Stop> {
        self.numbered(mailbox).await?;
        self.enters_its_mail(presses).await?;
        self.opened_at(mailbox, presses).await
    }

    async fn body(&self, at: &Address, mail: &Mail) -> Result<Read, Unread> {
        at.opens.body::<ByHand<N, InMail>>(&self.mail, mail).await
    }

    pub async fn talk(&self, thread: ThreadId) -> Result<Talk, Stop> {
        let held = email_sealed::thread(&self.mail, thread, self.account).await?;
        let Held { thread, mails } = held.ok_or(Stop::NoSuchThread(thread))?;
        let at = self.in_mailbox(thread.mailbox, false).await?;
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
                        Standing::Refused { why } => at.opens.why(&mail.sealed, *attempt, why),
                        _ => None,
                    };
                    (Some(named_by(&names, *by)), why)
                }
            };
            opened.push(Opened {
                envelope: at.opens.envelope(&mail.sealed),
                read: self.body(&at, &mail).await,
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
        let told = ByHand::<N, InMail>::tell(&self.mail, Op::Seen { thread, mail }).await;
        if let Err(refusal) = told {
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
        let at = self.in_mailbox(mail.mailbox, false).await?;
        let read = self.body(&at, &mail).await.map_err(Stop::Unread)?;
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
        let at = self.in_mailbox(mail.mailbox, true).await?;
        let read = self.body(&at, &mail).await.map_err(Stop::Unread)?;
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
        self.enters_its_mail(true).await?;
        let at = self.opened_at(mailbox, true).await?;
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
        let place = (&at.mailbox, thread);
        let id = email_sealed::letter_id(&self.mail).await?;
        let op =
            email_sealed::letter::<ByHand<N, InMail>>(&self.mail, &at.opens, place, id, letter);
        let op = op.await.map_err(Stop::Unsealed)?;
        let kept = match (self.mail.net).send(PROGRAM, abi::encode(&op)).await {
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
        let at = self.in_mailbox(mail.mailbox, true).await?;
        let op = email_sealed::once_more::<ByHand<N, InMail>>(&self.mail, &at.opens, &mail).await;
        let op = op.map_err(Stop::Unsealed)?;
        ByHand::<N, InMail>::tell(&self.mail, op).await?;
        Ok(mail.thread)
    }
}
