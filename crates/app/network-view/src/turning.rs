//! How far the network's computers are with the core it adopted last, whose turn it is, and the vote
//! a person can cast on the way: the same core again, or the rules it brings (README).
use serde::{Deserialize, Serialize};
use valset_contract::protocol::Turns;
use view::methods::catalog::CorePlatform;
use view::prelude::*;

use crate::by_vote::{ByVote, Goes};
use crate::who::{self, Who};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turning {
    pub first: Option<First>,
    pub away: Vec<String>,
    pub behind: Vec<String>,
    pub residents_behind: u64,
    pub validators: u64,
    pub press: Option<ByVote>,
}

/// How the first validator's try stands, until it has signed as the new core.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

    pub fn goes_in_turns(&self) -> bool {
        self.validators > 0
    }

    pub fn begins_rules(&self) -> bool {
        let goes = self.press.as_ref().map(|press| &press.goes);
        matches!(goes, Some(Goes::Version { .. }))
    }
}

pub async fn read(
    host: &Host,
    turns: &Turns,
    validators: &[Vec<u8>],
    on_it: &[bool],
) -> Result<Turning, Error> {
    let away: Vec<&Vec<u8>> = turns.away.iter().map(|away| &away.key).collect();
    let mut turning = Turning {
        validators: validators.len() as u64,
        ..Turning::default()
    };
    if let Some(failed) = turns.failed.as_ref().filter(|_| !turns.signed) {
        turning.first = Some(First::WentBack {
            who: who::read(host, &failed.key).await?,
            why: failed.why.clone(),
        });
        return Ok(turning);
    }
    if !turns.signed {
        let mut away = turns.away.iter();
        let first = away.find(|away| away.decision == turns.decision);
        turning.first = Some(match first {
            Some(first) => First::Tries(who::read(host, &first.key).await?),
            None => First::Waits,
        });
        return Ok(turning);
    }
    for (key, on_it) in validators.iter().zip(on_it) {
        if away.contains(&key) {
            turning.away.push(who::read(host, key).await?.in_full());
        } else if !on_it {
            turning.behind.push(who::read(host, key).await?.in_full());
        }
    }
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
