//! How the talk shown is encrypted: whom its next words go to and whether that agent answers what is, the
//! conversation in the frame told of it and answered what it asks (its words opened, the key of an answer
//! being written, and each message encrypted on its way out), and what the reader presses there: who can
//! read it, asking the agent again, clearing its notes.
use conversations_sealed::talk as agent_talk;
use std::collections::{BTreeMap, BTreeSet};

use conversation::frame::{self, FilesHere, Given, POST, PostAsk, Posted, SEALED_OPEN, SealedOpen};
use conversations_sealed::frame::{HEARD_KEY, HeardKey, NEXT_POST, NextPost, NextPostAsk};
use conversations_sealed::talk::{Encrypted, Message, NextKey, Sent, Waits, With};
use conversations_sealed::talk::{
    keys::{TalkAnswers, Talks},
    on_device::Talk,
};
use encryption_role::device::Keys;
use messaging_trait::Resource;
use quickchat_contract::{Contract, Op, QuickchatId};
use sealed_talk_trait::NotAnswered;
use sealed_talk_trait::act::{AskAgain, ClearNotes};
use sealed_words::feed::Key;
use view::methods::{FrameAnswer, FrameAnswering, OverAll};
use view::prelude::*;
use view::{Ended, FrameAsked};

use crate::Quickchats;
use crate::going::Goes;

view::export_answers!(TalkAnswers<OfQuickchat>);

/// Quickchats, as the code of other programs asks for what is encrypted in them.
pub(crate) struct OfQuickchat;

impl Talks for OfQuickchat {
    const PROGRAM: &'static str = quickchat_contract::PROGRAM;

    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    fn conversation_with_agent(agent: String) -> String {
        say!(conversation_with_agent, agent)
    }

    async fn agent_in(host: &Host, place: &Resource, person: u64) -> Result<Option<u64>, Error> {
        if place.kind != quickchat_contract::QUICKCHAT {
            return Ok(None);
        }
        let Ok(quickchat) = place.id.parse() else {
            return Ok(None);
        };
        let asked = quickchat_contract::ask::Quickchat { quickchat };
        let row = host.query(asked).await?;
        let row = row.filter(|row| person == row.opener);
        Ok(row.map(|row| row.agent))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Press {
    AskAgain,
    ClearNotes,
}

#[derive(Default)]
pub(crate) struct Seal {
    of: Option<Goes>,
    stands: Reread<Option<Talk>>,
    keys: Waits,
    /// The last way the conversation was told to send. A change has it ask again, as a key's
    /// arrival has it ask for the words again.
    told: Option<NextPost>,
    moved: u64,
    /// Leaving the talk needn't stop a send. Leaving the account does.
    sending: BTreeMap<u64, Posting>,
    shows_readers: bool,
    pressed: BTreeMap<Press, Task<()>>,
}

struct Posting {
    _pending: Task<()>,
    waiting: Option<Resource>,
}

impl Seal {
    fn next_post(&self) -> NextPost {
        match self.stands.ready() {
            Some(Some(talk)) => NextPost::ToAnAgent {
                agent: talk.stands.agent,
            },
            Some(None) => NextPost::AsItStands,
            None => NextPost::Unread,
        }
    }

    fn talk(&self) -> Option<&Talk> {
        self.stands.ready()?.as_ref()
    }
}

/// What a line about the talk offers beside its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Offers {
    Nothing,
    ToAskAgain,
    WhoReads,
}

impl Quickchats {
    fn resource_of(&self, quickchat: QuickchatId) -> Resource {
        quickchat_contract::resource(&self.runs_as, quickchat)
    }

    fn words_go_to(&self) -> Option<Goes> {
        if matches!(self.over_all, Some(OverAll::Here { .. })) {
            return Some(Goes {
                id: self.circle.talk_in_front()?,
                agent: self.agent_in_front()?,
            });
        }
        self.shown().map(|shown| Goes {
            id: shown.id,
            agent: shown.agent,
        })
    }

    pub(crate) fn follow_the_seal(&mut self, cx: &mut Context<Self>) {
        let of = self.words_go_to();
        if self.seal.of != of {
            self.seal = Seal {
                of,
                moved: self.seal.moved,
                sending: std::mem::take(&mut self.seal.sending),
                ..Seal::default()
            };
            self.read_the_seal(cx);
        }
        let next = self.seal.next_post();
        if self.seal.told.replace(next) != Some(next) {
            self.seal.moved += 1;
        }
    }

