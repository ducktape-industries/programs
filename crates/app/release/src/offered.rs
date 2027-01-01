//! The switch for the updates of another network, as the link to it shows it:
//! `from/<network>/<scheme>/<authority>` (crosspond-contract's `offered`).
use ::program::preview::LinkAction;
use ::program::{AccountNumber, Error, QueryCtx};
use abi::role;
use crosspond_contract::offered::{Offered, TURN_OFF, TURN_ON, by, voted};

use crate::confirming::called_over;
use crate::{FROM, Followed, Following, Op, ROLE, STABLE, rules, wanted};

/// What is known here of the network the switch is for.
struct Shown {
    offered: Offered,
    name: String,
    /// Why the last try opened no link to it.
    why: Option<String>,
}

/// None for a network that a link only says is there, and where another program than crosspond links the
/// networks here: a press sends crosspond's own ops (`Reach`, `Decide`). A network gives crosspond what name
/// it likes, so programs says which one it runs under.
fn shown(ctx: &QueryCtx, path: &[String]) -> Result<Option<Shown>, Error> {
    let Some((kind, rest)) = path.split_first() else {
        return Ok(None);
    };
    let Some(offered) = Offered::read(rest).filter(|_| kind == FROM) else {
        return Ok(None);
    };
    let crosspond = ctx.runs_as(crosspond_contract::PROGRAM)?;
    if ctx.env().roles.get(role::CROSSPOND) != Some(&crosspond) {
        return Ok(None);
    }
    if let Some(unlinked) = offered.unlinked(ctx)? {
        return Ok(Some(Shown {
            offered,
            name: unlinked.name,
            why: unlinked.why,
        }));
    }
    for link in crosspond_trait::links_to(ctx, offered.network)? {
        if crosspond_trait::is_open(ctx, link)? {
            return Ok(Some(Shown {
                offered,
                name: called_over(ctx, link)?,
                why: None,
            }));
        }
    }
    Ok(None)
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    Ok(shown(ctx, path)?.map(|shown| format!("Updates from {}", shown.name)))
}

/// What `reader` may send from the switch as it stands now.
pub(crate) fn actions(
    ctx: &QueryCtx,
    path: &[String],
    reader: AccountNumber,
) -> Result<Vec<LinkAction>, Error> {
    let Some(shown) = shown(ctx, path)? else {
        return Ok(Vec::new());
    };
    let followed = wanted::followed(ctx, shown.offered.network, STABLE.to_owned())?;
    Ok(match followed.map(|Followed { state, .. }| state) {
        None | Some(Some(Following::LinkClosed)) => vec![turn_on(ctx, &shown, reader)?],
        Some(None) if shown.why.is_some() => {
            vec![
                shown.offered.tries_again(ctx)?,
                turn_off(ctx, &shown, reader)?,
            ]
        }
        Some(_) => vec![turn_off(ctx, &shown, reader)?],
    })
}

/// release refuses to follow while its role is shut to that network, and programs to let it install before
/// it asks, which it does as it follows: so the order is theirs.
fn turn_on(ctx: &QueryCtx, shown: &Shown, reader: AccountNumber) -> Result<LinkAction, Error> {
    let Shown { offered, name, .. } = shown;
    let follows = Op::FollowNetwork {
        network: offered.network,
        channel: STABLE.to_owned(),
        auto: true,
        ring: Some(reader),
    };
    let lets_it = programs_role::Op::LetUpdate {
        account: rules::own_account(ctx)?,
        may: true,
    };
    let [reaches, takes] = offered.opens(ROLE);
    let parts = vec![
        reaches,
        takes,
        by(ROLE, &follows),
        by(role::PROGRAMS, &lets_it),
    ];
    let note = format!(
        "New versions of the apps here that {name} makes install by themselves, security fixes among them. From then on {name} decides how those apps change."
    );
    voted(ctx, reader, TURN_ON, parts, note)
}

fn turn_off(ctx: &QueryCtx, shown: &Shown, reader: AccountNumber) -> Result<LinkAction, Error> {
    let Shown { offered, name, .. } = shown;
    let unfollows = Op::UnfollowNetwork {
        network: offered.network,
        channel: STABLE.to_owned(),
    };
    let note = format!(
        "New versions from {name} no longer come by themselves, fixes for security holes included. The apps here stay as they are."
    );
    voted(ctx, reader, TURN_OFF, vec![by(ROLE, &unfollows)], note)
}
