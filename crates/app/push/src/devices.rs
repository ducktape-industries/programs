//! The home network's sealed registrations. The frame owns the device identity, and identity owns its current membership.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::{Query as Identity, Reply as Answer};
use program::{
    AccountNumber, Error, ExecCtx, QueryCtx, invalid, unauthorized, unexpected_reply, wrong_state,
};
use store::{Item, Map, PageRequest, PageResponse};

use crate::{Key, ROUTE};

pub(crate) const DEVICES: Map<(AccountNumber, Vec<u8>), Registration> = Map::new("devices/");
pub const ORDER: Item<u64> = Item::new("order");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Registration {
    pub generation: u64,
    pub sender: Key,
    pub order: u64,
    pub sealed: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Device {
    pub key: Vec<u8>,
    pub registration: Registration,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Retired {
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub sealed: [u8; 32],
}

pub use push_contract::{Address, Token};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Contact {
    pub recipient: Key,
    pub token: Vec<u8>,
    pub same_address: [u8; 32],
}

#[derive(BorshSerialize, BorshDeserialize)]
pub struct Enrollment {
    pub network: Vec<u8>,
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub generation: u64,
    pub sender: Key,
    pub contact: Contact,
}

impl Enrollment {
    pub fn seal(
        &self,
        program: &str,
        random: &delivery::Seeds,
    ) -> Result<Vec<u8>, delivery::Refused> {
        let recipient = delivery::node_recipient(&self.sender)?;
        let letter = abi::encode(&(program.to_owned(), abi::encode(self)));
        delivery::seal(recipient, random, &letter)
    }
}

#[derive(BorshSerialize, BorshDeserialize)]
pub struct Locator {
    network: Vec<u8>,
    account: AccountNumber,
    device: Vec<u8>,
    generation: u64,
    change: u64,
}

impl Locator {
    pub fn open(
        pending: delivery::Pending,
        sealed: &[u8],
        network: &[u8],
        account: AccountNumber,
        key: &[u8],
        generation: u64,
    ) -> Option<u64> {
        let bytes = pending.accept(sealed).ok()?;
        let letter: Self = abi::decode(&bytes).ok()?;
        let matches = letter.network == network
            && letter.account == account
            && letter.device == key
            && letter.generation == generation;
        matches.then_some(letter.change)
    }
}

impl Device {
    pub fn retired(&self, ctx: &QueryCtx, account: AccountNumber) -> Retired {
        Retired {
            account,
            key: self.key.clone(),
            sealed: ctx.sha256(self.registration.sealed.as_slice()),
        }
    }

    pub fn locator(&self, network: &[u8], account: AccountNumber, change: u64) -> Vec<u8> {
        abi::encode(&Locator {
            network: network.to_vec(),
            account,
            device: self.key.clone(),
            generation: self.registration.generation,
            change,
        })
    }

    pub fn contact(
        &self,
        network: &[u8],
        account: AccountNumber,
        opened: &[u8],
    ) -> Option<Contact> {
        let letter: Enrollment = abi::decode(opened).ok()?;
        let matches = letter.network == network
            && letter.account == account
            && letter.key == self.key
            && letter.generation == self.registration.generation
            && letter.sender == self.registration.sender;
        matches.then_some(letter.contact)
    }
}

fn generation(ctx: &QueryCtx, key: &[u8]) -> Result<u64, Error> {
    let env = ctx.env();
    let target = env.role(abi::role::IDENTITY)?;
    match ctx.query(target, &Identity::Generation { key: key.to_vec() })? {
        Answer::Generation(n) => Ok(n),
        other => Err(unexpected_reply(target, "Generation", &other)),
    }
}

fn signing(ctx: &ExecCtx) -> Result<(AccountNumber, Vec<u8>), Error> {
    let env = ctx.env();
    let key = env.signer()?;
    let account = ctx.sender_account()?;
    let target = env.role(abi::role::IDENTITY)?;
    match ctx.query(target, &Identity::OfKey { key: key.clone() })? {
        Answer::Number(Some(owner)) if owner == account => Ok((account, key)),
        Answer::Number(_) => Err(unauthorized(
            "only a device of the acting account can register",
        )),
        other => Err(unexpected_reply(target, "OfKey", &other)),
    }
}

pub(crate) fn register(ctx: &ExecCtx, sender: Key, sealed: Vec<u8>) -> Result<(), Error> {
    let device = signing(ctx)?;
    if ROUTE.get(ctx)?.map(|route| route.key) != Some(sender) {
        return Err(wrong_state("seal to the home network's current sender"));
    }
    if sealed.is_empty() {
        return Err(invalid("a device needs a sealed registration"));
    }
    let generation = generation(ctx, &device.1)?;
    let order = ORDER
        .get(ctx)?
        .unwrap_or_default()
        .checked_add(1)
        .ok_or_else(|| wrong_state("push enrollment order exhausted"))?;
    ORDER.put(ctx, &order);
    DEVICES.put(
        ctx,
        &device,
        &Registration {
            generation,
            sender,
            order,
            sealed,
        },
    );
    Ok(())
}

pub(crate) fn unregister(ctx: &ExecCtx) -> Result<(), Error> {
    let device = signing(ctx)?;
    DEVICES.remove(ctx, &device);
    Ok(())
}

pub(crate) fn retire_gone(ctx: &ExecCtx, wakes: &[Retired], gone: &[u32]) -> Result<(), Error> {
    for position in gone {
        let Some(device) = wakes.get(*position as usize) else {
            continue;
        };
        let at = (device.account, device.key.clone());
        let Some(row) = DEVICES.get(ctx, &at)? else {
            continue;
        };
        if ctx.sha256(row.sealed.as_slice()) == device.sealed {
            DEVICES.remove(ctx, &at);
        }
    }
    Ok(())
}

pub(crate) fn devices(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: PageRequest,
) -> Result<PageResponse<Device>, Error> {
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
    let route = ROUTE.get(ctx)?;
    let mut page = DEVICES
        .range_of(ctx, &account, &page)?
        .map(|((_, key), registration)| Device { key, registration });
    let mut live = Vec::new();
    if let (Some(owner), Some(route)) = (active, route) {
        for device in page.items {
            let belongs = device.registration.sender == route.key && owner.holds(&device.key);
            if !belongs {
                continue;
            }
            if device.registration.generation == generation(ctx, &device.key)? {
                live.push(device);
            }
        }
    }
    page.items = live;
    Ok(page)
}