    fn read_the_seal(&mut self, cx: &mut Context<Self>) {
        let Some(Goes { id, agent }) = self.seal.of else {
            return;
        };
        let with = With {
            at: self.resource_of(id),
            agent,
        };
        cx.reread_then(
            self,
            |view| &mut view.seal.stands,
            |_, reading| {
                let host = reading.host();
                async move { agent_talk::on_device::read(&host, &with).await }
            },
            Self::read_the_seal,
            move |view, cx| {
                if let Some(Some(talk)) = view.seal.stands.ready() {
                    let at = view.resource_of(id);
                    Self::wait_to_open(&mut view.seal.keys, &at, &talk.stands.missing, cx);
                }
                cx.notify();
            },
        );
    }

    fn wait_to_open(
        keys: &mut Waits,
        at: &Resource,
        lacked: &BTreeSet<u32>,
        cx: &mut Context<Self>,
    ) {
        let again = |view: &mut Self, cx: &mut Context<Self>| {
            view.seal.moved += 1;
            view.read_the_seal(cx);
            cx.notify();
        };
        keys.wait(at, lacked, |view| &mut view.seal.keys, again, cx);
    }

    /// A sealed talk has a lock even before its first word. An older one gets it with its first sealed word.
    pub(crate) fn is_locked(&self) -> bool {
        self.seal
            .talk()
            .is_some_and(|talk| !talk.begins_with_the_next_message())
    }

    pub(crate) fn is_pressed(&self, press: Press) -> bool {
        self.seal.pressed.contains_key(&press)
    }

    /// Who can read the talk, where the reader asked for that in place of its words.
    pub(crate) fn readers_shown(&self) -> Option<&Talk> {
        self.seal.talk().filter(|_| self.seal.shows_readers)
    }

    pub(crate) fn toggle_the_readers(&mut self, cx: &mut Context<Self>) {
        self.seal.shows_readers = !self.seal.shows_readers;
        if self.is_the_circle() {
            match self.seal.shows_readers {
                true => self.circle.keeps_the_keys_from_the_talk(),
                false => self.circle.takes_up_the_keys(),
            }
        }
        cx.notify();
    }

    /// No name while the first encrypted message is still to come: only a public name could stand then.
    pub(crate) fn seals_a_name(&self) -> Option<bool> {
        let shown = self.shown()?;
        let talk = self.seal.stands.ready()?;
        if let Some(talk) = talk {
            return talk.stands.since.map(|_| true);
        }
        let was_sealed = self.rename.as_ref().is_some_and(|rename| rename.sealed);
        Some(was_sealed || shown.sealed)
    }

    /// What must be said over the talk shown even where room is short: that it is open, or what is in the
    /// way of its encryption. Nothing until it is read which, and nothing leaves before then.
    pub(crate) fn seal_warns(&self) -> Option<(String, Offers)> {
        use crate::readers::words;
        let Goes { id, agent } = self.seal.of?;
        let Some(talk) = self.seal.stands.ready()? else {
            let agent = self.agent_named(agent)?;
            return Some((words::not_encrypted(&agent), Offers::Nothing));
        };
        let at = self.resource_of(id);
        if talk.stands.stopped.is_none() && self.seal.keys.lacks(&at) {
            return Some((words::KEY_NOT_HERE.to_owned(), Offers::Nothing));
        }
        if self
            .seal
            .sending
            .values()
            .any(|post| post.waiting.as_ref() == Some(&at))
        {
            return Some((words::KEY_NOT_MADE.to_owned(), Offers::Nothing));
        }
        let why = talk.stands.stopped.as_ref()?;
        let offers = match why {
            NotAnswered::Failed(_) => Offers::ToAskAgain,
            _ => Offers::Nothing,
        };
        let agent = self.agent_named(talk.stands.agent)?;
        Some((words::has_no_answer(&agent, why), offers))
    }

    /// What a page says of the talk over its words, which has room for it.
    pub(crate) fn seal_says(&self) -> Option<(String, Offers)> {
        use crate::readers::words;
        self.seal_warns().or_else(|| {
            let begins = self.seal.talk()?.begins_with_the_next_message();
            Some(match begins {
                true => (words::NEXT_IS_SEALED.to_owned(), Offers::Nothing),
                false => (words::SEALED.to_owned(), Offers::WhoReads),
            })
        })
    }

