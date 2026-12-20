//! The program side of MLS groups (RFC 9420) a program keeps beside its own places: leaf tables,
//! KeyPackages, commits and a reader device's own external commit checked by mls-check against
//! identity's device entries, each group's door (its current GroupInfo), and each leaf's standing.
use std::collections::{BTreeMap, BTreeSet};

use ::identity as role;
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, code, invalid, unauthorized, unexpected_reply,
    wrong_state,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use store::{Map, Set};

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
pub const DOORS: Map<String, (u64, Vec<u8>)> = Map::new("mls-door/");
pub const DEPARTURES: Map<String, Vec<(AccountNumber, u64)>> = Map::new("mls-departures/");
pub const ACCOUNT_POOLS: Map<(String, AccountNumber), AccountPool> = Map::new("mls-account-pool/");
pub const POOL_UPLOADS: Map<(String, AccountNumber, u64), PoolUpload> =
    Map::new("mls-pool-upload/");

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
pub struct AccountPool {
    pub generation: u64,
    pub epoch: u64,
    pub uploads: u64,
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
pub struct PoolUpload {
    pub generation: u64,
    pub epoch: u64,
    pub sealed: Vec<u8>,
}

pub struct Standing {
    pub left: Option<AccountNumber>,
    pub stale: Option<AccountNumber>,
    pub acts: bool,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyPackageRow {
    pub device: Vec<u8>,
    pub bytes: Vec<u8>,
    pub last_resort: bool,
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

pub fn leaf_of<R: Registry>(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    account: AccountNumber,
    device: &[u8],
) -> Result<Option<role::AccountLeaf>, Error> {
    let mut answered = R::account_leaves(ctx, program, &[account], device)?;
    Ok(answered.pop().flatten())
}

pub fn acts_for<R: Registry>(ctx: &QueryCtx, leaf: &Leaf, device: &[u8]) -> Result<bool, Error> {
    if leaf.device == device {
        return Ok(true);
    }
    let Some((program, account)) =
        account_of(&leaf.device).filter(|(_, account)| *account == leaf.account)
    else {
        return Ok(false);
    };
    let standing = leaf_of::<R>(ctx, &program, account, device)?;
    Ok(standing.is_some_and(|standing| standing.acts))
}

fn accounts_of(group: &Group) -> Vec<AccountNumber> {
    let held: BTreeSet<AccountNumber> = (group.leaves.iter().flatten())
        .map(|leaf| leaf.account)
        .collect();
    held.into_iter().collect()
}

pub fn departures<R: Registry>(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
) -> Result<Vec<(AccountNumber, u64)>, Error> {
    if accounts.is_empty() {
        return Ok(Vec::new());
    }
    let counts = R::departures(ctx, accounts)?;
    if counts.len() != accounts.len() {
        return Err(wrong_state(format!(
            "identity answered {} departure counts for {} accounts",
            counts.len(),
            accounts.len()
        )));
    }
    Ok(accounts.iter().copied().zip(counts).collect())
}

fn keep_departures<R: Registry>(ctx: &ExecCtx, key: &str, group: &Group) -> Result<(), Error> {
    let now = departures::<R>(ctx, &accounts_of(group))?;
    DEPARTURES.put(ctx, &key.to_owned(), &now);
    Ok(())
}

pub fn left<R: Registry>(
    ctx: &QueryCtx,
    key: &str,
    group: &Group,
) -> Result<Option<AccountNumber>, Error> {
    let kept = DEPARTURES.get(ctx, &key.to_owned())?.unwrap_or_default();
    let kept: BTreeMap<AccountNumber, u64> = kept.into_iter().collect();
    for (account, count) in departures::<R>(ctx, &accounts_of(group))? {
        let at_the_last_commit = kept.get(&account).copied().unwrap_or(0);
        if count != at_the_last_commit {
            return Ok(Some(account));
        }
    }
    Ok(None)
}

pub fn standing<R: Registry>(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    key: &str,
    group: &Group,
    device: &[u8],
) -> Result<Standing, Error> {
    let seated: Vec<&Leaf> = (group.leaves.iter().flatten())
        .filter(|leaf| account_of(&leaf.device).is_some())
        .collect();
    let mut standing = Standing {
        left: left::<R>(ctx, key, group)?,
        stale: None,
        acts: false,
    };
    if seated.is_empty() {
        return Ok(standing);
    }
    let accounts: Vec<AccountNumber> = seated.iter().map(|leaf| leaf.account).collect();
    let answered = R::account_leaves(ctx, program, &accounts, device)?;
    if answered.len() != seated.len() {
        return Err(wrong_state(format!(
            "identity answered {} account leaves for {} accounts",
            answered.len(),
            seated.len()
        )));
    }
    for (leaf, answered) in seated.into_iter().zip(answered) {
        let named = account_device(program, leaf.account) == leaf.device;
        let key = answered
            .as_ref()
            .and_then(|answered| answered.mls_signature_key);
        let live = named && key == Some(leaf.mls_signature_key);
        if !live {
            standing.stale = standing.stale.or(Some(leaf.account));
        }
        standing.acts |= named && answered.is_some_and(|answered| answered.acts);
    }
    Ok(standing)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offers {
    OneProgram,
    EveryProgram,
}

fn offerer<R: Registry>(program: &::program::ProgramId, device: &[u8]) -> Vec<u8> {
    match R::OFFERS {
        Offers::OneProgram => device.to_vec(),
        Offers::EveryProgram => abi::encode(&(program.clone(), device.to_vec())),
    }
}

fn offer<R: Registry>(program: &::program::ProgramId, bytes: &[u8]) -> [u8; 32] {
    match R::OFFERS {
        Offers::OneProgram => Sha256::digest(bytes).into(),
        Offers::EveryProgram => {
            let scoped = [abi::encode(program).as_slice(), bytes].concat();
            Sha256::digest(scoped).into()
        }
    }
}

pub trait Registry {
    const OFFERS: Offers;

    fn device(ctx: &QueryCtx, key: &[u8]) -> Result<Option<role::Device>, Error>;
    fn acts_as(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error>;
    fn is_person(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error>;
    fn devices_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error>;
    fn account_leaves(
        ctx: &QueryCtx,
        program: &::program::ProgramId,
        accounts: &[AccountNumber],
        device: &[u8],
    ) -> Result<Vec<Option<role::AccountLeaf>>, Error>;
    fn departures(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<u64>, Error>;
}

pub struct Asked;

impl Registry for Asked {
    const OFFERS: Offers = Offers::OneProgram;

    fn device(ctx: &QueryCtx, key: &[u8]) -> Result<Option<role::Device>, Error> {
        device(ctx, key)
    }

    fn acts_as(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
        acts_as(ctx, key)
    }

    fn is_person(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
        user(ctx, account)
    }

    fn devices_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
        devices_of(ctx, account)
    }

    fn account_leaves(
        ctx: &QueryCtx,
        program: &::program::ProgramId,
        accounts: &[AccountNumber],
        device: &[u8],
    ) -> Result<Vec<Option<role::AccountLeaf>>, Error> {
        account_leaves(ctx, program, accounts, device)
    }

    fn departures(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<u64>, Error> {
        let identity = identity_role(ctx)?;
        let asked = role::Query::Departures {
            accounts: accounts.to_vec(),
        };
        match ctx.query::<role::Query, role::Reply>(&identity, &asked)? {
            role::Reply::Departures(counts) => Ok(counts),
            other => Err(unexpected_reply(&identity, "Departures", &other)),
        }
    }
}

fn account_leaves(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    accounts: &[AccountNumber],
    device: &[u8],
) -> Result<Vec<Option<role::AccountLeaf>>, Error> {
    let identity = identity_role(ctx)?;
    let asked = role::Query::AccountLeaves {
        program: program.clone(),
        accounts: accounts.to_vec(),
        device: device.to_vec(),
    };
    match ctx.query::<role::Query, role::Reply>(&identity, &asked)? {
        role::Reply::AccountLeaves(leaves) => Ok(leaves),
        other => Err(unexpected_reply(&identity, "AccountLeaves", &other)),
    }
}

fn device(ctx: &QueryCtx, key: &[u8]) -> Result<Option<role::Device>, Error> {
    let identity = identity_role(ctx)?;
    let asked = role::Query::Device { key: key.to_vec() };
    match ctx.query::<role::Query, role::Reply>(&identity, &asked)? {
        role::Reply::Device(record) => Ok(record),
        other => Err(unexpected_reply(&identity, "Device", &other)),
    }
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

pub fn person<R: Registry>(ctx: &QueryCtx, account: AccountNumber) -> Result<(), Error> {
    match R::is_person(ctx, account)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {account} is no person: an MLS group's readers are people, never an agent or a program"
        ))),
    }
}

pub fn entry<R: Registry>(
    ctx: &QueryCtx,
    device: &[u8],
    program: &::program::ProgramId,
    admits: Admits,
) -> Result<Option<(AccountNumber, [u8; 32])>, Error> {
    if let Some((of, account)) = account_of(device) {
        let a_person_of_this_program = &of == program && R::is_person(ctx, account)?;
        if !a_person_of_this_program {
            return Ok(None);
        }
        let key = leaf_of::<R>(ctx, &of, account, &[])?.and_then(|leaf| leaf.mls_signature_key);
        return Ok(key.map(|key| (account, key)));
    }
    let Some(record) = R::device(ctx, device)? else {
        return Ok(None);
    };
    let kind_admitted = match record.kind {
        ::identity::DeviceKind::Person => R::is_person(ctx, record.account)?,
        ::identity::DeviceKind::Node => admits == Admits::PeopleAndNodes,
    };
    let acts_for_its_account = kind_admitted && R::acts_as(ctx, device)? == Some(record.account);
    if !acts_for_its_account {
        return Ok(None);
    }
    let own_entry = record.entry_for(ctx, program)?;
    Ok(own_entry.map(|entry| (record.account, entry.mls_signature_key)))
}

fn devices_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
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

pub fn member<R: Registry>(ctx: &ExecCtx, key: &str, group: &Group) -> Result<Leaf, Error> {
    let device = ctx.env().signer()?;
    let account = ctx.sender()?.account();
    let mut held = None;
    let own = (group.leaves.iter().flatten()).filter(|leaf| Some(leaf.account) == account);
    for leaf in own {
        if acts_for::<R>(ctx, leaf, &device)? {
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

pub fn publish_key_packages<R: Registry>(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
    admits: Admits,
) -> Result<(), Error> {
    let device = ctx.env().signer()?;
    let account = ctx.sender_account()?;
    let Some((holder, mls_signature_key)) = entry::<R>(ctx, &device, program, admits)? else {
        return Err(unauthorized(
            "this frame's key has no live entry for this program on a device of a kind it admits in identity: publish one with identity's PublishDeviceEntry first",
        ));
    };
    if holder != account {
        return Err(unauthorized("this frame's key is another account's device"));
    }
    keep_key_packages::<R>(
        ctx,
        program,
        device,
        account,
        mls_signature_key,
        key_packages,
        last_resort,
    )
}

pub fn publish_account_key_packages<R: Registry>(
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
    let Some(leaf) = leaf_of::<R>(ctx, program, account, &device)? else {
        return Err(wrong_state(
            "this account has no device group for this program in identity: found it first",
        ));
    };
    if !leaf.acts {
        return Err(unauthorized(
            "this frame's key holds no live leaf of its sender's device group",
        ));
    }
    let Some(mls_signature_key) = leaf.mls_signature_key else {
        return Err(wrong_state(
            "this account has no live account key for this program: set one first",
        ));
    };
    let held = account_device(program, account);
    let by = offerer::<R>(program, &held);
    let offered = DEVICE_KEY_PACKAGES.prefix_of(&by);
    for (_, key, kind, hash) in DEVICE_KEY_PACKAGES.scan(ctx, offered)? {
        KEY_PACKAGES.remove(ctx, &hash);
        DEVICE_KEY_PACKAGES.remove(ctx, &(by.clone(), key, kind, hash));
    }
    keep_key_packages::<R>(
        ctx,
        program,
        held,
        account,
        mls_signature_key,
        key_packages,
        last_resort,
    )?;
    let at = (program.clone(), account);
    let uploads = ACCOUNT_POOLS.get(ctx, &at)?.map_or(0, |pool| pool.uploads);
    let kept = PoolUpload {
        generation: leaf.generation,
        epoch: leaf.epoch,
        sealed: upload,
    };
    POOL_UPLOADS.put(ctx, &(program.clone(), account, uploads), &kept);
    let pool = AccountPool {
        generation: leaf.generation,
        epoch: leaf.epoch,
        uploads: uploads + 1,
    };
    ACCOUNT_POOLS.put(ctx, &at, &pool);
    Ok(())
}

pub fn account_pool(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    account: AccountNumber,
) -> Result<Option<AccountPool>, Error> {
    ACCOUNT_POOLS.get(ctx, &(program.clone(), account))
}

pub fn pool_uploads(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    account: AccountNumber,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, PoolUpload)>, Error> {
    let mut range = POOL_UPLOADS.prefix_of(&(program.clone(), account));
    range.start = POOL_UPLOADS.key(&(program.clone(), account, from));
    let range = range.limit(u64::from(limit.max(1)));
    let rows = POOL_UPLOADS.scan(ctx, range)?.into_iter();
    Ok(rows.map(|((_, _, n), upload)| (n, upload)).collect())
}

fn keep_key_packages<R: Registry>(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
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
    let by = offerer::<R>(program, &device);
    if last_resort.is_some() {
        let held = DEVICE_KEY_PACKAGES.prefix_of(&(by.clone(), mls_signature_key, LAST_RESORT));
        for (_, _, _, hash) in DEVICE_KEY_PACKAGES.scan(ctx, held)? {
            KEY_PACKAGES.remove(ctx, &hash);
            DEVICE_KEY_PACKAGES.remove(ctx, &(by.clone(), mls_signature_key, LAST_RESORT, hash));
        }
    }
    let rows = key_packages
        .into_iter()
        .map(|bytes| (bytes, ONE_TIME))
        .chain(last_resort.map(|bytes| (bytes, LAST_RESORT)));
    for (bytes, kind) in rows {
        let hash = offer::<R>(program, &bytes);
        let row = KeyPackageRow {
            device: device.clone(),
            bytes,
            last_resort: kind == LAST_RESORT,
        };
        KEY_PACKAGES.put(ctx, &hash, &row);
        DEVICE_KEY_PACKAGES.insert(ctx, &(by.clone(), mls_signature_key, kind, hash));
    }
    Ok(())
}

pub fn adopt_key_package<R: Registry>(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    device: Vec<u8>,
    bytes: Vec<u8>,
    last_resort: bool,
    admits: Admits,
) -> Result<bool, Error> {
    let Some((holder, mls_signature_key)) = entry::<R>(ctx, &device, program, admits)? else {
        return Ok(false);
    };
    let identity = credential(&ctx.env().chain_id, holder);
    if checked_key_package(&bytes, &identity, &mls_signature_key).is_err() {
        return Ok(false);
    }
    let hash = offer::<R>(program, &bytes);
    let by = offerer::<R>(program, &device);
    let kind = match last_resort {
        true => LAST_RESORT,
        false => ONE_TIME,
    };
    let row = KeyPackageRow {
        device,
        bytes,
        last_resort,
    };
    KEY_PACKAGES.put(ctx, &hash, &row);
    DEVICE_KEY_PACKAGES.insert(ctx, &(by, mls_signature_key, kind, hash));
    Ok(true)
}

pub fn found<R: Registry>(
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
    let Some((holder, mls_signature_key)) = entry::<R>(ctx, &device, program, Admits::People)?
    else {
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
    keep_departures::<R>(ctx, key, &group)?;
    DEVICE_GROUPS.insert(ctx, &(device, id));
    Ok(readers)
}

fn take_key_package<R: Registry>(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    epoch: u64,
    readers: &BTreeSet<AccountNumber>,
    admits: Admits,
    seated: &mut BTreeSet<Vec<u8>>,
    add: &mls_check::Added,
) -> Result<Leaf, Error> {
    let hash = offer::<R>(program, &add.key_package_bytes);
    let Some(row) = KEY_PACKAGES.get(ctx, &hash)? else {
        return Err(invalid(
            "an add's KeyPackage is none a device published here, or it is used up",
        ));
    };
    let Some((account, mls_signature_key)) = entry::<R>(ctx, &row.device, program, admits)? else {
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
    let by = offerer::<R>(program, &row.device);
    if row.last_resort {
        let one_time = DEVICE_KEY_PACKAGES
            .prefix_of(&(by, mls_signature_key, ONE_TIME))
            .limit(1);
        let one_time_left = !DEVICE_KEY_PACKAGES.scan(ctx, one_time)?.is_empty();
        if one_time_left {
            return Err(invalid(
                "an add takes a device's last-resort KeyPackage while it has one-time ones left",
            ));
        }
    } else {
        KEY_PACKAGES.remove(ctx, &hash);
        DEVICE_KEY_PACKAGES.remove(ctx, &(by, mls_signature_key, ONE_TIME, hash));
    }
    Ok(Leaf {
        device: row.device,
        account,
        mls_signature_key,
        added: epoch,
        rejoining: false,
    })
}

fn has_key_packages<R: Registry>(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    device: &[u8],
    key: &[u8; 32],
) -> Result<bool, Error> {
    let any = DEVICE_KEY_PACKAGES
        .prefix_of(&(offerer::<R>(program, device), *key))
        .limit(1);
    Ok(!DEVICE_KEY_PACKAGES.scan(ctx, any)?.is_empty())
}

pub fn commit<R: Registry>(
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
    if !acts_for::<R>(ctx, &committer, &device)? {
        return Err(unauthorized(format!(
            "leaf {} is another device's: a commit is framed by its committer's key, or for an account leaf by a device of the account's device group",
            read.committer
        )));
    }
    let Some((_, mls_signature_key)) = entry::<R>(ctx, &committer.device, program, admits)? else {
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
        added.push(take_key_package::<R>(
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
        let live = entry::<R>(ctx, &leaf.device, program, admits)?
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
        let account_joinable = match entry::<R>(ctx, &account_held, program, admits)? {
            Some((_, key)) => has_key_packages::<R>(ctx, program, &account_held, &key)?,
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
        for held in R::devices_of(ctx, *account)? {
            let joinable = match entry::<R>(ctx, &held, program, admits)? {
                Some((_, key)) => has_key_packages::<R>(ctx, program, &held, &key)?,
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
    keep_departures::<R>(ctx, key, &group)
}

pub fn enter<R: Registry>(
    ctx: &ExecCtx,
    key: &str,
    program: &::program::ProgramId,
    readers: impl FnOnce() -> Result<BTreeSet<AccountNumber>, Error>,
    admits: Admits,
    bytes: Vec<u8>,
) -> Result<(), Error> {
    let id = key.to_owned();
    let mut group = group_of(ctx, key)?;
    let read = mls_check::external_commit(&bytes)
        .map_err(|refused| invalid(format!("the external commit does not read: {refused}")))?;
    if read.group_id != group.group_id {
        return Err(invalid(format!(
            "the external commit is for another group than {key}'s"
        )));
    }
    if read.epoch != group.epoch {
        return Err(wrong_state(format!(
            "{key} is at epoch {}, not {}: enter through its door at the current epoch",
            group.epoch, read.epoch
        )));
    }
    let account = ctx.sender_account()?;
    if !readers()?.contains(&account) {
        return Err(unauthorized(format!(
            "account {account} does not read {key}: only a reader's device enters it"
        )));
    }
    let device = ctx.env().signer()?;
    let Some((holder, mls_signature_key)) = entry::<R>(ctx, &device, program, admits)? else {
        return Err(unauthorized(
            "this frame's key has no live entry for this program: a device enters under the MLS key identity holds for it",
        ));
    };
    if holder != account || read.leaf.signature_key != mls_signature_key.as_slice() {
        return Err(invalid(
            "the entering leaf's signature key is not this device's MLS key in identity",
        ));
    }
    if read.leaf.identity != credential(&ctx.env().chain_id, account) {
        return Err(invalid(
            "the entering leaf's basic credential is not this network and account (mls_groups::credential)",
        ));
    }
    for removed in &read.removes {
        let own = (group.leaves.get(*removed as usize).cloned().flatten())
            .is_some_and(|leaf| leaf.device == device);
        if !own {
            return Err(unauthorized(format!(
                "leaf {removed} is not this device's: an external commit removes only the entering device's own earlier leaf"
            )));
        }
    }
    let still_seated = (group.leaves.iter().enumerate()).any(|(index, leaf)| {
        let removed = read.removes.contains(&(index as u32));
        !removed && leaf.as_ref().is_some_and(|leaf| leaf.device == device)
    });
    if still_seated {
        return Err(wrong_state(format!(
            "this device already holds a leaf of {key}: it reads on from it, or removes it in its external commit"
        )));
    }
    let leaf = Leaf {
        device: device.clone(),
        account,
        mls_signature_key,
        added: group.epoch,
        rejoining: false,
    };
    mls_check::place(&mut group.leaves, &read.removes, [leaf]).map_err(|refused| {
        invalid(format!(
            "the external commit's leaf does not place: {refused}"
        ))
    })?;
    COMMITS.put(ctx, &(id.clone(), group.epoch), &bytes);
    DEVICE_GROUPS.insert(ctx, &(device, id.clone()));
    group.epoch += 1;
    group.seated.retain(|seated| *seated != account);
    GROUPS.put(ctx, &id, &group);
    keep_departures::<R>(ctx, key, &group)
}

pub fn open_door<R: Registry>(ctx: &ExecCtx, key: &str, bytes: Vec<u8>) -> Result<(), Error> {
    let group = group_of(ctx, key)?;
    member::<R>(ctx, key, &group)?;
    let read = mls_check::group_info(&bytes)
        .map_err(|refused| invalid(format!("the GroupInfo does not read: {refused}")))?;
    if read.group_id != group.group_id {
        return Err(invalid(format!(
            "the GroupInfo is for another group than {key}'s"
        )));
    }
    if read.epoch != group.epoch {
        return Err(wrong_state(format!(
            "{key} is at epoch {}, not {}: open its door at the current epoch",
            group.epoch, read.epoch
        )));
    }
    DOORS.put(ctx, &key.to_owned(), &(read.epoch, bytes));
    Ok(())
}

pub fn door(ctx: &QueryCtx, key: &str) -> Result<Option<Vec<u8>>, Error> {
    let Some(group) = group(ctx, key)? else {
        return Ok(None);
    };
    let door = DOORS.get(ctx, &key.to_owned())?;
    Ok(door
        .filter(|(epoch, _)| *epoch == group.epoch)
        .map(|(_, bytes)| bytes))
}

pub fn rejoin(ctx: &ExecCtx, key: &str) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let device = ctx.env().signer()?;
    let mut group = group_of(ctx, key)?;
    let own = |leaf: &&mut Leaf| leaf.account == account && leaf.device == device;
    let Some(leaf) = group.leaves.iter_mut().flatten().find(own) else {
        return Err(unauthorized(format!(
            "this frame's key holds no device leaf of {key}'s group: a leaf an account holds takes no rejoin, since each of its devices opens the group from the archive rows the others write"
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

pub fn key_packages<R: Registry>(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    devices: &[Vec<u8>],
    admits: Admits,
) -> Result<Offered, Error> {
    let mut answered = Vec::new();
    for device in devices {
        let usable = match entry::<R>(ctx, device, program, admits)? {
            Some((_, key)) => {
                let first = DEVICE_KEY_PACKAGES
                    .prefix_of(&(offerer::<R>(program, device), key))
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
