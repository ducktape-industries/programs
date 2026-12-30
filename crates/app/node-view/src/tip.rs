//! What the connected node says of itself and of every member's newest vote, read again at each head.
//! Votes the node does not tell this reader are no refusal but `None`.
//! `silent` is why no head comes; what a head moves here is heard by whoever reads it.
use node_wire::{Network, tells};
use serde::{Deserialize, Serialize};
use view::host;
use view::prelude::*;

use crate::queries::Node;
use crate::row::{self, Row};
use crate::{Unheard, is_answered, log_refused};

type Served<T> = Option<T>;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Votes(#[serde(with = "view::borsh_bytes")] Network);

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Tip {
    pub(crate) status: Reread<NodeStatus>,
    votes: Reread<Served<Votes>>,
    #[serde(skip)]
    pub(crate) silent: Option<Error>,
}

fn shown<T: Clone>(slot: &Reread<T>) -> (Option<T>, Option<Error>) {
    (slot.ready().cloned(), slot.failed().cloned())
}

impl Tip {
    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        self.read_status(cx);
        self.read_votes(cx);
    }

    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        self.status = Reread::default();
        self.silent = None;
        self.read(cx);
        cx.notify();
    }

    pub(crate) fn hears(&mut self, silent: Option<Error>, cx: &mut Context<Self>) {
        if self.silent != silent {
            self.silent = silent;
            cx.notify();
        }
    }

    fn read_status(&mut self, cx: &mut Context<Self>) {
        let host = cx.host().at_heads();
        cx.reread_showing(
            self,
            |tip| &mut tip.status,
            |tip| shown(&tip.status),
            move |tip, _| status(host, tip.status.ready().is_some()),
            Self::read_status,
        );
    }

    fn read_votes(&mut self, cx: &mut Context<Self>) {
        let host = cx.host().at_heads();
        cx.reread_showing(
            self,
            |tip| &mut tip.votes,
            |tip| shown(&tip.votes),
            move |tip, _| votes(host, tip.unserved()),
            Self::read_votes,
        );
    }

    pub(crate) fn is_answered(&self) -> bool {
        is_answered(&self.status) & is_answered(&self.votes)
    }

    pub(crate) fn answering(&self) -> bool {
        self.status.ready().is_some() && self.silent.is_none()
    }

    pub(crate) fn this(&self) -> Option<&[u8]> {
        self.status.ready().map(|status| status.identity.as_slice())
    }

    pub(crate) fn is_this(&self, key: &[u8]) -> bool {
        self.this() == Some(key)
    }

    pub(crate) fn heard(&self) -> Option<&Network> {
        let this = self.this()?;
        let Votes(network) = self.votes.ready()?.as_ref()?;
        let votes = network
            .members
            .iter()
            .any(|peer| peer.key == this && peer.signed.is_some());
        votes.then_some(network)
    }

    pub(crate) fn unheard(&self) -> Option<Unheard> {
        if self.unserved() {
            return Some(Unheard::NoNetwork);
        }
        let is_read = self.this().is_some() & self.votes.ready().is_some();
        let not_voting = is_read & self.heard().is_none();
        not_voting.then_some(Unheard::NotVoting)
    }

    pub(crate) fn cells(&self, node: &Node) -> Row {
        self.heard()
            .map_or(row::BLANK, |network| row::synced(node, network))
    }

    fn unserved(&self) -> bool {
        matches!(self.votes.ready(), Some(None))
    }
}

async fn status(host: Host, is_shown: bool) -> Result<NodeStatus, Error> {
    let answer = host.ask::<ChainStatus>(()).await;
    if let Some(refusal) = answer.as_ref().err().filter(|_| is_shown) {
        log_refused(&host, "the node's status", refusal);
    }
    answer
}

async fn votes(host: Host, is_known_unserved: bool) -> Result<Served<Votes>, Error> {
    let refusal = match host.ask::<Tells<tells::Network>>(()).await {
        Ok(network) => return Ok(Some(Votes(network))),
        Err(refusal) => refusal,
    };
    let is_unserved = host::stands(&refusal);
    if !(is_unserved && is_known_unserved) {
        log_refused(&host, "the validators' votes", &refusal);
    }
    match is_unserved {
        true => Ok(None),
        false => Err(refusal),
    }
}
