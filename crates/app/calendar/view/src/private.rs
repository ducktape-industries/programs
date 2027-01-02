//! The words of private events, which only the devices of their people open. Those on the screen are
//! opened as they come. What somebody writes is encrypted here and sent, and is kept on this device
//! until it stands, so that it goes on its way again when the calendar is opened the next time.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use calendar_contract::Words;
use calendar_contract::{Contract, EVENT, Event, EventId, Op, Said, Sealed, Shown, WORDS};
use encryption_role::device::{Error, Keys};
use encryption_role::{KEY_BEHIND, NO_KEY, Resource, in_thing};
use view::design;
use view::host::Ended;
use view::methods::{decode, encode};
use view::prelude::*;

use crate::Calendar;
use crate::held::{Thing, there};

const DRAFTS: &str = "private";

/// How far this device is with opening the words of an event.
pub(crate) enum Text {
    Coming,
    /// It has no key for them yet, and another device of the reader's hands it on.
    Waits,
    Read(Words),
    Shut(Error),
}

struct Opening {
    sealed: Sealed,
    text: Text,
    _work: Option<Task<()>>,
}

/// Why what was written here isn't on its way.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stopped {
    /// Somebody else wrote there since.
    Behind,
    Refused(String),
}

/// What was written here for an event and doesn't stand yet.
#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Draft {
    event: EventId,
    over: u32,
    words: Words,
    #[borsh(skip)]
    pub(crate) stopped: Option<Stopped>,
}

#[derive(Default)]
pub(crate) struct Private {
    texts: BTreeMap<EventId, Opening>,
    drafts: Vec<Draft>,
    out: BTreeMap<EventId, Task<()>>,
}

impl Private {
    pub(crate) fn draft(&self, event: EventId) -> Option<&Draft> {
        self.drafts.iter().find(|draft| draft.event == event)
    }

    pub(crate) fn text(&self, event: EventId) -> Option<&Text> {
        self.texts.get(&event).map(|opening| &opening.text)
    }

    /// What it says as far as this device knows: what is on its way from here, else what stands.
    fn says(&self, event: EventId) -> Option<&Words> {
        let on_its_way = self.draft(event).filter(|draft| draft.stopped.is_none());
        let stands = || match self.text(event)? {
            Text::Read(words) => Some(words),
            _ => None,
        };
        on_its_way.map(|draft| &draft.words).or_else(stands)
    }

    fn is_kept_out(&self, event: EventId) -> bool {
        matches!(self.text(event), Some(Text::Shut(Error::NotAllowed)))
    }

    /// Those that did not open are opened again as they are met.
    pub(crate) fn opens_again(&mut self) {
        (self.texts).retain(|_, opening| !matches!(opening.text, Text::Shut(_)));
    }
}

/// Ends once this device can write under a key that came after `version`.
async fn key_after(keys: &Keys<Host>, thing: &Resource, version: Option<u32>) -> Result<(), Error> {
    let newest = keys.wait_for_next(thing, version).await?;
    keys.wait_to_open(thing, newest).await
}

/// Encrypts what was written and sends it, once more under the next key as often as somebody was
/// taken out of the event meanwhile.
async fn sent(
    host: Host,
    program: String,
    thing: Resource,
    draft: Draft,
) -> Result<(Sealed, Ended), Error> {
    let keys = Keys(host.clone());
    let plain = encode(&draft.words);
    let its_words = in_thing(&thing, WORDS);
    let mut under = None;
    loop {
        let words = match keys.encrypt(&its_words, plain.clone()).await {
            Err(Error::NoKey | Error::KeyBehind) => {
                key_after(&keys, &thing, under).await?;
                continue;
            }
            words => words?,
        };
        under = Some(words.version);
        let op = Op::Seal {
            event: draft.event,
            words: words.clone(),
            over: draft.over,
        };
        let answer = host.ask::<Submit<Contract>>(op).await;
        let ended = host.ended(&program, answer).await;
        let lacks_the_key = matches!(
            &ended,
            Ended::Refused(why) if [KEY_BEHIND, NO_KEY].contains(&why.code.as_str())
        );
        if !lacks_the_key {
            return Ok((words, ended));
        }
        key_after(&keys, &thing, under).await?;
    }
}

/// Why this device can't open or write what is encrypted.
pub(crate) fn shut(why: &Error) -> String {
    match why {
        Error::AppTooOld => say!(app_too_old_to_open_it).to_owned(),
        Error::NotAllowed => say!(only_its_people_open_it).to_owned(),
        Error::Failed(refused) => design::sentence(refused),
        Error::NoKey | Error::KeyBehind | Error::Damaged => say!(it_cant_be_opened).to_owned(),
    }
}

