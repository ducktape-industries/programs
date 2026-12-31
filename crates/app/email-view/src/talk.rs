//! The open thread: its mails, which of them stand unfolded, the bodies this device opened, and how
//! far its reader has seen it, told once its newest mail was opened in front of them.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use email_contract::{Envelope, Letter, Mail, MailId, MailboxId, Op, Person, ThreadId, Way};
use email_sealed::{Answered, Held, Keys, Opens, Says};
use encryption_role::Waits;
use view::prelude::*;

use crate::draft::Draft;
use crate::opens::{self, Opened};
use crate::send;
use crate::waits::lacked;

pub(crate) enum Body {
    /// Its parts are on their way.
    Reading(#[expect(dead_code, reason = "dropped, the reading ends")] Task<()>),
    Read(Rc<Opened>),
    Unread(Error),
}

pub(crate) struct Talk {
    pub(crate) mailbox: MailboxId,
    pub(crate) thread: ThreadId,
    me: u64,
    pub(crate) held: Reread<Option<Held>>,
    opens: Option<Opens>,
    envelopes: BTreeMap<MailId, Envelope>,
    bodies: BTreeMap<MailId, Body>,
    unfolded: BTreeSet<MailId>,
    /// The mails whose quoted part is drawn too.
    quoted: BTreeSet<MailId>,
    /// The newest mail whose folding was decided: only newer ones unfold by themselves.
    decided: Option<MailId>,
    is_visible: bool,
    told_seen: Option<MailId>,
    pub(crate) asks_to_delete: bool,
    pub(crate) scroll: ScrollHandle,
    waits: Waits,
    /// The letter this reader just wrote: the box it was written in stands under the mails, so it
    /// comes in at their end, out of sight, and they are brought there once it is read.
    follows: Option<MailId>,
}

/// Whom an answer goes to: what its first one is called, everybody it goes to, and who else is on the
/// mail it answers, whom it leaves out until its reader says so.
pub(crate) struct Whom {
    pub(crate) called: String,
    pub(crate) to: Vec<Person>,
    pub(crate) others: Vec<Person>,
}

/// Puts a mail in, or takes it out where it stands in already.
fn turn(mails: &mut BTreeSet<MailId>, mail: MailId) {
    if !mails.remove(&mail) {
        mails.insert(mail);
    }
}

impl Talk {
    pub(crate) fn of(
        (mailbox, thread): (MailboxId, ThreadId),
        me: u64,
        opens: Option<Opens>,
        is_visible: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut talk = Self {
            mailbox,
            thread,
            me,
            held: Reread::default(),
            opens,
            envelopes: BTreeMap::new(),
            bodies: BTreeMap::new(),
            unfolded: BTreeSet::new(),
            quoted: BTreeSet::new(),
            decided: None,
            is_visible,
            told_seen: None,
            asks_to_delete: false,
            scroll: ScrollHandle::new(),
            waits: Waits::default(),
            follows: None,
        };
        talk.read(cx);
        talk
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |talk| &mut talk.held,
            |talk, reading| {
                let (host, thread, me) = (reading.host(), talk.thread, talk.me);
                let keys = Keys(host.clone());
                async move { email_sealed::thread(&host, &keys, thread, me).await }
            },
            Self::read,
            Self::landed,
        );
    }

    /// The thread, once read: null while it is not, or where it is gone.
    pub(crate) fn thread(&self) -> Option<&Held> {
        self.held.ready()?.as_ref()
    }

    fn landed(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.held.ready().and_then(Option::as_ref) else {
            return;
        };
        let mails = held.mails.iter().map(|mail| (&mail.sealed, &held.contents));
        let (thing, lacked) = (email_sealed::thing(held.thread.home()), lacked(mails));
        self.waits
            .wait(&thing, &lacked, |talk| &mut talk.waits, Self::read, cx);
        let seen_to = self.decided.or(held.thread.seen);
        let mails = held.mails.iter();
        let fresh = mails.map(|mail| mail.id).filter(|id| Some(*id) > seen_to);
        let newest = held.mails.last().map(|mail| mail.id);
        self.unfolded.extend(fresh.chain(newest));
        if let Some(decided) = self.decided {
            let mine = held.mails.last().filter(|mail| self.wrote(mail));
            let came = mine.map(|mail| mail.id).filter(|id| *id > decided);
            self.follows = came.or(self.follows);
        }
        self.decided = newest.or(self.decided);
        self.open(cx);
    }

    fn wrote(&self, mail: &Mail) -> bool {
        matches!(mail.way, Way::Out { by, .. } if by == self.me)
    }

    pub(crate) fn opens_with(&mut self, opens: Option<Opens>, cx: &mut Context<Self>) {
        if self.opens != opens {
            self.opens = opens;
            self.open(cx);
        }
    }

    pub(crate) fn is_shown(&mut self, is_visible: bool, cx: &mut Context<Self>) {
        self.is_visible = is_visible;
        self.see(cx);
    }

    pub(crate) fn unfold(&mut self, mail: MailId, cx: &mut Context<Self>) {
        turn(&mut self.unfolded, mail);
        self.open(cx);
    }

    pub(crate) fn show_quoted(&mut self, mail: MailId, cx: &mut Context<Self>) {
        turn(&mut self.quoted, mail);
        cx.notify();
    }

    pub(crate) fn shows_quoted(&self, mail: MailId) -> bool {
        self.quoted.contains(&mail)
    }

    pub(crate) fn is_unfolded(&self, mail: MailId) -> bool {
        self.unfolded.contains(&mail)
    }

