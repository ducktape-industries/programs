//! What valset announces at the subscriptions role: the web app and the core the validators' vote took
//! up, newer rules as they begin, and what came of a vote on an op for a role's program, so whoever
//! waits for one hears of it and need not ask.
use ::program::{Error, ExecCtx};
use scheduler_role::run_apart;
use store::ends::WaitEnd;
use subscriptions_trait::{Announced, announcement, seated};
use valset_contract::{ADOPTED_KIND, Adopted, VOTED_KIND, VoteCame, VoteEnd};

use crate::rules::named;
use crate::{Motion, OBJECT, schedule};

const WEB: &str = "web";
const CORE: &str = "core";
const RULES: &str = "rules";

pub(crate) fn end(path: &[String]) -> Option<WaitEnd> {
    let [adopted] = path else {
        return None;
    };
    [WEB, CORE, RULES]
        .contains(&adopted.as_str())
        .then_some(WaitEnd::Comes)
}

/// Has newer rules announced at the block they begin at.
pub(crate) fn once_they_begin(ctx: &ExecCtx, from: u64) -> Result<(), Error> {
    if seated(ctx).is_none() {
        return Ok(());
    }
    schedule::book(ctx, from, &crate::Op::Begun)
}

pub(crate) fn begun(ctx: &ExecCtx) -> Result<(), Error> {
    if let Some(rules) = schedule::in_force(ctx, ctx.env().height)? {
        announce(ctx, &Adopted::Rules(rules));
    }
    Ok(())
}

pub(crate) fn announce(ctx: &ExecCtx, adopted: &Adopted) {
    let (below, text) = match adopted {
        Adopted::Web(_) => (WEB, "the workspace put up a web app"),
        Adopted::Core(_) => (CORE, "the workspace chose what its computers run"),
        Adopted::Rules(_) => (RULES, "newer rules began"),
    };
    let event = abi::encode(adopted);
    say(ctx, &[below], ADOPTED_KIND, text.to_owned(), event);
}

pub(crate) fn vote_end(ctx: &ExecCtx, motion: &Motion, came: VoteCame) {
    let Motion::Role { role, op } = motion else {
        return;
    };
    let text = match &came {
        VoteCame::Applied | VoteCame::GoesOn(_) => "it was approved, and its op applied".to_owned(),
        VoteCame::Refused { why } => format!("it was approved, and its op was refused: {why}"),
        VoteCame::Dropped { why } => why.clone(),
    };
    let id = abi::hex(&named(ctx, motion));
    let end = VoteEnd {
        role: role.clone(),
        op: op.clone(),
        came,
    };
    say(ctx, &[OBJECT, &id], VOTED_KIND, text, abi::encode(&end));
}

fn say(ctx: &ExecCtx, below: &[&str], kind: &str, text: String, event: Vec<u8>) {
    let address = ducklink::path(&ctx.env().program, below);
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: kind.to_owned(),
        by: None,
        text,
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    };
    if let Some((subscriptions, announce)) = announcement(ctx, announced) {
        run_apart(ctx, subscriptions, announce);
    }
}
