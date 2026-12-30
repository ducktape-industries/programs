//! A vote that passed, as the link to it opens it: what it was for, and what of it was not done and why.
//! valset says which part its program refused and which programs were left out, and programs why, and which
//! change it took never landed (README).
use std::collections::BTreeMap;

use programs_contract::{Change, Doing, Op as Programs, PageRequest, Unlanded};
use schedule_view::why_unlanded;
use valset_contract::{Done, Motion, Outcome, Passed as Kept, programs_op};
use view::prelude::*;
use vote_view::{open, who};

use crate::network::Network;
use crate::votes::{self, Line, Vote, What};
use crate::words;

const PAGE: u64 = 50;

#[derive(Clone, Debug, PartialEq)]
pub struct Passed {
    pub vote: Vote,
    pub asked_by: Option<String>,
    pub at: u64,
    pub done: Done,
    outcome: Outcome,
    left_out: Vec<Line>,
}

impl Passed {
    /// Each thing the vote was for that was not done, with why.
    pub fn not_done(&self, network: &Network) -> Vec<Line> {
        let outcomes = match &self.outcome {
            Outcome::Each(outcomes) => outcomes.as_slice(),
            outcome => std::slice::from_ref(outcome),
        };
        let parts = self.vote.parts.iter().zip(outcomes);
        let refused = parts.filter_map(|(part, outcome)| {
            let Outcome::Refused { why, .. } = outcome else {
                return None;
            };
            let lines = words::of_a_part(network, part);
            let what = lines.first()?.what.clone();
            Some(Line::of(what, words::title(&lines), design::capital(why)))
        });
        refused.chain(self.left_out.iter().cloned()).collect()
    }
}

fn programs_ops(kept: &Kept) -> Vec<Programs> {
    let motions = kept.parts().into_iter();
    let ops = motions.filter_map(|(motion, _)| match motion {
        Motion::Role { role, op } => programs_op(&role, &op),
        _ => None,
    });
    ops.collect()
}

/// Why each of the vote's changes that programs left out, or took and never landed, is not there, by program.
/// A row is the vote's where programs had that very change between the vote and the last answer to it. The
/// newest is listed first, so the first one that ended before the vote ends the walk.
async fn reasons(
    host: &Host,
    kept: &Kept,
    changes: &[&Change],
) -> Result<BTreeMap<String, String>, Error> {
    let mut reasons = BTreeMap::new();
    if changes.is_empty() {
        return Ok(reasons);
    }
    let mut after = None;
    let passed = kept.decision.height;
    let is_the_votes = |row: &&Unlanded| {
        let was_there = |asked: programs_contract::Asked| {
            asked.height <= kept.answered && row.ended.height >= passed
        };
        changes.contains(&&row.change) && row.asked.is_some_and(was_there)
    };
    loop {
        let page = PageRequest::resume(after, PAGE);
        let unlanded = host.query_where_known(programs_contract::ask::Unlanded { page });
        let Some(unlanded) = unlanded.await? else {
            return Ok(reasons);
        };
        for row in unlanded.items.iter().filter(is_the_votes) {
            reasons.insert(row.program.clone(), why_unlanded(&row.why));
        }
        let is_from_before = |row: &Unlanded| row.ended.height < passed;
        let is_the_last = unlanded.next.is_none() || unlanded.items.iter().any(is_from_before);
        if is_the_last {
            return Ok(reasons);
        }
        after = unlanded.next;
    }
}

fn left_out(program: &str, doings: &[Doing<'_>], why: Option<&String>) -> Line {
    let mut doings = doings.iter();
    let doing = doings.find(|doing| doing.program == program);
    let line = doing.and_then(|doing| votes::changed(*doing).into_iter().next());
    let unread = || Line::of(What::Other, design::program_name(program), "");
    Line {
        detail: why
            .map_or(say!(no_reason_was_given), String::as_str)
            .to_owned(),
        ..line.unwrap_or_else(unread)
    }
}

/// None for a vote that has not passed, and for one valset kept nothing of.
pub async fn read(host: &Host, id: &str) -> Result<Option<Passed>, Error> {
    let Some(vote) = abi::unhex(id) else {
        return Ok(None);
    };
    let asked = valset_contract::ask::Passed { vote };
    let Some(mut kept) = host.query(asked).await? else {
        return Ok(None);
    };
    let vote = open::Vote {
        id: id.to_owned(),
        motion: kept.motion.bytes().to_vec(),
        voters: Vec::new(),
        from: None,
        request: None,
        unasked: Vec::new(),
        answered_at: None,
    };
    let asked_by = match kept.asked_by {
        Some(account) => Some(who::name(host, account).await?),
        None => None,
    };
    let ops = programs_ops(&kept);
    let changes: Vec<&Change> = ops.iter().flat_map(Programs::changes).collect();
    let reasons = reasons(host, &kept, &changes).await?;
    let never_landed = reasons.keys().filter(|name| !kept.left_out.contains(name));
    let never_landed: Vec<String> = never_landed.cloned().collect();
    kept.left_out.extend(never_landed);
    let doings: Vec<Doing<'_>> = ops.iter().flat_map(Programs::doings).collect();
    let names = kept.left_out.iter();
    let left_out = names.map(|name| left_out(name, &doings, reasons.get(name)));
    let left_out = left_out.collect();
    let roles = votes::roles(host, std::iter::once(&vote)).await?;
    Ok(Some(Passed {
        vote: votes::carried(host, &roles, vote).await?,
        asked_by,
        at: kept.at,
        done: kept.done(),
        outcome: kept.decision.outcome,
        left_out,
    }))
}