    /// A frame asks even when the answer changed to AsItStands, or it would go on using its last one.
    pub(crate) fn given_sealed(&self, given: Given) -> Given {
        Given {
            posts: true,
            seal: self.seal.moved,
            files: FilesHere::Sent,
            ..given
        }
    }

    pub(crate) fn frame_asked(&mut self, asked: &FrameAsked, cx: &mut Context<Self>) {
        let Some(ask) = asked.ask else {
            return;
        };
        let body = &asked.body;
        let here = |place: &Resource| {
            self.seal
                .of
                .is_some_and(|of| self.resource_of(of.id) == *place)
        };
        let is_read = match asked.kind.as_str() {
            SEALED_OPEN => frame::decode::<SealedOpen>(body)
                .filter(|open| here(&open.at.resource))
                .map(|open| self.open_the_words(ask, open, cx)),
            NEXT_POST => frame::decode::<NextPostAsk>(body).map(|request| {
                let next = match here(&request.place) {
                    true => self.seal.next_post(),
                    false => NextPost::Unread,
                };
                answer(ask, frame::encode(&next), cx);
            }),
            HEARD_KEY => frame::decode::<HeardKey>(body)
                .filter(|heard| here(&heard.at.resource))
                .map(|heard| self.open_its_key(ask, heard, cx)),
            POST => frame::decode::<PostAsk>(body).map(|post| self.post(ask, post, cx)),
            _ => None,
        };
        if is_read.is_none() {
            answer(ask, Vec::new(), cx);
        }
    }

    fn open_the_words(&mut self, ask: u64, open: SealedOpen, cx: &mut Context<Self>) {
        let (host, whose) = (cx.host(), self.whose.clone());
        let SealedOpen { at, seqs } = open;
        let at = at.resource;
        let (of, wanted) = (at.clone(), seqs.clone());
        let shown = async move {
            let keys = Keys(host.clone());
            agent_talk::shown(&host, &keys, &of, &wanted).await
        };
        cx.land(shown, move |view, shown, cx| {
            let opened = match shown {
                Ok(Some((rows, lacked))) if view.whose == whose && view.runs_as == at.program => {
                    if view.seal.of.is_some_and(|of| view.resource_of(of.id) == at) {
                        Self::wait_to_open(&mut view.seal.keys, &at, &lacked, cx);
                    }
                    conversations_sealed::frame::opened(rows)
                }
                Ok(_) => conversations_sealed::frame::unopened(&seqs),
                Err(refused) => {
                    cx.log_refused("what was said in a quickchat", &refused);
                    conversations_sealed::frame::unopened(&seqs)
                }
            };
            answer(ask, frame::encode(&opened), cx);
            cx.notify();
        })
        .detach();
    }

    fn open_its_key(&self, ask: u64, heard: HeardKey, cx: &mut Context<Self>) {
        let whose = self.whose.clone();
        let program = self.runs_as.clone();
        let key = agent_talk::heard_by(Keys(cx.host()), heard);
        cx.land(key, move |view, key: Result<Key, Error>, cx| {
            if let Err(refused) = &key {
                cx.log_refused("the key of an answer being written", refused);
            }
            let key = key
                .ok()
                .filter(|_| view.whose == whose && view.runs_as == program);
            answer(ask, frame::encode(&key), cx);
        })
        .detach();
    }

    pub(crate) fn leave_reader(&mut self, cx: &mut Context<Self>) {
        for (ask, pending) in std::mem::take(&mut self.seal).sending {
            drop(pending);
            let refusal = Posted::Refused(say!(session_changed).to_owned());
            answer(ask, frame::encode(&refusal), cx);
        }
    }

