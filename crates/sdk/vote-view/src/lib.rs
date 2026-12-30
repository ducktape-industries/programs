//! A role vote's final tally, and what the program that counts the votes says became of the op it
//! passed. And the votes that are open, how a page shows one, and who each validator is (README).

#[macro_use(as_is, say)]
extern crate view as _;

use serde::{Deserialize, Serialize};
use valset_contract::protocol::Upgrade;
use valset_contract::{Motion, Op, Reply, Voted};
use view::host::{Ended, is_declined, needs_press};
use view::methods::{
    Call, ChainTx, Located, NamedQuery, Outcome, ProgramDescribe, Receipt, Submitted, TxAsk, TxRef,
};
use view::prelude::{Error, Host, design};

pub mod open;
pub mod ui;
pub mod voters;
pub mod who;

#[cfg(test)]
mod tests;

pub async fn reads(host: &Host, program: &str, op: Vec<u8>) -> bool {
    let described = host.ask::<ProgramDescribe>((program.to_owned(), op));
    matches!(described.await, Ok(Some(_)))
}

/// Why what was sent was not kept, whether it only needs a press, and whether the person declined it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Undone {
    pub why: String,
    pub needs_press: bool,
    pub is_declined: bool,
}

impl Undone {
    pub fn of(answer: &Result<Submitted, Error>) -> Option<Undone> {
        let why = design::failure(answer)?;
        Some(Undone {
            why,
            needs_press: answer.as_ref().is_err_and(needs_press),
            is_declined: answer.as_ref().is_err_and(is_declined),
        })
    }

    /// The same of an op whose end was waited for ([`Host::ended`]).
    pub fn at_the_end(ended: &Ended) -> Option<Undone> {
        let why = design::ended(ended)?;
        let needs_press = matches!(ended, Ended::Unsent(error) if needs_press(error));
        Some(Undone {
            why,
            needs_press,
            is_declined: ended.is_declined(),
        })
    }
}

impl From<String> for Undone {
    fn from(why: String) -> Undone {
        Undone {
            why,
            ..Undone::default()
        }
    }
}

impl From<RoleVote> for Undone {
    fn from(vote: RoleVote) -> Undone {
        vote.message().into()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RoleVote {
    Counted { votes: u64, needed: u64 },
    Applied,
    ChangeRefused(Error),
    VoteRefused(Error),
    Unknown,
}

impl RoleVote {
    pub fn message(&self) -> String {
        match self {
            Self::Counted { votes, needed } if votes >= needed => {
                say!(vote_passed_change_follows).into()
            }
            Self::Counted { votes, needed } => say!(vote_counted_votes_of_needed, votes, needed),
            Self::Applied => say!(vote_passed_change_applied).into(),
            Self::ChangeRefused(error) => say!(vote_passed_change_refused_error, error),
            Self::VoteRefused(error) => say!(vote_refused_error, error),
            Self::Unknown => say!(vote_sent_change_not_confirmed).into(),
        }
    }
}

/// The motions that wait for votes, each by its bytes, as a view read them once block `read_at` had
/// run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waits {
    read_at: u64,
    motions: Vec<Vec<u8>>,
}

impl Waits {
    /// None where the valset that runs is older than a vote that names a block: each is then voted
    /// without one, since the vote that updates that valset is among them.
    pub async fn read(host: &Host, read_at: u64, motions: Vec<Motion>) -> Self {
        let waits = Self {
            read_at,
            motions: motions.iter().map(abi::encode).collect(),
        };
        let Some(motion) = motions.into_iter().next() else {
            return waits;
        };
        let vote = abi::encode(&waits.vote(motion));
        match reads(host, valset_contract::PROGRAM, vote).await {
            true => waits,
            false => Self::default(),
        }
    }

    /// The vote for `motion`: one that waits is joined as it was read, so where others passed it
    /// meanwhile that answers; any other is opened.
    pub fn vote(&self, motion: Motion) -> Op {
        let waits = self.motions.contains(&abi::encode(&motion));
        match waits {
            true => Op::VoteSince {
                motion,
                since: self.read_at,
            },
            false => Op::Vote(motion),
        }
    }
}

/// What a vote is for, and the last block its sender knew where the vote names one.
struct Cast {
    motion: Motion,
    since: Option<u64>,
}

impl Cast {
    fn of(op: Op) -> Option<Cast> {
        match op {
            Op::Vote(motion) => Some(Cast {
                motion,
                since: None,
            }),
            Op::VoteSince { motion, since } => Some(Cast {
                motion,
                since: Some(since),
            }),
            _ => None,
        }
    }

