//! Device groups: the MLS group of one account's devices for one program, its archive key chain,
//! the account's MLS key and the secrets its devices share by name, how many keys and entries
//! stopped acting for each account, and when what could open a generation last left it.
use std::collections::{BTreeMap, BTreeSet};

use ::program::crosspond::is_protocol_role;
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, code, invalid, unauthorized, wrong_state};
use mls_groups::{
    Admits, Entered, Group, Leaf, Offered, Offers, Registry, entered_in_identity, group_of,
};
use store::{Map, Set};

use crate::rules::{ACCOUNTS, CROSSINGS, DEPARTED};
use crate::{
    AccountLeaf, AccountMlsKey, AccountNumber, DeviceGroup, DeviceLeaf, FOREIGN, RoleKey,
    SharedSecret, device_group_id, device_group_key, device_group_of,
};

use identity_contract::tables::{
    ACCOUNT_MLS_KEYS as ACCOUNT_KEYS, DEVICE_GROUP_CHAINS as CHAINS,
    DEVICE_GROUP_GENERATIONS as GENERATIONS, DEVICE_OFFERS,
};
pub(crate) const SHARES: Map<(ProgramId, AccountNumber, [u8; 32]), SharedSecret> =
    Map::new("shared-secret/");
pub(crate) const COULD_OPEN: Set<(Vec<u8>, ProgramId, u64)> = Set::new("could-open/");
pub(crate) const LEFT: Map<(ProgramId, AccountNumber, u64), u64> = Map::new("device-group-left/");

const PEOPLE: Admits = Admits::People;

pub(crate) struct Own;

impl Registry for Own {
    const OFFERS: Offers = Offers::EveryProgram;

    fn entered(ctx: &QueryCtx, program: &ProgramId, key: &[u8]) -> Result<Option<Entered>, Error> {
        match crate::devices::device(ctx, key)? {
            Some(record) => entered_in_identity(ctx, program, record),
            None => Ok(None),
        }
    }

    fn acts_as(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
        match crate::rules::of_key(ctx, &key.to_vec()) {
            Ok(account) => Ok(account),
            Err(refused) if refused.code == code::UNAUTHORIZED => Ok(None),
            Err(fault) => Err(fault),
        }
    }

    fn holds_keys(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
        let nature = ACCOUNTS.get(ctx, &account)?.and_then(|kept| kept.nature());
        Ok(nature.is_some_and(|nature| nature.has_devices()))
    }

    fn devices_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
        crate::devices::keys_of(ctx, account)
    }

    fn account_leaves(
        ctx: &QueryCtx,
        program: &ProgramId,
        accounts: &[AccountNumber],
        device: &[u8],
    ) -> Result<Vec<Option<AccountLeaf>>, Error> {
        account_leaves(ctx, program, accounts, device)
    }

    fn departures(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<u64>, Error> {
        departures(ctx, accounts)
    }
}

fn current(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
) -> Result<(u64, String), Error> {
    let generation = GENERATIONS
        .get(ctx, &(program.clone(), account))?
        .ok_or_else(|| {
            wrong_state(format!(
                "account {account} has no device group for {program} yet: FoundDeviceGroup starts it"
            ))
        })?;
    Ok((generation, device_group_key(program, account, generation)))
}

fn live(ctx: &QueryCtx, program: &ProgramId, leaf: &Leaf) -> Result<bool, Error> {
    let entry = mls_groups::entry::<Own>(ctx, &leaf.device, program, PEOPLE)?;
    Ok(entry == Some((leaf.account, leaf.mls_signature_key)))
}

fn acts(ctx: &QueryCtx, program: &ProgramId, kept: &Group, device: &[u8]) -> Result<bool, Error> {
    match kept
        .leaves
        .iter()
        .flatten()
        .find(|leaf| leaf.device == device)
    {
        Some(leaf) => live(ctx, program, leaf),
        None => Ok(false),
    }
}

fn holds(ctx: &ExecCtx, program: &ProgramId, kept: &Group) -> Result<(), Error> {
    let device = ctx.env().signer()?;
    match acts(ctx, program, kept, &device)? {
        true => Ok(()),
        false => Err(unauthorized(
            "this frame's key holds no live leaf of your device group for this program: a device of the group adds it with CommitDeviceGroup",
        )),
    }
}