    /// Posts what was written in the frame, encrypted, once this device has the key it goes under. The
    /// frame holds the words until it is answered.
    fn post(&mut self, ask: u64, post: PostAsk, cx: &mut Context<Self>) {
        let Some(sender) = self.account else {
            return answer(ask, Vec::new(), cx);
        };
        let at = post.at.resource.clone();
        let of = self.seal.of.filter(|of| self.resource_of(of.id) == at);
        let Some(Goes {
            agent,
            id: quickchat,
        }) = of
        else {
            return answer(ask, Vec::new(), cx);
        };
        let with = With {
            at: at.clone(),
            agent,
        };
        let host = cx.host();
        let pending = cx.spawn(async move |this, cx| {
            let waits = async |next: NextKey| {
                let _ = this.update(&mut cx.clone(), |view, cx| {
                    if let Some(post) = view.seal.sending.get_mut(&ask) {
                        post.waiting = Some(at.clone());
                        cx.notify();
                    }
                });
                match next.is_made {
                    true => Ok(()),
                    false => make_a_key(&host, quickchat, &at).await,
                }
            };
            let posted = posted(&host, &with, sender, post, waits).await;
            let _ = this.update(cx, |view, cx| {
                view.seal.sending.remove(&ask);
                answer(ask, frame::encode(&posted), cx);
                cx.notify();
            });
        });
        self.seal.sending.insert(
            ask,
            Posting {
                _pending: pending,
                waiting: None,
            },
        );
    }

    pub(crate) fn press(&mut self, press: Press, cx: &mut Context<Self>) {
        let Some(Goes { id: quickchat, .. }) = self.seal.of else {
            return;
        };
        self.told = None;
        let (host, resource) = (cx.host(), self.resource_of(quickchat));
        let ended = async move {
            match press {
                Press::AskAgain => host.act(AskAgain { resource }).await,
                Press::ClearNotes => host.act(ClearNotes { resource }).await,
            }
        };
        let pending = cx.hear(ended, move |view, ended: Ended, cx| {
            view.seal.pressed.remove(&press);
            match (design::ended(&ended), press) {
                (Some(why), _) => {
                    view.told = Some(why);
                    view.holds_what_they_wrote = false;
                }
                (None, Press::AskAgain) => view.results.say(crate::readers::words::ASKED_AGAIN),
                (None, Press::ClearNotes) => view.results.say(crate::readers::words::NOTES_CLEARED),
            }
            cx.notify();
        });
        self.seal.pressed.insert(press, pending);
        cx.notify();
    }
}

/// An older quickchat goes on encrypted under a key that is made for it with the next message.
async fn make_a_key(host: &Host, quickchat: QuickchatId, at: &Resource) -> Result<(), Error> {
    let sent = host
        .ask::<Submit<Contract>>(Op::MakeKey { quickchat })
        .await;
    match host.ended(quickchat_contract::PROGRAM, sent).await {
        Ended::Refused(why) | Ended::Unsent(why) => return Err(why),
        Ended::Applied(_) | Ended::Unknown | Ended::Lost => {}
    }
    match agent_talk::key_requested(host, at).await? {
        true => Ok(()),
        false => Err(Error::new(error::code::AWAY, say!(still_no_key))),
    }
}

/// The frame sends clear posts itself. Even the first encrypted post in an older talk must stay encrypted.
async fn posted(
    host: &Host,
    with: &With,
    sender: u64,
    post: PostAsk,
    waits: impl AsyncFn(NextKey) -> Result<(), Error>,
) -> Posted {
    let message_id = post.message_id.clone();
    let message = Message {
        sender,
        message_id: post.message_id,
        blocks: post.blocks,
        files: post.files.0,
    };
    let lands = async |encrypted: Encrypted| agent_talk::post(host, encrypted).await;
    let keys = Keys(host.clone());
    let sent = agent_talk::send_when_it_can(host, &keys, with, message, lands, waits).await;
    let (why, may_be_there) = match sent {
        Sent::Landed => return Posted::Taken,
        Sent::InTheClear(_) => return Posted::Yours,
        Sent::Held(_) => return Posted::Refused(say!(still_no_key).to_owned()),
        Sent::Unknown(why) => (why, true),
        Sent::Refused(why) => {
            let is_taken = why.code == error::code::ALREADY_EXISTS;
            (why, is_taken)
        }
    };
    let found = match may_be_there {
        true => question_view::put(host, message_id).await.ok().flatten(),
        false => None,
    };
    match found.is_some_and(|found| found.at == with.at) {
        true => Posted::Taken,
        false => Posted::Refused(design::sentence(&why)),
    }
}

fn answer(ask: u64, body: Vec<u8>, cx: &mut Context<Quickchats>) {
    let answered = cx.host().ask::<FrameAnswer>(FrameAnswering { ask, body });
    cx.spawn(async move |_, _| {
        let _ = answered.await;
    })
    .detach();
}
