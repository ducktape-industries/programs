// The rules: who acts as an account, then the ops and queries.

use std::collections::BTreeSet;

use ::program::{
    Error, ExecCtx, Need, Origin, Ownership, Party, ProgramId, QueryCtx, Resource, Scheme,
    already_exists, code, decoded, invalid, not_found, unauthorized, wrong_state,
};
use abi::BlobId;
use abi::open::{Later, Open};
use identity_contract::tables::INVITES;
use store::{Item, Map, Renamed, Set};

use crate::devices::STOPPED;
use crate::ephemeral::EPHEMERAL;
use crate::finding::keep;
use crate::refusals::{called, no_account, not_its_steward, sent_by, voted};
use crate::{
    Account, AccountNumber, Admission, Answering, Asker, CONSENT_NAMESPACE, Card, Category, Change,
    Computer, Consent, Control, Crossing, FOREIGN, Founder, Genesis, Key, Kind, Life, LinkId, Look,
    Op, PageRequest, PageResponse, ReaderKey, ReadsFor, Reference, RemovalAgreement, Reply,
    ResourceAddress, Script, Shown, Standing, Status,
};

pub(crate) use identity_contract::tables::{ACCOUNTS, ANSWERS, CROSSINGS, DEPARTED, OF_KEY};
pub(crate) const OF_PROGRAM: Map<ProgramId, AccountNumber> = Map::new("m/");
pub(crate) const GENERATION: Map<Vec<u8>, u64> = Map::new("g/");
pub(crate) const MANAGED: Set<(AccountNumber, AccountNumber)> = Set::new("d/");
pub(crate) const STATUSES: Map<AccountNumber, Status> = Map::new("status/");
pub(crate) const LOOKS: Map<(AccountNumber, u8), BlobId> = Map::new("look/");
pub(crate) const FIRST_ACCOUNT: Map<Vec<u8>, AccountNumber> = Map::new("first-account/");
pub(crate) const NEXT: Item<AccountNumber> = Item::new("next");
pub(crate) const FOUNDER: Item<AccountNumber> = Item::new("founder");
const FOUNDER_NAME: &str = "founder";
pub(crate) const OF_FOREIGN: Map<(LinkId, AccountNumber), AccountNumber> = Map::new("f/");
pub(crate) const NEXT_FOREIGN: Item<AccountNumber> = Item::new("next-foreign");
pub(crate) const OF_RESOURCE: Map<(AccountNumber, String, String), AccountNumber> =
    Map::new("resource/");
pub(crate) const BOUND_TO: Map<AccountNumber, (String, String)> = Map::new("bound-to/");
pub(crate) const FOREIGN_NAMED: Set<(LinkId, String, AccountNumber)> = Set::new("fn/");
pub(crate) const REMOVAL_AGREEMENTS: Set<(AccountNumber, Vec<u8>, Vec<u8>)> = Set::new("removal/");
pub(crate) const READER_KEYS: Map<Vec<u8>, ReaderKey> = Map::new("reader/");
pub(crate) const READER_KEYS_OF: Set<(AccountNumber, Vec<u8>)> = Set::new("readers/");
pub(crate) const READER_KEYS_BY: Set<(Vec<u8>, Vec<u8>)> = Set::new("readers-by/");
pub(crate) const NAMES: Renamed = Renamed::new("program-name/");
pub(crate) const SUSPENDED: Map<AccountNumber, u64> = Map::new("suspended/");

pub(crate) fn as_now(ctx: &QueryCtx, mut account: Account) -> Result<Account, Error> {
    if let Control::Program {
        script: Some(script),
        ..
    } = &mut account.control
    {
        script.calls = NAMES.now(ctx, &script.calls)?;
    }
    Ok(account)
}

