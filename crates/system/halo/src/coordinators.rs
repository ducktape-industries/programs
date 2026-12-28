//! The coordinators the network's nodes meet at: the validators' vote names the whole list, each a
//! node key and the host:port it takes halo links on over UDP, and each change raises the sequence
//! by one, from where the founding left it.

use ::program::{Error, ExecCtx, QueryCtx, invalid};
use halo_contract::tables::COORDINATORS;

use crate::placements::voted;
use crate::{Coordinator, Coordinators, MAX_PAGE};

pub(crate) const KEY: usize = 32;

pub(crate) fn found(ctx: &ExecCtx, founded: Coordinators) -> Result<(), Error> {
    listable(&founded.list)?;
    COORDINATORS.put(ctx, &founded);
    Ok(())
}

pub(crate) fn name(ctx: &ExecCtx, list: Vec<Coordinator>) -> Result<(), Error> {
    ctx.env().authority().map_err(|_| {
        voted(
            ctx,
            "the network's coordinators are named by the validators' vote",
        )
    })?;
    listable(&list)?;
    let held = coordinators(ctx)?;
    let sequence = held.sequence + 1;
    COORDINATORS.put(ctx, &Coordinators { sequence, list });
    Ok(())
}

/// A key listed already is listed at the address named now; the sequence stays where nothing changes.
pub(crate) fn change(
    ctx: &ExecCtx,
    add: Vec<Coordinator>,
    remove: Vec<Vec<u8>>,
) -> Result<(), Error> {
    let held = coordinators(ctx)?.list;
    let mut list = held.clone();
    list.retain(|coordinator| !remove.contains(&coordinator.key));
    for added in add {
        match list.iter_mut().find(|listed| listed.key == added.key) {
            Some(listed) => *listed = added,
            None => list.push(added),
        }
    }
    match list == held {
        true => Ok(()),
        false => name(ctx, list),
    }
}

pub(crate) fn coordinators(ctx: &QueryCtx) -> Result<Coordinators, Error> {
    Ok(COORDINATORS.get(ctx)?.unwrap_or_default())
}

fn listable(list: &[Coordinator]) -> Result<(), Error> {
    if list.len() > MAX_PAGE as usize {
        return Err(invalid(format!(
            "a network lists at most {MAX_PAGE} coordinators, not {}",
            list.len()
        )));
    }
    for (at, coordinator) in list.iter().enumerate() {
        if coordinator.key.len() != KEY {
            return Err(invalid(format!(
                "a coordinator's key is a {KEY}-byte node key, not {} bytes",
                coordinator.key.len()
            )));
        }
        let addressed = coordinator
            .at
            .rsplit_once(':')
            .is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok());
        if !addressed {
            return Err(invalid(format!(
                "a coordinator is reached at host:port, not {:?}",
                coordinator.at
            )));
        }
        let repeated = list[..at].iter().any(|held| held.key == coordinator.key);
        if repeated {
            return Err(invalid(format!(
                "the coordinator {} is listed twice",
                abi::hex(&coordinator.key)
            )));
        }
    }
    Ok(())
}
