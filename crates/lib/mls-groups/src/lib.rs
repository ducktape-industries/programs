//! The program side of MLS groups (RFC 9420) a program keeps beside its own places: each group's
//! leaf table, its devices' KeyPackages, commits checked by mls-check against identity's device
//! entries for the program, the device kinds it admits, and the removal sweep that marks Behind.
use std::collections::BTreeSet;

use ::identity as role;
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, code, invalid, unauthorized, unexpected_reply,
    wrong_state,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use store::{Item, Map, Set};

#[cfg(feature = "testing")]
pub mod testing;

pub type DevicePackage = (Vec<u8>, [u8; 32], u8, [u8; 32]);
pub type Offered = Vec<(Vec<u8>, Option<Vec<u8>>)>;

pub const GROUPS: Map<String, Group> = Map::new("mls-group/");
pub const DEVICE_GROUPS: Set<(Vec<u8>, String)> = Set::new("mls-device-room/");
pub const KEY_PACKAGES: Map<[u8; 32], KeyPackageRow> = Map::new("mls-key-package/");
pub const DEVICE_KEY_PACKAGES: Set<DevicePackage> = Set::new("mls-device-key-package/");
pub const COMMITS: Map<(String, u64), Vec<u8>> = Map::new("mls-commit/");
pub const WELCOMES: Map<(String, u64), Vec<u8>> = Map::new("mls-welcome/");
pub const SWEPT: Item<Swept> = Item::new("mls-swept");
pub const ACCOUNT_KEYS: Map<(String, AccountNumber), AccountKey> = Map::new("mls-account-key/");
pub const ACCOUNT_UPLOADS: Map<(String, AccountNumber, u64), (u64, Vec<u8>)> =
    Map::new("mls-account-upload/");

const ACCOUNT_DEVICE: &str = "account/";

