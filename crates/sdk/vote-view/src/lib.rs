//! A role vote's final tally and the result of the one operation it can dispatch, and which changes
//! of a bulk were not taken, each with its reason.
use futures::StreamExt as _;
use valset_contract::{Motion, Op, Voted};
use view::methods::{
    Bulked, ChainHeads, ChainTx, Located, Outcome, Receipt, Submitted, TxAsk, TxRef,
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

pub async fn submitted(host: &Host, answer: Result<Submitted, Error>) -> Result<RoleVote, String> {
    let Ok(Submitted::Applied { frame, until, .. }) = answer else {
        return Err(design::failure(&answer).unwrap_or_else(|| RoleVote::Unknown.message()));
    };
    let vote = resolve(host, valset_contract::PROGRAM, frame, until).await;
    match vote {
        RoleVote::Counted { .. } | RoleVote::Applied => Ok(vote),
        other => Err(other.message()),
    }
}

pub async fn bulked(
    host: &Host,
    answer: Result<Bulked, Error>,
    changes: usize,
    steps: usize,
) -> Result<(), Undone> {
    let ran = match &answer {
        Ok(Bulked::Applied { frame, until, .. } | Bulked::Refused { frame, until, .. }) => {
            Some((*frame, *until))
        }
        _ => None,
    };
    let receipt = match ran {
        Some((frame, until)) => landed(host, frame, until)
            .await
            .filter(|found| found.tx.hash == frame)
            .and_then(|found| found.tx.receipt),
        None => None,
    };
    let refused = design::failure(&answer.map(Bulked::submitted));
    let untaken = receipt.map(|receipt| untaken(&receipt, changes, steps));
    let why = match (refused, &untaken) {
        (Some(refused), _) => refused,
        (None, Some(untaken)) if untaken.is_empty() => return Ok(()),
        (None, Some(_)) => "Not every change was taken.".to_owned(),
        (None, None) => RoleVote::Unknown.message(),
    };
    Err(Undone {
        why,
        untaken: untaken.unwrap_or_default(),
    })
}

fn untaken(bulk: &Receipt, changes: usize, steps: usize) -> Vec<(usize, String)> {
    let undone = matches!(bulk.outcome, Outcome::Rejected(_));
    let stopped_before_the_last = undone && bulk.nested.len() < steps;
    let from = match stopped_before_the_last {
        true => bulk.nested.len().saturating_sub(1),
        false => 0,
    };
    let changes = bulk.nested.iter().enumerate().take(changes).skip(from);
    changes
        .filter_map(|(at, step)| Some((at, why_untaken(step, undone)?)))
        .collect()
}

fn why_untaken(step: &Receipt, undone: bool) -> Option<String> {
    if step.program != valset_contract::PROGRAM {
        return match &step.outcome {
            Outcome::Applied { .. } => None,
            Outcome::Rejected(error) => Some(design::sentence(error)),
        };
    }
    match outcome(valset_contract::PROGRAM, step) {
        RoleVote::Applied => None,
        RoleVote::Counted { .. } if !undone => None,
        vote => Some(vote.message()),
    }
}

pub async fn resolve(host: &Host, voter: &str, frame: [u8; 32], until: u64) -> RoleVote {
    match landed(host, frame, until).await {
        Some(found) => result(voter, frame, found),
        None => RoleVote::Unknown,
    }
}

async fn landed(host: &Host, frame: [u8; 32], until: u64) -> Option<Located> {
    let mut heads = host.subscribe::<ChainHeads>(());
    let ask = TxAsk {
        tx: TxRef::Hash(frame),
        most: 0,
    };
    let mut past = false;
    loop {
        match host.ask::<ChainTx>(ask.clone()).await {
            Ok(Some(found)) => return Some(found),
            Ok(None) if !past => {}
            _ => return None,
        }
        let Some(Ok(head)) = heads.next().await else {
            return None;
        };
        past = head.height > until;
    }
}

fn result(voter: &str, frame: [u8; 32], found: Located) -> RoleVote {
    let tx = found.tx;
    let Some(receipt) = tx.receipt else {
        return RoleVote::Unknown;
    };
    let ours = tx.hash == frame && tx.target == voter && receipt.program == voter;
    match ours {
        true => outcome(voter, &receipt),
        false => RoleVote::Unknown,
    }
}

fn outcome(voter: &str, receipt: &Receipt) -> RoleVote {
    let output = match &receipt.outcome {
        Outcome::Rejected(error) => return RoleVote::VoteRefused(error.clone()),
        Outcome::Applied { output } => output,
    };
    match (abi::decode::<Voted>(output), receipt.nested.as_slice()) {
        (Ok(Voted::Counted { votes, needed }), []) => RoleVote::Counted { votes, needed },
        (Ok(Voted::Enacted), [change, reply]) => {
            let completed =
                reply.program == voter && matches!(reply.outcome, Outcome::Applied { .. });
            if !completed {
                return RoleVote::Unknown;
            }
            match &change.outcome {
                Outcome::Applied { .. } => RoleVote::Applied,
                Outcome::Rejected(error) => RoleVote::ChangeRefused(error.clone()),
            }
        }
        _ => RoleVote::Unknown,
    }
}
