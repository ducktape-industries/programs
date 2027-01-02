//! A switch for one thing two networks do together, such as the updates one takes from the other: the link
//! to it and what a press of it sends. The link names the other network and a public node of its, which is
//! asked who speaks for that network where no link to it is open yet. The program that does the thing
//! answers for its own switch (`link_previews`, `link_actions`), so that a page, an agent and a client of
//! somebody else's send the same vote.
//!
//! Anybody can write such a link. So a switch names the network as crosspond here knows it, is offered only
//! for one the founding offered or a link is open to, and a wrong node opens nothing: only what that
//! network's own validators signed does.
use ::program::preview::{LinkAction, LinkOp};
use ::program::{AccountNumber, Error, QueryCtx, code};
use abi::role;
use borsh::BorshSerialize;
use crosspond_role::ask::Unlinked;
use store::PageRequest;
use validators_role::{Motion, Part, WhichVotes, ask};

use crate::{Decision, NetworkId, Op, Reaching, RoleFrom, Tie};

/// What the switch offers, by the label of its action.
pub const TURN_ON: &str = "Turn on";
pub const TURN_OFF: &str = "Turn off";
pub const TRY_AGAIN: &str = "Try again";
pub const GET_NEWER: &str = "Get what's new";

/// The first segment of the link to the switch for the channel people of both networks share, before
/// [`Offered::path`].
pub const CHANNEL: &str = "channel";

/// The role by which another network's messages come here.
pub const MESSAGES: &str = "crosspond/messaging";

/// What is known here of the network a switch is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub name: String,
    /// Why the last try opened no link to it.
    pub why: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub network: NetworkId,
    /// Where that network's public node answers.
    pub origin: String,
}

impl Offered {
    /// Reads what follows a switch's own first segment in the link to it.
    pub fn read(path: &[String]) -> Option<Self> {
        let [network, scheme, authority] = path else {
            return None;
        };
        Some(Self {
            network: abi::unhex(network)?.try_into().ok()?,
            origin: format!("{scheme}://{authority}"),
        })
    }

    /// What [`Self::read`] reads. A segment holds no `/`, so the origin stands in two.
    pub fn path(&self) -> Option<[String; 3]> {
        let (scheme, authority) = self.origin.split_once("://")?;
        Some([
            abi::hex(&self.network),
            scheme.to_owned(),
            authority.to_owned(),
        ])
    }

    /// Has the two networks linked, unless they are, and lets that one use `role` here. What another
    /// program is to do with it comes after: it refuses while its role is shut to that network.
    pub fn opens(&self, role: &str) -> [Part; 2] {
        let reach = Op::Reach {
            network: self.network,
            origin: self.origin.clone(),
        };
        let take = Decision::Take {
            role: role.to_owned(),
            welcome: None,
        };
        [by(role::CROSSPOND, &reach), self.decides(take)]
    }

    fn decides(&self, decision: Decision) -> Part {
        let op = Op::Decide {
            network: self.network,
            decision,
        };
        by(role::CROSSPOND, &op)
    }

    /// Takes the role back. The link stays, with whatever else goes over it.
    pub fn shuts(&self, role: &str) -> Part {
        let role = role.to_owned();
        self.decides(Decision::StopTaking { role })
    }

    /// Another try at the link, which the vote for it stands for until it is open, so anybody sends it.
    pub fn tries_again(&self, ctx: &QueryCtx) -> Result<LinkAction, Error> {
        let op = crosspond_role::Op::Seek {
            network: self.network,
        };
        action(ctx, TRY_AGAIN, role::CROSSPOND, abi::encode(&op))
    }

