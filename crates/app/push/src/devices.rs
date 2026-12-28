//! The home network's sealed registrations. The frame owns the device identity, and identity owns its current membership.
use abi::open::Open;
use identity_contract::{Query as Identity, Reply as Answer};
pub use push_contract::devices::*;
pub use push_contract::{Enrollment, Holder, Registration, Sealed};

use program::{
    AccountNumber, Error, ExecCtx, QueryCtx, invalid, unauthorized, unexpected_reply, wrong_state,
};

use store::{Item, Map, PageRequest, PageResponse};

use crate::send::sending;
use crate::{Key, ROUTED};

pub(crate) const DEVICES: Map<(AccountNumber, Vec<u8>), Registration> = Map::new("devices/");
pub const ORDER: Item<u64> = Item::new("order");

fn generation(ctx: &QueryCtx, key: &[u8]) -> Result<u64, Error> {
    let env = ctx.env();
    let target = env.role(abi::role::IDENTITY)?;
    match ctx.query(target, &Identity::Generation { key: key.to_vec() })? {
        Answer::Generation(n) => Ok(n),
        other => Err(unexpected_reply(target, "Generation", &other)),
    }
}

pub(crate) fn signing(ctx: &ExecCtx) -> Result<(AccountNumber, Vec<u8>), Error> {
    let env = ctx.env();
    let key = env.signer()?;
    let account = ctx.sender_account()?;
    let target = env.role(abi::role::IDENTITY)?;
    match ctx.query(target, &Identity::OfKey { key: key.clone() })? {
        Answer::Number(Some(owner)) if owner == account => Ok((account, key)),
        Answer::Number(_) => Err(unauthorized(
            "a device enrolls and speaks for itself alone, signing with its own key: its person does this in the app on that device",
        )),
        other => Err(unexpected_reply(target, "OfKey", &other)),
    }
}

pub(crate) fn next_order(ctx: &ExecCtx) -> Result<u64, Error> {
    let order = ORDER
        .get(ctx)?
        .unwrap_or_default()
        .checked_add(1)
        .ok_or_else(|| wrong_state("push enrollment order exhausted"))?;
    ORDER.put(ctx, &order);
    Ok(order)
}

pub(crate) fn registered(
    ctx: &ExecCtx,
    key: &[u8],
    sender: Key,
    sealed: Sealed<Open<Enrollment>>,
) -> Result<Registration, Error> {
    let sealed = sealed.bytes;
    if ROUTED.get(ctx)?.map(|route| route.key) != Some(sender) {
        return Err(wrong_state(
            "another computer sends for this network now: seal to the key Routed answers",
        ));
    }
    if sealed.is_empty() {
        return Err(invalid(
            "sealed is empty: seal the enrollment to the key Routed answers",
        ));
    }
    Ok(Registration {
        generation: generation(ctx, key)?,
        sender,
        order: next_order(ctx)?,
        sealed,
    })
}

pub(crate) fn enroll(
    ctx: &ExecCtx,
    sender: Key,
    sealed: Sealed<Open<Enrollment>>,
) -> Result<(), Error> {
    let device = signing(ctx)?;
    let registration = registered(ctx, &device.1, sender, sealed)?;
    DEVICES.put(ctx, &device, &registration);
    Ok(())
}

pub(crate) fn unregister(ctx: &ExecCtx) -> Result<(), Error> {
    let device = signing(ctx)?;
    DEVICES.remove(ctx, &device);
    crate::cards::drop_device(ctx, &device)
}

pub(crate) fn retire_gone(ctx: &ExecCtx, wakes: &[Retired], gone: &[u32]) -> Result<(), Error> {
    for position in gone {
        let Some(device) = wakes.get(*position as usize) else {
            continue;
        };
        if !drop_sealed(ctx, device)? {
            let at = (device.account, device.key.clone());
            crate::cards::drop_sealed(ctx, &at, &device.sealed)?;
        }
    }
    Ok(())
}

pub(crate) fn dropped(ctx: &ExecCtx, devices: &[Retired]) -> Result<(), Error> {
    sending(ctx)?;
    for device in devices {
        drop_sealed(ctx, device)?;
    }
    Ok(())
}

fn drop_sealed(ctx: &ExecCtx, device: &Retired) -> Result<bool, Error> {
    let at = (device.account, device.key.clone());
    let row = DEVICES.get(ctx, &at)?;
    let stands = row.is_some_and(|row| ctx.sha256(row.sealed.as_slice()) == device.sealed);
    if stands {
        DEVICES.remove(ctx, &at);
    }
    Ok(stands)
}

/// Whom a sealed registration still stands for: an account that acts, under the route's sender.
pub(crate) struct Standing {
    owner: identity_contract::Account,
    sender: Key,
}

impl Standing {
    pub(crate) fn of(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Standing>, Error> {
        let env = ctx.env();
        let target = env.role(abi::role::IDENTITY)?;
        let owner = match ctx.query(target, &Identity::Get { number: account })? {
            Answer::Account(owner) => owner,
            other => return Err(unexpected_reply(target, "Get", &other)),
        };
        let active = owner.filter(|owner| {
            !matches!(
                owner.control,
                identity_contract::Control::Program {
                    life: identity_contract::Life::Suspended { .. },
                    ..
                }
            )
        });
        let sender = ROUTED.get(ctx)?.map(|route| route.key);
        Ok(active
            .zip(sender)
            .map(|(owner, sender)| Standing { owner, sender }))
    }

    pub(crate) fn holds(
        &self,
        ctx: &QueryCtx,
        key: &[u8],
        registration: &Registration,
    ) -> Result<bool, Error> {
        let belongs = registration.sender == self.sender && self.owner.holds(key);
        match belongs {
            true => Ok(registration.generation == generation(ctx, key)?),
            false => Ok(false),
        }
    }
}

pub(crate) fn seen_to(
    ctx: &QueryCtx,
    account: AccountNumber,
    key: &[u8],
) -> Result<Option<Key>, Error> {
    let Some(standing) = Standing::of(ctx, account)? else {
        return Ok(None);
    };
    let registered = DEVICES.scan(ctx, DEVICES.prefix_of(&account))?;
    let others = (registered.into_iter()).filter(|((_, device), _)| device != key);
    for ((_, device), registration) in others {
        if standing.holds(ctx, &device, &registration)? {
            return Ok(Some(standing.sender));
        }
    }
    Ok(None)
}

pub(crate) fn devices(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: PageRequest,
) -> Result<PageResponse<Device>, Error> {
    let standing = Standing::of(ctx, account)?;
    let mut page = DEVICES
        .range_of(ctx, &account, &page)?
        .map(|((_, key), registration)| Device { key, registration });
    let mut live = Vec::new();
    if let Some(standing) = standing {
        for device in page.items {
            if standing.holds(ctx, &device.key, &device.registration)? {
                live.push(device);
            }
        }
    }
    page.items = live;
    Ok(page)
}