pub(crate) fn found(
    ctx: &ExecCtx,
    program: ProgramId,
    generation: u64,
    chain: Vec<u8>,
) -> Result<(), Error> {
    if generation == u64::MAX {
        return Err(invalid(format!(
            "generation {generation} has none after it: found a lower one"
        )));
    }
    let account = ctx.sender_account()?;
    if !Own::holds_keys(ctx, account)? {
        return Err(unauthorized(format!(
            "account {account} is no person's and no agent's: only theirs share keys among their devices"
        )));
    }
    let at = (program.clone(), account);
    if let Some(kept) = GENERATIONS.get(ctx, &at)?
        && generation != kept + 1
    {
        return Err(wrong_state(format!(
            "your device group for {program} is at generation {kept}: the next one is {}",
            kept + 1
        )));
    }
    let key = device_group_key(&program, account, generation);
    let group_id = device_group_id(&ctx.env().chain_id, &program, account, generation);
    mls_groups::found::<Own>(ctx, &key, &program, group_id, || {
        Ok::<_, Error>(vec![account])
    })?;
    GENERATIONS.put(ctx, &at, &generation);
    if !chain.is_empty() {
        CHAINS.put(ctx, &(key.clone(), 0), &chain);
    }
    let founded = group_of(ctx, &key)?;
    let_in(ctx, &program, generation, &founded);
    Ok(())
}

pub(crate) fn commit(
    ctx: &ExecCtx,
    program: ProgramId,
    commit: Vec<u8>,
    welcome: Option<Vec<u8>>,
    chain: Vec<u8>,
) -> Result<(), Error> {
    if chain.is_empty() {
        return Err(invalid(
            "a device group's commit carries the archive key of the epoch it leaves, sealed under the one it makes",
        ));
    }
    let account = ctx.sender_account()?;
    let (generation, key) = current(ctx, &program, account)?;
    let readers = || Ok::<_, Error>(BTreeSet::from([account]));
    mls_groups::commit::<Own>(ctx, &key, &program, readers, PEOPLE, commit, welcome)?;
    let committed = group_of(ctx, &key)?;
    CHAINS.put(ctx, &(key, committed.epoch), &chain);
    let_in(ctx, &program, generation, &committed);
    Ok(())
}

fn let_in(ctx: &ExecCtx, program: &ProgramId, generation: u64, group: &Group) {
    for leaf in group.leaves.iter().flatten() {
        COULD_OPEN.insert(ctx, &(leaf.device.clone(), program.clone(), generation));
    }
}

/// A key that recovery words let in was handed by them what stands sealed to them.
pub(crate) fn let_in_by_words(ctx: &ExecCtx, key: &[u8], sealed: Vec<(ProgramId, u64)>) {
    for (program, generation) in sealed {
        COULD_OPEN.insert(ctx, &(key.to_vec(), program, generation));
    }
}

pub(crate) fn publish_key_packages(
    ctx: &ExecCtx,
    program: ProgramId,
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
) -> Result<(), Error> {
    mls_groups::publish_key_packages::<Own>(ctx, &program, key_packages, last_resort, PEOPLE)?;
    let at = (program, ctx.sender_account()?);
    let offered = DEVICE_OFFERS.get(ctx, &at)?.unwrap_or(0);
    DEVICE_OFFERS.put(ctx, &at, &(offered + 1));
    Ok(())
}

pub(crate) fn seals(
    ctx: &ExecCtx,
    program: &ProgramId,
    generation: u64,
    epoch: u64,
    sealed: &str,
) -> Result<AccountNumber, Error> {
    let account = ctx.sender_account()?;
    let (kept_generation, key) = current(ctx, program, account)?;
    let kept = group_of(ctx, &key)?;
    let on_the_current_epoch = generation == kept_generation && epoch == kept.epoch;
    if !on_the_current_epoch {
        return Err(wrong_state(format!(
            "your device group for {program} is at generation {kept_generation}, epoch {}: seal {sealed} under that epoch's archive key",
            kept.epoch
        )));
    }
    if kept.behind {
        return Err(wrong_state(format!(
            "your device group for {program} is behind: commit it first, so no device it lost opens {sealed}"
        )));
    }
    holds(ctx, program, &kept)?;
    Ok(account)
}

