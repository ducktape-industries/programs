//! The switch for the code of another network, as the link to it shows it:
//! `code/<network>/<scheme>/<authority>/<repository>` (crosspond-contract's `offered`).
use ::program::preview::{LinkAction, LinkOp};
use ::program::{AccountNumber, Error, QueryCtx};
use crosspond_contract::offered::{
    self, GET_NEWER, Offered, TRY_AGAIN, TURN_OFF, TURN_ON, by, voted,
};

use crate::rules::{PORT, copied};
use crate::{CODE, Copied, Copying, Op, copy_name};

/// The repository the switch is for, and what is known here of its network.
struct Shown {
    offered: Offered,
    known: offered::Shown,
    repo: String,
}

fn shown(ctx: &QueryCtx, path: &[String]) -> Result<Option<Shown>, Error> {
    let [kind, network @ .., repo] = path else {
        return Ok(None);
    };
    let Some(offered) = Offered::read(network).filter(|_| kind == CODE) else {
        return Ok(None);
    };
    let known = offered.shown(ctx)?;
    Ok(known.map(|known| Shown {
        offered,
        known,
        repo: repo.clone(),
    }))
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    Ok(shown(ctx, path)?.map(|shown| format!("Code from {}", shown.known.name)))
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
    let Some(Copied { local, stands, .. }) =
        copied(ctx, shown.offered.network, shown.repo.clone())?
    else {
        return Ok(vec![turn_on(ctx, &shown, reader)?]);
    };
    let syncs = |label: &str| LinkAction {
        label: label.to_owned(),
        sends: vec![LinkOp {
            program: ctx.env().program.clone(),
            op: abi::encode(&Op::Sync { local }),
        }],
    };
    let first = match stands {
        Copying::LinkClosed | Copying::Shut => return Ok(vec![turn_on(ctx, &shown, reader)?]),
        Copying::Connecting if shown.known.why.is_some() => Some(shown.offered.tries_again(ctx)?),
        Copying::Connecting | Copying::Syncing => None,
        Copying::InStep => Some(syncs(GET_NEWER)),
        Copying::Failed { .. } => Some(syncs(TRY_AGAIN)),
    };
    let last = turn_off(ctx, &shown, reader)?;
    Ok(first.into_iter().chain([last]).collect())
}

/// forge-sync refuses what comes of a copy while its role is shut to that network, so the role opens first.
fn turn_on(ctx: &QueryCtx, shown: &Shown, reader: AccountNumber) -> Result<LinkAction, Error> {
    let Shown {
        offered,
        known,
        repo,
    } = shown;
    let name = &known.name;
    let copies = Op::Copy {
        network: offered.network,
        repo: repo.clone(),
        local: copy_name(name, repo),
    };
    let [reaches, takes] = offered.opens(PORT);
    let note = format!(
        "Copies the code {name} keeps as {repo} into Forge here, as it stands now, where everyone in this network can read it. What {name} changes later comes only when somebody asks for it."
    );
    voted(
        ctx,
        reader,
        TURN_ON,
        vec![reaches, takes, by(PORT, &copies)],
        note,
    )
}

fn turn_off(ctx: &QueryCtx, shown: &Shown, reader: AccountNumber) -> Result<LinkAction, Error> {
    let Shown {
        offered,
        known,
        repo,
    } = shown;
    let ends = Op::EndCopy {
        network: offered.network,
        repo: repo.clone(),
    };
    let note = format!(
        "Nothing newer of the code {} keeps as {repo} comes here. The copy in Forge is archived, and can still be read.",
        known.name
    );
    voted(ctx, reader, TURN_OFF, vec![by(PORT, &ends)], note)
}
