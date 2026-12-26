//! How far the network's computers are with the core it adopted last, whose turn it is, and the vote
//! a person can start on the way: the same core again, or the rules it brings (README).
use valset_contract::protocol::Turns;
use view::methods::catalog::CorePlatform;
use view::prelude::*;
use vote_view::who::{self, Who};

use super::goes::{ByVote, Goes};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turning {
    pub first: Option<First>,
    pub validators: u64,
    pub press: Option<ByVote>,
}

/// How the first validator's try stands, until it has signed as the new core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum First {
    Waits,
    Tries(Who),
    WentBack { who: Who, why: String },
}

const SPARES_ANOTHER: u64 = 7;
const SPARES_ONE: u64 = 4;

impl Turning {
    pub fn spares_another(&self) -> bool {
        self.validators >= SPARES_ANOTHER
    }

    pub fn spares_the_first(&self) -> bool {
        self.validators >= SPARES_ONE
    }

    pub fn begins_rules(&self) -> bool {
        let goes = self.press.as_ref().map(|press| &press.goes);
        matches!(goes, Some(Goes::Version { .. }))
    }
}

pub async fn read(host: &Host, turns: &Turns, validators: u64) -> Result<Turning, Error> {
    let mut turning = Turning {
        validators,
        ..Turning::default()
    };
    if turns.signed {
        return Ok(turning);
    }
    if let Some(failed) = &turns.failed {
        turning.first = Some(First::WentBack {
            who: who::read(host, &failed.key).await?,
            why: failed.why.clone(),
        });
        return Ok(turning);
    }
    let mut away = turns.away.iter();
    let first = away.find(|away| away.decision == turns.decision);
    turning.first = Some(match first {
        Some(first) => First::Tries(who::read(host, &first.key).await?),
        None => First::Waits,
    });
    Ok(turning)
}

pub fn again(
    turning: &Turning,
    turns: &Turns,
    decisions: u64,
    voted: &[CorePlatform],
) -> Option<ByVote> {
    let may = match turning.first.as_ref()? {
        First::Waits => false,
        First::Tries(_) => turning.spares_another(),
        First::WentBack { .. } => true,
    };
    let goes = Goes::Core {
        previous: decisions,
        platforms: voted.to_vec(),
        source: turns.source.as_ref().map(|source| source.bytes().to_vec()),
    };
    may.then(|| ByVote::new(goes))
}
