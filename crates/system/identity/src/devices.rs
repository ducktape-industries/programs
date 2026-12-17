//! Device records: each signing key's entries, one per program that keeps device keys on it, and
//! the removal log of every record or entry that went (`Removals`).
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, invalid, not_found, unauthorized};
use store::{Item, Map, Set};

use crate::rules::{OF_KEY, account};
use crate::{
    AccountNumber, DEVICE_ENTRY_PURPOSE, Device, DeviceEntry, DeviceKind, PageRequest,
    PageResponse, Removed, Reply, device_entry_statement,
};

const DEVICES: Map<Vec<u8>, Device> = Map::new("device/");
const DEVICES_OF: Set<(AccountNumber, Vec<u8>)> = Set::new("devices/");
const REMOVALS: Map<u64, Removed> = Map::new("removed/");
const REMOVAL_HEAD: Item<u64> = Item::new("removed-head");

fn signing(ctx: &ExecCtx) -> Result<(Vec<u8>, AccountNumber), Error> {
    let key = ctx.env().signer()?;
    let number = ctx
        .sender()?
        .account()
        .ok_or_else(|| unauthorized("the system acts as no account"))?;
    let held_by_sender = OF_KEY.get(ctx, &key)? == Some(number);
    if !held_by_sender {
        return Err(unauthorized(
            "a device record belongs to the key that signs the frame, and this frame's key is not one your account holds",
        ));
    }
    Ok((key, number))
}

pub(crate) fn publish(
    ctx: &ExecCtx,
    kind: DeviceKind,
    program: ProgramId,
    agreement_key: [u8; 32],
    mls_signature_key: [u8; 32],
    signature: Vec<u8>,
) -> Result<(), Error> {
    let (key, number) = signing(ctx)?;
    let scheme = account(ctx, number)?
        .keys()
        .iter()
        .find(|held| held.key == key)
        .map(|held| held.scheme)
        .ok_or_else(|| unauthorized("this frame's key acts as your account no more"))?;
    let env = ctx.env();
    let statement = device_entry_statement(
        &program,
        &env.chain_id,
        number,
        &key,
        &agreement_key,
        &mls_signature_key,
    );
    let signed = ctx.verify(
        scheme,
        key.clone(),
        ::program::view_sign::VIEW_SIGN,
        statement,
        signature.clone(),
    )?;
    if !signed {
        return Err(invalid(format!(
            "signature does not sign this entry of {program} for account {number} on this network with this frame's key, under ducktape/view-sign/v1 as {program}'s {DEVICE_ENTRY_PURPOSE}"
        )));
    }
    let mut device = DEVICES.get(ctx, &key)?.unwrap_or_else(|| Device {
        account: number,
        key: key.clone(),
        kind: kind.clone(),
        entries: Vec::new(),
    });
    let replaced = device.entries.iter().any(|entry| entry.program == program);
    if replaced {
        log(ctx, &key, number, Some(program.clone()))?;
        crate::groups::departed(ctx, number, &key, [program.clone()])?;
    }
    device.kind = kind;
    device.entries.retain(|entry| entry.program != program);
    device.entries.push(DeviceEntry {
        program,
        agreement_key,
        mls_signature_key,
        signature,
        added_at: env.time,
    });
    DEVICES_OF.insert(ctx, &(number, key.clone()));
    DEVICES.put(ctx, &key, &device);
    Ok(())
}

pub(crate) fn retire(ctx: &ExecCtx, program: ProgramId) -> Result<(), Error> {
    let (key, number) = signing(ctx)?;
    let Some(mut device) = DEVICES.get(ctx, &key)? else {
        return Err(not_found("this frame's key holds no device record"));
    };
    let held = device.entries.iter().any(|entry| entry.program == program);
    if !held {
        return Err(not_found(format!(
            "this frame's key holds no entry of {program}"
        )));
    }
    device.entries.retain(|entry| entry.program != program);
    log(ctx, &key, number, Some(program.clone()))?;
    crate::groups::departed(ctx, number, &key, [program])?;
    if device.entries.is_empty() {
        DEVICES.remove(ctx, &key);
        DEVICES_OF.remove(ctx, &(number, key));
        return Ok(());
    }
    DEVICES.put(ctx, &key, &device);
    Ok(())
}

pub(crate) fn forget(ctx: &ExecCtx, account: AccountNumber, key: &[u8]) -> Result<(), Error> {
    let key = key.to_vec();
    let Some(device) = DEVICES.get(ctx, &key)? else {
        return crate::groups::departed(ctx, account, &key, []);
    };
    DEVICES.remove(ctx, &key);
    DEVICES_OF.remove(ctx, &(device.account, key.clone()));
    log(ctx, &key, device.account, None)?;
    let programs = device.entries.into_iter().map(|entry| entry.program);
    crate::groups::departed(ctx, account, &key, programs)
}

fn log(
    ctx: &ExecCtx,
    key: &[u8],
    account: AccountNumber,
    program: Option<ProgramId>,
) -> Result<(), Error> {
    let seq = REMOVAL_HEAD.get(ctx)?.unwrap_or(0) + 1;
    REMOVAL_HEAD.put(ctx, &seq);
    let removed = Removed {
        seq,
        key: key.to_vec(),
        account,
        program,
    };
    REMOVALS.put(ctx, &seq, &removed);
    Ok(())
}

pub(crate) fn device(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Device>, Error> {
    DEVICES.get(ctx, &key.to_vec())
}

pub(crate) fn keys_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
    let held = DEVICES_OF.scan(ctx, DEVICES_OF.prefix_of(&account))?;
    Ok(held.into_iter().map(|(_, key)| key).collect())
}

pub(crate) fn devices_of(
    ctx: &QueryCtx,
    number: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Device>, Error> {
    DEVICES_OF
        .range_of(ctx, &number, page)?
        .try_map(|(_, key)| {
            DEVICES
                .get(ctx, &key)?
                .ok_or_else(|| not_found("a listed device record is not kept"))
        })
}

pub(crate) fn removals(ctx: &QueryCtx, after: u64, limit: u32) -> Result<Reply, Error> {
    let limit = u64::from(limit.max(1));
    let range = REMOVALS
        .prefix_of(&())
        .after(REMOVALS.key(&after))
        .limit(limit);
    let removed = REMOVALS
        .scan(ctx, range)?
        .into_iter()
        .map(|(_, removed)| removed)
        .collect();
    let head = REMOVAL_HEAD.get(ctx)?.unwrap_or(0);
    Ok(Reply::Removals { removed, head })
}
