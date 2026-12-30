//! The validators' vote on one computer, for a reader whose seated key votes for a validator
//! (valset's `Voices`): what may be voted about the member picked, how many already voted so, and
//! the press. A storage's votes (`storages.rs`)
//! are cast here too; what else the whole network agrees on is voted in Network settings, which
//! valset carries.
//! A press the reader's uncast voices would carry to the quorum, or that leaves the network few
//! validators, waits for a yes first ([`Voting::confirming`]).
//! A promotion with its votes in waits for the computer's own word, and can be taken back until it
//! comes. What the computer said of itself is valset's `Seating`, read for the member shown ([`Seat`]).
use abi::hex;
use valset_contract::{Candidates, Contract as Valset, Motion, Op, Seating, Voted};
use view::Ended;
use view::prelude::*;
use vote_view::{Undone, Waits};

use crate::Nodes;
use crate::computers::Owned;
use crate::queries::{self, Motions, Node};

/// What valset tells of the member shown, before a vote that would seat it.
#[derive(Default)]
pub(crate) struct Seat {
    of: Option<Vec<u8>>,
    reading: Reread<Option<Seating>>,
}

#[derive(Default)]
pub(crate) struct Voting {
    pub(crate) signer: Option<Vec<u8>>,
    /// The validators the reader's key votes for, none until it is known.
    voices: Option<Vec<Vec<u8>>>,
    pub(crate) hearing: Option<Task<()>>,
    pub(crate) motions: Reread<Motions>,
    pub(crate) candidates: Reread<Option<Candidates>>,
    pub(crate) seat: Seat,
    pub(crate) confirming: Vec<Asked>,
    // the motions that waited as the press was made
    pub(crate) waits: Waits,
    casting: Option<Task<()>>,
    pub(crate) outcome: Option<Result<String, String>>,
    pub(crate) pressed_on: Option<Vec<u8>>,
    pub(crate) asked_by: SharedString,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Promote,
    Demote,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    pub(crate) motion: Motion,
    pub(crate) words: String,
}

impl Act {
    pub(crate) fn on(node: &Node) -> &'static [Self] {
        match node.validator {
            true => &[Self::Demote, Self::Remove],
            false => &[Self::Promote],
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Promote => "nodes-promote",
            Self::Demote => "nodes-demote",
            Self::Remove => "nodes-remove",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Promote => say!(promote),
            Self::Demote => say!(demote),
            Self::Remove => say!(remove),
        }
    }

    pub(crate) fn asked(self, node: &Node) -> Asked {
        let key = node.key.clone();
        let named = design::short_hex(&hex(&key));
        let (motion, words) = match self {
            Self::Promote => (
                Motion::Promote { key },
                say!(promote_named_to_validator, named),
            ),
            Self::Demote => (
                Motion::Demote { key },
                say!(demote_named_to_resident, named),
            ),
            Self::Remove => (
                hosting_view::motion(&halo_contract::Op::TakeOut { node: key }),
                say!(remove_named_from_network, named),
            ),
        };
        Asked { motion, words }
    }
}

impl Voting {
    pub(crate) fn votes(&self) -> bool {
        !self.voices().is_empty()
    }

    /// Whether it is still being read whom the reader's key votes for.
    pub(crate) fn is_unheard(&self) -> bool {
        self.signer.is_some() & self.voices.is_none()
    }

    fn voices(&self) -> &[Vec<u8>] {
        self.voices.as_deref().unwrap_or_default()
    }

    pub(crate) fn sends(&self) -> bool {
        self.casting.is_some()
    }

    pub(crate) fn pressable(&self) -> bool {
        self.casting.is_none() && self.motions.ready().is_some()
    }

    /// The motions the reader is shown waiting, which a press now votes beside.
    pub(crate) fn shown(&self) -> Waits {
        let motions = self.motions.ready();
        motions.map_or_else(Waits::default, |motions| motions.waits.clone())
    }

    /// What valset tells of `node`, none until it answered.
    pub(crate) fn seating(&self, node: &Node) -> Option<&Seating> {
        let is_shown = self.seat.of.as_ref() == Some(&node.key);
        let told = self.seat.reading.ready().filter(|_| is_shown)?;
        told.as_ref()
    }

    /// The motion that seats `node` where the votes for it are in, so its computer alone is waited for.
    pub(crate) fn waits_for(&self, node: &Node) -> Option<Motion> {
        let motion = Act::Promote.asked(node).motion;
        let motions = self.motions.ready().filter(|_| !node.validator)?;
        motions.has_its_votes(&motion).then_some(motion)
    }

    pub(crate) fn is_still_weighed(&self, node: &Node) -> bool {
        let is_weighed = match &*self.candidates {
            Loadable::Idle | Loadable::Loading(_) => false,
            Loadable::Ready(Some(stands)) | Loadable::Reloading(Some(stands), _) => {
                let votes_unread = matches!(&*self.motions, Loadable::Idle | Loadable::Loading(_));
                !(stands.need_no_vote() && votes_unread)
            }
            _ => true,
        };
        !(is_weighed || node.validator)
    }

