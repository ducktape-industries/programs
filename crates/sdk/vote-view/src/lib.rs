//! A role vote's final tally, what the program that counts the votes says became of the op it passed,
//! and which changes of a bulk were not taken: of one refused whole the counter kept nothing, so its
//! receipt says why.
use serde::{Deserialize, Serialize};
use valset_contract::{Motion, Op, Query, Reply, Voted};
use view::host::needs_press;
use view::methods::{
    Bulked, Call, ChainTx, Located, NamedQuery, Outcome, ProgramDescribe, Receipt, Submitted,
    TxAsk, TxRef,
};
use view::prelude::{Error, Host, design};

#[cfg(test)]
mod tests;

/// Why what was sent was not kept, each step of a bulk not taken, and whether it only needs a press.
#[derive(Debug, PartialEq, Eq)]
pub struct Undone {
    pub why: String,
    pub untaken: Vec<(usize, String)>,
    pub needs_press: bool,
}

impl Undone {
    pub fn of(answer: &Result<Submitted, Error>) -> Option<Undone> {
        let why = design::failure(answer)?;
        Some(Undone {
            why,
            untaken: Vec::new(),
            needs_press: answer.as_ref().is_err_and(needs_press),
        })
    }
}

impl From<RoleVote> for Undone {
    fn from(vote: RoleVote) -> Undone {
        Undone {
            why: vote.message(),
            untaken: Vec::new(),
            needs_press: false,
        }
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
            Self::Counted { votes, needed } => format!("Vote counted, {votes} of {needed}"),
            Self::Applied => "Vote passed, change applied".into(),
            Self::ChangeRefused(error) => format!("Vote passed, change refused: {error}"),
            Self::VoteRefused(error) => format!("Vote refused: {error}"),
            Self::Unknown => "Vote sent, change not confirmed".into(),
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
        let vote = (
            valset_contract::PROGRAM.to_owned(),
            abi::encode(&waits.vote(motion)),
        );
        match host.ask::<ProgramDescribe>(vote).await {
            Ok(Some(_)) => waits,
            _ => Self::default(),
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
    let is_for_a_role = cast.is_some_and(|cast| matches!(cast.motion, Motion::Role { .. }));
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
) -> Result<RoleVote, String> {
    match answer {
        Ok(Submitted::Applied { frame, until, .. }) => {
            Ok(cast(host, valset_contract::PROGRAM, vote, frame, until).await)
        }
        Ok(Submitted::InDoubt { .. }) => Ok(RoleVote::Unknown),
        answer => Err(design::failure(&answer).unwrap_or_else(|| RoleVote::Unknown.message())),
    }
}

pub async fn bulked(
    host: &Host,
    first: &str,
    changes: Vec<Option<Op>>,
    steps: usize,
    answer: Result<Bulked, Error>,
) -> Result<Vec<RoleVote>, Undone> {
    let ran = match &answer {
        Ok(
            Bulked::Applied { frame, until, .. }
            | Bulked::Refused { frame, until, .. }
            | Bulked::InDoubt { frame, until },
        ) => Some((*frame, *until)),
        _ => None,
    };
    let found = match ran {
        Some((frame, until)) => landed(host, first, frame, until).await,
        None => None,
    };
    let was_in_doubt = matches!(answer, Ok(Bulked::InDoubt { .. }));
    let needs_press = answer.as_ref().is_err_and(needs_press);
    let is_told_late = was_in_doubt && found.is_some();
    let refused = match found.as_ref().filter(|_| was_in_doubt) {
        Some(found) => found
            .tx
            .receipt
            .as_ref()
            .and_then(refused_with)
            .map(design::sentence),
        None => design::failure(&answer.map(Bulked::submitted)),
    };
    let stand = match found {
        Some(found) => stand(host, changes, steps, found).await,
        None => None,
    };
    let (why, untaken) = match (refused, stand) {
        (Some(refused), stand) => {
            if is_told_late {
                host.failed();
            }
            (refused, stand.unwrap_or_default().untaken)
        }
        (None, Some(stand)) if stand.untaken.is_empty() => return Ok(stand.counted),
        (None, Some(stand)) => {
            host.failed();
            ("Not every change was taken.".to_owned(), stand.untaken)
        }
        (None, None) => (RoleVote::Unknown.message(), Vec::new()),
    };
    Err(Undone {
        why,
        untaken,
        needs_press,
    })
}

/// How the changes of a bulk stand: the votes still being counted, and what was not taken, by its step.
#[derive(Default)]
struct Stand {
    counted: Vec<RoleVote>,
    untaken: Vec<(usize, String)>,
}

async fn stand(
    host: &Host,
    changes: Vec<Option<Op>>,
    steps: usize,
    found: Located,
) -> Option<Stand> {
    let bulk = found.tx.receipt?;
    let mut stand = Stand::default();
    if let Outcome::Rejected(_) = &bulk.outcome {
        stand.untaken = undone(&bulk.nested, changes.len(), steps);
        return Some(stand);
    }
    for (at, vote) in changes.into_iter().enumerate() {
        let Some(cast) = vote.and_then(Cast::of) else {
            continue;
        };
        let voter = valset_contract::PROGRAM;
        let vote = match bulk.nested.get(at) {
            Some(step) => outcome(host, voter, cast, found.height, step).await,
            None => RoleVote::Unknown,
        };
        match vote {
            RoleVote::Applied => {}
            RoleVote::Counted { .. } => stand.counted.push(vote),
            _ => stand.untaken.push((at, vote.message())),
        }
    }
    Some(stand)
}

fn undone(ran: &[Receipt], changes: usize, steps: usize) -> Vec<(usize, String)> {
    let stopped_before_the_last = ran.len() < steps;
    let from = match stopped_before_the_last {
        true => ran.len().saturating_sub(1),
        false => 0,
    };
    let changes = ran.iter().enumerate().take(changes).skip(from);
    changes
        .filter_map(|(at, step)| Some((at, why_undone(step)?)))
        .collect()
}

fn why_undone(step: &Receipt) -> Option<String> {
    if step.program != valset_contract::PROGRAM {
        return refused_with(step).map(design::sentence);
    }
    if let Some(vote) = not_passed(step) {
        return Some(vote.message());
    }
    let refusal = refused_with(step.nested.first()?)?;
    Some(RoleVote::ChangeRefused(refusal.clone()).message())
}

fn refused_with(receipt: &Receipt) -> Option<&Error> {
    match &receipt.outcome {
        Outcome::Applied { .. } => None,
        Outcome::Rejected(error) => Some(error),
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
    let vote = match found.tx.receipt.filter(|receipt| receipt.program == voter) {
        Some(receipt) => outcome(host, voter, cast, found.height, &receipt).await,
        None => RoleVote::Unknown,
    };
    if matches!(vote, RoleVote::ChangeRefused(_) | RoleVote::VoteRefused(_)) {
        host.failed();
    }
    vote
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
    let asked = Call {
        target: voter.to_owned(),
        body: abi::encode(&Query::Decision { motion }),
    };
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
    match decision.outcome {
        valset_contract::Outcome::Sent => RoleVote::Unknown,
        valset_contract::Outcome::Applied => RoleVote::Applied,
        valset_contract::Outcome::Refused { code, why } => {
            RoleVote::ChangeRefused(Error::new(code, why))
        }
    }
}