    pub(crate) fn envelope(&self, mail: MailId) -> Option<&Envelope> {
        self.envelopes.get(&mail)
    }

    /// Whether every mail of the thread opened.
    pub(crate) fn is_open(&self) -> bool {
        let mails = self.thread().map_or(&[][..], |held| &held.mails);
        mails
            .iter()
            .all(|mail| self.envelopes.contains_key(&mail.id))
    }

    pub(crate) fn body(&self, mail: MailId) -> Option<&Body> {
        self.bodies.get(&mail)
    }

    pub(crate) fn opened(&self, mail: MailId) -> Option<&Rc<Opened>> {
        match self.bodies.get(&mail)? {
            Body::Read(opened) => Some(opened),
            Body::Reading(_) | Body::Unread(_) => None,
        }
    }

    pub(crate) fn why(&self, mail: &Mail, attempt: u32, why: &[u8]) -> Option<String> {
        self.opens()?.why(&mail.sealed, attempt, why)
    }

    pub(crate) fn opens(&self) -> Option<Opens> {
        let contents = self.thread()?.contents.clone();
        Some(self.opens.clone()?.with(contents))
    }

    /// Opens every envelope, and each body that stands unfolded or that an answer answers.
    fn open(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let held = self.held.ready().and_then(Option::as_ref);
        let (Some(opens), Some(held)) = (self.opens(), held) else {
            return;
        };
        let unopened = held.mails.iter();
        let unopened = unopened.filter(|mail| !self.envelopes.contains_key(&mail.id));
        let envelopes: Vec<(MailId, Envelope)> = unopened
            .filter_map(|mail| Some((mail.id, opens.envelope(&mail.sealed)?)))
            .collect();
        self.envelopes.extend(envelopes);
        let answered = held.answered().map(|mail| mail.id);
        let is_owed = |mail: &&Mail| {
            let is_drawn = self.unfolded.contains(&mail.id) || answered == Some(mail.id);
            let is_openable = self.envelopes.contains_key(&mail.id);
            is_drawn && is_openable && !self.bodies.contains_key(&mail.id)
        };
        let owed: Vec<Mail> = held.mails.iter().filter(is_owed).cloned().collect();
        for mail in owed {
            self.read_body(mail, opens.clone(), cx);
        }
        self.see(cx);
    }

    fn read_body(&mut self, mail: Mail, opens: Opens, cx: &mut Context<Self>) {
        let id = mail.id;
        let reading = cx.hear(
            opens::body(cx.host(), opens, mail),
            move |talk, read, cx| {
                let body = match read {
                    Ok(opened) => Body::Read(Rc::new(opened)),
                    Err(refusal) => {
                        cx.host().log(format!("mail {id} did not open: {refusal}"));
                        Body::Unread(refusal)
                    }
                };
                talk.bodies.insert(id, body);
                if talk.follows == Some(id) {
                    talk.follows = None;
                    talk.scroll.scroll_to_bottom();
                }
                talk.see(cx);
                cx.notify();
            },
        );
        self.bodies.insert(id, Body::Reading(reading));
    }

    pub(crate) fn read_body_again(&mut self, mail: MailId, cx: &mut Context<Self>) {
        self.bodies.remove(&mail);
        self.open(cx);
    }

    fn see(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.held.ready().and_then(Option::as_ref) else {
            return;
        };
        let Some(newest) = held.thread.newest_in else {
            return;
        };
        let is_read = matches!(self.bodies.get(&newest), Some(Body::Read(_)));
        let is_new = held.thread.unread() && self.told_seen < Some(newest);
        let is_seen = self.is_visible && is_read && is_new;
        if !is_seen {
            return;
        }
        self.told_seen = Some(newest);
        let (host, thread) = (cx.host(), self.thread);
        let told = async move {
            let mail = newest;
            send::unasked(&host, Op::Seen { thread, mail }).await
        };
        cx.land(told, |_, told, cx| {
            if let Err(refusal) = told {
                cx.host()
                    .log(format!("a thread's reading was not told: {refusal}"));
            }
        })
        .detach();
    }

    /// What whoever an answer goes to is called, once this device opened the mail it answers: by
    /// their address where a mail asks for its answer elsewhere than where it came from.
    pub(crate) fn answers_whom(&self, ours: &str) -> Option<Whom> {
        let mail = self.thread()?.answered()?;
        let opened = self.opened(mail.id)?;
        let Answered { to, others, .. } = Answered::of(mail, &opened.read, ours);
        let first = to.first()?;
        let goes_elsewhere = mail.way == Way::In && first.address != opened.read.from.address;
        let called = match goes_elsewhere {
            true => first.address.clone(),
            false => crate::ui::called(first),
        };
        Some(Whom { called, to, others })
    }

    pub(crate) fn answer(&self, from: &str, draft: &Draft) -> Result<Letter, String> {
        let mail = self.thread().and_then(Held::answered);
        let opened = mail.and_then(|mail| Some((mail, self.opened(mail.id)?)));
        let (mail, opened) = opened.ok_or(say!(mail_you_are_answering_is))?;
        let answered = Answered::of(mail, &opened.read, from);
        let to_others = draft.goes_to(&answered.others);
        let Says { text, files } = draft.text.goes_with(&draft.files);
        Ok(answered.letter(from, to_others, text, files))
    }

    pub(crate) fn asks_to_delete(&mut self, asks: bool, cx: &mut Context<Self>) {
        self.asks_to_delete = asks;
        cx.notify();
    }
}
