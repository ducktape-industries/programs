//! The switch for the updates of another network, as the link to it shows it:
//! `from/<network>/<scheme>/<authority>` (crosspond-contract's `offered`).
use ::program::preview::LinkAction;
use ::program::{AccountNumber, Error, QueryCtx};
use abi::role;
use crosspond_contract::offered::{self, Offered, TURN_OFF, TURN_ON, by, voted};

use crate::{FROM, Followed, Following, Op, ROLE, STABLE, rules, wanted};

/// The network the switch is for, and what is known here of it.
struct Shown {
    offered: Offered,
    known: offered::Shown,
}

fn shown(ctx: &QueryCtx, path: &[String]) -> Result<Option<Shown>, Error> {
    let Some((kind, rest)) = path.split_first() else {
        return Ok(None);
    };
    let Some(offered) = Offered::read(rest).filter(|_| kind == FROM) else {
        return Ok(None);
    };
    let known = offered.shown(ctx)?;
    Ok(known.map(|known| Shown { offered, known }))
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    Ok(shown(ctx, path)?.map(|shown| format!("Updates from {}", shown.known.name)))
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
        Some(None) if shown.known.why.is_some() => {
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
    let Shown { offered, known } = shown;
    let name = &known.name;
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
    let Shown { offered, known } = shown;
    let name = &known.name;
    let unfollows = Op::UnfollowNetwork {
        network: offered.network,
        channel: STABLE.to_owned(),
    };
    let note = format!(
        "New versions from {name} no longer come by themselves, fixes for security holes included. The apps here stay as they are."
    );
    voted(ctx, reader, TURN_OFF, vec![by(ROLE, &unfollows)], note)
}
