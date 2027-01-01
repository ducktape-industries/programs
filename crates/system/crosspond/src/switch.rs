//! The switch for the channel that people of this network and of another one share, as the link to it shows
//! it: `channel/<network>/<scheme>/<authority>` (crosspond-contract's `offered`).
use ::program::preview::LinkAction;
use ::program::{AccountNumber, Error, QueryCtx};
use crosspond_contract::offered::{CHANNEL, MESSAGES, Offered, Stands, TURN_OFF, TURN_ON, voted};

use crate::queries::{linked_with, name_of_network, role_from};
use crate::rules::open_links;
use crate::state::{OFFERED, REACHING};

/// The network the switch is for with the name it goes by here, none for one that a link only says is.
fn shown(ctx: &QueryCtx, path: &[String]) -> Result<Option<(Offered, String)>, Error> {
    let Some((kind, rest)) = path.split_first() else {
        return Ok(None);
    };
    let Some(offered) = Offered::read(rest).filter(|_| kind == CHANNEL) else {
        return Ok(None);
    };
    let name = match open_links(ctx, offered.network)?.is_empty() {
        true => OFFERED.get(ctx, &offered.network)?.map(|offer| offer.name),
        false => Some(name_of_network(ctx, &offered.network)?),
    };
    Ok(name.map(|name| (offered, crate::rules::holders::quoted(&name))))
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    Ok(shown(ctx, path)?.map(|(_, name)| format!("Chat with {name}")))
}

/// What `reader` may send from the switch as it stands now.
pub(crate) fn actions(
    ctx: &QueryCtx,
    path: &[String],
    reader: AccountNumber,
) -> Result<Vec<LinkAction>, Error> {
    let Some((offered, name)) = shown(ctx, path)? else {
        return Ok(Vec::new());
    };
    let network = offered.network;
    let role = role_from(ctx, network, MESSAGES.to_owned())?;
    let is_linked = !open_links(ctx, network)?.is_empty();
    let tie = linked_with(ctx, network)?;
    let reaching = REACHING.get(ctx, &network)?;
    let turn_on = || {
        let note = format!(
            "Opens one channel that this network and {name} share. Everyone in either of them can read it and write in it."
        );
        voted(ctx, reader, TURN_ON, offered.opens(MESSAGES).into(), note)
    };
    let turn_off = || {
        let note = format!(
            "Nothing new goes between this network and {name} in the channel they share. What was written there stays."
        );
        voted(ctx, reader, TURN_OFF, vec![offered.shuts(MESSAGES)], note)
    };
    Ok(
        match Stands::of(&role, (is_linked, tie.as_ref()), reaching.as_ref()) {
            Stands::Off | Stands::Ended => vec![turn_on()?],
            Stands::Connecting | Stands::On => vec![turn_off()?],
            Stands::Failed(_) => vec![offered.tries_again(ctx)?, turn_off()?],
        },
    )
}
