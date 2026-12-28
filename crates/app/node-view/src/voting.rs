//! The validators' vote on one computer, for a reader whose seated key votes for a validator
//! (valset's `Voices`): what may be voted about the member picked, how many already voted so, and
//! the press. A storage's votes (`storages.rs`)
//! are cast here too; what else the whole network agrees on is voted in Network settings, which
//! valset carries.
//! A press the reader's uncast voices would carry to the quorum enacts, so it waits for a yes first
//! ([`Voting::confirming`]).
use abi::hex;
use valset_contract::{Contract as Valset, Motion, Op, Voted};
use view::Ended;
use view::prelude::*;
use vote_view::Waits;

use crate::Nodes;
use crate::computers::Owned;
use crate::queries::{self, Motions, Node};

#[derive(Default)]
pub(crate) struct Voting {
    pub(crate) signer: Option<Vec<u8>>,
    pub(crate) voices: Vec<Vec<u8>>,
    pub(crate) hearing: Option<Task<()>>,
    pub(crate) motions: Reread<Motions>,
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
        !self.voices.is_empty()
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

    pub(crate) fn enacts(&self, motion: &Motion) -> bool {
        let Some(motions) = self.motions.ready() else {
            return true;
        };
        let voters = motions.voters(motion);
        let uncast = self.voices.iter().filter(|v| !voters.contains(v)).count();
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
        if self.storages.reader != session.account {
            self.storages.reader = session.account;
            self.taking = None;
            self.owned = Owned::default();
            self.read_computers(cx);
            cx.notify();
        }
        let signer = design::unhex(&session.signer).filter(|key| !key.is_empty());
        if signer != self.voting.signer {
            self.voting.voices.clear();
            self.voting.confirming.clear();
            self.voting.signer = signer;
            self.read_voices(cx);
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
                    view.voting.voices = voices;
                    view.read_motions(cx);
                }
                Err(refusal) => cx.log_refused("whom this key votes for", &refusal),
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

    pub(crate) fn press_asked(&mut self, asked: Vec<Asked>, cx: &mut Context<Self>) {
        if !self.voting.pressable() {
            return;
        }
        self.voting.waits = self.voting.shown();
        let enacts = |asked: &Asked| self.voting.enacts(&asked.motion);
        match asked.iter().any(enacts) {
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
        self.voting.outcome = None;
        self.voting.pressed_on = self.open();
        let waits = self.voting.waits.clone();
        let host = cx.host();
        let outcome = async move {
            let mut last = Ok(String::new());
            for Asked { motion, .. } in asked {
                last = cast(&host, waits.vote(motion)).await;
                if last.is_err() {
                    break;
                }
            }
            Ok(last)
        };
        let casting = cx.land(outcome, |view, answer, cx| {
            view.voting.casting = None;
            let said = answer.unwrap_or_else(|error| Err(design::sentence(&error)));
            if said.is_ok() {
                cx.haptic(Haptic::Done);
            }
            let closed = view.voting.pressed_on.is_some() && view.voting.pressed_on != view.open();
            view.voting.outcome = (said.is_err() || !closed).then_some(said);
            cx.notify();
        });
        self.voting.casting = Some(casting);
    }

    pub(crate) fn dismiss_outcome(&mut self, cx: &mut Context<Self>) {
        self.voting.outcome = None;
        cx.notify();
    }
}

pub(crate) async fn cast(host: &Host, vote: Op) -> Result<String, String> {
    let is_for_a_role = vote_view::is_role_vote(valset_contract::PROGRAM, &abi::encode(&vote));
    let answer = host.ask::<Submit<Valset>>(vote.clone()).await;
    match is_for_a_role {
        true => {
            let vote = vote_view::submitted(host, vote, answer).await;
            vote.map(|vote| vote.message()).map_err(|undone| undone.why)
        }
        false => said(host.ended(valset_contract::PROGRAM, answer).await),
    }
}

pub(crate) fn said(ended: Ended) -> Result<String, String> {
    if let Some(why) = design::ended(&ended) {
        return Err(why);
    }
    let voted = match ended {
        Ended::Applied(output) => abi::decode::<Voted>(&output).ok(),
        _ => None,
    };
    Ok(match voted {
        Some(Voted::Enacted) => say!(enacted).to_owned(),
        Some(Voted::Counted { votes, needed }) => say!(vote_counted_votes_of_needed, votes, needed),
        None => say!(voted).to_owned(),
    })
}