    pub(crate) fn needs_no_vote(&self, node: &Node) -> Option<&Candidates> {
        let stands = self.candidates.ready()?.as_ref()?;
        let motions = self.motions.ready().filter(|_| !node.validator)?;
        let has_a_vote = !motions.voters(&Act::Promote.asked(node).motion).is_empty();
        (stands.need_no_vote() && !has_a_vote).then_some(stands)
    }

    pub(crate) fn suggests(&self) -> Option<&Candidates> {
        let stands = self.candidates.ready()?.as_ref()?;
        (self.votes() && stands.could_grow()).then_some(stands)
    }

    pub(crate) fn voted_for(&self, motion: &Motion) -> bool {
        let voters = self.motions.ready().map(|motions| motions.voters(motion));
        let mut voices = self.voices().iter();
        voices.any(|voice| voters.is_some_and(|voters| voters.contains(voice)))
    }

    /// Whether a press now brings the last vote it needs.
    pub(crate) fn completes(&self, motion: &Motion) -> bool {
        let Some(motions) = self.motions.ready() else {
            return true;
        };
        let voters = motions.voters(motion);
        let voices = self.voices().iter();
        let uncast = voices.filter(|voice| !voters.contains(voice)).count();
        (voters.len() + uncast) as u64 >= motions.needed
    }
}

