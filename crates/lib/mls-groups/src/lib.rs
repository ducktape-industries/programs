//! The program side of MLS groups (RFC 9420) a program keeps beside its places: leaf tables,
//! KeyPackages, commits checked by mls-check against identity's device entries, the standing of each
//! leaf's account, a place's next generation, and the copy of a group another network orders.
use std::collections::{BTreeMap, BTreeSet};

use ::identity as role;
use ::program::schema::Table;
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
pub const DEPARTURES: Map<String, Vec<(AccountNumber, u64)>> = Map::new("mls-departures/");
pub const ACCOUNT_POOLS: Map<(String, AccountNumber), AccountPool> = Map::new("mls-account-pool/");
pub const POOL_UPLOADS: Map<(String, AccountNumber, u64), PoolUpload> =
    Map::new("mls-pool-upload/");

pub const PAST: Map<(String, u64), Group> = Map::new("mls-past-group/");

const GENERATION: &str = "//";

// What a program with MLS groups names beside its own tables.
pub const TABLES: &[Table] = &[
    GROUPS.table(),
    PAST.table(),
    DEVICE_GROUPS.table(),
    KEY_PACKAGES.table(),
    DEVICE_KEY_PACKAGES.table(),
    COMMITS.table(),
    WELCOMES.table(),
    DEPARTURES.table(),
    ACCOUNT_POOLS.table(),
    POOL_UPLOADS.table(),
];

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

pub struct Ends {
    pub ours: AccountNumber,
    pub our_credential: Vec<u8>,
    pub theirs: AccountNumber,
    pub their_key: Option<[u8; 32]>,
}

