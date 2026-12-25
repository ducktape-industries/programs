//! A role vote's final tally, what the program that counts the votes says became of the op it passed,
//! and which changes of a bulk were not taken: of one refused whole the counter kept nothing, so its
//! receipt says why.
use valset_contract::{Motion, Op, Query, Reply, Voted};
use view::methods::{
    Bulked, Call, ChainTx, Located, NamedQuery, Outcome, Receipt, Submitted, TxAsk, TxRef,
};
use view::prelude::{Error, Host, design};

#[cfg(test)]
mod tests;

/// Why a bulk of changes was not kept: the frame's own words, and each change not taken, by its step.
#[derive(Debug, PartialEq, Eq)]
pub struct Undone {
    pub why: String,
    pub untaken: Vec<(usize, String)>,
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

pub fn is_role_vote(target: &str, bytes: &[u8]) -> bool {
    target == valset_contract::PROGRAM
        && matches!(abi::decode(bytes), Ok(Op::Vote(Motion::Role { .. })))
}

pub async fn submitted(
    host: &Host,
    motion: Motion,
    answer: Result<Submitted, Error>,
) -> Result<RoleVote, String> {
    let (Ok(Submitted::Applied { frame, until, .. }) | Ok(Submitted::InDoubt { frame, until })) =
        answer
    else {
        return Err(design::failure(&answer).unwrap_or_else(|| RoleVote::Unknown.message()));
    };
    let vote = cast(host, valset_contract::PROGRAM, motion, frame, until).await;
    match vote {
        RoleVote::Counted { .. } | RoleVote::Applied => Ok(vote),
        other => Err(other.message()),
    }
}

/// What the network made of a vote as it was sent: `Unknown` where that can't be told, and why not
/// where it never took it.
pub async fn taken(
    host: &Host,
    motion: Motion,
    answer: Result<Submitted, Error>,
) -> Result<RoleVote, String> {
    match answer {
        Ok(Submitted::Applied { frame, until, .. }) => {
            Ok(cast(host, valset_contract::PROGRAM, motion, frame, until).await)
        }
        Ok(Submitted::InDoubt { .. }) => Ok(RoleVote::Unknown),
        answer => Err(design::failure(&answer).unwrap_or_else(|| RoleVote::Unknown.message())),
    }
}

pub async fn bulked(
    host: &Host,
    first: &str,
    changes: Vec<Option<Motion>>,
    steps: usize,
    answer: Result<Bulked, Error>,
) -> Result<(), Undone> {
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
    let untaken = match found {
        Some(found) => untaken(host, changes, steps, found).await,
        None => None,
    };
    let why = match (refused, &untaken) {
        (Some(refused), _) => {
            if is_told_late {
                host.failed();
            }
            refused
        }
        (None, Some(untaken)) if untaken.is_empty() => return Ok(()),
        (None, Some(_)) => {
            host.failed();
            "Not every change was taken.".to_owned()
        }
        (None, None) => RoleVote::Unknown.message(),
    };
    Err(Undone {
        why,
        untaken: untaken.unwrap_or_default(),
    })
}

async fn untaken(
    host: &Host,
    changes: Vec<Option<Motion>>,
    steps: usize,
    found: Located,
) -> Option<Vec<(usize, String)>> {
    let bulk = found.tx.receipt?;
    if let Outcome::Rejected(_) = &bulk.outcome {
        return Some(undone(&bulk.nested, changes.len(), steps));
    }
    let mut untaken = Vec::new();
    for (at, motion) in changes.into_iter().enumerate() {
        let Some(motion) = motion else {
            continue;
        };
        let voter = valset_contract::PROGRAM;
        let vote = match bulk.nested.get(at) {
            Some(step) => outcome(host, voter, motion, found.height, step).await,
            None => RoleVote::Unknown,
        };
        if !matches!(vote, RoleVote::Counted { .. } | RoleVote::Applied) {
            untaken.push((at, vote.message()));
        }
    }
    Some(untaken)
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
        Ok(Op::Vote(motion)) => cast(host, voter, motion, frame, until).await,
        _ => RoleVote::Unknown,
    }
}

async fn cast(host: &Host, voter: &str, motion: Motion, frame: [u8; 32], until: u64) -> RoleVote {
    let Some(found) = landed(host, voter, frame, until).await else {
        return RoleVote::Unknown;
    };
    let vote = match found.tx.receipt.filter(|receipt| receipt.program == voter) {
        Some(receipt) => outcome(host, voter, motion, found.height, &receipt).await,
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

async fn outcome(
    host: &Host,
    voter: &str,
    motion: Motion,
    height: u64,
    receipt: &Receipt,
) -> RoleVote {
    if let Some(vote) = not_passed(receipt) {
        return vote;
    }
    let asked = Call {
        target: voter.to_owned(),
        body: abi::encode(&Query::Decision { motion }),
    };
    match host.ask::<NamedQuery>(asked).await {
        Ok(answer) => decided(&answer, height),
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

fn decided(answer: &[u8], height: u64) -> RoleVote {
    let Ok(Reply::Decision(Some(decision))) = abi::decode::<Reply>(answer) else {
        return RoleVote::Unknown;
    };
    if decision.height < height {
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