impl Nodes {
    pub(crate) fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let chain = Some(session.chain_id).filter(|chain| !chain.is_empty());
        if self.chain != chain {
            self.chain = chain;
            self.network_changed(cx);
        }
        let signer = design::unhex(&session.signer).filter(|key| !key.is_empty());
        let is_another_reader = self.storages.reader != session.account;
        let signs_with_another = self.voting.signer != signer;
        if is_another_reader {
            self.storages.reader = session.account;
            cx.host().ask_refused_anew();
            self.taking = None;
            self.owned = Owned::default();
        }
        if signs_with_another {
            self.voting.voices = None;
            self.voting.confirming.clear();
            self.voting.signer = signer;
            self.read_voices(cx);
        }
        if is_another_reader {
            self.read_asking(cx);
        }
        if is_another_reader | signs_with_another {
            self.read_computers(cx);
            cx.notify();
        }
        self.opens_as_led(cx);
    }

    pub(crate) fn read_voices(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.voting.signer.clone() else {
            self.voting.hearing = None;
            return;
        };
        let voices =
            move |_: &mut Nodes, reading: &Reading| queries::voices(reading.host(), key.clone());
        let hearing = cx.keep(voices, |view, answer, cx| {
            match answer {
                Ok(voices) => {
                    view.voting.voices = Some(voices);
                    view.read_motions(cx);
                    view.read_candidates(cx);
                    view.show_seat(cx);
                }
                Err(refusal) => {
                    view.voting.voices.get_or_insert_default();
                    cx.log_refused("whom this key votes for", &refusal);
                }
            }
            cx.notify();
        });
        self.voting.hearing = Some(hearing);
    }

    pub(crate) fn read_motions(&mut self, cx: &mut Context<Self>) {
        if !self.voting.votes() {
            return;
        }
        cx.reread(
            self,
            |view| &mut view.voting.motions,
            |_, reading| queries::motions(reading.host()),
            Self::read_motions,
        );
    }

    /// Whether the votes on a member, and whose they are, are still being read.
    pub(crate) fn reads_the_votes_on(&self, node: &Node) -> bool {
        let voting = &self.voting;
        let is_weighed = voting.votes() & voting.is_still_weighed(node);
        voting.is_unheard() | is_weighed | self.reads_whose_it_is(node)
    }

    fn read_candidates(&mut self, cx: &mut Context<Self>) {
        if !self.voting.votes() {
            return;
        }
        cx.reread(
            self,
            |view| &mut view.voting.candidates,
            |_, reading| queries::candidates(reading.host()),
            Self::read_candidates,
        );
    }

    /// Reads how the member shown stands for a seat, for a reader who votes.
    pub(crate) fn show_seat(&mut self, cx: &mut Context<Self>) {
        let shown = self.member_shown(cx).filter(|_| self.voting.votes());
        if shown != self.voting.seat.of {
            self.voting.seat = Seat {
                of: shown,
                ..Seat::default()
            };
            self.read_seat(cx);
        }
    }

    fn read_seat(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.voting.seat.of.clone() else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.voting.seat.reading,
            move |_, reading| queries::seating(reading.host(), key),
            Self::read_seat,
        );
    }

    pub(crate) fn stops_after(&self, motion: &Motion) -> Option<String> {
        let nodes = self.nodes.ready()?.iter();
        let validators = nodes.filter(|node| node.validator);
        let validators: Vec<Vec<u8>> = validators.map(|node| node.key.clone()).collect();
        valset_contract::stops_after(&validators, motion).map(vote_view::ui::stops_with)
    }

    pub(crate) fn press_asked(&mut self, asked: Vec<Asked>, cx: &mut Context<Self>) {
        if !self.voting.pressable() {
            return;
        }
        self.voting.waits = self.voting.shown();
        let asks_first = |asked: &Asked| {
            self.voting.completes(&asked.motion) || self.stops_after(&asked.motion).is_some()
        };
        match asked.iter().any(asks_first) {
            true => self.voting.confirming = asked,
            false => self.vote(asked, cx),
        }
        cx.notify();
    }

    pub(crate) fn keys_to_the_question(
        &mut self,
        asked_by: impl Into<SharedString>,
        window: &mut Window,
    ) {
        if self.voting.confirming.is_empty() {
            return;
        }
        self.voting.asked_by = asked_by.into();
        window.focus("nodes-confirm-no");
    }

    pub(crate) fn confirm(&mut self, cx: &mut Context<Self>) {
        let asked = std::mem::take(&mut self.voting.confirming);
        self.vote(asked, cx);
        cx.notify();
    }

    pub(crate) fn hold(&mut self, cx: &mut Context<Self>) {
        self.voting.confirming.clear();
        cx.notify();
    }

    pub(crate) fn vote(&mut self, asked: Vec<Asked>, cx: &mut Context<Self>) {
        let waits = self.voting.waits.clone();
        let votes = asked.into_iter().map(|asked| waits.vote(asked.motion));
        self.send(votes.collect(), cx);
    }

    pub(crate) fn take_back(&mut self, motion: Motion, cx: &mut Context<Self>) {
        if self.voting.pressable() {
            self.send(vec![Op::Unvote(motion)], cx);
            cx.notify();
        }
    }

    fn send(&mut self, votes: Vec<Op>, cx: &mut Context<Self>) {
        self.voting.outcome = None;
        self.voting.pressed_on = self.open();
        let host = cx.host();
        let outcome = async move {
            let mut last = Ok(String::new());
            for vote in votes {
                last = cast(&host, vote).await;
                if last.is_err() {
                    break;
                }
            }
            Ok(last)
        };
        let casting = cx.land(outcome, |view, answer, cx| {
            let said = answer.unwrap_or_else(|error| Err(design::sentence(&error).into()));
            if said.is_err() {
                return view.tells(said, cx);
            }
            cx.haptic(Haptic::Done);
            let shown = cx.once_read_anew(|view, cx| view.tells(said, cx));
            view.voting.casting = Some(shown);
        });
        self.voting.casting = Some(casting);
    }

    /// What the votes came to, once the page shows what they did or nothing came of them.
    fn tells(&mut self, said: Result<String, Undone>, cx: &mut Context<Self>) {
        self.voting.casting = None;
        let closed = self.voting.pressed_on.is_some() && self.voting.pressed_on != self.open();
        let is_told = match &said {
            Ok(_) => !closed,
            Err(undone) => !undone.is_declined,
        };
        self.voting.outcome = is_told.then_some(said.map_err(|undone| undone.why));
        cx.notify();
    }

    pub(crate) fn dismiss_outcome(&mut self, cx: &mut Context<Self>) {
        self.voting.outcome = None;
        cx.notify();
    }
}

pub(crate) async fn cast(host: &Host, vote: Op) -> Result<String, Undone> {
    let is_for_a_role = vote_view::is_role_vote(valset_contract::PROGRAM, &abi::encode(&vote));
    let answer = host.ask::<Submit<Valset>>(vote.clone()).await;
    match is_for_a_role {
        true => {
            let vote = vote_view::submitted(host, vote, answer).await;
            vote.map(|vote| vote.message())
        }
        false => said(&vote, host.ended(valset_contract::PROGRAM, answer).await),
    }
}

pub(crate) fn said(vote: &Op, ended: Ended) -> Result<String, Undone> {
    if let Some(undone) = Undone::at_the_end(&ended) {
        return Err(undone);
    }
    let voted = match ended {
        Ended::Applied(output) => abi::decode::<Voted>(&output).ok(),
        _ => None,
    };
    Ok(match (vote, voted) {
        (Op::Unvote(_), _) => say!(your_vote_is_taken_back).to_owned(),
        (_, Some(Voted::Enacted)) => say!(enacted).to_owned(),
        (_, Some(Voted::Counted { votes, needed })) if votes >= needed => {
            say!(votes_are_in).to_owned()
        }
        (_, Some(Voted::Counted { votes, needed })) => {
            say!(vote_counted_votes_of_needed, votes, needed)
        }
        (_, None) => say!(voted).to_owned(),
    })
}
