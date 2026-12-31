//! Whom what a guest, a person or agent of a linked network, says here passes the turn to where this
//! network has one agent answer its guests (identity's `GuestsAnsweredBy`): to that agent, whomever
//! here the words were written to, wherever its program says that the place is that agent's.
use ::program::{Error, Principal, QueryCtx};
use identity_role::{AccountNumber, Moderation as _};
use messaging_trait::Resource;
use messaging_trait::foreign::is_foreign;

use crate::agents::answers;
use crate::turn::Turn;

/// The agent named to answer guests, where `from` is one.
pub(crate) fn named_for(
    ctx: &QueryCtx,
    from: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    match is_foreign(from) {
        true => ctx.guests_answered_by(),
        false => Ok(None),
    }
}

/// The agent that answers `from` in place of every other: the one named, where it does answer them.
pub(crate) fn answerer_of(
    ctx: &QueryCtx,
    from: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    let Some(named) = named_for(ctx, from)? else {
        return Ok(None);
    };
    let answers_them = answers(ctx, named, &Principal::Account(from))?;
    Ok(answers_them.then_some(named))
}

pub(crate) fn passed(
    ctx: &QueryCtx,
    author: Option<AccountNumber>,
    place: &Resource,
    turn: Turn,
) -> Result<Turn, Error> {
    let Some(guest) = author else {
        return Ok(turn);
    };
    let Some(answerer) = answerer_of(ctx, guest)? else {
        return Ok(turn);
    };
    let guest = Principal::Account(guest);
    let hears_the_place = crate::conversations::is_a_talk_with(ctx, answerer, place)?;
    if !hears_the_place {
        return Ok(turn);
    }
    let meant = turn.clone().takers();
    let mut takers = Vec::new();
    for agent in &meant {
        let is_its_own = is_foreign(*agent) || answers(ctx, *agent, &guest)?;
        let taker = if is_its_own { *agent } else { answerer };
        if !takers.contains(&taker) {
            takers.push(taker);
        }
    }
    Ok(match takers == meant {
        true => turn,
        false => Turn::Tagged(takers),
    })
}