    /// What a switch of another program than crosspond shows of it. None for a network that a link only
    /// says is there, and where another program than crosspond links the networks here: a press sends
    /// crosspond's own ops (`Reach`, `Decide`). A network gives crosspond what name it likes, so programs
    /// says which one it runs under.
    pub fn shown(&self, ctx: &QueryCtx) -> Result<Option<Shown>, Error> {
        let crosspond = ctx.runs_as(crate::PROGRAM)?;
        if ctx.env().roles.get(role::CROSSPOND) != Some(&crosspond) {
            return Ok(None);
        }
        if let Some(unlinked) = self.unlinked(ctx)? {
            return Ok(Some(Shown {
                name: unlinked.name,
                why: unlinked.why,
            }));
        }
        for link in crosspond_trait::links_to(ctx, self.network)? {
            let Some(row) = crosspond_trait::link(ctx, link)?.filter(|row| !row.closed) else {
                continue;
            };
            let called = crosspond_trait::called(ctx, link)?;
            return Ok(Some(Shown {
                name: called.unwrap_or(row.name),
                why: None,
            }));
        }
        Ok(None)
    }

    /// What the founding calls it, and why no link to it is open. None where the founding offered no such
    /// network, a link to it is open, or the program that links networks here keeps no offers.
    pub fn unlinked(&self, ctx: &QueryCtx) -> Result<Option<crate::Unlinked>, Error> {
        let asked = Unlinked {
            network: self.network,
        };
        match ctx.ask_role(asked) {
            Err(refused) if refused.code == code::UNSUPPORTED => Ok(None),
            unlinked => Ok(unlinked?.and_then(|unlinked| unlinked.read())),
        }
    }
}

/// An op the program of `role` is sent as the vote.
pub fn by(role: &str, op: &impl BorshSerialize) -> Part {
    Part::Role {
        role: role.to_owned(),
        op: abi::encode(op),
        with: Vec::new(),
    }
}

fn action(ctx: &QueryCtx, label: &str, role: &str, op: Vec<u8>) -> Result<LinkAction, Error> {
    let program = ctx.env().role(role)?.clone();
    Ok(LinkAction {
        label: label.to_owned(),
        sends: vec![LinkOp { program, op }],
    })
}

/// What `reader` sends to have `parts` carried out: their own vote where that is all it takes, else an ask
/// to everybody who votes, with `note` for them to read.
pub fn voted(
    ctx: &QueryCtx,
    reader: AccountNumber,
    label: &str,
    parts: Vec<Part>,
    note: String,
) -> Result<LinkAction, Error> {
    let motion = match parts.as_slice() {
        [part] => part.motion(),
        _ => Motion::Together(parts),
    };
    let op = match decides_alone(ctx, reader)? {
        true => validators_role::Op::Vote(motion),
        false => validators_role::Op::Propose {
            motion,
            note,
            from: None,
        },
    };
    action(ctx, label, role::VALIDATORS, abi::encode(&op))
}

fn decides_alone(ctx: &QueryCtx, reader: AccountNumber) -> Result<bool, Error> {
    let none_but_how_many_it_takes = ask::Votes {
        of: WhichVotes::These(Vec::new()),
        page: PageRequest::first(1),
    };
    let (needed, _) = ctx.ask_role(none_but_how_many_it_takes)?;
    let voters = validators_role::voters(ctx)?;
    let theirs = voters.iter().filter(|voter| voter.votes == Some(reader));
    Ok(theirs.count() as u64 >= needed)
}

/// How what an offered network does here by a role of its own stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    Off,
    /// The networks were linked and are no more, so nothing comes.
    Ended,
    Connecting,
    /// The newest try opened no link, and why.
    Failed(String),
    On,
}

impl Stands {
    /// `is_linked` is whether a link to that network is open, also one whose other end is still to be known.
    /// `tie` names none of that kind, so a link that comes after one that closed would read as closed.
    pub fn of(
        role: &RoleFrom,
        (is_linked, tie): (bool, Option<&Tie>),
        reaching: Option<&Reaching>,
    ) -> Self {
        let why = reaching.and_then(|reaching| reaching.why.clone());
        let has_ended = !is_linked & tie.is_some();
        match (role.open, role.decided, why) {
            (Some(_), ..) => Self::On,
            (None, false, _) => Self::Off,
            (None, true, Some(why)) => Self::Failed(why),
            (None, true, None) if has_ended & reaching.is_none() => Self::Ended,
            (None, true, None) => Self::Connecting,
        }
    }
}