impl Calendar {
    fn thing(&self, event: EventId) -> Resource {
        Resource::new(&self.runs_as, EVENT, &event.to_string())
    }

    /// Whether the reader is in it. Of a long list only the first are told of.
    pub(crate) fn is_in(&self, shown: &Shown) -> bool {
        let people = there(&shown.people);
        let is_told = people
            .iter()
            .any(|there| Some(there.account) == self.account);
        let may_be_among_the_rest = people.len() < shown.in_it as usize;
        self.may_write()
            & (is_told | may_be_among_the_rest)
            & !self.private.is_kept_out(shown.event)
    }

    /// What an event says, where it is open or this device opened it.
    pub(crate) fn words(&self, event: &Event) -> Option<Words> {
        match event.said.read()? {
            Said::Open(words) => Some(words),
            Said::Private(None) => {
                Some((self.private.says(event.event).cloned()).unwrap_or_default())
            }
            Said::Private(Some(_)) => self.private.says(event.event).cloned(),
        }
    }

    /// What an event of which `title` is told is called here: a private one tells none.
    pub(crate) fn name_of(&self, event: EventId, title: &str) -> String {
        let opened = || {
            let words = self.private.says(event).filter(|_| title.is_empty());
            words.map(|words| words.title.clone())
        };
        let title = Some(title.to_owned()).filter(|title| !title.is_empty());
        let title = title.or_else(opened).filter(|title| !title.is_empty());
        title.unwrap_or_else(|| say!(private_event).to_owned())
    }

    /// Whoever isn't in a private event is told only who is busy.
    pub(crate) fn called(&self, shown: &Shown) -> String {
        if !shown.is_private | self.is_in(shown) {
            return self.name_of(shown.event, &shown.title);
        }
        let people = there(&shown.people);
        let people: Vec<_> = people.iter().map(|there| there.account).collect();
        say!(
            names_are_busy,
            names = self.all_named(&people, shown.in_it as usize)
        )
    }

    /// Whether the reader may change an event, and knows what it says.
    pub(crate) fn may_rewrite(&self, shown: &Shown) -> bool {
        let is_theirs = !shown.is_private | self.is_in(shown);
        let is_read = shown.sealed.is_none() | self.private.says(shown.event).is_some();
        self.may_write() & is_theirs & is_read
    }

    /// Opens what is on the screen of the private events the reader is in, once for each text.
    pub(crate) fn opens_private(&mut self, cx: &mut Context<Self>) {
        let on_the_days = self.held.items().iter().filter_map(|item| match item {
            Thing::Event(shown) => Some(shown),
            Thing::Listed(_) => None,
        });
        let open = self.open.whole().map(|whole| &whole.shown);
        let theirs = on_the_days.chain(open).filter(|shown| self.is_in(shown));
        let texts = theirs.filter_map(|shown| Some((shown.event, shown.sealed.clone()?)));
        let texts: BTreeMap<EventId, Sealed> = texts.collect();
        for (event, sealed) in texts {
            let held = self.private.texts.get(&event);
            if held.is_none_or(|opening| opening.sealed != sealed) {
                self.opens_text(event, sealed, cx);
            }
        }
    }

    fn opens_text(&mut self, event: EventId, sealed: Sealed, cx: &mut Context<Self>) {
        let (keys, named) = (Keys(cx.host()), in_thing(&self.thing(event), WORDS));
        let text = sealed.clone();
        let opens = async move { keys.decrypt(&named, text).await };
        let work = cx.hear(opens, move |view, opened, cx| match opened {
            Err(Error::NoKey) => view.waits_for_the_key(event, cx),
            Err(why) => view.text_is(event, Text::Shut(why), cx),
            Ok(words) => {
                let words = decode(&words).map(Text::Read);
                view.text_is(event, words.unwrap_or(Text::Shut(Error::Damaged)), cx);
            }
        });
        let opening = Opening {
            sealed,
            text: Text::Coming,
            _work: Some(work),
        };
        self.private.texts.insert(event, opening);
    }

    fn text_is(&mut self, event: EventId, text: Text, cx: &mut Context<Self>) {
        if let Some(opening) = self.private.texts.get_mut(&event) {
            opening.text = text;
        }
        self.asks_of_links(cx);
        cx.notify();
    }