pub(crate) fn set_account_key(
    ctx: &ExecCtx,
    program: ProgramId,
    generation: u64,
    epoch: u64,
    mls_signature_key: [u8; 32],
    sealed: Vec<u8>,
) -> Result<(), Error> {
    if sealed.is_empty() {
        return Err(invalid(
            "an account's MLS key carries its secret sealed under the device group's archive key of the epoch it is set at",
        ));
    }
    let account = seals(ctx, &program, generation, epoch, "the account's MLS key")?;
    let row = AccountMlsKey {
        generation,
        epoch,
        mls_signature_key,
        sealed,
        retired: false,
    };
    keep_account_key(ctx, &(program, account), &row)
}

fn keep_account_key(
    ctx: &ExecCtx,
    at: &(ProgramId, AccountNumber),
    row: &AccountMlsKey,
) -> Result<(), Error> {
    let before = crate::rules::card_told(ctx, at.1)?;
    ACCOUNT_KEYS.put(ctx, at, row);
    crate::rules::keys_changed(ctx, at.1, before)
}

pub(crate) fn share_secret(
    ctx: &ExecCtx,
    program: ProgramId,
    name: [u8; 32],
    generation: u64,
    epoch: u64,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    if sealed.is_empty() {
        return Err(invalid("a shared secret carries its sealed bytes"));
    }
    let account = seals(ctx, &program, generation, epoch, "the secret")?;
    let at = (program, account, name);
    if !SHARES.has(ctx, &at) {
        let secret = SharedSecret {
            generation,
            epoch,
            sealed,
        };
        SHARES.put(ctx, &at, &secret);
    }
    Ok(())
}

pub(crate) enum Gone {
    Key,
    EntriesOf(Vec<ProgramId>),
}

