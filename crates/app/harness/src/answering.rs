//! A place an agent's conversation is bound to is its `Answer` there, said by harness for it
//! (`AnswerFor`) as it binds an active agent, and taken back as it lets go, whatever its standing.
//! A forge change that names the agent its reviewer is where it hears, never a place it answers.
use ::program::{Error, ExecCtx, Principal, QueryCtx, unexpected_reply};
use identity_contract::{AccountNumber, Standing};
use store::PageRequest;

use crate::Place;
use crate::agents::{harnessed, profile};

pub(crate) fn say(
    ctx: &ExecCtx,
    agent: AccountNumber,
    place: &Place,
    answering: bool,
) -> Result<(), Error> {
    if matches!(place, Place::Part { .. }) {
        return Ok(());
    }
    let me = ctx.env().program.clone();
    let standing = profile(ctx, agent)?
        .as_ref()
        .and_then(|profile| harnessed(profile, &me))
        .map(|(_, standing)| standing);
    let Some(standing) = standing else {
        return Ok(());
    };
    let takes = answering && (standing != Standing::Active || reviews(ctx, agent, place)?);
    if takes {
        return Ok(());
    }
    let op = ::conversations::Op::AnswerFor {
        account: agent,
        resource: place.resource(),
        thread: place.root(),
        answering,
    };
    ctx.emit(::conversations::PROGRAM, &op, ::program::Reply::None);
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
