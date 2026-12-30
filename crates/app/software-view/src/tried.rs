//! What was sent for each app and did not go in, by its last try: its vote passed and the network left it
//! out, or its change had its turn and was refused (README, "One that was not updated").
use std::collections::BTreeMap;

use programs_role::{Came, PageRequest, Which, Why};
use serde::{Deserialize, Serialize};
use validators_role::{Outcome, WhichVotes};
use view::prelude::*;

use crate::pack::{becomes, brought_by};

const VOTES: u64 = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tried {
    pub code: String,
    pub at: u64,
    pub why: String,
}

/// By the last vote for each app: what that one put through is no failure of it.
async fn left_out(host: &Host) -> Result<BTreeMap<String, Tried>, Error> {
    let passed = host.query_where_offered(validators_role::ask::Votes {
        of: WhichVotes::Passed,
        page: PageRequest::first(VOTES),
    });
    let passed = passed.await?.map(|(_, passed)| passed.items);
    let passed = passed.iter().flatten().rev();
    let mut tried = BTreeMap::new();
    for vote in passed.filter_map(|vote| vote.read()?.as_passed()) {
        for (motion, outcome) in vote.parts() {
            let refused = match outcome {
                Outcome::Refused { why, .. } => Some(why.as_str()),
                _ => None,
            };
            for (app, code) in brought_by(&motion) {
                let left_out = vote
                    .left_out
                    .contains(&app)
                    .then_some(say!(no_reason_was_given));
                match refused.or(left_out) {
                    Some(why) => {
                        let (at, why) = (vote.at, why.to_owned());
                        tried.insert(app, Tried { code, at, why });
                    }
                    None => {
                        tried.remove(&app);
                    }
                }
            }
        }
    }
    Ok(tried)
}

/// The oldest first. A change somebody took back was not refused.
async fn refused(host: &Host) -> Result<Vec<(String, Tried)>, Error> {
    let asked = programs_role::ask::Changes {
        of: Which::Unlanded,
        page: PageRequest::every(),
    };
    let (_, unlanded) = host.query(asked).await?;
    let refused = unlanded.items.iter().rev().filter_map(|unlanded| {
        let unlanded = unlanded.read()?;
        let (app, code) = becomes(&unlanded.change)?;
        let Came::Unlanded {
            ended,
            why: Why::Refused(refusal),
            ..
        } = unlanded.came
        else {
            return None;
        };
        let (at, why) = (ended.time, refusal.sentence);
        Some((app, Tried { code, at, why }))
    });
    Ok(refused.collect())
}

/// Of two that tell of one try, programs' has the reason: it is the later, or the last of two as late.
pub async fn read(host: &Host) -> Result<BTreeMap<String, Tried>, Error> {
    let left_out = left_out(host).await?;
    let refused = refused(host).await?;
    let mut tries: Vec<(String, Tried)> = left_out.into_iter().chain(refused).collect();
    tries.sort_by_key(|(_, tried)| tried.at);
    Ok(tries.into_iter().collect())
}