pub struct Followed {
    pub commit: Vec<u8>,
    pub welcome: Option<Vec<u8>>,
    pub signed_by: [u8; 32],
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

pub fn place_at(place: &str, generation: u64) -> String {
    match generation {
        0 => place.to_owned(),
        generation => format!("{generation}{GENERATION}{place}"),
    }
}

pub fn placed(named: &str) -> (&str, u64) {
    let started_again = named.split_once(GENERATION).and_then(|(count, place)| {
        let generation = count.parse::<u64>().ok()?;
        (generation > 0 && place_at(place, generation) == named).then_some((place, generation))
    });
    started_again.unwrap_or((named, 0))
}

pub fn generation_of(group_id: &[u8]) -> u64 {
    let named = abi::decode::<(Vec<u8>, String)>(group_id).map(|(_, place)| place);
    let named = named
        .or_else(|_| abi::decode::<(Vec<u8>, String, String)>(group_id).map(|(_, _, place)| place));
    named.map_or(0, |place| placed(&place).1)
}

fn group_id_at(group_id: Vec<u8>, generation: u64) -> Result<Vec<u8>, Error> {
    if generation == 0 {
        return Ok(group_id);
    }
    if let Ok((chain, place)) = abi::decode::<(Vec<u8>, String)>(&group_id) {
        return Ok(abi::encode(&(chain, place_at(&place, generation))));
    }
    let named = abi::decode::<(Vec<u8>, String, String)>(&group_id);
    let (chain, program, place) = named.map_err(|_| {
        invalid("this group's id names no place, so another cannot be started after it")
    })?;
    Ok(abi::encode(&(chain, program, place_at(&place, generation))))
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

fn takes_over<R: Registry>(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    admits: Admits,
    group: &Group,
    leaf: &Leaf,
    device: &[u8],
) -> Result<bool, Error> {
    let seated = (group.leaves.iter().flatten()).any(|held| held.device == device);
    if seated || account_of(&leaf.device).is_some() {
        return Ok(false);
    }
    let now = entry::<R>(ctx, device, program, admits)?;
    Ok(now == Some((leaf.account, leaf.mls_signature_key)))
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

/// The MLS key a device signs with for one program, and whose device it says it is.
pub struct Entered {
    pub account: AccountNumber,
    pub kind: role::DeviceKind,
    pub mls_signature_key: [u8; 32],
}

/// What a device published in identity for a program.
pub fn entered_in_identity(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    record: role::Device,
) -> Result<Option<Entered>, Error> {
    let mls_key = (record.entry_for(ctx, program)?).map(|entry| entry.mls_signature_key);
    Ok(mls_key.map(|mls_signature_key| Entered {
        account: record.account,
        kind: record.kind,
        mls_signature_key,
    }))
}

pub trait Registry {
    const OFFERS: Offers;

    fn entered(
        ctx: &QueryCtx,
        program: &::program::ProgramId,
        key: &[u8],
    ) -> Result<Option<Entered>, Error>;
    fn acts_as(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error>;
    /// Whether an account of this kind may hold the keys of a group kept here.
    fn holds_keys(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error>;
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

    fn entered(
        ctx: &QueryCtx,
        program: &::program::ProgramId,
        key: &[u8],
    ) -> Result<Option<Entered>, Error> {
        match device(ctx, key)? {
            Some(record) => entered_in_identity(ctx, program, record),
            None => Ok(None),
        }
    }

    fn acts_as(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
        acts_as(ctx, key)
    }

    fn holds_keys(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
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
    match R::holds_keys(ctx, account)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {account} is no person: an MLS group's readers are people, never an agent or a program. The people who are to read it seal it themselves, on their own devices in the app, where no agent is among them"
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
        let a_person_of_this_program = &of == program && R::holds_keys(ctx, account)?;
        if !a_person_of_this_program {
            return Ok(None);
        }
        let key = leaf_of::<R>(ctx, &of, account, &[])?.and_then(|leaf| leaf.mls_signature_key);
        return Ok(key.map(|key| (account, key)));
    }
    let Some(entered) = R::entered(ctx, program, device)? else {
        return Ok(None);
    };
    let kind_admitted = match entered.kind {
        ::identity::DeviceKind::Person => R::holds_keys(ctx, entered.account)?,
        ::identity::DeviceKind::Node => admits == Admits::PeopleAndNodes,
    };
    let acts_for_its_account = kind_admitted && R::acts_as(ctx, device)? == Some(entered.account);
    Ok(acts_for_its_account.then_some((entered.account, entered.mls_signature_key)))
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

pub fn generation(ctx: &QueryCtx, key: &str) -> Result<u64, Error> {
    if let Some(standing) = group(ctx, key)? {
        return Ok(generation_of(&standing.group_id));
    }
    let last = PAST.prefix_of(&key.to_owned()).reverse().limit(1);
    let last = PAST.scan(ctx, last)?.into_iter().next();
    Ok(last.map_or(0, |((_, ended), _)| ended + 1))
}

pub fn next_group_id(ctx: &QueryCtx, key: &str, group_id: Vec<u8>) -> Result<Vec<u8>, Error> {
    let at = generation(ctx, key)?;
    let stands = GROUPS.has(ctx, &key.to_owned());
    group_id_at(group_id, at + u64::from(stands))
}

pub fn group_at(ctx: &QueryCtx, key: &str, at: u64) -> Result<Option<Group>, Error> {
    match PAST.get(ctx, &(key.to_owned(), at))? {
        Some(ended) => Ok(Some(ended)),
        None if at == generation(ctx, key)? => group(ctx, key),
        None => Ok(None),
    }
}

pub fn end(ctx: &ExecCtx, key: &str) -> Result<(), Error> {
    let id = key.to_owned();
    let ended = group_of(ctx, key)?;
    let at = generation(ctx, key)?;
    for leaf in ended.leaves.iter().flatten() {
        DEVICE_GROUPS.remove(ctx, &(leaf.device.clone(), id.clone()));
    }
    DEPARTURES.remove(ctx, &id);
    GROUPS.remove(ctx, &id);
    PAST.put(ctx, &(id, at), &ended);
    Ok(())
}

pub fn holds_leaf(ctx: &QueryCtx, device: &[u8], key: &str) -> bool {
    DEVICE_GROUPS.has(ctx, &(device.to_vec(), key.to_owned()))
}

pub fn groups_of(ctx: &QueryCtx, device: &[u8]) -> Result<Vec<String>, Error> {
    let held = DEVICE_GROUPS.prefix_of(&device.to_vec());
    let held = DEVICE_GROUPS.scan(ctx, held)?.into_iter();
    Ok(held.map(|(_, key)| key).collect())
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
            "a KeyPackage's leaf signature key is not the MLS key this device published for this program",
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
        &credential(&ctx.env().chain_id, account),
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
    clear_key_packages::<R>(ctx, program, &held)?;
    keep_key_packages::<R>(
        ctx,
        program,
        held,
        &credential(&ctx.env().chain_id, account),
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

pub fn last_resort<R: Registry>(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    account: AccountNumber,
) -> Result<Option<Vec<u8>>, Error> {
    let held = account_device(program, account);
    let Some((_, key)) = entry::<R>(ctx, &held, program, Admits::People)? else {
        return Ok(None);
    };
    let offered = DEVICE_KEY_PACKAGES
        .prefix_of(&(offerer::<R>(program, &held), key, LAST_RESORT))
        .limit(1);
    let offered = DEVICE_KEY_PACKAGES.scan(ctx, offered)?;
    let Some((_, _, _, hash)) = offered.first() else {
        return Ok(None);
    };
    Ok(KEY_PACKAGES.get(ctx, hash)?.map(|row| row.bytes))
}

pub fn keep_lent<R: Registry>(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    account: AccountNumber,
    identity: &[u8],
    lent: Vec<u8>,
) -> Result<(), Error> {
    let held = account_device(program, account);
    let Some((_, mls_signature_key)) = entry::<R>(ctx, &held, program, Admits::People)? else {
        return Err(wrong_state(format!(
            "account {account}'s card gives no key for this program, so its KeyPackage cannot be told as its own"
        )));
    };
    checked_key_package(&lent, identity, &mls_signature_key)?;
    clear_key_packages::<R>(ctx, program, &held)?;
    put_key_packages::<R>(
        ctx,
        program,
        &held,
        mls_signature_key,
        Vec::new(),
        Some(lent),
    );
    Ok(())
}

/// The MLS key a KeyPackage's leaf signs with, read before anything says whose package it is.
pub fn mls_key_of(key_package: &[u8]) -> Result<[u8; 32], Error> {
    let read = mls_check::key_package(key_package)
        .map_err(|refused| invalid(format!("a KeyPackage does not read: {refused}")))?;
    <[u8; 32]>::try_from(read.leaf.signature_key.as_slice())
        .map_err(|_| invalid("a KeyPackage's leaf signature key is not 32 bytes"))
}

pub fn has_one_time<R: Registry>(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    device: &[u8],
    mls_signature_key: &[u8; 32],
) -> Result<bool, Error> {
    let left = (offerer::<R>(program, device), *mls_signature_key, ONE_TIME);
    let left = DEVICE_KEY_PACKAGES.prefix_of(&left).limit(1);
    Ok(!DEVICE_KEY_PACKAGES.scan(ctx, left)?.is_empty())
}

pub fn clear_key_packages<R: Registry>(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    device: &[u8],
) -> Result<(), Error> {
    let by = offerer::<R>(program, device);
    let offered = DEVICE_KEY_PACKAGES.prefix_of(&by);
    for (_, key, kind, hash) in DEVICE_KEY_PACKAGES.scan(ctx, offered)? {
        KEY_PACKAGES.remove(ctx, &hash);
        DEVICE_KEY_PACKAGES.remove(ctx, &(by.clone(), key, kind, hash));
    }
    Ok(())
}

fn keep_key_packages<R: Registry>(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    device: Vec<u8>,
    identity: &[u8],
    mls_signature_key: [u8; 32],
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
) -> Result<(), Error> {
    for bytes in key_packages.iter().chain(last_resort.iter()) {
        checked_key_package(bytes, identity, &mls_signature_key)?;
    }
    let by = offerer::<R>(program, &device);
    if last_resort.is_some() {
        let held = DEVICE_KEY_PACKAGES.prefix_of(&(by.clone(), mls_signature_key, LAST_RESORT));
        for (_, _, _, hash) in DEVICE_KEY_PACKAGES.scan(ctx, held)? {
            KEY_PACKAGES.remove(ctx, &hash);
            DEVICE_KEY_PACKAGES.remove(ctx, &(by.clone(), mls_signature_key, LAST_RESORT, hash));
        }
    }
    put_key_packages::<R>(
        ctx,
        program,
        &device,
        mls_signature_key,
        key_packages,
        last_resort,
    );
    Ok(())
}

fn put_key_packages<R: Registry>(
    ctx: &ExecCtx,
    program: &::program::ProgramId,
    device: &[u8],
    mls_signature_key: [u8; 32],
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
) {
    let by = offerer::<R>(program, device);
    let rows = key_packages
        .into_iter()
        .map(|bytes| (bytes, ONE_TIME))
        .chain(last_resort.map(|bytes| (bytes, LAST_RESORT)));
    for (bytes, kind) in rows {
        let hash = offer::<R>(program, &bytes);
        let row = KeyPackageRow {
            device: device.to_vec(),
            bytes,
            last_resort: kind == LAST_RESORT,
        };
        KEY_PACKAGES.put(ctx, &hash, &row);
        DEVICE_KEY_PACKAGES.insert(ctx, &(by.clone(), mls_signature_key, kind, hash));
    }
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
    if GROUPS.has(ctx, &key.to_owned()) {
        return Err(wrong_state(format!("{key} is sealed already")));
    }
    let at = generation(ctx, key)?;
    let founded = founding::<R>(ctx, key, program, group_id_at(group_id, at)?, readers)?;
    start::<R>(ctx, key, founded)
}

pub fn restart<R: Registry>(
    ctx: &ExecCtx,
    key: &str,
    program: &::program::ProgramId,
    group_id: Vec<u8>,
    readers: impl FnOnce() -> Result<Vec<AccountNumber>, Error>,
) -> Result<Vec<AccountNumber>, Error> {
    let at = generation(ctx, key)? + 1;
    let founded = founding::<R>(ctx, key, program, group_id_at(group_id, at)?, readers)?;
    end(ctx, key)?;
    start::<R>(ctx, key, founded)
}

fn founding<R: Registry>(
    ctx: &ExecCtx,
    key: &str,
    program: &::program::ProgramId,
    group_id: Vec<u8>,
    readers: impl FnOnce() -> Result<Vec<AccountNumber>, Error>,
) -> Result<(Group, Vec<AccountNumber>), Error> {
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
            device,
            account: sealer,
            mls_signature_key,
            added: 0,
            rejoining: false,
        })],
        behind: others,
        seated: Vec::new(),
    };
    Ok((group, readers))
}

fn start<R: Registry>(
    ctx: &ExecCtx,
    key: &str,
    (group, readers): (Group, Vec<AccountNumber>),
) -> Result<Vec<AccountNumber>, Error> {
    let id = key.to_owned();
    GROUPS.put(ctx, &id, &group);
    keep_departures::<R>(ctx, key, &group)?;
    for leaf in group.leaves.into_iter().flatten() {
        DEVICE_GROUPS.insert(ctx, &(leaf.device, id.clone()));
    }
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
        if has_one_time::<R>(ctx, program, &row.device, &mls_signature_key)? {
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
    let seated_as = group
        .leaves
        .get(read.committer as usize)
        .cloned()
        .flatten()
        .ok_or_else(|| invalid(format!("leaf {} holds no member", read.committer)))?;
    let committer = match takes_over::<R>(ctx, program, admits, &group, &seated_as, &device)? {
        true => Leaf {
            device: device.clone(),
            ..seated_as.clone()
        },
        false => seated_as.clone(),
    };
    if let Some(seat) = group.leaves.get_mut(read.committer as usize) {
        *seat = Some(committer.clone());
    }
    if !acts_for::<R>(ctx, &committer, &device)? {
        return Err(unauthorized(format!(
            "leaf {} is another device's: a commit is framed by its committer's key, by the key its account's device now publishes the leaf's MLS key under, or for an account leaf by a device of the account's device group",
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
            "the committer's leaf signature key is not the MLS key its device publishes now: commit with a path under that one",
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
        for seat in offered_seats::<R>(ctx, program, *account, admits)? {
            if taken.contains(&seat) {
                continue;
            }
            let add = match seat == account_device(program, *account) {
                true => "account leaf".to_owned(),
                false => format!("device {}", abi::hex(&seat)),
            };
            return Err(wrong_state(format!(
                "account {account} reads {key} and holds no leaf: add its {add}"
            )));
        }
    }
    let at = (place_at(key, generation(ctx, key)?), group.epoch);
    COMMITS.put(ctx, &at, &bytes);
    if let Some(welcome) = welcome {
        WELCOMES.put(ctx, &at, &welcome);
    }
    if committer.device != seated_as.device {
        DEVICE_GROUPS.remove(ctx, &(seated_as.device, id.clone()));
        DEVICE_GROUPS.insert(ctx, &(committer.device, id.clone()));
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

fn leaf_there(
    program: &::program::ProgramId,
    ends: &Ends,
    credential: &[u8],
    key: [u8; 32],
    added: u64,
) -> Leaf {
    let theirs = ends.their_key == Some(key);
    let ours = !theirs && credential == ends.our_credential;
    let account = match ours {
        true => ends.ours,
        false => ends.theirs,
    };
    let device = match ours || theirs {
        true => account_device(program, account),
        false => key.to_vec(),
    };
    Leaf {
        device,
        account,
        mls_signature_key: key,
        added,
        rejoining: false,
    }
}

fn copy_to_follow(
    ctx: &ExecCtx,
    key: &str,
    program: &::program::ProgramId,
    ends: &Ends,
    read: &mls_check::Commit,
    signed_by: [u8; 32],
) -> Result<Group, Error> {
    let standing = group(ctx, key)?;
    let followed = (standing.as_ref()).filter(|copy| copy.group_id == read.group_id);
    if let Some(copy) = followed {
        if copy.epoch != read.epoch {
            return Err(wrong_state(format!(
                "{key} is at epoch {}, not {}: a commit was missed, so start another group",
                copy.epoch, read.epoch
            )));
        }
        return Ok(copy.clone());
    }
    let is_first = read.epoch == 0 && read.committer == 0;
    let generation = generation_of(&read.group_id);
    let after_the_last =
        (standing.as_ref()).is_none_or(|ended| generation > generation_of(&ended.group_id));
    let starts_the_copy = is_first && after_the_last;
    if !starts_the_copy {
        return Err(wrong_state(format!(
            "{key} follows another group: only the first commit of a later one starts after it"
        )));
    }
    if let Some(ended) = standing {
        PAST.put(
            ctx,
            &(key.to_owned(), generation_of(&ended.group_id)),
            &ended,
        );
    }
    let founder = leaf_there(program, ends, &[], signed_by, 0);
    Ok(Group {
        group_id: read.group_id.clone(),
        epoch: 0,
        leaves: vec![Some(founder)],
        behind: false,
        seated: Vec::new(),
    })
}

pub fn follow(
    ctx: &ExecCtx,
    key: &str,
    program: &::program::ProgramId,
    ends: &Ends,
    followed: Followed,
) -> Result<(), Error> {
    let Followed {
        commit,
        welcome,
        signed_by,
    } = followed;
    let read = mls_check::commit(&commit)
        .map_err(|refused| invalid(format!("the commit does not read: {refused}")))?;
    let adds_without_a_welcome = !read.adds.is_empty() && welcome.is_none();
    if adds_without_a_welcome {
        return Err(invalid(
            "a commit that adds carries the welcome its new members join by",
        ));
    }
    let mut copy = copy_to_follow(ctx, key, program, ends, &read, signed_by)?;
    let mut added = Vec::new();
    for add in &read.adds {
        let leaf = &add.key_package.leaf;
        let key = <[u8; 32]>::try_from(leaf.signature_key.as_slice())
            .map_err(|_| invalid("an add's leaf signature key is not 32 bytes"))?;
        added.push(leaf_there(program, ends, &leaf.identity, key, copy.epoch));
    }
    let committer = read.committer as usize;
    if !matches!(copy.leaves.get(committer), Some(Some(_))) {
        return Err(invalid(format!("leaf {} holds no member", read.committer)));
    }
    mls_check::place(&mut copy.leaves, &read.removes, added)
        .map_err(|refused| invalid(format!("the commit's leaves do not place: {refused}")))?;
    if let Some(Some(leaf)) = copy.leaves.get_mut(committer) {
        *leaf = leaf_there(program, ends, &[], signed_by, leaf.added);
    }
    let at = (place_at(key, generation_of(&copy.group_id)), copy.epoch);
    COMMITS.put(ctx, &at, &commit);
    if let Some(welcome) = welcome {
        WELCOMES.put(ctx, &at, &welcome);
    }
    copy.epoch += 1;
    GROUPS.put(ctx, &key.to_owned(), &copy);
    Ok(())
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
    generation: u64,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let id = place_at(key, generation);
    let mut range = COMMITS.prefix_of(&id);
    range.start = COMMITS.key(&(id, from));
    let range = range.limit(u64::from(limit.max(1)));
    Ok(COMMITS
        .scan(ctx, range)?
        .into_iter()
        .map(|((_, epoch), bytes)| (epoch, bytes))
        .collect())
}

pub fn welcome(
    ctx: &QueryCtx,
    key: &str,
    generation: u64,
    epoch: u64,
) -> Result<Option<Vec<u8>>, Error> {
    WELCOMES.get(ctx, &(place_at(key, generation), epoch))
}

pub fn offered_seats<R: Registry>(
    ctx: &QueryCtx,
    program: &::program::ProgramId,
    account: AccountNumber,
    admits: Admits,
) -> Result<Vec<Vec<u8>>, Error> {
    let offers = |device: &[u8]| match entry::<R>(ctx, device, program, admits)? {
        Some((_, key)) => has_key_packages::<R>(ctx, program, device, &key),
        None => Ok(false),
    };
    let account_leaf = account_device(program, account);
    if offers(&account_leaf)? {
        return Ok(vec![account_leaf]);
    }
    let mut seats = Vec::new();
    for device in R::devices_of(ctx, account)? {
        if offers(&device)? {
            seats.push(device);
        }
    }
    Ok(seats)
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
