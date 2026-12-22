//! The places each agent answers: where a conversation of an active agent is bound, kept here as it
//! binds and let go as it lets go. The turn reads them for a person's untagged word. A forge change
//! that names the agent its reviewer is where it hears, never a place it answers.
use ::program::{Error, ExecCtx, Principal, QueryCtx, unexpected_reply};
use conversations_contract::Resource;
use identity_contract::{AccountNumber, Standing};
use store::{Map, PageRequest};

use crate::Place;
use crate::agents::{harnessed, profile};
use crate::turn::Answering;

pub const ANSWERS: Map<(String, Option<u64>, AccountNumber), u64> = Map::new("answers/");

pub(crate) fn say(
    ctx: &ExecCtx,
    agent: AccountNumber,
    place: &Place,
    answering: bool,
) -> Result<(), Error> {
    if matches!(place, Place::Part { .. }) {
        return Ok(());
    }
    let key = (place.resource().key(), place.root(), agent);
    if !answering {
        ANSWERS.remove(ctx, &key);
        return Ok(());
    }
    let me = ctx.env().program.clone();
    let standing = profile(ctx, agent)?
        .as_ref()
        .and_then(|profile| harnessed(profile, &me))
        .map(|(_, standing)| standing);
    let active = standing == Some(Standing::Active);
    if !active || reviews(ctx, agent, place)? {
        return Ok(());
    }
    if !ANSWERS.has(ctx, &key) {
        ANSWERS.put(ctx, &key, &ctx.env().height);
    }
    Ok(())
}

pub(crate) fn at(ctx: &QueryCtx, root_key: &str, thread: Option<u64>) -> Result<Answering, Error> {
    let resource = Resource::of_key(root_key).map(|resource| resource.key());
    let mut around = Vec::new();
    if thread.is_some() {
        around.push((root_key.to_owned(), None));
    }
    if let Some(resource) = resource.filter(|resource| resource != root_key) {
        around.push((resource, None));
    }
    let mut around_it_nearest_first = Vec::new();
    for part in around {
        around_it_nearest_first.push(in_the_order_they_said_so(ctx, part)?);
    }
    Ok(Answering {
        at_its_part: in_the_order_they_said_so(ctx, (root_key.to_owned(), thread))?,
        around_it_nearest_first,
    })
}

pub(crate) fn respell(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let batch = ANSWERS.range(ctx, page)?;
    for ((key, root, agent), height) in batch.items {
        let spelled = crate::place_names::root_key(ctx, &key)?;
        if spelled == key {
            continue;
        }
        ANSWERS.remove(ctx, &(key, root, agent));
        let moved = (spelled, root, agent);
        let first = ANSWERS
            .get(ctx, &moved)?
            .map_or(height, |held| held.min(height));
        ANSWERS.put(ctx, &moved, &first);
    }
    Ok(batch.next)
}

fn in_the_order_they_said_so(
    ctx: &QueryCtx,
    part: (String, Option<u64>),
) -> Result<Vec<AccountNumber>, Error> {
    let mut said = ANSWERS.scan(ctx, ANSWERS.prefix_of(&part))?;
    said.sort_by_key(|(key, height)| (*height, key.2));
    Ok(said.into_iter().map(|(key, _)| key.2).collect())
}

fn reviews(ctx: &QueryCtx, agent: AccountNumber, place: &Place) -> Result<bool, Error> {
    let resource = place.resource();
    let in_forge = ctx.same_program(&resource.program, forge_contract::PROGRAM)?;
    let change = forge_contract::change_named(&resource.kind, &resource.id);
    let Some((repo, n)) = change.filter(|_| in_forge) else {
        return Ok(false);
    };
    let asked = forge_contract::Query::Change {
        repo: repo.to_owned(),
        n,
        page: PageRequest::default(),
    };
    let change = match ctx.query(forge_contract::PROGRAM, &asked)? {
        forge_contract::Reply::Change { change, .. } => change,
        other => return Err(unexpected_reply(forge_contract::PROGRAM, "Change", &other)),
    };
    Ok(change.reviewers.contains(&Principal::Account(agent)))
}