const ONE_TIME: u8 = 0;
const LAST_RESORT: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admits {
    People,
    PeopleAndNodes,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct Leaf {
    pub device: Vec<u8>,
    pub account: AccountNumber,
    pub mls_signature_key: [u8; 32],
    pub added: u64,
    pub rejoining: bool,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct Group {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub leaves: Vec<Option<Leaf>>,
    pub behind: bool,
    pub seated: Vec<AccountNumber>,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct AccountKey {
    pub devices: String,
    pub epoch: u64,
    pub mls_signature_key: [u8; 32],
    pub sealed: Vec<u8>,
    pub uploads: u64,
    pub retired: bool,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyPackageRow {
    pub device: Vec<u8>,
    pub bytes: Vec<u8>,
    pub last_resort: bool,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Swept {
    pub seq: u64,
    pub after_room: Option<String>,
}

pub fn credential(chain_id: &[u8], account: AccountNumber) -> Vec<u8> {
    abi::encode(&(chain_id.to_vec(), account))
}

pub fn account_device(program: &str, account: AccountNumber) -> Vec<u8> {
    format!("{ACCOUNT_DEVICE}{program}/{account}").into_bytes()
}

pub fn account_of(device: &[u8]) -> Option<(String, AccountNumber)> {
    let text = std::str::from_utf8(device).ok()?;
    let (program, number) = text.strip_prefix(ACCOUNT_DEVICE)?.rsplit_once('/')?;
    let account = number.parse::<AccountNumber>().ok()?;
    (account_device(program, account) == device).then(|| (program.to_owned(), account))
}

fn holds_device_leaf(
    ctx: &QueryCtx,
    devices: &str,
    device: &[u8],
    account: AccountNumber,
) -> Result<bool, Error> {
    let Some(group) = group(ctx, devices)? else {
        return Ok(false);
    };
    let holds = (group.leaves.iter().flatten())
        .any(|leaf| leaf.device == device && leaf.account == account && !leaf.rejoining);
    Ok(holds)
}

pub fn acts_for(ctx: &QueryCtx, leaf: &Leaf, device: &[u8]) -> Result<bool, Error> {
    if leaf.device == device {
        return Ok(true);
    }
    let Some(at) = account_of(&leaf.device).filter(|(_, account)| *account == leaf.account) else {
        return Ok(false);
    };
    let Some(row) = ACCOUNT_KEYS.get(ctx, &at)? else {
        return Ok(false);
    };
    holds_device_leaf(ctx, &row.devices, device, leaf.account)
}

fn identity_role(ctx: &QueryCtx) -> Result<::program::ProgramId, Error> {
    Ok(ctx.env().role(abi::role::IDENTITY)?.clone())
}

fn acts_as(ctx: &QueryCtx, signer: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let identity = identity_role(ctx)?;
    let asked = role::Query::OfKey {
        key: signer.to_vec(),
    };
    match ctx.query::<role::Query, role::Reply>(&identity, &asked) {
        Ok(role::Reply::Number(account)) => Ok(account),
        Ok(other) => Err(unexpected_reply(&identity, "Account", &other)),
        Err(refused) if refused.code == code::UNAUTHORIZED => Ok(None),
        Err(fault) => Err(fault),
    }
}

fn user(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    let identity = identity_role(ctx)?;
    let asked = role::Query::Profile { number: account };
    match ctx.query::<role::Query, role::Reply>(&identity, &asked)? {
        role::Reply::Profile(profile) => Ok(matches!(
            profile.map(|profile| profile.kind),
            Some(role::Kind::User)
        )),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

pub fn person(ctx: &QueryCtx, account: AccountNumber) -> Result<(), Error> {
    match user(ctx, account)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {account} is no person: an MLS group's readers are people, never an agent or a program"
        ))),
    }
}

pub fn entry(
    ctx: &QueryCtx,
    device: &[u8],
    program: &::program::ProgramId,
    admits: Admits,
) -> Result<Option<(AccountNumber, [u8; 32])>, Error> {
    if let Some((of, account)) = account_of(device) {
        if &of != program || !user(ctx, account)? {
            return Ok(None);
        }
        let row = ACCOUNT_KEYS.get(ctx, &(of, account))?;
        let live = row.filter(|row| !row.retired);
        return Ok(live.map(|row| (account, row.mls_signature_key)));
    }
    let registry = identity_role(ctx)?;
    let asked = ::identity::Query::Device {
        key: device.to_vec(),
    };
    let record = match ctx.query::<::identity::Query, ::identity::Reply>(&registry, &asked)? {
        ::identity::Reply::Device(record) => record,
        other => return Err(unexpected_reply(&registry, "Device", &other)),
    };
    let Some(record) = record else {
        return Ok(None);
    };
    let kind_admitted = match record.kind {
        ::identity::DeviceKind::Person => user(ctx, record.account)?,
        ::identity::DeviceKind::Node => admits == Admits::PeopleAndNodes,
    };
    if !kind_admitted || acts_as(ctx, device)? != Some(record.account) {
        return Ok(None);
    }
    let own_entry = record
        .entries
        .iter()
        .find(|entry| &entry.program == program);
    Ok(own_entry.map(|entry| (record.account, entry.mls_signature_key)))
}

pub fn devices_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
    let registry = identity_role(ctx)?;
    let asked = ::identity::Query::Devices {
        account,
        page: store::PageRequest::every(),
    };
    match ctx.query::<::identity::Query, ::identity::Reply>(&registry, &asked)? {
        ::identity::Reply::Devices(page) => {
            Ok(page.items.into_iter().map(|record| record.key).collect())
        }
        other => Err(unexpected_reply(&registry, "Devices", &other)),
    }
}

fn removals(
    ctx: &QueryCtx,
    after: u64,
    limit: u32,
) -> Result<(Vec<::identity::Removed>, u64), Error> {
    let registry = identity_role(ctx)?;
    let asked = ::identity::Query::Removals { after, limit };
    match ctx.query::<::identity::Query, ::identity::Reply>(&registry, &asked)? {
        ::identity::Reply::Removals { removed, head } => Ok((removed, head)),
        other => Err(unexpected_reply(&registry, "Removals", &other)),
    }
}

pub fn swept_to(ctx: &QueryCtx) -> Result<(u64, u64), Error> {
    let swept = SWEPT.get(ctx)?.map_or(0, |swept| swept.seq);
    let (_, head) = removals(ctx, swept, 1)?;
    Ok((swept, head))
}

pub fn group(ctx: &QueryCtx, key: &str) -> Result<Option<Group>, Error> {
    GROUPS.get(ctx, &key.to_owned())
}

pub fn group_of(ctx: &QueryCtx, key: &str) -> Result<Group, Error> {
    GROUPS.get(ctx, &key.to_owned())?.ok_or_else(|| {
        wrong_state(format!(
            "{key} has no MLS group yet: a reader's device starts it"
        ))
    })
}

pub fn holds_leaf(ctx: &QueryCtx, device: &[u8], key: &str) -> bool {
    DEVICE_GROUPS.has(ctx, &(device.to_vec(), key.to_owned()))
}

pub fn acts_for_account(ctx: &QueryCtx, device: &[u8], group: &Group) -> Result<bool, Error> {
    for leaf in group.leaves.iter().flatten() {
        if account_of(&leaf.device).is_some() && acts_for(ctx, leaf, device)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn member(ctx: &ExecCtx, key: &str, group: &Group) -> Result<Leaf, Error> {
    let device = ctx.env().signer()?;
    let account = ctx.sender()?.account();
    let mut held = None;
    for leaf in group.leaves.iter().flatten() {
        if Some(leaf.account) == account && acts_for(ctx, leaf, &device)? {
            held = Some(leaf);
            break;
        }
    }
    held.cloned().ok_or_else(|| {
        unauthorized(format!(
            "this frame's key holds no leaf of {key}'s group for its sender: act from a device a commit added for your account"
        ))
    })
}

pub fn mark_behind(ctx: &ExecCtx, key: &str) -> Result<(), Error> {
    let id = key.to_owned();
    let Some(mut group) = GROUPS.get(ctx, &id)? else {
        return Ok(());
    };
    if !group.behind {
        group.behind = true;
        GROUPS.put(ctx, &id, &group);
    }
    Ok(())
}

pub fn seat(ctx: &ExecCtx, key: &str, account: AccountNumber) -> Result<(), Error> {
    let id = key.to_owned();
    if let Some(mut group) = GROUPS.get(ctx, &id)? {
        group.seated.push(account);
        group.behind = true;
        GROUPS.put(ctx, &id, &group);
    }
    Ok(())
}

pub fn unseat(ctx: &ExecCtx, key: &str, account: AccountNumber) -> Result<(), Error> {
    let id = key.to_owned();
    let Some(mut group) = GROUPS.get(ctx, &id)? else {
        return Ok(());
    };
    group.seated.retain(|seated| *seated != account);
    let holds_a_leaf = group
        .leaves
        .iter()
        .flatten()
        .any(|leaf| leaf.account == account);
    if holds_a_leaf {
        group.behind = true;
    }
    GROUPS.put(ctx, &id, &group);
    Ok(())
}

fn checked_key_package(
    bytes: &[u8],
    identity: &[u8],
    mls_signature_key: &[u8; 32],
) -> Result<(), Error> {
    let read = mls_check::key_package(bytes)
        .map_err(|refused| invalid(format!("a KeyPackage does not read: {refused}")))?;
    if read.cipher_suite != mls_check::X25519_SUITE {
        return Err(invalid(format!(
            "a KeyPackage is of cipher suite {}, not {}",
            read.cipher_suite,
            mls_check::X25519_SUITE
        )));
    }
    let signs_with_the_entry = read.leaf.signature_key == mls_signature_key.as_slice();
    if !signs_with_the_entry {
        return Err(invalid(
            "a KeyPackage's leaf signature key is not this device's MLS key in its identity entry for this program",
        ));
    }
    let names_the_account = read.leaf.identity == identity;
    if !names_the_account {
        return Err(invalid(
            "a KeyPackage's basic credential is not this network and account (mls_groups::credential)",
        ));
    }
    Ok(())
}

pub fn publish_key_packages(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
    admits: Admits,
) -> Result<(), Error> {
    let device = ctx.env().signer()?;
    let account = ctx.sender_account()?;
    let Some((holder, mls_signature_key)) = entry(ctx, &device, program, admits)? else {
        return Err(unauthorized(
            "this frame's key has no live entry for this program on a device of a kind it admits in identity: publish one with identity's PublishDeviceEntry first",
        ));
    };
    if holder != account {
        return Err(unauthorized("this frame's key is another account's device"));
    }
    keep_key_packages(
        ctx,
        device,
        account,
        mls_signature_key,
        key_packages,
        last_resort,
    )
}

pub fn set_account_key(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    devices: &str,
    epoch: u64,
    mls_signature_key: [u8; 32],
    sealed: Vec<u8>,
) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    if sealed.is_empty() {
        return Err(invalid(
            "an account key carries its signing key sealed for the device group's epoch it is set at",
        ));
    }
    let device = ctx.env().signer()?;
    person(ctx, account)?;
    let group = group_of(ctx, devices)?;
    if group.epoch != epoch {
        return Err(wrong_state(format!(
            "{devices} is at epoch {}, not {epoch}: set the account key on the current epoch",
            group.epoch
        )));
    }
    if group.behind {
        return Err(wrong_state(format!(
            "{devices} is behind: commit it first, so no device it lost opens the account key"
        )));
    }
    if !holds_device_leaf(ctx, devices, &device, account)? {
        return Err(unauthorized(format!(
            "this frame's key holds no leaf of {devices} for its sender"
        )));
    }
    let at = (program.clone(), account);
    let old = ACCOUNT_KEYS.get(ctx, &at)?;
    if let Some(old) = &old {
        let held = account_device(program, account);
        for kind in [ONE_TIME, LAST_RESORT] {
            let prefix =
                DEVICE_KEY_PACKAGES.prefix_of(&(held.clone(), old.mls_signature_key, kind));
            for (_, _, _, hash) in DEVICE_KEY_PACKAGES.scan(ctx, prefix)? {
                KEY_PACKAGES.remove(ctx, &hash);
                DEVICE_KEY_PACKAGES.remove(ctx, &(held.clone(), old.mls_signature_key, kind, hash));
            }
        }
    }
    let row = AccountKey {
        devices: devices.to_owned(),
        epoch,
        mls_signature_key,
        sealed,
        uploads: old.map_or(0, |old| old.uploads),
        retired: false,
    };
    ACCOUNT_KEYS.put(ctx, &at, &row);
    Ok(())
}

pub fn account_key(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    account: AccountNumber,
) -> Result<Option<AccountKey>, Error> {
    ACCOUNT_KEYS.get(ctx, &(program.clone(), account))
}

pub fn publish_account_key_packages(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
    upload: Vec<u8>,
) -> Result<(), Error> {
    let device = ctx.env().signer()?;
    let account = ctx.sender_account()?;
    if upload.is_empty() {
        return Err(invalid(
            "account KeyPackages carry their upload, sealed for the account's devices",
        ));
    }
    let mut row = ACCOUNT_KEYS
        .get(ctx, &(program.clone(), account))?
        .ok_or_else(|| {
            wrong_state("this account has no account leaf key for this program: set one first")
        })?;
    if !holds_device_leaf(ctx, &row.devices, &device, account)? {
        return Err(unauthorized(format!(
            "this frame's key holds no leaf of {} for its sender",
            row.devices
        )));
    }
    let held = account_device(program, account);
    keep_key_packages(
        ctx,
        held,
        account,
        row.mls_signature_key,
        key_packages,
        last_resort,
    )?;
    let epoch = group_of(ctx, &row.devices)?.epoch;
    ACCOUNT_UPLOADS.put(
        ctx,
        &(program.clone(), account, row.uploads),
        &(epoch, upload),
    );
    row.uploads += 1;
    ACCOUNT_KEYS.put(ctx, &(program.clone(), account), &row);
    Ok(())
}

pub fn account_uploads(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    account: AccountNumber,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, u64, Vec<u8>)>, Error> {
    let mut range = ACCOUNT_UPLOADS.prefix_of(&(program.clone(), account));
    range.start = ACCOUNT_UPLOADS.key(&(program.clone(), account, from));
    let range = range.limit(u64::from(limit.max(1)));
    let rows = ACCOUNT_UPLOADS.scan(ctx, range)?.into_iter();
    Ok(rows
        .map(|((_, _, n), (epoch, upload))| (n, epoch, upload))
        .collect())
}

fn keep_key_packages(
    ctx: &ExecCtx,
    device: Vec<u8>,
    account: AccountNumber,
    mls_signature_key: [u8; 32],
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
) -> Result<(), Error> {
    let identity = credential(&ctx.env().chain_id, account);
    for bytes in key_packages.iter().chain(last_resort.iter()) {
        checked_key_package(bytes, &identity, &mls_signature_key)?;
    }
    if last_resort.is_some() {
        let held = DEVICE_KEY_PACKAGES.prefix_of(&(device.clone(), mls_signature_key, LAST_RESORT));
        for (_, _, _, hash) in DEVICE_KEY_PACKAGES.scan(ctx, held)? {
            KEY_PACKAGES.remove(ctx, &hash);
            DEVICE_KEY_PACKAGES
                .remove(ctx, &(device.clone(), mls_signature_key, LAST_RESORT, hash));
        }
    }
    let rows = key_packages
        .into_iter()
        .map(|bytes| (bytes, ONE_TIME))
        .chain(last_resort.map(|bytes| (bytes, LAST_RESORT)));
    for (bytes, kind) in rows {
        let hash: [u8; 32] = Sha256::digest(&bytes).into();
        let row = KeyPackageRow {
            device: device.clone(),
            bytes,
            last_resort: kind == LAST_RESORT,
        };
        KEY_PACKAGES.put(ctx, &hash, &row);
        DEVICE_KEY_PACKAGES.insert(ctx, &(device.clone(), mls_signature_key, kind, hash));
    }
    Ok(())
}

pub fn adopt_key_package(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    device: Vec<u8>,
    bytes: Vec<u8>,
    last_resort: bool,
    admits: Admits,
) -> Result<bool, Error> {
    let Some((holder, mls_signature_key)) = entry(ctx, &device, program, admits)? else {
        return Ok(false);
    };
    let identity = credential(&ctx.env().chain_id, holder);
    if checked_key_package(&bytes, &identity, &mls_signature_key).is_err() {
        return Ok(false);
    }
    let hash: [u8; 32] = Sha256::digest(&bytes).into();
    let kind = match last_resort {
        true => LAST_RESORT,
        false => ONE_TIME,
    };
    let row = KeyPackageRow {
        device: device.clone(),
        bytes,
        last_resort,
    };
    KEY_PACKAGES.put(ctx, &hash, &row);
    DEVICE_KEY_PACKAGES.insert(ctx, &(device, mls_signature_key, kind, hash));
    Ok(true)
}

pub fn found(
    ctx: &ExecCtx,
    key: &str,
    program: &::program::ProgramId,
    group_id: Vec<u8>,
    readers: impl FnOnce() -> Result<Vec<AccountNumber>, Error>,
) -> Result<Vec<AccountNumber>, Error> {
    let id = key.to_owned();
    if GROUPS.has(ctx, &id) {
        return Err(wrong_state(format!("{key} is sealed already")));
    }
    let readers = readers()?;
    let device = ctx.env().signer()?;
    let sealer = ctx.sender_account()?;
    let Some((holder, mls_signature_key)) = entry(ctx, &device, program, Admits::People)? else {
        return Err(wrong_state(
            "this frame's key has no live entry for this program in identity: seal from a device, which becomes the group's first leaf",
        ));
    };
    let sealer_reads = holder == sealer && readers.contains(&sealer);
    if !sealer_reads {
        return Err(unauthorized(format!(
            "account {sealer} does not read {key}"
        )));
    }
    let others = readers.iter().any(|account| *account != sealer);
    let group = Group {
        group_id,
        epoch: 0,
        leaves: vec![Some(Leaf {
            device: device.clone(),
            account: sealer,
            mls_signature_key,
            added: 0,
            rejoining: false,
        })],
        behind: others,
        seated: Vec::new(),
    };
    GROUPS.put(ctx, &id, &group);
    DEVICE_GROUPS.insert(ctx, &(device, id));
    Ok(readers)
}

fn take_key_package(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    epoch: u64,
    readers: &BTreeSet<AccountNumber>,
    admits: Admits,
    seated: &mut BTreeSet<Vec<u8>>,
    add: &mls_check::Added,
) -> Result<Leaf, Error> {
    let hash: [u8; 32] = Sha256::digest(&add.key_package_bytes).into();
    let Some(row) = KEY_PACKAGES.get(ctx, &hash)? else {
        return Err(invalid(
            "an add's KeyPackage is none a device published here, or it is used up",
        ));
    };
    let Some((account, mls_signature_key)) = entry(ctx, &row.device, program, admits)? else {
        return Err(wrong_state(
            "an add's device has no live entry for this program in identity",
        ));
    };
    let under_the_current_key = add.key_package.leaf.signature_key == mls_signature_key.as_slice();
    if !under_the_current_key {
        return Err(wrong_state(
            "an add's KeyPackage is signed under an MLS key its device has replaced",
        ));
    }
    if !readers.contains(&account) {
        return Err(unauthorized(format!(
            "account {account} does not read this group's place"
        )));
    }
    if !seated.insert(row.device.clone()) {
        return Err(invalid(format!(
            "device {} is added twice",
            abi::hex(&row.device)
        )));
    }
    if row.last_resort {
        let one_time = DEVICE_KEY_PACKAGES
            .prefix_of(&(row.device.clone(), mls_signature_key, ONE_TIME))
            .limit(1);
        let one_time_left = !DEVICE_KEY_PACKAGES.scan(ctx, one_time)?.is_empty();
        if one_time_left {
            return Err(invalid(
                "an add takes a device's last-resort KeyPackage while it has one-time ones left",
            ));
        }
    } else {
        KEY_PACKAGES.remove(ctx, &hash);
        DEVICE_KEY_PACKAGES.remove(
            ctx,
            &(row.device.clone(), mls_signature_key, ONE_TIME, hash),
        );
    }
    Ok(Leaf {
        device: row.device,
        account,
        mls_signature_key,
        added: epoch,
        rejoining: false,
    })
}

fn has_key_packages(ctx: &QueryCtx, device: &[u8], key: &[u8; 32]) -> Result<bool, Error> {
    let any = DEVICE_KEY_PACKAGES
        .prefix_of(&(device.to_vec(), *key))
        .limit(1);
    Ok(!DEVICE_KEY_PACKAGES.scan(ctx, any)?.is_empty())
}

pub fn commit(
    ctx: &ExecCtx,
    key: &str,
    program: &::program::ProgramId,
    readers: impl FnOnce() -> Result<BTreeSet<AccountNumber>, Error>,
    admits: Admits,
    bytes: Vec<u8>,
    welcome: Option<Vec<u8>>,
) -> Result<(), Error> {
    let id = key.to_owned();
    let mut group = group_of(ctx, key)?;
    let read = mls_check::commit(&bytes)
        .map_err(|refused| invalid(format!("the commit does not read: {refused}")))?;
    if read.group_id != group.group_id {
        return Err(invalid(format!(
            "the commit is for another group than {key}'s"
        )));
    }
    if read.epoch != group.epoch {
        return Err(wrong_state(format!(
            "{key} is at epoch {}, not {}: commit on the current epoch",
            group.epoch, read.epoch
        )));
    }
    let device = ctx.env().signer()?;
    let committer = group
        .leaves
        .get(read.committer as usize)
        .cloned()
        .flatten()
        .ok_or_else(|| invalid(format!("leaf {} holds no member", read.committer)))?;
    if !acts_for(ctx, &committer, &device)? {
        return Err(unauthorized(format!(
            "leaf {} is another device's: a commit is framed by its committer's key, or for an account leaf by a device of the account's device group",
            read.committer
        )));
    }
    let Some((_, mls_signature_key)) = entry(ctx, &committer.device, program, admits)? else {
        return Err(unauthorized(
            "the committer's leaf has no live entry for this program",
        ));
    };
    let committer_key = match &read.path_leaf {
        Some(leaf) => leaf.signature_key.clone(),
        None => committer.mls_signature_key.to_vec(),
    };
    if committer_key != mls_signature_key.as_slice() {
        return Err(invalid(
            "the committer's leaf signature key is not its device's MLS key in identity: commit with a path under the current key",
        ));
    }
    if !read.adds.is_empty() && welcome.is_none() {
        return Err(invalid(
            "a commit that adds carries the welcome its new members join by",
        ));
    }
    let readers = readers()?;
    let mut seated: BTreeSet<Vec<u8>> = (group.leaves.iter().enumerate())
        .filter(|(index, _)| {
            !read
                .removes
                .iter()
                .any(|removed| *removed as usize == *index)
        })
        .filter_map(|(_, leaf)| leaf.as_ref().map(|leaf| leaf.device.clone()))
        .collect();
    let mut added = Vec::new();
    for add in &read.adds {
        added.push(take_key_package(
            ctx,
            program,
            group.epoch,
            &readers,
            admits,
            &mut seated,
            add,
        )?);
    }
    let taken: BTreeSet<Vec<u8>> = added.iter().map(|leaf| leaf.device.clone()).collect();
    let removed: Vec<Vec<u8>> = read
        .removes
        .iter()
        .filter_map(|leaf| group.leaves.get(*leaf as usize).cloned().flatten())
        .map(|leaf| leaf.device)
        .collect();
    let held: BTreeSet<AccountNumber> = group
        .leaves
        .iter()
        .flatten()
        .map(|leaf| leaf.account)
        .collect();
    let leafless: Vec<AccountNumber> = readers
        .iter()
        .copied()
        .filter(|account| !held.contains(account))
        .collect();
    mls_check::place(&mut group.leaves, &read.removes, added)
        .map_err(|refused| invalid(format!("the commit's leaves do not place: {refused}")))?;
    if let Some(Some(leaf)) = group.leaves.get_mut(read.committer as usize) {
        leaf.mls_signature_key = mls_signature_key;
    }
    for (index, leaf) in group.leaves.iter().enumerate() {
        let Some(leaf) = leaf else {
            continue;
        };
        let live = entry(ctx, &leaf.device, program, admits)?
            == Some((leaf.account, leaf.mls_signature_key));
        let stays = live && readers.contains(&leaf.account) && !leaf.rejoining;
        if !stays {
            return Err(wrong_state(format!(
                "leaf {index} (device {}) is no reader's live device, or asked to rejoin: remove it in this commit",
                abi::hex(&leaf.device)
            )));
        }
    }
    for account in &leafless {
        let account_held = account_device(program, *account);
        let account_joinable = match entry(ctx, &account_held, program, admits)? {
            Some((_, key)) => has_key_packages(ctx, &account_held, &key)?,
            None => false,
        };
        if account_joinable {
            if !taken.contains(&account_held) {
                return Err(wrong_state(format!(
                    "account {account} reads {key} and holds no leaf: add its account leaf"
                )));
            }
            continue;
        }
        for held in devices_of(ctx, *account)? {
            let joinable = match entry(ctx, &held, program, admits)? {
                Some((_, key)) => has_key_packages(ctx, &held, &key)?,
                None => false,
            };
            let left_out = joinable && !taken.contains(&held);
            if left_out {
                return Err(wrong_state(format!(
                    "account {account} reads {key} and holds no leaf: add its device {}",
                    abi::hex(&held)
                )));
            }
        }
    }
    COMMITS.put(ctx, &(id.clone(), group.epoch), &bytes);
    if let Some(welcome) = welcome {
        WELCOMES.put(ctx, &(id.clone(), group.epoch), &welcome);
    }
    for device in removed {
        DEVICE_GROUPS.remove(ctx, &(device, id.clone()));
    }
    for device in taken {
        DEVICE_GROUPS.insert(ctx, &(device, id.clone()));
    }
    group.epoch += 1;
    group.behind = false;
    group.seated.clear();
    GROUPS.put(ctx, &id, &group);
    Ok(())
}

pub fn sweep(
    ctx: &ExecCtx,
    limit: u32,
    program_of: impl Fn(&str) -> Option<::program::ProgramId>,
) -> Result<(), Error> {
    let mut swept = SWEPT.get(ctx)?.unwrap_or(Swept {
        seq: 0,
        after_room: None,
    });
    let (removed, head) = removals(ctx, swept.seq, limit)?;
    let page = u64::from(limit.max(1));
    for gone in removed {
        let mut groups = DEVICE_GROUPS.prefix_of(&gone.key);
        if let Some(after) = &swept.after_room {
            groups = groups.after(DEVICE_GROUPS.key(&(gone.key.clone(), after.clone())));
        }
        let held = DEVICE_GROUPS.scan(ctx, groups.limit(page + 1))?;
        let more = held.len() as u64 > page;
        for (_, key) in held.iter().take(page as usize) {
            let concerns = gone
                .program
                .as_ref()
                .is_none_or(|named| program_of(key).as_ref() == Some(named));
            if concerns {
                mark_behind(ctx, key)?;
                if let Some(program) = program_of(key) {
                    retire_account_key(ctx, &program, gone.account, key)?;
                }
            }
        }
        if more {
            swept.after_room = held.get(page as usize - 1).map(|(_, key)| key.clone());
            SWEPT.put(ctx, &swept);
            ctx.set_return_data(abi::encode(&true));
            return Ok(());
        }
        swept = Swept {
            seq: gone.seq,
            after_room: None,
        };
    }
    SWEPT.put(ctx, &swept);
    ctx.set_return_data(abi::encode(&(swept.seq < head)));
    Ok(())
}

fn retire_account_key(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    account: AccountNumber,
    devices: &str,
) -> Result<(), Error> {
    let at = (program.clone(), account);
    let Some(mut row) = ACCOUNT_KEYS.get(ctx, &at)? else {
        return Ok(());
    };
    if row.devices == devices && !row.retired {
        row.retired = true;
        ACCOUNT_KEYS.put(ctx, &at, &row);
    }
    Ok(())
}

pub fn stale_account(ctx: &QueryCtx, group: &Group) -> Result<Option<AccountNumber>, Error> {
    for leaf in group.leaves.iter().flatten() {
        let Some(at) = account_of(&leaf.device) else {
            continue;
        };
        let row = ACCOUNT_KEYS.get(ctx, &at)?;
        let live =
            row.is_some_and(|row| !row.retired && row.mls_signature_key == leaf.mls_signature_key);
        if !live {
            return Ok(Some(leaf.account));
        }
    }
    Ok(None)
}

pub fn rejoin(ctx: &ExecCtx, key: &str) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let device = ctx.env().signer()?;
    let mut group = group_of(ctx, key)?;
    let mut held = None;
    for (index, leaf) in group.leaves.iter().enumerate() {
        let Some(leaf) = leaf.as_ref().filter(|leaf| leaf.account == account) else {
            continue;
        };
        let preferred = held.is_none() || account_of(&leaf.device).is_some();
        if preferred && acts_for(ctx, leaf, &device)? {
            held = Some(index);
        }
    }
    let Some(Some(leaf)) = held.and_then(|index| group.leaves.get_mut(index)) else {
        return Err(unauthorized(format!(
            "this frame's key holds no leaf of {key}'s group"
        )));
    };
    leaf.rejoining = true;
    group.behind = true;
    GROUPS.put(ctx, &key.to_owned(), &group);
    Ok(())
}

pub fn commits(
    ctx: &QueryCtx,
    key: &str,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let id = key.to_owned();
    let mut range = COMMITS.prefix_of(&id);
    range.start = COMMITS.key(&(id, from));
    let range = range.limit(u64::from(limit.max(1)));
    Ok(COMMITS
        .scan(ctx, range)?
        .into_iter()
        .map(|((_, epoch), bytes)| (epoch, bytes))
        .collect())
}

pub fn welcome(ctx: &QueryCtx, key: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
    WELCOMES.get(ctx, &(key.to_owned(), epoch))
}

pub fn key_packages(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    devices: &[Vec<u8>],
    admits: Admits,
) -> Result<Offered, Error> {
    let mut answered = Vec::new();
    for device in devices {
        let usable = match entry(ctx, device, program, admits)? {
            Some((_, key)) => {
                let first = DEVICE_KEY_PACKAGES
                    .prefix_of(&(device.clone(), key))
                    .limit(1);
                match DEVICE_KEY_PACKAGES.scan(ctx, first)?.first() {
                    Some((_, _, _, hash)) => KEY_PACKAGES.get(ctx, hash)?.map(|row| row.bytes),
                    None => None,
                }
            }
            None => None,
        };
        answered.push((device.clone(), usable));
    }
    Ok(answered)
}
