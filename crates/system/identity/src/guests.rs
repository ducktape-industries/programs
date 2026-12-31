//! Who answers the people and agents of other networks: the one agent this network names for it, which
//! alone hears them from then on, or nobody named, and every agent that wasn't narrowed hears them.
use ::program::{Error, ExecCtx, QueryCtx, invalid};
use store::Item;

use crate::operators::moderating;
use crate::refusals::{called, voted};
use crate::rules::account;
use crate::{AccountNumber, Nature};

pub(crate) const GUESTS_ANSWERED_BY: Item<AccountNumber> = Item::new("guests-answered-by");

pub(crate) fn answered_by(ctx: &ExecCtx, agent: Option<AccountNumber>) -> Result<(), Error> {
    if !moderating(ctx)? {
        return Err(voted(
            ctx,
            "who answers the people of other networks is named by this network's operators (Operators names them) or by the validators' vote".into(),
        ));
    }
    let Some(agent) = agent else {
        GUESTS_ANSWERED_BY.remove(ctx);
        return Ok(());
    };
    let is_an_agent = matches!(account(ctx, agent)?.nature(), Some(Nature::Agent { .. }));
    if !is_an_agent {
        return Err(invalid(format!(
            "{} is no agent, so it would answer nobody: name an agent of this network",
            called(ctx, agent)?
        )));
    }
    GUESTS_ANSWERED_BY.put(ctx, &agent);
    Ok(())
}

/// Whether what a guest says is another agent's to hear than this one.
pub(crate) fn go_past(ctx: &QueryCtx, agent: AccountNumber) -> Result<bool, Error> {
    let named = GUESTS_ANSWERED_BY.get(ctx)?;
    Ok(named.is_some_and(|named| named != agent))
}
