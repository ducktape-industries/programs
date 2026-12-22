//! A role vote's final tally and the result of the one operation it can dispatch.
use futures::StreamExt as _;
use valset_contract::{Motion, Op, Voted};
use view::methods::{
    Bulked, ChainHeads, ChainTx, Located, Outcome, Receipt, Submitted, TxAsk, TxRef,
};
use view::prelude::{Error, Host, design};

#[cfg(test)]
mod tests;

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

pub async fn bulked(host: &Host, answer: Result<Bulked, Error>) -> Result<(), String> {
    let (frame, until) = match &answer {
        Ok(Bulked::Applied { frame, until, .. }) => (*frame, *until),
        _ => {
            let answer = answer.map(Bulked::submitted);
            return Err(design::failure(&answer).unwrap_or_else(|| RoleVote::Unknown.message()));
        }
    };
    let receipt = landed(host, frame, until)
        .await
        .filter(|found| found.tx.hash == frame)
        .and_then(|found| found.tx.receipt);
    match receipt {
        Some(receipt) => each_vote(&receipt),
        None => Err(RoleVote::Unknown.message()),
    }
}

fn each_vote(bulk: &Receipt) -> Result<(), String> {
    let votes = bulk
        .nested
        .iter()
        .filter(|step| step.program == valset_contract::PROGRAM);
    for step in votes {
        let vote = outcome(valset_contract::PROGRAM, step);
        if !matches!(vote, RoleVote::Counted { .. } | RoleVote::Applied) {
            return Err(vote.message());
        }
    }
    Ok(())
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
