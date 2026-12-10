//! A place an agent's conversation is bound to is the agent's `Answer` there in conversations: said
//! as the binding is made, taken back as it is let go, and said once for the bindings made before.
//! A forge change that names the agent its reviewer is where it hears, never a place it answers.
use ::program::{Error, ExecCtx, Principal, QueryCtx, Range, unexpected_reply};
use identity_contract::AccountNumber;
use store::PageRequest;

use crate::Place;
use crate::state::BOUND;

pub(crate) fn say(
    ctx: &ExecCtx,
    agent: AccountNumber,
    place: &Place,
    answering: bool,
) -> Result<(), Error> {
    let in_a_part = matches!(place, Place::Part { .. });
    if in_a_part || (answering && reviews(ctx, agent, place)?) {
        return Ok(());
    }
    let op = ::conversations::Op::Answer {
        resource: place.resource(),
        thread: place.root(),
        answering,
    };
    ctx.emit_as(agent, ::conversations::PROGRAM, &op, ::program::Reply::None);
    Ok(())
}

fn reviews(ctx: &QueryCtx, agent: AccountNumber, place: &Place) -> Result<bool, Error> {
    let resource = place.resource();
    let in_forge = resource.program == forge::PROGRAM;
    let change = forge::change_named(&resource.kind, &resource.id);
    let Some((repo, n)) = change.filter(|_| in_forge) else {
        return Ok(false);
    };
    let asked = forge::Query::Change {
        repo: repo.to_owned(),
        n,
        page: PageRequest::default(),
    };
    let change = match ctx.query(forge::PROGRAM, &asked)? {
        forge::Reply::Change { change, .. } => change,
        other => return Err(unexpected_reply(forge::PROGRAM, "Change", &other)),
    };
    Ok(change.reviewers.contains(&Principal::Account(agent)))
}

pub(crate) fn bound(
    ctx: &ExecCtx,
    from: Option<(AccountNumber, String)>,
    limit: u64,
) -> Result<(), Error> {
    let size = limit.max(1);
    let range = Range::prefix(BOUND.prefix());
    let range = match &from {
        Some(after) => range.after(BOUND.key(after)),
        None => range,
    };
    let rows = BOUND.scan(ctx, range.limit(size))?;
    let next = match rows.len() as u64 == size {
        true => rows.last().map(|(key, _)| key.clone()),
        false => None,
    };
    for ((agent, _), binding) in &rows {
        say(ctx, *agent, &binding.place, true)?;
    }
    ctx.set_return_data(abi::encode(&next));
    Ok(())
}