pub(crate) fn kept(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Account>, Error> {
    let account = ACCOUNTS.get(ctx, &number)?;
    account.map(|account| as_now(ctx, account)).transpose()
}

pub(crate) fn account(ctx: &QueryCtx, number: AccountNumber) -> Result<Account, Error> {
    kept(ctx, number)?.ok_or_else(|| no_account(number))
}

pub(crate) fn narrowed_to(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<Ownership>, Error> {
    let answers = ANSWERS.get(ctx, &number)?;
    answers
        .map(|answers| NAMES.ownership_now(ctx, answers))
        .transpose()
}

pub(crate) fn narrowed(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<(AccountNumber, Ownership)>, Error> {
    ANSWERS
        .range(ctx, page)?
        .try_map(|(number, answers)| Ok((number, NAMES.ownership_now(ctx, answers)?)))
}

pub(crate) fn of_key(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<AccountNumber>, Error> {
    match OF_KEY.get(ctx, key)? {
        Some(number) => acts(ctx, number),
        None => Ok(None),
    }
}

pub(crate) fn reads_as(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<AccountNumber>, Error> {
    if let Some(number) = OF_KEY.get(ctx, key)? {
        return acts(ctx, number);
    }
    let Some(reader) = READER_KEYS.get(ctx, key)? else {
        return Ok(None);
    };
    Ok(may_act(ctx, reader.account)?.then_some(reader.account))
}

pub(crate) fn reader_keys(
    ctx: &QueryCtx,
    number: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<ReaderKey>, Error> {
    READER_KEYS_OF
        .range_of(ctx, &number, page)?
        .try_map(|(_, key)| {
            READER_KEYS
                .get(ctx, &key)?
                .ok_or_else(|| not_found("a listed reader key is not kept"))
        })
}

fn acts(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<AccountNumber>, Error> {
    not_suspended(ctx, &account(ctx, number)?)?;
    match may_act(ctx, number)? {
        true => Ok(Some(number)),
        false => Err(suspended(number)),
    }
}

fn and_its_managers(
    ctx: &QueryCtx,
    account: &Account,
) -> Result<Vec<(AccountNumber, Control)>, Error> {
    let mut met = std::collections::BTreeSet::new();
    let mut up = Vec::new();
    let mut next = Some((account.number, account.control.clone()));
    while let Some((number, control)) = next.filter(|(number, _)| met.insert(*number)) {
        next = match &control {
            Control::Program { manager, .. } => {
                (ACCOUNTS.get(ctx, manager)?).map(|held| (*manager, held.control))
            }
            _ => None,
        };
        up.push((number, control));
    }
    Ok(up)
}

/// The accounts whose suspension by the network stops this one, nearest first, each with the
/// height it was suspended at: itself, and whoever manages it, however many managers up.
fn stopped_with(ctx: &QueryCtx, account: &Account) -> Result<Vec<(AccountNumber, u64)>, Error> {
    let mut stopping = Vec::new();
    for (at, _) in and_its_managers(ctx, account)? {
        if let Some(height) = SUSPENDED.get(ctx, &at)? {
            stopping.push((at, height));
        }
    }
    Ok(stopping)
}

/// The last one up from an account, manager by manager: itself where nobody else manages it.
pub(crate) fn last_manager_of(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<AccountNumber, Error> {
    let up = and_its_managers(ctx, &account(ctx, number)?)?;
    Ok(up.last().map_or(number, |(last, _)| *last))
}

pub(crate) fn person_of(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    let up = and_its_managers(ctx, &account(ctx, number)?)?;
    let last = up.last();
    Ok(last.and_then(|(number, control)| match control {
        Control::User { .. } => Some(*number),
        _ => None,
    }))
}

/// Whether an agent's manager wants it: true once they made it or said so (`SetManager` naming themselves),
/// false while somebody handed it to them unasked. Of one handed on before this was kept nothing is known.
pub(crate) const WANTED: Map<AccountNumber, bool> = Map::new("wanted/");

/// Whether an account is one of `any_of` or an agent under one, manager by manager, none of them
/// stopped. An agent handed to somebody who hasn't taken it on acts for nobody above it: whoever holds
/// its keys, or writes what it is told, may still be the one who handed it over.
pub(crate) fn acts_for(
    ctx: &QueryCtx,
    number: AccountNumber,
    any_of: &[AccountNumber],
) -> Result<bool, Error> {
    let acted_for = acted_for(ctx, number)?;
    Ok(acted_for.iter().any(|at| any_of.contains(at)))
}

/// Those of `among` that an account is or is an agent under (`acts_for`).
pub(crate) fn acts_as(
    ctx: &QueryCtx,
    number: AccountNumber,
    mut among: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let acted_for = acted_for(ctx, number)?;
    among.retain(|account| acted_for.contains(account));
    Ok(among)
}

/// An account and each one up from it that it acts for (`acts_for`), nearest first.
fn acted_for(ctx: &QueryCtx, number: AccountNumber) -> Result<Vec<AccountNumber>, Error> {
    let Some(held) = kept(ctx, number)? else {
        return Ok(Vec::new());
    };
    let mut up = Vec::new();
    for (at, _) in and_its_managers(ctx, &held)? {
        if !may_act(ctx, at)? {
            break;
        }
        up.push(at);
        if WANTED.get(ctx, &at)? == Some(false) {
            break;
        }
    }
    Ok(up)
}

/// The agents under `whose`, through however many managers, that act for them (`acts_for`).
pub(crate) fn agents_under(
    ctx: &QueryCtx,
    whose: &[AccountNumber],
) -> Result<BTreeSet<AccountNumber>, Error> {
    let mut met = BTreeSet::new();
    let mut agents = BTreeSet::new();
    let mut left = whose.to_vec();
    while let Some(at) = left.pop() {
        if !met.insert(at) || !may_act(ctx, at)? {
            continue;
        }
        if !whose.contains(&at) {
            if WANTED.get(ctx, &at)? == Some(false) {
                continue;
            }
            agents.insert(at);
        }
        for (_, managed) in MANAGED.scan(ctx, MANAGED.prefix_of(&at))? {
            let is_an_agent = |held: Account| match held.control {
                Control::Program { category, .. } => category == Category::Agent,
                _ => false,
            };
            if ACCOUNTS.get(ctx, &managed)?.is_some_and(is_an_agent) {
                left.push(managed);
            }
        }
    }
    Ok(agents)
}

/// The last one up from an account among `any_of`, itself aside, that it acts for (`acts_for`).
pub(crate) fn acts_under(
    ctx: &QueryCtx,
    number: AccountNumber,
    any_of: &[AccountNumber],
) -> Result<Option<AccountNumber>, Error> {
    let Some(held) = kept(ctx, number)? else {
        return Ok(None);
    };
    let mut last = None;
    for (at, _) in and_its_managers(ctx, &held)? {
        let is_above = at != number;
        if is_above && !may_act(ctx, at)? {
            break;
        }
        if is_above && any_of.contains(&at) {
            last = Some(at);
        }
        if WANTED.get(ctx, &at)? == Some(false) {
            break;
        }
    }
    Ok(last)
}

/// The height the network stopped an account at, if it is stopped now.
pub(crate) fn stopped_since(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<u64>, Error> {
    let stopping = stopped_with(ctx, &account(ctx, number)?)?;
    Ok(stopping.into_iter().map(|(_, height)| height).min())
}

fn not_suspended(ctx: &QueryCtx, account: &Account) -> Result<(), Error> {
    let number = account.number;
    match stopped_with(ctx, account)?.first() {
        None => Ok(()),
        Some((stopped, _)) if *stopped == number => Err(suspended(number)),
        Some((manager, _)) => Err(unauthorized(format!(
            "account {number} is suspended with account {manager}, which manages it"
        ))),
    }
}

/// An account as every answer tells it: a program account the network stopped, itself or with
/// whoever manages it, reads as suspended whatever its manager says of it.
pub(crate) fn told(ctx: &QueryCtx, mut account: Account) -> Result<Account, Error> {
    if stopped_with(ctx, &account)?.is_empty() {
        return Ok(account);
    }
    if let Control::Program { life, .. } = &mut account.control
        && let Life::Active { keys } = life
    {
        *life = Life::Suspended {
            keys: std::mem::take(keys),
        };
    }
    Ok(account)
}

pub(crate) fn shown(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Account>, Error> {
    let held = kept(ctx, number)?;
    held.map(|account| told(ctx, account)).transpose()
}

pub(crate) fn standing(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Standing>, Error> {
    let account = shown(ctx, number)?;
    Ok(account.map(|account| standing_of(ctx, &account)))
}

/// How an account stands, as `shown` tells it.
pub(crate) fn standing_of(ctx: &QueryCtx, account: &Account) -> Standing {
    if account.revoked() {
        return Standing::Revoked;
    }
    match &account.control {
        Control::Program { life, .. } => life.standing(),
        Control::User { .. } if SUSPENDED.has(ctx, &account.number) => Standing::Suspended,
        Control::User { .. } | Control::System { .. } | Control::Foreign { .. } => Standing::Active,
    }
}

pub(crate) fn may_act(ctx: &QueryCtx, number: AccountNumber) -> Result<bool, Error> {
    account(ctx, number)?;
    Ok(standing(ctx, number)? == Some(Standing::Active))
}

pub(crate) fn resolve(
    ctx: &QueryCtx,
    reference: &Reference,
) -> Result<Option<AccountNumber>, Error> {
    match reference {
        Reference::Account(number) => Ok(ACCOUNTS.has(ctx, number).then_some(*number)),
        Reference::Key(key) => OF_KEY.get(ctx, key),
        Reference::Name(name) => crate::finding::holder(ctx, name),
        Reference::Program(program) => OF_PROGRAM.get(ctx, program),
        Reference::Linked { link, account } => OF_FOREIGN.get(ctx, &(*link, *account)),
    }
}

pub(crate) fn profiles(
    ctx: &QueryCtx,
    after: Option<AccountNumber>,
    limit: u32,
) -> Result<Reply, Error> {
    let limit = u64::from(limit.max(1));
    let mut range = ACCOUNTS.prefix_of(&());
    if let Some(after) = after {
        range = range.after(ACCOUNTS.key(&after));
    }
    let mut accounts = ACCOUNTS.scan(ctx, range.limit(limit + 1))?;
    let more = accounts.len() as u64 > limit;
    accounts.truncate(limit as usize);
    let next = accounts.last().filter(|_| more).map(|(number, _)| *number);
    let profiles = (accounts.into_iter())
        .map(|(_, account)| Ok(told(ctx, account)?.profile()))
        .collect::<Result<_, Error>>()?;
    Ok(Reply::Profiles { profiles, next })
}

pub(crate) fn generation(ctx: &QueryCtx, key: &Vec<u8>) -> Result<u64, Error> {
    Ok(GENERATION.get(ctx, key)?.unwrap_or(0))
}

fn next_number(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    let number = NEXT.get(ctx)?.unwrap_or(1);
    NEXT.put(ctx, &(number + 1));
    Ok(number)
}

/// Refuses a key that can come on no account: one that is on an account, and an ephemeral one, whose
/// secret whoever was handed its link holds. That key was added with its own secret's proof, so nobody
/// keeps another's key from an account by this. An invite, and a key that reads, are taken on
/// somebody's word alone, so neither stops the key here.
pub(crate) fn may_come_on_an_account(ctx: &QueryCtx, key: &Vec<u8>) -> Result<(), Error> {
    if OF_KEY.has(ctx, key) {
        return Err(already_belongs());
    }
    if EPHEMERAL.has(ctx, key) {
        return Err(already_exists(
            "this key is an ephemeral one, which everybody who was handed its link holds: make a key of its own for this",
        ));
    }
    Ok(())
}

/// Refuses a key that stands for something here already, so that whoever is handed the secret of one
/// thing holds nothing else by it.
pub(crate) fn stands_for_nothing(ctx: &QueryCtx, key: &Vec<u8>) -> Result<(), Error> {
    may_come_on_an_account(ctx, key)?;
    if READER_KEYS.has(ctx, key) {
        return Err(already_belongs());
    }
    if INVITES.has(ctx, key) {
        return Err(already_exists(
            "this key is an invite's already: make another secret for this",
        ));
    }
    Ok(())
}

fn already_belongs() -> Error {
    already_exists("this key already belongs to an account")
}

fn admit_key(ctx: &ExecCtx, key: &Vec<u8>, number: AccountNumber) -> Result<(), Error> {
    may_come_on_an_account(ctx, key)?;
    if let Some(reader) = READER_KEYS.get(ctx, key)? {
        forget_reader_key(ctx, reader);
    }
    crate::asking::forget(ctx, key)?;
    OF_KEY.put(ctx, key, &number);
    GENERATION.put(ctx, key, &(generation(ctx, key)? + 1));
    Ok(())
}

fn leaves(ctx: &ExecCtx, number: AccountNumber, key: &Vec<u8>) -> Result<(), Error> {
    let first = first_account_of(ctx, key)? == Some(number);
    if first {
        FIRST_ACCOUNT.put(ctx, key, &number);
    }
    OF_KEY.remove(ctx, key);
    crate::guards::GUARDS.remove(ctx, &(number, key.clone()));
    Ok(())
}

pub(crate) fn first_account_of(
    ctx: &QueryCtx,
    key: &Vec<u8>,
) -> Result<Option<AccountNumber>, Error> {
    if let Some(first) = FIRST_ACCOUNT.get(ctx, key)? {
        return Ok(Some(first));
    }
    match generation(ctx, key)? {
        1 => OF_KEY.get(ctx, key),
        _ => Ok(None),
    }
}

fn drop_keys_preserving_generations(
    ctx: &ExecCtx,
    account: AccountNumber,
    keys: &[Key],
) -> Result<(), Error> {
    for key in keys {
        leaves(ctx, account, &key.key)?;
        crate::devices::forget(ctx, account, &key.key)?;
    }
    Ok(())
}

fn named(name: String) -> Result<String, Error> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err(invalid("a name is not empty"));
    }
    Ok(name)
}

fn fresh_named_card(ctx: &ExecCtx, name: String) -> Result<Card, Error> {
    Ok(Card {
        name: named(name)?,
        avatar: None,
        bio: None,
        updated_at: ctx.env().time,
    })
}

pub(crate) fn save(ctx: &ExecCtx, account: Account) -> Result<(), Error> {
    let before = card_told(ctx, account.number)?;
    save_told_before(ctx, account, before)
}

pub(crate) fn card_told(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Crossing>, Error> {
    match shown(ctx, number)? {
        Some(account) => card_of(ctx, &account),
        None => Ok(None),
    }
}

fn card_of(ctx: &QueryCtx, account: &Account) -> Result<Option<Crossing>, Error> {
    let Some(card) = account.crossing() else {
        return Ok(None);
    };
    let keys = match account.kind() {
        Kind::User => crate::groups::role_keys(ctx, account.number)?,
        Kind::Program { .. } | Kind::System(_) | Kind::Foreign { .. } => Vec::new(),
    };
    Ok(Some(Crossing {
        keys: Later(keys),
        ..card
    }))
}

pub(crate) fn keys_changed(
    ctx: &ExecCtx,
    number: AccountNumber,
    before: Option<Crossing>,
) -> Result<(), Error> {
    match ACCOUNTS.get(ctx, &number)? {
        Some(account) => save_told_before(ctx, account, before),
        None => Ok(()),
    }
}

fn save_told_before(
    ctx: &ExecCtx,
    account: Account,
    before: Option<Crossing>,
) -> Result<(), Error> {
    let now = card_of(ctx, &told(ctx, account.clone())?)?;
    crate::card::changed(ctx, account.number, before, now);
    put(ctx, account)
}

fn put(ctx: &ExecCtx, mut account: Account) -> Result<(), Error> {
    account.card.updated_at = ctx.env().time;
    keep(ctx, &account)
}

fn answer(ctx: &ExecCtx, number: AccountNumber, settled: Ownership) {
    if settled == Ownership::Anyone {
        ANSWERS.remove(ctx, &number);
        return;
    }
    ANSWERS.put(ctx, &number, &settled);
}

pub(crate) fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
    let genesis: Genesis = match params.is_empty() {
        true => Genesis::default(),
        false => decoded(crate::PROGRAM, "Genesis", params)?,
    };
    match genesis.founder {
        crate::Founding::Nobody => Ok(()),
        crate::Founding::Key(founder) => found(ctx, founder, FOUNDER_NAME.to_owned()),
        crate::Founding::Named { founder, name } => found(ctx, founder, name),
    }
}

fn found(ctx: &ExecCtx, founder: Founder, name: String) -> Result<(), Error> {
    let number = next_number(ctx)?;
    admit_key(ctx, &founder.key, number)?;
    let key = Key {
        scheme: founder.scheme,
        key: founder.key,
        label: None,
        added_at: ctx.env().time,
    };
    let account = Account {
        number,
        card: fresh_named_card(ctx, name)?,
        control: Control::User { keys: vec![key] },
    };
    keep(ctx, &account)?;
    FOUNDER.put(ctx, &number);
    Ok(())
}

pub(crate) fn register_program(ctx: &ExecCtx, program: ProgramId) -> Result<(), Error> {
    if ctx.env().origin != Origin::Root {
        return Err(unauthorized("only the system registers a program"));
    }
    if OF_PROGRAM.has(ctx, &program) {
        return Ok(());
    }
    let card = fresh_named_card(ctx, program.clone())?;
    let number = next_number(ctx)?;
    let account = Account {
        number,
        card,
        control: Control::System {
            program: program.clone(),
        },
    };
    keep(ctx, &account)?;
    OF_PROGRAM.put(ctx, &program, &number);
    Ok(())
}

pub(crate) fn rename_program(ctx: &ExecCtx, from: ProgramId, to: ProgramId) -> Result<(), Error> {
    if ctx.env().origin != Origin::Root {
        return Err(unauthorized("only the system renames a program"));
    }
    let number = match (OF_PROGRAM.get(ctx, &from)?, OF_PROGRAM.get(ctx, &to)?) {
        (None, Some(_)) => return Ok(()),
        (None, None) => return Err(not_found(format!("program {from} has no account"))),
        (Some(_), Some(other)) => {
            return Err(already_exists(format!(
                "program {to} already has account {other}"
            )));
        }
        (Some(number), None) => number,
    };
    let mut account = account(ctx, number)?;
    account.control = Control::System {
        program: to.clone(),
    };
    if account.card.name == from {
        account.card.name = to.clone();
    }
    put(ctx, account)?;
    OF_PROGRAM.remove(ctx, &from);
    OF_PROGRAM.put(ctx, &to, &number);
    Ok(())
}

fn hold_the_picture(ctx: &ExecCtx, number: AccountNumber, account: &Account) -> Result<(), Error> {
    let Some(picture) = account.card.avatar else {
        return Ok(());
    };
    match ctx.blob_hold_on(picture, picture_line(number)) {
        Err(refusal) if refusal.code != code::NOT_FOUND => Err(refusal),
        _ => Ok(()),
    }
}

pub(crate) fn pictures_held(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = ACCOUNTS.batch(ctx, after.as_deref(), limit)?;
    for (number, account) in batch.rows {
        hold_the_picture(ctx, number, &account)?;
    }
    Ok(batch.next)
}

pub(crate) fn create_uninvited(ctx: &ExecCtx, name: String, scheme: Scheme) -> Result<(), Error> {
    if ctx.answers_its_own_alone()? {
        return Err(unauthorized(
            "this network answers its own accounts and computers alone, so a new account needs an invite, which anyone who has an account here can make: send CreateInvited with it",
        ));
    }
    create(ctx, name, scheme)
}

pub(crate) fn create(ctx: &ExecCtx, name: String, scheme: Scheme) -> Result<(), Error> {
    let env = ctx.env();
    let signer = env.signer()?;
    let card = fresh_named_card(ctx, name)?;
    may_come_on_an_account(ctx, &signer)?;
    let number = next_number(ctx)?;
    admit_key(ctx, &signer, number)?;
    let key = Key {
        scheme,
        key: signer,
        label: None,
        added_at: env.time,
    };
    let account = Account {
        number,
        card,
        control: Control::User { keys: vec![key] },
    };
    keep(ctx, &account)?;
    crate::announced::user_created(ctx, &account);
    ctx.set_return_data(abi::encode(&number));
    Ok(())
}

pub(crate) fn acting(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    ctx.sender()?
        .account()
        .ok_or_else(|| unauthorized("the system acts as no account"))
}

pub(crate) fn foreign(
    ctx: &ExecCtx,
    link: LinkId,
    account: AccountNumber,
    name: String,
) -> Result<(), Error> {
    crosspond_as_itself(ctx)?;
    let number = issued(ctx, link, account)?;
    let held = ACCOUNTS.get(ctx, &number)?;
    let named = held.as_ref().is_some_and(|held| held.card.name == name);
    if !named {
        let updated_at = ctx.env().time;
        let card = match &held {
            Some(held) => Card {
                name,
                updated_at,
                ..held.card.clone()
            },
            None => Card {
                name,
                avatar: None,
                bio: None,
                updated_at,
            },
        };
        keep_foreign(ctx, link, account, number, held, card)?;
    }
    ctx.set_return_data(abi::encode(&number));
    Ok(())
}

pub(crate) fn crossed(
    ctx: &ExecCtx,
    link: LinkId,
    account: AccountNumber,
    card: Open<Crossing>,
    pictured: bool,
) -> Result<(), Error> {
    crosspond_as_itself(ctx)?;
    let number = issued(ctx, link, account)?;
    carded(ctx, link, account, number, card, pictured)?;
    ctx.set_return_data(abi::encode(&number));
    Ok(())
}

pub(crate) fn recrossed(
    ctx: &ExecCtx,
    link: LinkId,
    account: AccountNumber,
    card: Open<Crossing>,
    pictured: bool,
) -> Result<(), Error> {
    crosspond_as_itself(ctx)?;
    match OF_FOREIGN.get(ctx, &(link, account))? {
        Some(number) => carded(ctx, link, account, number, card, pictured),
        None => Ok(()),
    }
}

fn carded(
    ctx: &ExecCtx,
    link: LinkId,
    account: AccountNumber,
    number: AccountNumber,
    card: Open<Crossing>,
    pictured: bool,
) -> Result<(), Error> {
    let read = card.read().ok_or_else(|| {
        invalid(format!(
            "the card of account {account} over link {link} holds no name this network reads"
        ))
    })?;
    let kept = CROSSINGS.get(ctx, &number)?;
    let older_than_kept =
        (kept.as_ref().and_then(Open::read)).is_some_and(|kept| read.updated_at < kept.updated_at);
    if !older_than_kept {
        let avatar = read.avatar.filter(|_| pictured);
        show(ctx, link, account, number, read.name, avatar)?;
        if kept.as_ref() != Some(&card) {
            CROSSINGS.put(ctx, &number, &card);
        }
    }
    Ok(())
}

fn show(
    ctx: &ExecCtx,
    link: LinkId,
    account: AccountNumber,
    number: AccountNumber,
    name: String,
    avatar: Option<BlobId>,
) -> Result<(), Error> {
    match avatar {
        Some(picture) => ctx.blob_hold_on(picture, picture_line(number))?,
        None => ctx.blob_release_lines(picture_line(number)),
    }
    let held = ACCOUNTS.get(ctx, &number)?;
    let shown = Card {
        name,
        avatar,
        bio: None,
        updated_at: ctx.env().time,
    };
    let shows_it_already = held.as_ref().is_some_and(|held| {
        let unchanged = Card {
            updated_at: held.card.updated_at,
            ..shown.clone()
        };
        held.card == unchanged
    });
    if !shows_it_already {
        keep_foreign(ctx, link, account, number, held, shown)?;
    }
    Ok(())
}

pub(crate) fn crossing(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<Open<Crossing>>, Error> {
    let Some(account) = shown(ctx, number)? else {
        return Ok(None);
    };
    match card_of(ctx, &account)? {
        Some(ours) => Ok(Some(ours.into())),
        None => CROSSINGS.get(ctx, &number),
    }
}

pub(crate) fn being(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<crate::Being>, Error> {
    let crossing = crossing(ctx, number)?.and_then(|crossing| crossing.read());
    Ok(crossing
        .and_then(|crossing| crossing.nature.read())
        .map(Into::into))
}

/// Whether a linked network's account set a picture there that has not come here yet.
pub(crate) fn awaits_its_picture(ctx: &QueryCtx, account: &Account) -> Result<bool, Error> {
    if account.card.avatar.is_some() {
        return Ok(false);
    }
    let card = CROSSINGS.get(ctx, &account.number)?;
    let set_there = card.and_then(|card| card.read()?.avatar);
    Ok(set_there.is_some())
}

pub(crate) fn home_card(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<crate::HomeCard>, Error> {
    let card = shown(ctx, number)?.and_then(|account| account.crossing());
    Ok(card.as_ref().and_then(crate::HomeCard::of))
}

pub(crate) fn halo_account(ctx: &QueryCtx) -> Result<Option<AccountNumber>, Error> {
    match ctx.env().role(abi::role::HALO) {
        Ok(program) => OF_PROGRAM.get(ctx, program),
        Err(_) => Ok(None),
    }
}

fn program_as_itself(ctx: &QueryCtx) -> Result<Option<AccountNumber>, Error> {
    let env = ctx.env();
    let Origin::Program(program) = &env.origin else {
        return Ok(None);
    };
    let its_own_account = OF_PROGRAM.get(ctx, program)?;
    Ok(its_own_account.filter(|number| env.sender == Some(::program::Principal::Account(*number))))
}

fn role_as_itself(ctx: &QueryCtx, role: &str) -> Result<Option<AccountNumber>, Error> {
    let env = ctx.env();
    let bound = env.role(role).ok();
    let from_it = matches!(&env.origin, Origin::Program(program) if Some(program) == bound);
    match from_it {
        true => program_as_itself(ctx),
        false => Ok(None),
    }
}

fn crosspond_as_itself(ctx: &ExecCtx) -> Result<(), Error> {
    match role_as_itself(ctx, abi::role::CROSSPOND)? {
        Some(_) => Ok(()),
        None => Err(unauthorized(
            "only the program bound to the crosspond role, acting as itself, issues a foreign account or writes its card",
        )),
    }
}

fn issued(ctx: &ExecCtx, link: LinkId, account: AccountNumber) -> Result<AccountNumber, Error> {
    let key = (link, account);
    if let Some(number) = OF_FOREIGN.get(ctx, &key)? {
        return Ok(number);
    }
    let next = NEXT_FOREIGN.get(ctx)?.unwrap_or(1);
    NEXT_FOREIGN.put(ctx, &(next + 1));
    let number = FOREIGN | next;
    OF_FOREIGN.put(ctx, &key, &number);
    Ok(number)
}

fn keep_foreign(
    ctx: &ExecCtx,
    link: LinkId,
    account: AccountNumber,
    number: AccountNumber,
    held: Option<Account>,
    card: Card,
) -> Result<(), Error> {
    let renamed = held.as_ref().is_none_or(|held| held.card.name != card.name);
    if renamed {
        if let Some(held) = &held {
            FOREIGN_NAMED.remove(ctx, &(link, held.card.name.clone(), number));
        }
        FOREIGN_NAMED.insert(ctx, &(link, card.name.clone(), number));
    }
    let row = Account {
        number,
        card,
        control: Control::Foreign { link, account },
    };
    keep(ctx, &row)
}

const NODE_KEY_LABEL: &str = "halo node";
const NODE_NAME_PREFIX: &str = "machine-";
const NODE_NAME_HEX_DIGITS: usize = 8;
const ED25519_KEY_BYTES: usize = 32;

fn halo_as_itself(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    role_as_itself(ctx, abi::role::HALO)?.ok_or_else(|| {
        unauthorized(
            "only the program bound to the halo role, acting as itself, gives a node's key its account",
        )
    })
}

/// What a computer's key is told to be, by halo alone. Answers the account halo manages for the key.
pub(crate) fn set_computer(
    ctx: &ExecCtx,
    key: Vec<u8>,
    to: Computer,
) -> Result<Option<AccountNumber>, Error> {
    let halo = halo_as_itself(ctx)?;
    match to {
        Computer::Acts => node_account(ctx, halo, key, true),
        Computer::Stopped => node_account(ctx, halo, key, false),
        Computer::Invited {
            name,
            invite,
            proof,
        } => {
            let name = named(name)?;
            crate::invites::used_by_node(ctx, key.clone(), invite, proof)?;
            node_account_named(ctx, halo, key, name)
        }
    }
}

fn node_account(
    ctx: &ExecCtx,
    halo: AccountNumber,
    key: Vec<u8>,
    active: bool,
) -> Result<Option<AccountNumber>, Error> {
    match OF_KEY.get(ctx, &key)? {
        Some(number) => node_account_standing(ctx, halo, number, active),
        None => first_node_account(ctx, halo, key, active, None),
    }
}

fn node_account_named(
    ctx: &ExecCtx,
    halo: AccountNumber,
    key: Vec<u8>,
    name: String,
) -> Result<Option<AccountNumber>, Error> {
    let Some(number) = OF_KEY.get(ctx, &key)? else {
        return first_node_account(ctx, halo, key, true, Some(name));
    };
    let managed = node_account_standing(ctx, halo, number, true)?;
    if managed.is_some() {
        let mut account = account(ctx, number)?;
        account.card.name = name;
        save(ctx, account)?;
    }
    Ok(managed)
}

fn first_node_account(
    ctx: &ExecCtx,
    halo: AccountNumber,
    key: Vec<u8>,
    active: bool,
    name: Option<String>,
) -> Result<Option<AccountNumber>, Error> {
    if !active {
        return Ok(None);
    }
    if key.len() != ED25519_KEY_BYTES {
        return Err(invalid(format!(
            "a node's key is a {ED25519_KEY_BYTES}-byte Ed25519 key: this one has {} bytes",
            key.len()
        )));
    }
    if generation(ctx, &key)? != 0 {
        return Err(wrong_state(
            "this key held an account before and was taken off it: run the node under a new key",
        ));
    }
    let number = next_number(ctx)?;
    admit_key(ctx, &key, number)?;
    let name = name.unwrap_or_else(|| {
        let digits = &abi::hex(&key)[..NODE_NAME_HEX_DIGITS];
        format!("{NODE_NAME_PREFIX}{digits}")
    });
    let held = Key {
        scheme: Scheme::Ed25519,
        key,
        label: Some(NODE_KEY_LABEL.to_owned()),
        added_at: ctx.env().time,
    };
    let card = fresh_named_card(ctx, name)?;
    keep_managed(ctx, number, card, halo, Category::Computer, vec![held])?;
    Ok(Some(number))
}

fn node_account_standing(
    ctx: &ExecCtx,
    halo: AccountNumber,
    number: AccountNumber,
    active: bool,
) -> Result<Option<AccountNumber>, Error> {
    let account = account(ctx, number)?;
    let Control::Program { manager, life, .. } = &account.control else {
        return Ok(None);
    };
    let managed_by_halo = *manager == halo;
    if !managed_by_halo {
        if active {
            crate::computers::settled(ctx, account)?;
        }
        return Ok(None);
    }
    match (life.clone(), active) {
        (Life::Revoked, _) => return Err(revoked(number)),
        (Life::Active { keys }, false) => live(ctx, account, Life::Suspended { keys })?,
        (Life::Suspended { keys }, true) => live(ctx, account, Life::Active { keys })?,
        (Life::Active { .. }, true) | (Life::Suspended { .. }, false) => {}
    }
    Ok(Some(number))
}

// Moves a program account's life. One that leaves Active says until when its keys acted; a revoked
// account's keys say it as each is taken off (`devices::forget`).
fn live(ctx: &ExecCtx, mut account: Account, now: Life) -> Result<(), Error> {
    let Control::Program { life, .. } = &mut account.control else {
        return Ok(());
    };
    let still_acts = matches!(now, Life::Active { .. });
    let stopping = match std::mem::replace(life, now) {
        Life::Active { keys } if !still_acts => keys,
        _ => Vec::new(),
    };
    for held in stopping {
        crate::devices::stopped(ctx, account.number, &held.key)?;
    }
    save(ctx, account)
}

fn picture_line(number: AccountNumber) -> Vec<u8> {
    [b"picture/".as_slice(), &number.to_be_bytes()].concat()
}

fn looks_line(number: AccountNumber) -> Vec<u8> {
    [b"look/".as_slice(), &number.to_be_bytes()].concat()
}

fn look_line(number: AccountNumber, look: Look) -> Vec<u8> {
    [looks_line(number).as_slice(), &[look.byte()]].concat()
}

fn keep_managed(
    ctx: &ExecCtx,
    number: AccountNumber,
    card: Card,
    manager: AccountNumber,
    category: Category,
    keys: Vec<Key>,
) -> Result<(), Error> {
    let account = Account {
        number,
        card,
        control: Control::Program {
            manager,
            category,
            life: Life::Active { keys },
            script: None,
        },
    };
    keep(ctx, &account)?;
    MANAGED.insert(ctx, &(manager, number));
    WANTED.put(ctx, &number, &true);
    Ok(())
}

/// Made under the sender, changed as told, and handed over last, since the sender changes only what it
/// manages.
pub(crate) fn make_agent(
    ctx: &ExecCtx,
    name: String,
    manager: Option<AccountNumber>,
    changes: Vec<Change>,
) -> Result<(), Error> {
    let maker = acting(ctx)?;
    let card = fresh_named_card(ctx, name)?;
    let number = next_number(ctx)?;
    keep_managed(ctx, number, card, maker, Category::Agent, Vec::new())?;
    set_account(ctx, number, changes)?;
    if let Some(manager) = manager {
        set_manager(ctx, number, manager)?;
    }
    ctx.set_return_data(abi::encode(&number));
    Ok(())
}

pub(crate) fn resource_account(
    ctx: &ExecCtx,
    kind: String,
    id: String,
    name: String,
) -> Result<(), Error> {
    let program = program_as_itself(ctx)?.ok_or_else(|| {
        unauthorized(
            "only a program, acting as itself, asks for the account of a resource it keeps",
        )
    })?;
    let resource = (program, kind, id);
    let number = match OF_RESOURCE.get(ctx, &resource)? {
        Some(number) => shown_by_name(ctx, number, name)?,
        None => first_resource_account(ctx, resource, name)?,
    };
    ctx.set_return_data(abi::encode(&number));
    Ok(())
}

fn first_resource_account(
    ctx: &ExecCtx,
    resource: (AccountNumber, String, String),
    name: String,
) -> Result<AccountNumber, Error> {
    let card = fresh_named_card(ctx, name)?;
    let number = next_number(ctx)?;
    OF_RESOURCE.put(ctx, &resource, &number);
    let (program, kind, id) = resource;
    BOUND_TO.put(ctx, &number, &(kind, id));
    keep_managed(ctx, number, card, program, Category::Resource, Vec::new())?;
    Ok(number)
}

fn shown_by_name(
    ctx: &ExecCtx,
    number: AccountNumber,
    name: String,
) -> Result<AccountNumber, Error> {
    let mut account = account(ctx, number)?;
    if account.revoked() {
        return Err(revoked(number));
    }
    let name = named(name)?;
    if account.card.name != name {
        account.card.name = name;
        save(ctx, account)?;
    }
    Ok(number)
}

pub(crate) fn of_resource(
    ctx: &QueryCtx,
    program: &ProgramId,
    kind: String,
    id: String,
) -> Result<Option<AccountNumber>, Error> {
    match OF_PROGRAM.get(ctx, program)? {
        Some(program) => OF_RESOURCE.get(ctx, &(program, kind, id)),
        None => Ok(None),
    }
}

pub(crate) fn bound_to(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<Open<ResourceAddress>>, Error> {
    let Some((kind, id)) = BOUND_TO.get(ctx, &number)? else {
        return Ok(None);
    };
    let program = program_keeping(ctx, &account(ctx, number)?)?;
    Ok(program.map(|program| Open::of(&ResourceAddress { program, kind, id })))
}

fn program_keeping(ctx: &QueryCtx, held: &Account) -> Result<Option<ProgramId>, Error> {
    let Control::Program {
        manager,
        category: Category::Resource,
        ..
    } = held.control
    else {
        return Ok(None);
    };
    match account(ctx, manager)?.control {
        Control::System { program } => Ok(Some(program)),
        Control::User { .. } | Control::Program { .. } | Control::Foreign { .. } => Ok(None),
    }
}

fn no_resources_account(account: &Account) -> Result<(), Error> {
    let a_resources = matches!(
        account.control,
        Control::Program {
            category: Category::Resource,
            ..
        }
    );
    match a_resources {
        true => Err(wrong_state(format!(
            "account {} is a resource's: the program that keeps the resource acts as it, and nothing else ever does",
            account.number
        ))),
        false => Ok(()),
    }
}

fn managing(ctx: &ExecCtx, manager: AccountNumber, number: AccountNumber) -> Result<(), Error> {
    if the_vote_rules(ctx, manager, number)? {
        return ctx
            .env()
            .authority()
            .map_err(|_| ruled_by_the_vote(ctx, number));
    }
    let acting = acting(ctx)?;
    if acting != manager {
        let managed = match acting == number {
            true => "itself".into(),
            false => called(ctx, number)?,
        };
        let sender = called(ctx, acting)?;
        return Err(sent_by(
            ctx,
            manager,
            format!("{sender} does not manage {managed}: account {manager} does"),
        ));
    }
    Ok(())
}

fn revoked(number: AccountNumber) -> Error {
    wrong_state(format!(
        "account {number} is revoked for good: use an active account instead"
    ))
}

fn suspended(number: AccountNumber) -> Error {
    unauthorized(format!("account {number} is suspended"))
}

fn not_managed(number: AccountNumber) -> Error {
    wrong_state(format!("account {number} is not a program account"))
}

fn ruled_by_the_vote(ctx: &QueryCtx, number: AccountNumber) -> Error {
    voted(
        ctx,
        format!(
            "account {number} manages itself or its manager is revoked: only the validators' vote changes its standing"
        ),
    )
}

fn the_vote_rules(
    ctx: &QueryCtx,
    manager: AccountNumber,
    number: AccountNumber,
) -> Result<bool, Error> {
    if manager == number {
        return Ok(true);
    }
    let manager = ACCOUNTS.get(ctx, &manager)?;
    Ok(manager.is_some_and(|manager| manager.revoked()))
}

fn governed(ctx: &QueryCtx, account: &Account) -> Result<(), Error> {
    let number = account.number;
    let Control::Program { manager, .. } = account.control else {
        return Ok(());
    };
    match the_vote_rules(ctx, manager, number)? {
        true => ctx
            .env()
            .authority()
            .map_err(|_| ruled_by_the_vote(ctx, number)),
        false => Ok(()),
    }
}

pub(crate) fn add_key(
    ctx: &ExecCtx,
    scheme: Scheme,
    label: Option<String>,
    consent: Consent,
) -> Result<(), Error> {
    let env = ctx.env();
    let mut account = account(ctx, consent.account)?;
    no_resources_account(&account)?;
    let is_let_in_by_its_own_key = account.holds(&consent.key);
    let consenting = |keys: &[Key]| {
        keys.iter()
            .find(|key| key.key == consent.key)
            .map(|key| key.scheme)
    };
    let (keys, key, consenting_scheme) = match &mut account.control {
        Control::User { keys } if keys.is_empty() => {
            return Err(revoked(consent.account));
        }
        Control::User { keys } => {
            let consenting_scheme = consenting(keys)
                .ok_or_else(|| unauthorized("the consenting key is not on this account: sign the consent with a key currently held by the account"))?;
            (keys, env.signer()?, consenting_scheme)
        }
        Control::Program {
            manager,
            life: Life::Active { keys },
            ..
        } => match consenting(keys) {
            Some(_) if managing(ctx, *manager, consent.account).is_ok() => {
                return Err(already_exists("that key is already on this account"));
            }
            Some(consenting_scheme) => (keys, env.signer()?, consenting_scheme),
            None => {
                managing(ctx, *manager, consent.account)?;
                (keys, consent.key.clone(), scheme)
            }
        },
        Control::Program {
            manager,
            life: Life::Suspended { keys },
            ..
        } => match consenting(keys) {
            Some(_) => return Err(suspended(consent.account)),
            None => {
                managing(ctx, *manager, consent.account)?;
                (keys, consent.key.clone(), scheme)
            }
        },
        Control::Program {
            manager,
            life: Life::Revoked,
            ..
        } => {
            managing(ctx, *manager, consent.account)?;
            return Err(revoked(consent.account));
        }
        Control::System { .. } => {
            return Err(wrong_state("a system account holds no keys"));
        }
        Control::Foreign { .. } => return Err(holds_no_keys()),
    };
    match is_let_in_by_its_own_key {
        true => crate::guards::signs(ctx, consent.account, &consent.key)?,
        false => crate::guards::by_one(ctx)?,
    }
    if keys.iter().any(|held| held.key == key) {
        return Ok(());
    }
    let sealed_to_the_consenting = crate::recovery::sealed_to(ctx, &consent.key)?;
    let number = consent.account;
    let consenting = consent.key.clone();
    consented(ctx, &key, scheme, consent, consenting_scheme)?;
    admit_key(ctx, &key, number)?;
    crate::groups::let_in_by_words(ctx, &key, sealed_to_the_consenting);
    if let Some(consenting) = keys.iter().find(|held| held.key == consenting) {
        crate::let_in::note(ctx, number, &key, consenting);
    }
    keys.push(Key {
        scheme,
        key,
        label,
        added_at: env.time,
    });
    keys.sort_by(|a, b| a.key.cmp(&b.key));
    crate::computers::settle(ctx, &mut account)?;
    save(ctx, account)?;
    crate::announced::key_came(ctx, number)
}

/// Whether `consent` lets `key` on its account now: signed by the key it names, for this network, this
/// key and the times it has joined an account so far.
fn consented(
    ctx: &ExecCtx,
    key: &Vec<u8>,
    scheme: Scheme,
    consent: Consent,
    consenting_scheme: Scheme,
) -> Result<(), Error> {
    let env = ctx.env();
    if env.time > consent.expires_at {
        return Err(unauthorized("the consent has expired"));
    }
    let admission = Admission {
        network: env.chain_id.clone(),
        scheme,
        key: key.clone(),
        generation: generation(ctx, key)?,
        account: consent.account,
        expires_at: consent.expires_at,
    };
    let verified = ctx.verify(
        consenting_scheme,
        consent.key,
        CONSENT_NAMESPACE,
        admission.preimage(),
        consent.proof,
    )?;
    match verified {
        true => Ok(()),
        false => Err(unauthorized(
            "the consent does not verify: obtain a new consent signed by the account's key",
        )),
    }
}

/// Puts a key on a person's own account by that key's own consent, and says that it is a guard, and so are
/// those `beside` it, which the account holds already.
pub(crate) fn add_guard(
    ctx: &ExecCtx,
    scheme: Scheme,
    label: Option<String>,
    consent: Consent,
    beside: Vec<Vec<u8>>,
) -> Result<(), Error> {
    let number = crate::entrusted::a_person_signs(ctx)?;
    if consent.account != number {
        return Err(unauthorized(format!(
            "a guard goes on the account that sends this, account {number}, and this key consents to join account {}",
            consent.account
        )));
    }
    let mut account = account(ctx, number)?;
    crate::guards::all_on(&account, &beside)?;
    let key = consent.key.clone();
    let Control::User { keys } = &mut account.control else {
        return Err(holds_no_keys());
    };
    if !keys.iter().any(|held| held.key == key) {
        consented(ctx, &key, scheme, consent, scheme)?;
        admit_key(ctx, &key, number)?;
        let lets_it_in = ctx.env().signer()?;
        if let Some(lets_it_in) = keys.iter().find(|held| held.key == lets_it_in) {
            crate::let_in::note(ctx, number, &key, lets_it_in);
        }
        keys.push(Key {
            scheme,
            key: key.clone(),
            label,
            added_at: ctx.env().time,
        });
        keys.sort_by(|a, b| a.key.cmp(&b.key));
        crate::computers::settle(ctx, &mut account)?;
        save(ctx, account)?;
        crate::announced::key_came(ctx, number)?;
    }
    let guards = std::iter::once(key).chain(beside).collect();
    crate::guards::mark(ctx, number, guards, true);
    Ok(())
}

/// Whether a removal takes the key now, finds it taken already or waits for more of the account's
/// keys to agree.
enum Removal {
    /// The key goes now.
    Now,
    /// The key was on the account and went before.
    Gone,
    /// A senior key stays until enough junior keys have asked to remove it.
    AwaitingAgreement,
}

fn gone_before(ctx: &QueryCtx, number: AccountNumber, key: &[u8]) -> Result<Removal, Error> {
    match STOPPED.has(ctx, &(number, key.to_vec())) {
        true => Ok(Removal::Gone),
        false => Err(not_found(
            "that key is not on this account: read the account's keys and choose one it holds",
        )),
    }
}

fn remove_own(
    ctx: &ExecCtx,
    number: AccountNumber,
    keys: &[Key],
    key: &[u8],
) -> Result<Removal, Error> {
    let signer = ctx.env().signer().unwrap_or_default();
    let held = |wanted: &[u8]| keys.iter().find(|held| held.key == wanted);
    let remover = held(&signer).ok_or_else(|| {
        sent_by(
            ctx,
            number,
            format!("only a key of account {number} removes one of its keys"),
        )
    })?;
    let Some(removed) = held(key) else {
        return gone_before(ctx, number, key);
    };
    if keys.len() == 1 {
        return Err(wrong_state(
            "an account keeps its last key: add another key before removing this one",
        ));
    }
    let takes_itself_off = signer == key;
    if !takes_itself_off {
        crate::guards::signs(ctx, number, &signer)?;
    }
    let is_guard = |key: &[u8]| crate::guards::is_one(ctx, number, key);
    let guards = keys.iter().filter(|held| is_guard(&held.key)).count();
    let removes_a_senior_key = removed.added_at < remover.added_at;
    let is_of_the_removers_standing = guards == 0 || is_guard(key);
    if !(removes_a_senior_key && is_of_the_removers_standing) {
        return Ok(Removal::Now);
    }
    let let_in_by = crate::let_in::agrees_with(ctx, number, &signer)?;
    for agreeing in let_in_by.into_iter().chain([signer]) {
        REMOVAL_AGREEMENTS.insert(ctx, &(number, key.to_vec(), agreeing));
    }
    let agreeing =
        REMOVAL_AGREEMENTS.scan(ctx, REMOVAL_AGREEMENTS.prefix_of(&(number, key.to_vec())))?;
    let agreeing = agreeing
        .iter()
        .filter(|(_, _, by)| guards == 0 || is_guard(by))
        .count();
    let have_a_say = match guards {
        0 => keys.len(),
        guards => guards,
    };
    let agreements_needed = crate::agreements_needed_to_remove_a_senior_key(have_a_say);
    match agreeing >= agreements_needed {
        true => Ok(Removal::Now),
        false => Ok(Removal::AwaitingAgreement),
    }
}

pub(crate) fn removal_agreements(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Vec<RemovalAgreement>, Error> {
    let recorded = REMOVAL_AGREEMENTS.scan(ctx, REMOVAL_AGREEMENTS.prefix_of(&number))?;
    let mut agreements: Vec<RemovalAgreement> = recorded
        .into_iter()
        .map(|(_, removed, agreeing)| RemovalAgreement { removed, agreeing })
        .collect();
    for agreement in agreed_by_what_let_the_asker_in(ctx, number)? {
        if !agreements.contains(&agreement) {
            agreements.push(agreement);
        }
    }
    Ok(agreements)
}

fn agreed_by_what_let_the_asker_in(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Vec<RemovalAgreement>, Error> {
    let asker = ctx.env().signer().unwrap_or_default();
    let Some(let_in_by) = crate::let_in::agrees_with(ctx, number, &asker)? else {
        return Ok(Vec::new());
    };
    let account = account(ctx, number)?;
    let keys = account.keys();
    let Some(asking) = keys.iter().find(|held| held.key == asker) else {
        return Ok(Vec::new());
    };
    let older = keys.iter().filter(|held| held.added_at < asking.added_at);
    Ok(older
        .map(|held| RemovalAgreement {
            removed: held.key.clone(),
            agreeing: let_in_by.clone(),
        })
        .collect())
}

fn forget_removal_agreements(
    ctx: &ExecCtx,
    number: AccountNumber,
    forgets: impl Fn(&[u8], &[u8]) -> bool,
) -> Result<(), Error> {
    let agreements = REMOVAL_AGREEMENTS.scan(ctx, REMOVAL_AGREEMENTS.prefix_of(&number))?;
    for agreement in agreements {
        let (_, removed, agreeing) = &agreement;
        if forgets(removed.as_slice(), agreeing.as_slice()) {
            REMOVAL_AGREEMENTS.remove(ctx, &agreement);
        }
    }
    Ok(())
}

fn remove_managed(
    ctx: &ExecCtx,
    manager: AccountNumber,
    number: AccountNumber,
    keys: &[Key],
    key: &[u8],
) -> Result<Removal, Error> {
    managing(ctx, manager, number)?;
    crate::guards::by_one(ctx)?;
    match keys.iter().any(|held| held.key == key) {
        true => Ok(Removal::Now),
        false => gone_before(ctx, number, key),
    }
}

pub(crate) fn add_reader_key(
    ctx: &ExecCtx,
    number: AccountNumber,
    scheme: Scheme,
    key: Vec<u8>,
    label: Option<String>,
) -> Result<(), Error> {
    holds_keys_for(ctx, &account(ctx, number)?)?;
    if key.is_empty() {
        return Err(invalid(
            "a reader key is not empty: an unsigned query is signed by the empty key",
        ));
    }
    stands_for_nothing(ctx, &key)?;
    let added_by = ctx.env().signer().unwrap_or_default();
    let reader = ReaderKey {
        account: number,
        scheme,
        key: key.clone(),
        label,
        added_at: ctx.env().time,
        added_by: added_by.clone(),
    };
    READER_KEYS.put(ctx, &key, &reader);
    READER_KEYS_OF.insert(ctx, &(number, key.clone()));
    READER_KEYS_BY.insert(ctx, &(added_by, key));
    Ok(())
}

fn forget_reader_key(ctx: &ExecCtx, reader: ReaderKey) {
    READER_KEYS.remove(ctx, &reader.key);
    READER_KEYS_BY.remove(ctx, &(reader.added_by, reader.key.clone()));
    READER_KEYS_OF.remove(ctx, &(reader.account, reader.key));
}

fn drop_reader_keys_added_by(ctx: &ExecCtx, key: &Vec<u8>) -> Result<(), Error> {
    for (_, reader) in READER_KEYS_BY.scan(ctx, READER_KEYS_BY.prefix_of(key))? {
        if let Some(reader) = READER_KEYS.get(ctx, &reader)? {
            forget_reader_key(ctx, reader);
        }
    }
    Ok(())
}

fn holds_keys_for(ctx: &ExecCtx, account: &Account) -> Result<(), Error> {
    let number = account.number;
    match &account.control {
        Control::User { keys } if keys.is_empty() => Err(revoked(number)),
        Control::User { .. } => {
            let acting = acting(ctx)?;
            match acting == number {
                true => Ok(()),
                false => Err(sent_by(
                    ctx,
                    number,
                    format!("account {acting} is not account {number}, whose keys are its own"),
                )),
            }
        }
        Control::Program {
            manager,
            life: Life::Revoked,
            ..
        } => {
            managing(ctx, *manager, number)?;
            Err(revoked(number))
        }
        Control::Program { manager, .. } => match acting(ctx)? == number {
            true => Ok(()),
            false => managing(ctx, *manager, number),
        },
        Control::System { .. } => Err(wrong_state("a system account holds no keys")),
        Control::Foreign { .. } => Err(holds_no_keys()),
    }
}

fn holds_no_keys() -> Error {
    wrong_state("a foreign account holds no keys: it acts only over its link")
}

fn remove_reader_key(ctx: &ExecCtx, number: AccountNumber, reader: ReaderKey) -> Result<(), Error> {
    if reader.account != number {
        return Err(not_found(
            "that key is not on this account: read the account's reader keys and choose one it holds",
        ));
    }
    holds_keys_for(ctx, &account(ctx, number)?)?;
    forget_reader_key(ctx, reader);
    Ok(())
}

fn drop_reader_keys(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    for (_, key) in READER_KEYS_OF.scan(ctx, READER_KEYS_OF.prefix_of(&number))? {
        if let Some(reader) = READER_KEYS.get(ctx, &key)? {
            forget_reader_key(ctx, reader);
        }
    }
    Ok(())
}

pub(crate) fn remove_key(ctx: &ExecCtx, number: AccountNumber, key: &Vec<u8>) -> Result<(), Error> {
    if let Some(reader) = READER_KEYS.get(ctx, key)? {
        return remove_reader_key(ctx, number, reader);
    }
    let mut account = account(ctx, number)?;
    let (keys, removal) = match &mut account.control {
        Control::User { keys } => {
            let removal = remove_own(ctx, number, keys, key)?;
            (keys, removal)
        }
        Control::Program {
            manager,
            life: Life::Active { keys },
            ..
        } => {
            let by_itself = acting(ctx)? == number;
            let removal = match by_itself {
                true => remove_own(ctx, number, keys, key)?,
                false => remove_managed(ctx, *manager, number, keys, key)?,
            };
            (keys, removal)
        }
        Control::Program {
            manager,
            life: Life::Suspended { keys },
            ..
        } => {
            let removal = remove_managed(ctx, *manager, number, keys, key)?;
            (keys, removal)
        }
        Control::Program {
            manager,
            life: Life::Revoked,
            ..
        } => {
            managing(ctx, *manager, number)?;
            return Err(revoked(number));
        }
        Control::System { .. } => {
            return Err(wrong_state("a system account holds no keys"));
        }
        Control::Foreign { .. } => return Err(holds_no_keys()),
    };
    match removal {
        Removal::Now => {}
        Removal::Gone | Removal::AwaitingAgreement => return Ok(()),
    }
    keys.retain(|held| &held.key != key);
    leaves(ctx, number, key)?;
    crate::devices::forget(ctx, number, key)?;
    drop_reader_keys_added_by(ctx, key)?;
    forget_removal_agreements(ctx, number, |removed, agreeing| {
        removed == key.as_slice() || agreeing == key.as_slice()
    })?;
    crate::computers::settle(ctx, &mut account)?;
    save(ctx, account)
}

fn editable(ctx: &ExecCtx, number: AccountNumber) -> Result<Account, Error> {
    let account = account(ctx, number)?;
    stewarded(ctx, &account)?;
    if account.revoked() {
        return Err(revoked(number));
    }
    Ok(account)
}

pub fn account_key(number: AccountNumber) -> String {
    number.to_string()
}

pub(crate) fn needs(op: &Op) -> Vec<Need> {
    match op {
        Op::SetName { account, .. }
        | Op::SetAccount { account, .. }
        | Op::Pause { account, .. }
        | Op::SetProfile { account, .. }
        | Op::SetAvatar { account, .. }
        | Op::SetStatus { account, .. }
        | Op::SetLook { account, .. }
        | Op::Suspend { account }
        | Op::Resume { account }
        | Op::Revoke { account }
        | Op::SetScript { account, .. }
        | Op::SetOwnership { account, .. }
        | Op::AnswerParty { account, .. }
        | Op::SetBio { account, .. }
        | Op::NarrowTo { account, .. } => vec![Need::write(account_key(*account))],
        Op::RevokeMany { accounts } => accounts
            .iter()
            .map(|account| Need::write(account_key(*account)))
            .collect(),
        Op::CarryOn
        | Op::SetManager { .. }
        | Op::Create { .. }
        | Op::CreateAgent { .. }
        | Op::MakeAgent { .. }
        | Op::ActAs { .. }
        | Op::SetComputer { .. }
        | Op::SetEphemeralKey { .. }
        | Op::ResourceAccount { .. }
        | Op::AddKey { .. }
        | Op::AddReaderKey { .. }
        | Op::Foreign { .. }
        | Op::ForeignCard { .. }
        | Op::Crossed { .. }
        | Op::Recrossed { .. }
        | Op::PublishDeviceEntry { .. }
        | Op::RetireDeviceEntry { .. }
        | Op::FoundDeviceGroup { .. }
        | Op::CommitDeviceGroup { .. }
        | Op::PublishDeviceKeyPackages { .. }
        | Op::SetAccountMlsKey { .. }
        | Op::ShareSecret { .. }
        | Op::NodeInvited { .. }
        | Op::AddEphemeralKey { .. }
        | Op::RemoveEphemeralKey { .. }
        | Op::Invite { .. }
        | Op::InviteFor { .. }
        | Op::InviteNode { .. }
        | Op::WithdrawInvite { .. }
        | Op::CreateInvited { .. }
        | Op::AddKeyInvited { .. }
        | Op::NodeAccount { .. }
        | Op::PublishRecoveryKey { .. }
        | Op::SealToRecoveryKey { .. }
        | Op::AskToJoin { .. }
        | Op::StopAsking { .. }
        | Op::AnswerAsking { .. }
        | Op::Block { .. }
        | Op::SetStandIns { .. }
        | Op::AnswerGuestsBy { .. }
        | Op::Entrust { .. }
        | Op::TakeBack { .. }
        | Op::GiveBack { .. }
        | Op::ActFor { .. }
        | Op::UseEntrusted { .. }
        | Op::AgreeAhead { .. }
        | Op::AgreeAheadTo { .. }
        | Op::AskMeAgain
        | Op::DoAgreed { .. }
        | Op::AddGuard { .. }
        | Op::SetGuards { .. }
        | Op::RemoveKey { .. } => Vec::new(),
    }
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let Ok(number) = key.parse::<AccountNumber>() else {
        return Ok(Resource::default());
    };
    let Some(account) = ACCOUNTS.get(ctx, &number)? else {
        return Ok(Resource::default());
    };
    let (owner, default) = stewards(ctx, &account)?;
    let default = with_the_vote(ctx, &account, &owner, default)?;
    Ok(Resource {
        owner: Some(owner),
        default: Some(default),
    })
}

fn with_the_vote(
    ctx: &QueryCtx,
    account: &Account,
    owner: &Party,
    default: Ownership,
) -> Result<Ownership, Error> {
    let vote = Party::Program(ctx.env().role(abi::role::VALIDATORS)?.clone());
    let is_system_account = matches!(account.control, Control::System { .. });
    let vote_already_owns_it = *owner == vote;
    let vote_revokes_it = !is_system_account && !vote_already_owns_it;
    if !vote_revokes_it {
        return Ok(default);
    }
    let listed = match default {
        Ownership::Owner => vec![vote],
        Ownership::Listed(listed) => listed.into_iter().chain([vote]).collect(),
        Ownership::Anyone => return Ok(Ownership::Anyone),
    };
    Ok(Ownership::Listed(listed).settled(Some(owner)))
}

fn stewards(ctx: &QueryCtx, account: &Account) -> Result<(Party, Ownership), Error> {
    let number = account.number;
    let Control::Program { manager, .. } = account.control else {
        return Ok((Party::Account(number), Ownership::Owner));
    };
    let steward = match the_vote_rules(ctx, manager, number)? {
        true => Party::Program(ctx.env().role(abi::role::VALIDATORS)?.clone()),
        false => Party::Account(manager),
    };
    let itself = Ownership::Listed(vec![Party::Account(number)]);
    Ok((steward, itself))
}

fn stewarded(ctx: &QueryCtx, account: &Account) -> Result<(), Error> {
    if ctx.env().kernel().is_ok() {
        return Ok(());
    }
    let number = account.number;
    let (owner, default) = stewards(ctx, account)?;
    if default.allows(Some(&owner), &ctx.env().actor()) {
        return Ok(());
    }
    Err(not_its_steward(ctx, number, &owner))
}

pub(crate) fn foreign_named(
    ctx: &QueryCtx,
    link: LinkId,
    name: String,
    after: Option<AccountNumber>,
    limit: u32,
) -> Result<Reply, Error> {
    let limit = u64::from(limit.max(1));
    let prefix = (link, name);
    let mut range = FOREIGN_NAMED.prefix_of(&prefix);
    if let Some(after) = after {
        range = range.after(FOREIGN_NAMED.key(&(prefix.0, prefix.1.clone(), after)));
    }
    let mut held = FOREIGN_NAMED.scan(ctx, range.limit(limit + 1))?;
    let more = held.len() as u64 > limit;
    held.truncate(limit as usize);
    let numbers: Vec<AccountNumber> = held.into_iter().map(|(_, _, number)| number).collect();
    let next = numbers.last().copied().filter(|_| more);
    Ok(Reply::Numbers { numbers, next })
}

fn card_editable(ctx: &ExecCtx, number: AccountNumber) -> Result<Account, Error> {
    let account = editable(ctx, number)?;
    if let Control::Foreign { .. } = account.control {
        return Err(wrong_state(
            "a foreign account shows the card its network's packets carry",
        ));
    }
    Ok(account)
}

/// Every change in the order it stands: those of the card at once, so that a linked network hears of them
/// once, then what stands beside it. Each is allowed or refused by its own rule.
pub(crate) fn set_account(
    ctx: &ExecCtx,
    number: AccountNumber,
    changes: Vec<Change>,
) -> Result<(), Error> {
    let of_the_card =
        |change: &Change| matches!(change, Change::Name(_) | Change::Avatar(_) | Change::Bio(_));
    let (card, beside): (Vec<Change>, Vec<Change>) = changes.into_iter().partition(of_the_card);
    if !card.is_empty() {
        change_card(ctx, number, card)?;
    }
    for change in beside {
        match change {
            Change::Status(text) => set_status(ctx, number, text)?,
            Change::Look { look, picture } => set_look(ctx, number, look, picture)?,
            Change::Script(script) => set_script(ctx, number, script)?,
            Change::Answers(answering) => set_answers(ctx, number, answering)?,
            Change::Name(_) | Change::Avatar(_) | Change::Bio(_) => {}
        }
    }
    Ok(())
}

fn change_card(ctx: &ExecCtx, number: AccountNumber, changes: Vec<Change>) -> Result<(), Error> {
    let was = card_editable(ctx, number)?;
    let mut account = was.clone();
    for change in changes {
        match change {
            Change::Name(name) => account.card.name = named(name)?,
            Change::Avatar(avatar) => set_picture(ctx, &mut account, avatar)?,
            Change::Bio(bio) => account.card.bio = written(bio),
            Change::Status(_) | Change::Look { .. } | Change::Script(_) | Change::Answers(_) => {}
        }
    }
    match account.card == was.card {
        true => Ok(()),
        false => save(ctx, account),
    }
}

fn written(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

fn set_picture(ctx: &ExecCtx, account: &mut Account, avatar: Option<BlobId>) -> Result<(), Error> {
    if account.card.avatar != avatar {
        match avatar {
            Some(picture) => ctx.blob_hold_on(picture, picture_line(account.number))?,
            None => ctx.blob_release_lines(picture_line(account.number)),
        }
    }
    account.card.avatar = avatar;
    Ok(())
}

fn set_look(
    ctx: &ExecCtx,
    number: AccountNumber,
    look: Look,
    picture: Option<abi::BlobId>,
) -> Result<(), Error> {
    card_editable(ctx, number)?;
    let at = (number, look.byte());
    if LOOKS.get(ctx, &at)? == picture {
        return Ok(());
    }
    match picture {
        Some(picture) => {
            ctx.blob_hold_on(picture, look_line(number, look))?;
            LOOKS.put(ctx, &at, &picture);
        }
        None => {
            ctx.blob_release_lines(look_line(number, look));
            LOOKS.remove(ctx, &at);
        }
    }
    Ok(())
}

pub(crate) fn looks(ctx: &QueryCtx, number: AccountNumber) -> Result<Vec<Open<Shown>>, Error> {
    let held = LOOKS.scan(ctx, LOOKS.prefix_of(&number))?.into_iter();
    let shown = held.map(|((_, look), picture)| Shown {
        look: Look::of_byte(look),
        picture,
    });
    Ok(shown.map(|shown| Open::of(&shown)).collect())
}

/// The account, and whether the sender runs it: a program account's manager or itself. Refused
/// for anyone who neither runs it nor moderates the network.
fn suspendable(
    ctx: &ExecCtx,
    number: AccountNumber,
) -> Result<(Account, Result<(), Error>), Error> {
    let account = account(ctx, number)?;
    let run = match account.control {
        Control::Program { .. } => governed(ctx, &account).and_then(|()| stewarded(ctx, &account)),
        Control::User { .. } => Err(voted(
            ctx,
            format!(
                "user {number} is suspended and resumed by an operator of the network or the validators' vote"
            ),
        )),
        Control::System { .. } | Control::Foreign { .. } => {
            stewarded(ctx, &account)?;
            return Err(not_managed(number));
        }
    };
    if !crate::operators::moderating(ctx)? {
        run.clone()?;
    }
    if account.revoked() {
        return Err(revoked(number));
    }
    Ok((account, run))
}

pub(crate) fn suspend(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    let (account, run) = suspendable(ctx, number)?;
    if run.is_err() {
        if SUSPENDED.has(ctx, &number) {
            return Ok(());
        }
        let before = card_told(ctx, number)?;
        SUSPENDED.put(ctx, &number, &ctx.env().height);
        return save_told_before(ctx, account, before);
    }
    let Control::Program {
        life: Life::Active { keys },
        ..
    } = &account.control
    else {
        return Ok(());
    };
    let keys = keys.clone();
    live(ctx, account, Life::Suspended { keys })
}

pub(crate) fn resume(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    let (account, run) = suspendable(ctx, number)?;
    let lifted = SUSPENDED.has(ctx, &number) && crate::operators::moderating(ctx)?;
    let before = card_told(ctx, number)?;
    if lifted {
        SUSPENDED.remove(ctx, &number);
    }
    let paused = match &account.control {
        Control::Program {
            life: Life::Suspended { keys },
            ..
        } => Some(keys.clone()),
        _ => None,
    };
    match (paused, run) {
        (Some(keys), Ok(())) => live(ctx, account, Life::Active { keys })?,
        (Some(_), Err(refusal)) if !lifted => return Err(refusal),
        _ if lifted => save_told_before(ctx, account, before)?,
        _ => not_suspended(ctx, &account)?,
    }
    Ok(())
}

pub(crate) fn revoke_many(ctx: &ExecCtx, accounts: Vec<AccountNumber>) -> Result<(), Error> {
    let numbers: std::collections::BTreeSet<AccountNumber> = accounts.into_iter().collect();
    let revocations = numbers
        .into_iter()
        .map(|number| revocation(ctx, number))
        .collect::<Result<Vec<_>, Error>>()?;
    for (mut account, keys) in revocations.into_iter().flatten() {
        drop_keys_preserving_generations(ctx, account.number, &keys)?;
        for key in &keys {
            drop_reader_keys_added_by(ctx, &key.key)?;
        }
        drop_reader_keys(ctx, account.number)?;
        forget_removal_agreements(ctx, account.number, |_, _| true)?;
        STATUSES.remove(ctx, &account.number);
        ctx.blob_release_lines(picture_line(account.number));
        ctx.blob_release_lines(looks_line(account.number));
        for (at, _) in LOOKS.scan(ctx, LOOKS.prefix_of(&account.number))? {
            LOOKS.remove(ctx, &at);
        }
        account.card.avatar = None;
        account.card.bio = None;
        save(ctx, account)?;
    }
    Ok(())
}

fn revocation(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<(Account, Vec<Key>)>, Error> {
    let mut account = account(ctx, number)?;
    let voted = ctx.env().authority().is_ok();
    if !voted {
        governed(ctx, &account)?;
        stewarded(ctx, &account)?;
    }
    let keys = match &mut account.control {
        Control::User { keys } if keys.is_empty() => return Ok(None),
        Control::User { keys } => std::mem::take(keys),
        Control::Program { life, .. } => match std::mem::replace(life, Life::Revoked) {
            Life::Active { keys } | Life::Suspended { keys } => keys,
            Life::Revoked => return Ok(None),
        },
        Control::System { .. } | Control::Foreign { .. } => return Err(not_managed(number)),
    };
    Ok(Some((account, keys)))
}

fn set_script(ctx: &ExecCtx, number: AccountNumber, script: Option<Script>) -> Result<(), Error> {
    let mut account = account(ctx, number)?;
    stewarded(ctx, &account)?;
    no_resources_account(&account)?;
    let Control::Program {
        life,
        script: current,
        ..
    } = &mut account.control
    else {
        return Err(not_managed(number));
    };
    if *life == Life::Revoked {
        return Err(revoked(number));
    }
    if let Some(Script { calls, .. }) = &script
        && !OF_PROGRAM.has(ctx, calls)
    {
        return Err(not_found(format!(
            "no program runs as {calls}: name one by its whole id, as the network's list of programs gives it"
        )));
    }
    *current = script;
    crate::computers::settle(ctx, &mut account)?;
    save(ctx, account)
}

/// Whom a program that asks reads a query for, by who asked it. Whoever does not act reads as nobody.
pub(crate) fn read_for(ctx: &QueryCtx, asker: Asker) -> Result<ReadsFor, Error> {
    let account = match &asker {
        Asker::Key(key) => reads_as(ctx, key),
        Asker::Program {
            program,
            account: Some(account),
        } => runs(ctx, program, *account),
        Asker::Program {
            program,
            account: None,
        } => OF_PROGRAM.get(ctx, program),
    };
    let account = match account {
        Err(refused) if is_of_nobody(&refused) => None,
        account => account?,
    };
    if let Some(account) = account {
        return Ok(ReadsFor::Account(account));
    }
    let opens = match asker {
        Asker::Key(key) => crate::ephemeral::key(ctx, key)?,
        Asker::Program { .. } => None,
    };
    Ok(opens.map_or(ReadsFor::Nobody, ReadsFor::Ephemeral))
}

fn is_of_nobody(refused: &Error) -> bool {
    let stopped_or_none = [code::UNAUTHORIZED, code::NOT_FOUND];
    stopped_or_none.contains(&refused.code.as_str())
}

pub(crate) fn runs(
    ctx: &QueryCtx,
    program: &ProgramId,
    number: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    let not_run = || unauthorized(format!("{program} does not run account {number}"));
    let account = account(ctx, number)?;
    not_suspended(ctx, &account)?;
    let keeps_its_resource = program_keeping(ctx, &account)?.as_ref() == Some(program);
    let (life, script) = match account.control {
        Control::Program { life, script, .. } => (life, script),
        Control::Foreign { .. } => {
            let env = ctx.env();
            let crosspond = env.role(abi::role::CROSSPOND).ok();
            return match crosspond == Some(program) {
                true => Ok(Some(number)),
                false => Err(not_run()),
            };
        }
        Control::User { .. } | Control::System { .. } => return Err(not_run()),
    };
    let calls_program = script.is_some_and(|script| &script.calls == program);
    let runs_it = calls_program || keeps_its_resource;
    if !runs_it {
        return Err(not_run());
    }
    match life {
        Life::Active { .. } => Ok(Some(number)),
        Life::Suspended { .. } => Err(suspended(number)),
        Life::Revoked => Err(revoked(number)),
    }
}

/// Settled against its manager, whom a program account always answers. Anyone keeps no row.
fn set_answers(ctx: &ExecCtx, number: AccountNumber, answering: Answering) -> Result<(), Error> {
    let Control::Program { manager, .. } = editable(ctx, number)?.control else {
        return Err(not_managed(number));
    };
    let stood = narrowed_to(ctx, number)?.and_then(listing);
    let answers = match (answering, stood) {
        (Answering::Whole(ownership), _) => ownership,
        (Answering::One { .. }, None) => return Ok(()),
        (Answering::One { party, answered }, Some(mut listed)) => {
            let party = NAMES.party_now(ctx, party)?;
            listed.retain(|held| *held != party);
            if answered {
                listed.push(party);
            }
            Ownership::Listed(listed)
        }
        (Answering::NarrowedTo(party), stood) => {
            let mut listed = stood.unwrap_or_default();
            listed.push(NAMES.party_now(ctx, party)?);
            Ownership::Listed(listed)
        }
    };
    answer(ctx, number, answers.settled(Some(&Party::Account(manager))));
    Ok(())
}

fn listing(answers: Ownership) -> Option<Vec<Party>> {
    match answers {
        Ownership::Anyone => None,
        Ownership::Owner => Some(Vec::new()),
        Ownership::Listed(parties) => Some(parties),
    }
}

pub(crate) fn answers(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Ownership>, Error> {
    let Some(Account {
        control: Control::Program { .. },
        ..
    }) = ACCOUNTS.get(ctx, &number)?
    else {
        return Ok(None);
    };
    Ok(Some(narrowed_to(ctx, number)?.unwrap_or(Ownership::Anyone)))
}

pub(crate) fn hears(
    ctx: &QueryCtx,
    number: AccountNumber,
    from: AccountNumber,
) -> Result<bool, Error> {
    let held = account(ctx, number)?;
    answered(ctx, &held, from)?.ok_or_else(|| not_managed(number))
}

/// For each pair, whether the first is a program account that answers others and not the second.
pub(crate) fn unanswered(
    ctx: &QueryCtx,
    pairs: &[(AccountNumber, AccountNumber)],
) -> Result<Vec<bool>, Error> {
    let refuses = |(number, from): &(AccountNumber, AccountNumber)| {
        let Some(held) = ACCOUNTS.get(ctx, number)? else {
            return Ok(false);
        };
        Ok(answered(ctx, &held, *from)? == Some(false))
    };
    pairs.iter().map(refuses).collect()
}

/// Whether a program account answers another; none for any other account.
fn answered(ctx: &QueryCtx, held: &Account, from: AccountNumber) -> Result<Option<bool>, Error> {
    let Control::Program { manager, .. } = held.control else {
        return Ok(None);
    };
    let sent_by = ACCOUNTS.get(ctx, &from)?.map(|sender| sender.control);
    let is_a_guest = matches!(sent_by, Some(Control::Foreign { .. }));
    let answers = match narrowed_to(ctx, held.number)? {
        Some(narrowed) => narrowed,
        None if is_a_guest && crate::guests::go_past(ctx, held.number)? => Ownership::Owner,
        None => Ownership::Anyone,
    };
    let program = sent_by.and_then(|control| match control {
        Control::System { program } => Some(Party::Program(program)),
        Control::User { .. } | Control::Program { .. } | Control::Foreign { .. } => None,
    });
    let sender: Vec<Party> = std::iter::once(Party::Account(from))
        .chain(program)
        .collect();
    Ok(Some(
        answers.allows(Some(&Party::Account(manager)), &sender),
    ))
}

pub(crate) fn set_manager(
    ctx: &ExecCtx,
    number: AccountNumber,
    manager: AccountNumber,
) -> Result<(), Error> {
    let mut account = account(ctx, number)?;
    no_resources_account(&account)?;
    let Control::Program {
        manager: current,
        life,
        ..
    } = &mut account.control
    else {
        return Err(not_managed(number));
    };
    let was = *current;
    let stands_already = manager == was;
    match (life, stands_already) {
        (Life::Revoked, _) => {
            managing(ctx, was, number)?;
            return Err(revoked(number));
        }
        (_, true) => {
            if ctx.sender()?.account() == Some(manager) {
                WANTED.put(ctx, &number, &true);
            }
            return Ok(());
        }
        (_, false) => managing(ctx, was, number)?,
    }
    let named = ACCOUNTS
        .get(ctx, &manager)?
        .ok_or_else(|| no_account(manager))?;
    if named.revoked() {
        return Err(wrong_state(format!(
            "account {manager} is revoked and manages nothing"
        )));
    }
    let another = manager != number;
    let stopped = another && !stopped_with(ctx, &named)?.is_empty();
    if stopped {
        return Err(wrong_state(format!(
            "account {manager} is suspended and takes no account over until it acts again"
        )));
    }
    let is_wanted = !another || speaks_for(ctx, manager)?;
    *current = manager;
    WANTED.put(ctx, &number, &is_wanted);
    crate::announced::handed_over(ctx, &account, &named)?;
    save(ctx, account)?;
    MANAGED.remove(ctx, &(was, number));
    MANAGED.insert(ctx, &(manager, number));
    drop_reader_keys(ctx, number)?;
    if let Some(answers) = narrowed_to(ctx, number)? {
        answer(ctx, number, answers.settled(Some(&Party::Account(manager))));
    }
    if let Some(checker) = ::program::access_checker(&ctx.env().roles).cloned() {
        let cleared = access_role::Op::SetList {
            program: ctx.env().program.clone(),
            key: account_key(number),
            to: access_role::Letting::Whole(None),
        };
        ctx.emit(checker, &cleared, ::program::Reply::None);
    }
    Ok(())
}

/// Whether whoever hands an agent over says for its new manager that they want it: somebody above that
/// one, or a program, which hands on what it made for them (connect, as they approve a product) or what
/// the validators voted on.
fn speaks_for(ctx: &ExecCtx, manager: AccountNumber) -> Result<bool, Error> {
    let sender = acting(ctx)?;
    let sent = ACCOUNTS.get(ctx, &sender)?;
    let by_a_program = sent.is_some_and(|sent| matches!(sent.control, Control::System { .. }));
    Ok(by_a_program || acts_for(ctx, manager, &[sender])?)
}

fn set_status(ctx: &ExecCtx, number: AccountNumber, text: Option<String>) -> Result<(), Error> {
    editable(ctx, number)?;
    let text = written(text);
    let stands = STATUSES.get(ctx, &number)?.map(|status| status.text);
    if text == stands {
        return Ok(());
    }
    match text {
        Some(text) => STATUSES.put(
            ctx,
            &number,
            &Status {
                text,
                set_by: ctx.env().actor(),
            },
        ),
        None => STATUSES.remove(ctx, &number),
    }
    Ok(())
}