    fn waits_for_the_key(&mut self, event: EventId, cx: &mut Context<Self>) {
        let (keys, thing) = (Keys(cx.host()), self.thing(event));
        let Some(opening) = self.private.texts.get_mut(&event) else {
            return;
        };
        let version = opening.sealed.version;
        let comes = async move { keys.wait_to_open(&thing, version).await };
        opening.text = Text::Waits;
        opening._work = Some(cx.hear(comes, move |view, came, cx| {
            let sealed = view.private.texts.get(&event);
            let sealed = sealed.map(|opening| opening.sealed.clone());
            match (came, sealed) {
                (Ok(()), Some(sealed)) => view.opens_text(event, sealed, cx),
                (Err(why), _) => view.text_is(event, Text::Shut(why), cx),
                (Ok(()), None) => {}
            }
        }));
        cx.notify();
    }

    /// Goes on with what was written on this device and doesn't stand yet.
    pub(crate) fn reads_drafts(&mut self, cx: &mut Context<Self>) {
        let kept = cx.store().get::<Vec<Draft>>(DRAFTS);
        cx.hear(kept, |view, kept, cx| {
            let kept = kept.unwrap_or_else(|refused| {
                cx.log_refused("what was written here", &refused);
                None
            });
            for draft in kept.unwrap_or_default() {
                if view.private.draft(draft.event).is_none() {
                    let event = draft.event;
                    view.private.drafts.push(draft);
                    view.sends_the_draft(event, cx);
                }
            }
            cx.notify();
        })
        .detach();
    }

    /// Keeps what was written for an event over the words it had, and sends it.
    pub(crate) fn writes(
        &mut self,
        event: EventId,
        over: u32,
        words: Words,
        cx: &mut Context<Self>,
    ) {
        self.private.drafts.retain(|draft| draft.event != event);
        self.private.drafts.push(Draft {
            event,
            over,
            words,
            stopped: None,
        });
        cx.store().set(DRAFTS, &self.private.drafts);
        self.sends_the_draft(event, cx);
        self.asks_of_links(cx);
        cx.notify();
    }

    fn sends_the_draft(&mut self, event: EventId, cx: &mut Context<Self>) {
        let Some(draft) = self.private.draft(event).cloned() else {
            return;
        };
        let sent = sent(cx.host(), self.runs_as.clone(), self.thing(event), draft);
        let out = cx.hear(sent, move |view, ended, cx| {
            view.the_draft_ended(event, ended, cx);
        });
        self.private.out.insert(event, out);
    }

    fn the_draft_ended(
        &mut self,
        event: EventId,
        ended: Result<(Sealed, Ended), Error>,
        cx: &mut Context<Self>,
    ) {
        self.private.out.remove(&event);
        let drafts = &mut self.private.drafts;
        let Some(at) = drafts.iter().position(|draft| draft.event == event) else {
            return;
        };
        match ended {
            Ok((sealed, Ended::Applied(_))) => {
                let words = drafts.remove(at).words;
                let opening = Opening {
                    sealed,
                    text: Text::Read(words),
                    _work: None,
                };
                self.private.texts.insert(event, opening);
                cx.store().set(DRAFTS, &self.private.drafts);
            }
            Ok((_, ended)) if ended.is_stale() => drafts[at].stopped = Some(Stopped::Behind),
            Ok((_, ended)) => {
                let why = design::ended(&ended).unwrap_or_default();
                drafts[at].stopped = Some(Stopped::Refused(why));
            }
            Err(why) => drafts[at].stopped = Some(Stopped::Refused(shut(&why))),
        }
        self.asks_of_links(cx);
        cx.notify();
    }

    /// Sends what was written here once more, over the words that stand now.
    pub(crate) fn puts_the_draft_in(&mut self, cx: &mut Context<Self>) {
        let Some(event) = self.open.whole().map(|whole| &whole.event) else {
            return;
        };
        let (event, over) = (event.event, event.revision);
        if let Some(words) = self.private.draft(event).map(|draft| draft.words.clone()) {
            self.writes(event, over, words, cx);
        }
    }

    pub(crate) fn drops_the_draft(&mut self, cx: &mut Context<Self>) {
        let Some(event) = self.open.whole().map(|whole| whole.shown.event) else {
            return;
        };
        self.private.out.remove(&event);
        self.private.drafts.retain(|draft| draft.event != event);
        cx.store().set(DRAFTS, &self.private.drafts);
        self.asks_of_links(cx);
        cx.notify();
    }
}
