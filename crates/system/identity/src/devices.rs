//! Device records: each signing key's entries, one per program that keeps device keys on it (a
//! renamed program's ids are one program, `Device::entry_for`). What stops acting raises its
//! account's `Departed` count.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, invalid, not_found, unauthorized};
use identity_contract::tables::DEVICES;
use store::{Map, Set};

use crate::groups::{Gone, departed, left};
use crate::rules::{ACCOUNTS, DEPARTED, OF_KEY, account};
use crate::{
    AccountNumber, Acting, Control, DEVICE_ENTRY_PURPOSE, Device, DeviceEntry, DeviceKind, Life,
    PageRequest, PageResponse, device_entry_statement,
};

pub(crate) const DEVICES_OF: Set<(AccountNumber, Vec<u8>)> = Set::new("devices/");
pub(crate) const STOPPED: Map<(AccountNumber, Vec<u8>), u64> = Map::new("stopped/");
pub(crate) const KEYS_GONE: Map<AccountNumber, u64> = Map::new("keys-gone/");

/// What programs kept beside a key they handed out was the older count, `DEPARTED`, and is compared with
/// `KEYS_GONE` from now on: raised to it once, no account's count is below one that was kept.
pub(crate) fn count_the_departed(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = DEPARTED.batch(ctx, after.as_deref(), limit)?;
    for (number, departed) in batch.rows {
        let gone = KEYS_GONE.get(ctx, &number)?.unwrap_or(0);
        if departed > gone {
            KEYS_GONE.put(ctx, &number, &departed);
        }
    }
    Ok(batch.next)
}

pub(crate) fn signing(ctx: &ExecCtx) -> Result<(Vec<u8>, AccountNumber), Error> {
    let key = ctx.env().signer()?;
    let number = ctx
        .sender()?
        .account()
        .ok_or_else(|| unauthorized("the system acts as no account"))?;
    let held_by_sender = OF_KEY.get(ctx, &key)? == Some(number);
    if !held_by_sender {
        return Err(unauthorized(
            "a device record and a recovery key belong to the key that signs the frame, and this frame's key is not one your account holds",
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
    let the_frame_signs_it = signature.is_empty();
    let signed = the_frame_signs_it
        || ctx.verify(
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
    let mut kept = Vec::new();
    let mut left = Vec::new();
    for entry in std::mem::take(&mut device.entries) {
        if !ctx.same_program(&entry.program, &program)? {
            kept.push(entry);
            continue;
        }
        let same_keys =
            entry.agreement_key == agreement_key && entry.mls_signature_key == mls_signature_key;
        if !same_keys {
            left.push(entry.program);
        }
    }
    if !left.is_empty() {
        departed(ctx, number, &key, &Gone::EntriesOf(left))?;
    }
    device.kind = kind;
    device.entries = kept;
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
    let mut kept = Vec::new();
    let mut gone = Vec::new();
    for entry in std::mem::take(&mut device.entries) {
        match ctx.same_program(&entry.program, &program)? {
            true => gone.push(entry.program),
            false => kept.push(entry),
        }
    }
    if gone.is_empty() {
        return Err(not_found(format!(
            "this frame's key holds no entry of {program}"
        )));
    }
    device.entries = kept;
    departed(ctx, number, &key, &Gone::EntriesOf(gone))?;
    if device.entries.is_empty() {
        DEVICES.remove(ctx, &key);
        DEVICES_OF.remove(ctx, &(number, key));
        return Ok(());
    }
    DEVICES.put(ctx, &key, &device);
    Ok(())
}

/// Notes until which height a key acted: now, or since when the network has the account stopped.
pub(crate) fn stopped(ctx: &ExecCtx, account: AccountNumber, key: &[u8]) -> Result<(), Error> {
    let height = crate::rules::stopped_since(ctx, account)?.unwrap_or(ctx.env().height);
    STOPPED.put(ctx, &(account, key.to_vec()), &height);
    Ok(())
}

fn suspended(ctx: &QueryCtx, number: AccountNumber) -> Result<bool, Error> {
    let control = ACCOUNTS.get(ctx, &number)?.map(|account| account.control);
    Ok(matches!(
        control,
        Some(Control::Program {
            life: Life::Suspended { .. },
            ..
        })
    ))
}

pub(crate) fn acting(ctx: &QueryCtx, number: AccountNumber, key: Vec<u8>) -> Result<Acting, Error> {
    let held = OF_KEY.get(ctx, &key)? == Some(number);
    let runs = held && !suspended(ctx, number)?;
    if !runs {
        let until = STOPPED.get(ctx, &(number, key))?;
        return Ok(until.map_or(Acting::Never, Acting::Until));
    }
    let since = crate::rules::stopped_since(ctx, number)?;
    Ok(since.map_or(Acting::Now, Acting::Until))
}

/// Those of `among` that a key signs for, or signed for at the height `since` or later.
pub(crate) fn acted_since(
    ctx: &QueryCtx,
    key: &[u8],
    since: u64,
    among: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let mut acted = Vec::new();
    for number in among {
        let counts = match acting(ctx, number, key.to_vec())? {
            Acting::Now => true,
            Acting::Until(height) => height > since,
            Acting::Never => false,
        };
        if counts {
            acted.push(number);
        }
    }
    Ok(acted)
}

pub(crate) fn forget(ctx: &ExecCtx, account: AccountNumber, key: &[u8]) -> Result<(), Error> {
    let key = key.to_vec();
    if !suspended(ctx, account)? {
        stopped(ctx, account, &key)?;
    }
    crate::let_in::forget(ctx, account, &key)?;
    let sealed_to_it = crate::recovery::forget(ctx, account, &key)?;
    if let Some(device) = DEVICES.get(ctx, &key)? {
        DEVICES.remove(ctx, &key);
        DEVICES_OF.remove(ctx, &(device.account, key.clone()));
    }
    departed(ctx, account, &key, &Gone::Key)?;
    left(ctx, account, &key, sealed_to_it)?;
    key_gone(ctx, account)
}

/// Counts a key the account has no more: one that signed for it, or one its recovery words sealed to.
pub(crate) fn key_gone(ctx: &ExecCtx, account: AccountNumber) -> Result<(), Error> {
    let gone = KEYS_GONE.get(ctx, &account)?.unwrap_or(0);
    KEYS_GONE.put(ctx, &account, &(gone + 1));
    crate::announced::key_gone(ctx, account)
}

pub(crate) fn keys_gone(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<u64>, Error> {
    let gone = |account| Ok(KEYS_GONE.get(ctx, account)?.unwrap_or(0));
    accounts.iter().map(gone).collect()
}

pub(crate) fn device(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Device>, Error> {
    DEVICES.get(ctx, &key.to_vec())
}

pub(crate) fn entry_of(ctx: &QueryCtx, key: &[u8], program: &str) -> Result<Option<Device>, Error> {
    let Some(device) = device(ctx, key)? else {
        return Ok(None);
    };
    let serving = serving(ctx, device, program)?;
    Ok((!serving.entries.is_empty()).then_some(serving))
}

pub(crate) fn entries_of(
    ctx: &QueryCtx,
    number: AccountNumber,
    program: &str,
    page: &PageRequest,
) -> Result<PageResponse<Device>, Error> {
    devices_of(ctx, number, page)?.try_map(|device| serving(ctx, device, program))
}

fn serving(ctx: &QueryCtx, mut device: Device, program: &str) -> Result<Device, Error> {
    let entry = device.entry_for(ctx, program)?.cloned();
    device.entries = entry.into_iter().collect();
    Ok(device)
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
