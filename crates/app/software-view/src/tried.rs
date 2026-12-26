//! What was sent for each app and did not go in, by its last try: its vote passed and the network left it
//! out, or its change had its turn and was refused (README, "One that was not updated").
use std::collections::BTreeMap;

use programs_contract::{PageRequest, Why};
use schedule_view::known;
use serde::{Deserialize, Serialize};
use valset_contract::Outcome;
use view::prelude::*;

use crate::pack::{becomes, brought_by};

const VOTES: u64 = 10;
/// valset names a change that was left out, and programs, which says why, may be older than the question.
const UNSAID: &str = "no reason was given";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tried {
    pub code: String,
    pub at: u64,
    pub why: String,
}

/// By the last vote for each app: what that one put through is no failure of it.
async fn left_out(host: &Host) -> Result<BTreeMap<String, Tried>, Error> {
    let page = PageRequest::first(VOTES);
    let passed = host.query(valset_contract::ask::AllPassed { page }).await?;
    let mut tried = BTreeMap::new();
    for vote in passed.items.iter().rev() {
        for (motion, outcome) in vote.parts() {
            let refused = match outcome {
                Outcome::Refused { why, .. } => Some(why.as_str()),
                _ => None,
            };
            for (app, code) in brought_by(&motion) {
                let left_out = vote.left_out.contains(&app).then_some(UNSAID);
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
    let page = PageRequest::every();
    let unlanded = host
        .query(programs_contract::ask::Unlanded { page })
        .await?;
    let refused = unlanded.items.into_iter().rev().filter_map(|unlanded| {
        let (app, code) = becomes(&unlanded.change)?;
        let Why::Refused(refusal) = unlanded.why else {
            return None;
        };
        let (at, why) = (unlanded.ended.time, refusal.sentence);
        Some((app, Tried { code, at, why }))
    });
    Ok(refused.collect())
}

/// Of two that tell of one try, programs' has the reason: it is the later, or the last of two as late.
pub async fn read(host: &Host) -> Result<BTreeMap<String, Tried>, Error> {
    let left_out = known(left_out(host).await)?.unwrap_or_default();
    let refused = known(refused(host).await)?.unwrap_or_default();
    let mut tries: Vec<(String, Tried)> = left_out.into_iter().chain(refused).collect();
    tries.sort_by_key(|(_, tried)| tried.at);
    Ok(tries.into_iter().collect())
}