    /// The first block at which a decision answers this vote, cast at `height`: one others passed
    /// after the last block its sender knew is its answer too.
    fn answered_from(&self, height: u64) -> u64 {
        self.since.map_or(height, |since| height.min(since + 1))
    }
}

pub fn is_role_vote(target: &str, bytes: &[u8]) -> bool {
    let cast = abi::decode(bytes).ok().and_then(Cast::of);
    let sends_an_op = |cast: Cast| matches!(cast.motion, Motion::Role { .. } | Motion::Together(_));
    let is_for_a_role = cast.is_some_and(sends_an_op);
    target == valset_contract::PROGRAM && is_for_a_role
}

pub async fn submitted(
    host: &Host,
    vote: Op,
    answer: Result<Submitted, Error>,
) -> Result<RoleVote, Undone> {
    let (Ok(Submitted::Applied { frame, until, .. }) | Ok(Submitted::InDoubt { frame, until })) =
        answer
    else {
        return Err(Undone::of(&answer).unwrap_or_else(|| RoleVote::Unknown.into()));
    };
    let vote = cast(host, valset_contract::PROGRAM, vote, frame, until).await;
    match vote {
        RoleVote::Counted { .. } | RoleVote::Applied => Ok(vote),
        other => Err(other.into()),
    }
}

/// What the network made of a vote as it was sent: `Unknown` where that can't be told, and why not
/// where it never took it.
pub async fn taken(
    host: &Host,
    vote: Op,
    answer: Result<Submitted, Error>,
) -> Result<RoleVote, Undone> {
    match answer {
        Ok(Submitted::Applied { frame, until, .. }) => {
            Ok(cast(host, valset_contract::PROGRAM, vote, frame, until).await)
        }
        Ok(Submitted::InDoubt { .. }) => Ok(RoleVote::Unknown),
        answer => Err(Undone::of(&answer).unwrap_or_else(|| RoleVote::Unknown.into())),
    }
}

pub async fn resolve(
    host: &Host,
    voter: &str,
    vote: &[u8],
    frame: [u8; 32],
    until: u64,
) -> RoleVote {
    match abi::decode(vote) {
        Ok(vote) => cast(host, voter, vote, frame, until).await,
        Err(_) => RoleVote::Unknown,
    }
}

async fn cast(host: &Host, voter: &str, vote: Op, frame: [u8; 32], until: u64) -> RoleVote {
    let Some(cast) = Cast::of(vote) else {
        return RoleVote::Unknown;
    };
    let Some(found) = landed(host, voter, frame, until).await else {
        return RoleVote::Unknown;
    };
    let receipt = found
        .tx
        .receipt
        .and_then(|receipt| of_the_vote(receipt, voter));
    let vote = match receipt {
        Some(receipt) => outcome(host, voter, cast, found.height, &receipt).await,
        None => RoleVote::Unknown,
    };
    if matches!(vote, RoleVote::ChangeRefused(_) | RoleVote::VoteRefused(_)) {
        host.failed();
    }
    vote
}

/// The vote's own receipt, which for one sent in one act with other ops is that act's step.
fn of_the_vote(receipt: Receipt, voter: &str) -> Option<Receipt> {
    let steps = match receipt.program == abi::bulk::PROGRAM {
        true => receipt.nested,
        false => vec![receipt],
    };
    steps.into_iter().find(|step| step.program == voter)
}

async fn landed(host: &Host, wrote: &str, frame: [u8; 32], until: u64) -> Option<Located> {
    let shown = async || {
        let tx = TxRef::Hash(frame);
        host.ask::<ChainTx>(TxAsk { tx, most: 0 }).await
    };
    let found = host.landed_by(wrote, until, shown).await.ok().flatten();
    found.filter(|found| found.tx.hash == frame)
}

async fn outcome(host: &Host, voter: &str, cast: Cast, height: u64, receipt: &Receipt) -> RoleVote {
    if let Some(vote) = not_passed(receipt) {
        return vote;
    }
    let from = cast.answered_from(height);
    let motion = cast.motion;
    let asked = Call::query(voter, valset_contract::ask::Decision { motion });
    match host.ask::<NamedQuery>(asked).await {
        Ok(answer) => decided(&answer, from),
        Err(_) => RoleVote::Unknown,
    }
}

fn not_passed(receipt: &Receipt) -> Option<RoleVote> {
    let output = match &receipt.outcome {
        Outcome::Rejected(error) => return Some(RoleVote::VoteRefused(error.clone())),
        Outcome::Applied { output } => output,
    };
    match abi::decode::<Voted>(output) {
        Ok(Voted::Counted { votes, needed }) => Some(RoleVote::Counted { votes, needed }),
        Ok(Voted::Enacted) => None,
        Err(_) => Some(RoleVote::Unknown),
    }
}

fn decided(answer: &[u8], from: u64) -> RoleVote {
    let Ok(Reply::Decision(Some(decision))) = abi::decode::<Reply>(answer) else {
        return RoleVote::Unknown;
    };
    if decision.height < from {
        return RoleVote::Unknown;
    }
    became(decision.outcome)
}

/// Of several at once the first left out speaks for the vote, once none is still on its way.
fn became(outcome: valset_contract::Outcome) -> RoleVote {
    use valset_contract::Outcome as Became;
    match outcome {
        Became::Sent => RoleVote::Unknown,
        Became::Applied => RoleVote::Applied,
        Became::Refused { code, why } => RoleVote::ChangeRefused(Error::new(code, why)),
        Became::Each(outcomes) => {
            let each: Vec<RoleVote> = outcomes.into_iter().map(became).collect();
            let is_on_its_way = each.contains(&RoleVote::Unknown);
            let left_out = each.into_iter().find(|vote| *vote != RoleVote::Applied);
            match is_on_its_way {
                true => RoleVote::Unknown,
                false => left_out.unwrap_or(RoleVote::Applied),
            }
        }
    }
}

/// The command that votes for a protocol version from a validator's own computer, where a vote speaks
/// for what that computer runs (`Motion::UpgradeVouched`).
pub fn command(change: &Upgrade) -> String {
    let (was, becomes) = (change.previous, change.next);
    as_is!(
        "ducktape vote protocol upgrade --previous-version {} --previous-from {} --next-version {} --next-from {}",
        was.version,
        was.from,
        becomes.version,
        becomes.from
    )
}

view::sentences!();