impl Gone {
    fn reaches(&self, ctx: &QueryCtx, program: &ProgramId) -> Result<bool, Error> {
        let Gone::EntriesOf(names) = self else {
            return Ok(true);
        };
        for name in names {
            if ctx.same_program(name, program)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub(crate) fn departed(
    ctx: &ExecCtx,
    account: AccountNumber,
    key: &[u8],
    gone: &Gone,
) -> Result<(), Error> {
    let count = DEPARTED.get(ctx, &account)?.unwrap_or(0);
    DEPARTED.put(ctx, &account, &(count + 1));
    let mut opened = crate::recovery::opened(ctx, account)?;
    opened.extend(held(ctx, account, key)?);
    for (program, generation) in opened {
        if gone.reaches(ctx, &program)? {
            lost(ctx, &(program, account), generation)?;
        }
    }
    Ok(())
}

fn held(
    ctx: &QueryCtx,
    account: AccountNumber,
    key: &[u8],
) -> Result<BTreeSet<(ProgramId, u64)>, Error> {
    let groups = mls_groups::groups_of(ctx, key)?.into_iter();
    let theirs = groups
        .filter_map(|group| device_group_of(&group))
        .filter(|(_, holder, _)| *holder == account);
    Ok(theirs
        .map(|(program, _, generation)| (program, generation))
        .collect())
}

/// Notes that a key left its account, with every generation it could open: those it ever held a
/// leaf of, those the words that let it in handed it, and those sealed to it, if it was words.
pub(crate) fn left(
    ctx: &ExecCtx,
    account: AccountNumber,
    key: &[u8],
    sealed_to_it: Vec<(ProgramId, u64)>,
) -> Result<(), Error> {
    let mut could_open = held(ctx, account, key)?;
    could_open.extend(sealed_to_it);
    for noted in COULD_OPEN.scan(ctx, COULD_OPEN.prefix_of(&key.to_vec()))? {
        COULD_OPEN.remove(ctx, &noted);
        let (_, program, generation) = noted;
        could_open.insert((program, generation));
    }
    let newest: BTreeMap<ProgramId, u64> = could_open.into_iter().collect();
    for (program, generation) in &newest {
        note_left(ctx, program, account, *generation)?;
    }
    crate::announced::openers_left(ctx, account, newest)
}

fn note_left(
    ctx: &ExecCtx,
    program: &ProgramId,
    account: AccountNumber,
    generation: u64,
) -> Result<(), Error> {
    let noted = LEFT.scan(ctx, LEFT.prefix_of(&(program.clone(), account)))?;
    for (at, _) in noted {
        let says_less_from_now_on = at.2 <= generation;
        if says_less_from_now_on {
            LEFT.remove(ctx, &at);
        }
    }
    let at = (program.clone(), account, generation);
    LEFT.put(ctx, &at, &ctx.env().height);
    Ok(())
}

pub(crate) fn last_left(
    ctx: &QueryCtx,
    program: &ProgramId,
    keys: Vec<(AccountNumber, u64)>,
) -> Result<Vec<Option<u64>>, Error> {
    let answered = keys.into_iter().map(|(account, generation)| {
        let mut range = LEFT.prefix_of(&(program.clone(), account));
        range.start = LEFT.key(&(program.clone(), account, generation));
        let first = LEFT.scan(ctx, range.limit(1))?.pop();
        Ok(first.map(|(_, height)| height))
    });
    answered.collect()
}

pub(crate) fn lost(
    ctx: &ExecCtx,
    at: &(ProgramId, AccountNumber),
    generation: u64,
) -> Result<(), Error> {
    let Some(kept) = GENERATIONS.get(ctx, at)? else {
        return Ok(());
    };
    if generation == kept {
        mls_groups::mark_behind(ctx, &device_group_key(&at.0, at.1, generation))?;
    }
    let Some(mut row) = ACCOUNT_KEYS.get(ctx, at)? else {
        return Ok(());
    };
    let opened_the_key = (row.generation..=kept).contains(&generation);
    if opened_the_key {
        row.retired = true;
        keep_account_key(ctx, at, &row)?;
    }
    Ok(())
}

pub(crate) fn standing(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
) -> Result<Option<(u64, u64)>, Error> {
    let Some(generation) = GENERATIONS.get(ctx, &(program.clone(), account))? else {
        return Ok(None);
    };
    let kept = group_of(ctx, &device_group_key(program, account, generation))?;
    Ok(Some((generation, kept.epoch)))
}

pub(crate) fn device_group(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
) -> Result<Option<DeviceGroup>, Error> {
    let at = (program.clone(), account);
    let Some(generation) = GENERATIONS.get(ctx, &at)? else {
        return Ok(None);
    };
    let kept = group_of(ctx, &device_group_key(program, account, generation))?;
    let leaves = (kept.leaves.into_iter())
        .map(|leaf| {
            leaf.map(|leaf| DeviceLeaf {
                key: leaf.device,
                mls_signature_key: leaf.mls_signature_key,
                added: leaf.added,
            })
        })
        .collect();
    Ok(Some(DeviceGroup {
        generation,
        group_id: kept.group_id,
        epoch: kept.epoch,
        leaves,
        behind: kept.behind,
        account_key: ACCOUNT_KEYS.get(ctx, &at)?,
    }))
}

pub(crate) fn account_leaves(
    ctx: &QueryCtx,
    program: &ProgramId,
    accounts: &[AccountNumber],
    device: &[u8],
) -> Result<Vec<Option<AccountLeaf>>, Error> {
    accounts
        .iter()
        .map(|account| account_leaf(ctx, program, *account, device))
        .collect()
}

fn account_leaf(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
    device: &[u8],
) -> Result<Option<AccountLeaf>, Error> {
    if account & FOREIGN != 0 {
        return foreign_leaf(ctx, program, account);
    }
    let at = (program.clone(), account);
    let Some(generation) = GENERATIONS.get(ctx, &at)? else {
        return Ok(None);
    };
    let kept = group_of(ctx, &device_group_key(program, account, generation))?;
    let live_key = ACCOUNT_KEYS.get(ctx, &at)?.filter(|key| !key.retired);
    Ok(Some(AccountLeaf {
        generation,
        epoch: kept.epoch,
        behind: kept.behind,
        mls_signature_key: live_key.map(|key| key.mls_signature_key),
        acts: acts(ctx, program, &kept, device)?,
    }))
}

fn foreign_leaf(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
) -> Result<Option<AccountLeaf>, Error> {
    let Some(card) = CROSSINGS.get(ctx, &account)?.and_then(|card| card.read()) else {
        return Ok(None);
    };
    let mut roles = protocol_roles(ctx, program)?.into_iter();
    let given = roles.find_map(|role| card.keys.0.iter().find(|key| key.role == role));
    Ok(given.map(|key| AccountLeaf {
        generation: 0,
        epoch: 0,
        behind: false,
        mls_signature_key: Some(key.mls_signature_key),
        acts: false,
    }))
}

fn protocol_roles(ctx: &QueryCtx, program: &ProgramId) -> Result<Vec<String>, Error> {
    let now = ctx.runs_as(program)?;
    let fills = |(role, bound): &(&str, &ProgramId)| is_protocol_role(role) && **bound == now;
    let env = ctx.env();
    let roles = env.roles.iter().filter(fills);
    Ok(roles.map(|(role, _)| role.to_owned()).collect())
}

pub(crate) fn role_keys(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<RoleKey>, Error> {
    let mut keys: Vec<RoleKey> = Vec::new();
    let mut at = None;
    loop {
        at = next_grouped(ctx, at)?;
        let Some(program) = &at else {
            return Ok(keys);
        };
        let kept = ACCOUNT_KEYS.get(ctx, &(program.clone(), account))?;
        let Some(live) = kept.filter(|key| !key.retired) else {
            continue;
        };
        for role in protocol_roles(ctx, program)? {
            if !keys.iter().any(|key| key.role == role) {
                keys.push(RoleKey {
                    role,
                    mls_signature_key: live.mls_signature_key,
                });
            }
        }
    }
}

fn next_grouped(ctx: &QueryCtx, after: Option<ProgramId>) -> Result<Option<ProgramId>, Error> {
    let mut range = GENERATIONS.prefix_of(&());
    if let Some(after) = after {
        range = range.after(GENERATIONS.key(&(after, AccountNumber::MAX)));
    }
    let found = GENERATIONS.scan(ctx, range.limit(1))?.pop();
    Ok(found.map(|((program, _), _)| program))
}

pub(crate) fn commits(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
    generation: u64,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let group = device_group_key(program, account, generation);
    mls_groups::commits(ctx, &group, 0, from, limit)
}

pub(crate) fn welcome(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
    generation: u64,
    epoch: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let group = device_group_key(program, account, generation);
    mls_groups::welcome(ctx, &group, 0, epoch)
}

pub(crate) fn key_packages(
    ctx: &QueryCtx,
    program: &ProgramId,
    devices: &[Vec<u8>],
) -> Result<Offered, Error> {
    mls_groups::key_packages::<Own>(ctx, program, devices, PEOPLE)
}

fn sealed_from(
    ctx: &QueryCtx,
    rows: &Map<(String, u64), Vec<u8>>,
    group: String,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let mut range = rows.prefix_of(&group);
    range.start = rows.key(&(group, from));
    let range = range.limit(u64::from(limit.max(1)));
    let kept = rows.scan(ctx, range)?.into_iter();
    Ok(kept.map(|((_, epoch), sealed)| (epoch, sealed)).collect())
}

pub(crate) fn chain(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
    generation: u64,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let group = device_group_key(program, account, generation);
    sealed_from(ctx, &CHAINS, group, from, limit)
}

pub(crate) fn shared_secret(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
    name: [u8; 32],
) -> Result<Option<SharedSecret>, Error> {
    SHARES.get(ctx, &(program.clone(), account, name))
}

pub(crate) fn departed_of(ctx: &QueryCtx, account: AccountNumber) -> Result<u64, Error> {
    Ok(DEPARTED.get(ctx, &account)?.unwrap_or(0))
}

pub(crate) fn departures(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<u64>, Error> {
    let counted = accounts.iter().map(|account| departed_of(ctx, *account));
    counted.collect()
}
