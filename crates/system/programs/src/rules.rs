// The rules: what the kernel tells of each block's landing taken in, then the ops and queries.
// A change is made by the validators' vote or by an account (`actor`). The stored schedule always
// holds: `faults` walks it, so no op leaves a waiting change that could not land.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use ::program::crosspond;
use ::program::requires::{self, Stated};
use ::program::{AccountNumber, BlobId, Env, Origin, Principal, ProgramId, Roles};
use ::program::{
    Error, ExecCtx, QueryCtx, Reply as Wanted, already_exists, corrupt, decoded, invalid,
    not_found, unauthorized, wrong_state,
};
use abi::kernel::programs::{Ask, Place, Waiting};
use abi::version::Version;
use awaits_role::{Ending, Ends as _, Several, Unhindered, WorkEnd, WorkWent};
use identity_role::account_of;
use ownership_role::{GroupId, WhichGroup, WhichMembers, grouped};
use store::{Item, KeyCodec, LISTED, Map, PageRequest, PageResponse, Renamed, Set};

use crate::keys::{self, as_handed, settled};
use crate::laid::Codes;
use crate::turns::{self, CameIn, NEEDS, NeedsOf, Order};
use crate::{
    Asked, Before, Built, Carried, Change, ChangeEnded, Entry, Filled, Founding, Genesis, Holder,
    Landed, NOTICE, Needs, Op, Pending, Preparation, Provenance, Running, Scheduled, Sectioned,
    Standing, Step, Unlanded, View, Why, Written, address_of, held_code, holds, name_in,
    role_bound,
};
use crate::{announced, held, laid, ran, readers::Shown};
use programs_contract::tables::{PROGRAMS, ROLES};
use programs_contract::{every_role, is_office, the_votes_alone};
use scheduler_role::run_apart;

pub(crate) const VIEWS: Map<ProgramId, View> = Map::new("v/");
pub(crate) const HOOKS: Set<ProgramId> = Set::new("h/");
// Who holds each name that has a record: written by a name's first change (`schedule`), by
// genesis, and by `own`; a removal leaves it.
pub(crate) const OWNERS: Map<ProgramId, Holder> = Map::new("o/");
// Who holds each namespace that has a record: written by genesis and by `own_namespace`. A new
// name under a held namespace is made by its holder alone, and held by it.
pub(crate) const NAMESPACES: Map<String, Holder> = Map::new("ns/");
pub(crate) const UPDATERS: Map<AccountNumber, bool> = Map::new("may/");
pub(crate) type At = (u64, ProgramId);
pub(crate) const SCHEDULE: Map<At, Change> = Map::new("s/");
pub(crate) const TOUCHING: Set<(ProgramId, u64, ProgramId)> = Set::new("touching/");
pub(crate) const FOLDED: Item<u64> = Item::new("folded");
pub(crate) const BY: Map<At, AccountNumber> = Map::new("b/");
pub(crate) const RENAMED: Map<At, ProgramId> = Map::new("n/");
pub(crate) const NAMES: Renamed = Renamed::new("program-name/");
pub(crate) const CALLED: Set<(ProgramId, ProgramId)> = Set::new("called/");
pub(crate) const INDEXED: Item<bool> = Item::new("names-indexed");
pub(crate) const ASKED: Map<At, Asked> = Map::new("a/");
pub(crate) const LANDED: Map<(u64, ProgramId), Landed> = Map::new("l/");
pub(crate) const UNLANDED: Map<u64, Unlanded> = Map::new("u/");
pub(crate) const UNLANDED_SO_FAR: Item<u64> = Item::new("unlanded");
// The program a change scheduled with `ScheduleTold` tells how it ended, and the start of its op.
pub(crate) const TOLD: Map<At, (ProgramId, Vec<u8>)> = Map::new("t/");
// The changes of the schedule that bring code: by that code's borsh, each with the block it began to
// wait in, and in the order they began to. `waits` and `left` keep both with the schedule's rows.
pub(crate) const BRINGS: Map<(Vec<u8>, At), u64> = Map::new("w/");
pub(crate) const WAITING: Set<(u64, At)> = Set::new("q/");
pub(crate) const WAITING_KEPT: Item<bool> = Item::new("waiting_kept");
pub(crate) const TURN: Item<bool> = Item::new("turn");
/// Whether the code before the one that runs here has one new code land a block. It stands from the block
/// that took in this one until the kernel has told what landed there.
pub(crate) const CAME_IN: Item<bool> = Item::new("came-in");
// Which validators' node keys signed that they prepared a code, by the code's borsh; `forget` drops
// them once no change that waits brings it.
pub(crate) const PREPARED: Set<(Vec<u8>, Vec<u8>)> = Set::new("d/");

pub(crate) const BEFORE: Map<ProgramId, Before> = Map::new("before/");
// The calls whose op scheduled several changes, each until the last of them is over.
pub(crate) const TOGETHER: Several = Several::new("together/", "one-of/");

pub(crate) fn newest_first(height: u64) -> u64 {
    u64::MAX - height
}

pub(crate) fn init(ctx: &ExecCtx, genesis: Genesis) -> Result<(), Error> {
    let founding = match genesis.params.is_empty() {
        true => Founding::default(),
        false => decoded(crate::PROGRAM, "Founding", &genesis.params)?,
    };
    let programs = genesis.programs.iter().map(|entry| &entry.program);
    let mut named: BTreeSet<&String> = programs.collect();
    if let Some(twice) = genesis.blobs.iter().find(|view| !named.insert(&view.name)) {
        return Err(already_exists(format!(
            "the founding names {} twice: a view shares its name with no program and no other view",
            twice.name
        )));
    }
    for entry in genesis.programs {
        OWNERS.put(ctx, &entry.program, &Holder::Vote);
        PROGRAMS.put(ctx, &entry.program, &entry);
        ran::from_the_start(ctx, &entry.program, entry.code);
    }
    for stored in genesis.blobs {
        OWNERS.put(ctx, &stored.name, &Holder::Vote);
        let view = View {
            name: stored.name,
            view: stored.blob,
        };
        VIEWS.put(ctx, &view.name, &view);
        ran::from_the_start(ctx, &view.name, view.view);
    }
    for hook in genesis.hooks {
        HOOKS.insert(ctx, &hook);
    }
    for (role, program) in genesis.roles.iter() {
        ROLES.put(ctx, &role.to_owned(), program);
    }
    let holder = genesis
        .founder
        .map_or(Holder::Vote, |founder| Holder::Key(founder.key));
    if let Holder::Key(founder) = &holder {
        keys::UNSETTLED.put(ctx, founder, &0);
    }
    for namespace in founding.namespaces {
        NAMESPACES.put(ctx, &namespace, &holder);
    }
    FOLDED.put(ctx, &0);
    INDEXED.put(ctx, &true);
    WAITING_KEPT.put(ctx, &true);
    ran::founded(ctx);
    laid::founded(ctx)
}

fn actor(env: &Env, name: &str) -> Result<Option<AccountNumber>, Error> {
    if env.authority().is_ok() {
        return Ok(None);
    }
    let Some(account) = env.sender.as_ref().and_then(Principal::account) else {
        return Err(unauthorized(format!(
            "only an account, or the validators' vote, may change {name}"
        )));
    };
    Ok(Some(account))
}

fn fills_no_role(ctx: &QueryCtx, name: &str) -> Result<(), Error> {
    if role_bound(&roles_at(ctx, ctx.env().height)?, name) {
        return Err(unauthorized(format!(
            "{name} fills a role the kernel calls: its holder only sets its code, and only the validators' vote removes, renames or publishes it. {}",
            by_a_vote(ctx)
        )));
    }
    Ok(())
}

fn sends_as_other_accounts(ctx: &QueryCtx, name: &str) -> Result<bool, Error> {
    Ok(the_votes_alone(&roles_at(ctx, ctx.env().height)?, name))
}

fn by_a_vote(ctx: &QueryCtx) -> String {
    ctx.env().ask_to_vote(abi::role::PROGRAMS)
}

fn kept_by_the_vote(ctx: &QueryCtx, name: &str) -> String {
    format!(
        "{name} fills a role that sends as other accounts: only the validators' vote changes it, and it stays the vote's. {}",
        by_a_vote(ctx)
    )
}

fn renamed_away(ctx: &QueryCtx, id: &str) -> Result<bool, Error> {
    Ok(named_now(ctx, id)? != id)
}

fn retired(id: &str) -> Error {
    already_exists(format!(
        "a rename moved {id} to another id, and an id a rename moved away from stays retired: choose a new id"
    ))
}

// The holder of `name`: its record, else the vote's for a name that runs, is listed or has a
// change waiting (one from before records were kept), else none: the name is free.
pub(crate) fn holder_of(ctx: &QueryCtx, name: &str) -> Result<Option<Holder>, Error> {
    let key = name.to_owned();
    if let Some(holder) = OWNERS.get(ctx, &key)? {
        return settled(ctx, holder).map(Some);
    }
    let present = PROGRAMS.has(ctx, &key)
        || VIEWS.has(ctx, &key)
        || matching_change_waits(ctx, name, &[], |_| true)?;
    Ok(present.then_some(Holder::Vote))
}

fn belongs(ctx: &QueryCtx, name: &str, holder: &Holder) -> String {
    match holder {
        Holder::Vote => format!(
            "{name} belongs to the validators' vote: only the vote changes it, or hands it to an account (`Own`). {}",
            by_a_vote(ctx)
        ),
        Holder::Key(_) => format!(
            "{name} belongs to {holder}, and there is none yet: only the validators' vote changes it, or hands it on (`Own`). {}",
            by_a_vote(ctx)
        ),
        Holder::Account(_) | Holder::Accounts(_) | Holder::Group(_) => format!(
            "{name} belongs to {holder}, who changes it or hands it on (`Own`). {}",
            programs_contract::asked_of_the_holder(ctx, holder)
        ),
    }
}

pub(crate) fn namespace_holder(ctx: &QueryCtx, name: &str) -> Result<Option<Holder>, Error> {
    let Some((namespace, _)) = name.split_once('/') else {
        return Ok(None);
    };
    held_namespace(ctx, &namespace.to_owned())
}

pub(crate) fn held_namespace(ctx: &QueryCtx, namespace: &String) -> Result<Option<Holder>, Error> {
    NAMESPACES
        .get(ctx, namespace)?
        .map(|holder| settled(ctx, holder))
        .transpose()
}

// Whether `account` may change `name`: it holds it, or nobody does and its change claims it.
fn held_by(ctx: &QueryCtx, name: &str, account: AccountNumber) -> Result<(), Error> {
    let Some(holder) = holder_of(ctx, name)? else {
        return Ok(());
    };
    if holds(ctx, &holder, account)? {
        return Ok(());
    }
    Err(unauthorized(belongs(ctx, name, &holder)))
}

fn made_in_its_namespace(ctx: &QueryCtx, name: &str, account: AccountNumber) -> Result<(), Error> {
    if holder_of(ctx, name)?.is_some() {
        return Ok(());
    }
    let Some(holder) = namespace_holder(ctx, name)? else {
        return Ok(());
    };
    if holds(ctx, &holder, account)? {
        return Ok(());
    }
    let namespace = name
        .split_once('/')
        .map_or(name, |(namespace, _)| namespace);
    Err(unauthorized(format!(
        "{name} is a new name under {namespace}/, which only its holder makes: {}",
        belongs(ctx, &format!("{namespace}/"), &holder)
    )))
}

fn group_exists(ctx: &QueryCtx, group: GroupId) -> Result<bool, Error> {
    let nobody = WhichMembers::These(Vec::new());
    Ok(grouped(ctx, WhichGroup::Number(group), nobody)?.is_some())
}

fn handable(ctx: &QueryCtx, name: &str, to: &Holder) -> Result<(), Error> {
    if *to == Holder::Accounts(Vec::new()) {
        return Err(invalid(format!(
            "a list of no accounts holds nothing: hand {name} to the validators' vote instead"
        )));
    }
    let names_a_missing_group = match to {
        Holder::Group(group) => !group_exists(ctx, *group)?,
        Holder::Vote | Holder::Account(_) | Holder::Accounts(_) | Holder::Key(_) => false,
    };
    if names_a_missing_group {
        return Err(not_found(format!(
            "ownership keeps no group for {name}'s holder {to:?}"
        )));
    }
    Ok(())
}

pub(crate) fn own_namespace(ctx: &ExecCtx, namespace: String, to: Holder) -> Result<(), Error> {
    let named = !namespace.is_empty() && !namespace.contains('/');
    if !named {
        return Err(invalid(format!(
            "{namespace:?} is no namespace: a namespace is the owner part of an owner/name id, with no /. To share or hand on one program, send Own"
        )));
    }
    let shown = format!("{namespace}/");
    handable(ctx, &shown, &to)?;
    let to = as_handed(ctx, to)?;
    let by = actor(&ctx.env(), &shown)?;
    let holder = held_namespace(ctx, &namespace)?;
    if holder.as_ref() == Some(&to) {
        return Ok(());
    }
    if let Some(account) = by {
        let Some(holder) = holder else {
            return Err(unauthorized(format!(
                "nobody holds {shown}: only the validators' vote hands out a namespace nobody holds. {}",
                by_a_vote(ctx)
            )));
        };
        if !holds(ctx, &holder, account)? {
            return Err(unauthorized(belongs(ctx, &shown, &holder)));
        }
    }
    NAMESPACES.put(ctx, &namespace, &to);
    Ok(())
}

pub(crate) fn own(ctx: &ExecCtx, program: ProgramId, to: Holder) -> Result<(), Error> {
    handable(ctx, &program, &to)?;
    let hands_it_to_an_account = to != Holder::Vote;
    let sends_as_others = sends_as_other_accounts(ctx, &program)?;
    let kept_by_the_vote_alone = hands_it_to_an_account && sends_as_others;
    if kept_by_the_vote_alone {
        return Err(unauthorized(kept_by_the_vote(ctx, &program)));
    }
    let to = as_handed(ctx, to)?;
    let by = actor(&ctx.env(), &program)?;
    if OWNERS.get(ctx, &program)?.as_ref() == Some(&to) {
        return Ok(());
    }
    if let Some(account) = by {
        let Some(holder) = holder_of(ctx, &program)? else {
            return Err(not_found(format!(
                "nobody holds {program}: the first account to set it holds it"
            )));
        };
        if !holds(ctx, &holder, account)? {
            return Err(unauthorized(belongs(ctx, &program, &holder)));
        }
    }
    OWNERS.put(ctx, &program, &to);
    Ok(())
}

pub(crate) fn let_update(ctx: &ExecCtx, account: AccountNumber, may: bool) -> Result<(), Error> {
    let env = ctx.env();
    let by_the_vote = env.authority().is_ok();
    let by_itself = env.sender.as_ref().and_then(Principal::account) == Some(account);
    let was_let = UPDATERS.get(ctx, &account)?;
    match (by_the_vote, by_itself, may) {
        (false, false, _) => Err(unauthorized(format!(
            "only account {account} asks this for itself, and only the validators' vote lets it put new code under every name that runs: Propose it to the validators, as a vote of the role programs"
        ))),
        (false, true, true) => {
            UPDATERS.put(ctx, &account, &was_let.unwrap_or(false));
            Ok(())
        }
        (false, true, false) => {
            UPDATERS.remove(ctx, &account);
            Ok(())
        }
        (true, _, true) => {
            if was_let.is_none() {
                return Err(wrong_state(format!(
                    "account {account} does not ask to update what runs, or gave that up"
                )));
            }
            no_account_changes_its_program(ctx, account)?;
            UPDATERS.put(ctx, &account, &true);
            let is_new = was_let == Some(false);
            if is_new {
                announced::let_update(ctx, account);
            }
            Ok(())
        }
        (true, _, false) => {
            if was_let.is_some() {
                UPDATERS.put(ctx, &account, &false);
            }
            Ok(())
        }
    }
}

fn no_account_changes_its_program(ctx: &QueryCtx, account: AccountNumber) -> Result<(), Error> {
    for at in BY.all(ctx)?.into_iter().map(|(at, _)| at) {
        let change = SCHEDULE.get(ctx, &at)?;
        let names = change.iter().flat_map(Change::names);
        for name in names {
            if account_of(ctx, &name)? == Some(account) {
                return Err(wrong_state(format!(
                    "an account changes {name}, which acts as account {account}, at {}: the vote would let code in that it did not see, so let that change land or cancel it first",
                    at.0
                )));
            }
        }
    }
    Ok(())
}

fn acts_with_the_right(ctx: &QueryCtx, name: &ProgramId) -> Result<bool, Error> {
    let somebody_asks = !UPDATERS
        .scan(ctx, UPDATERS.prefix_of(&()).limit(1))?
        .is_empty();
    if !somebody_asks {
        return Ok(false);
    }
    Ok(match account_of(ctx, name)? {
        Some(account) => lets_update(ctx, account)? == Some(true),
        None => false,
    })
}

fn is_not_with_the_right(ctx: &QueryCtx, change: &Change) -> Result<(), Error> {
    for name in change.names() {
        if acts_with_the_right(ctx, &name)? {
            return Err(unauthorized(format!(
                "{name} may put new code under every name that runs: only the validators' vote changes it while it may. {}",
                by_a_vote(ctx)
            )));
        }
    }
    Ok(())
}

pub(crate) fn lets_update(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<bool>, Error> {
    UPDATERS.get(ctx, &account)
}

fn updates_what_runs(ctx: &QueryCtx, scheduled: &Scheduled) -> Result<bool, Error> {
    let running = roster(ctx, scheduled.height)?;
    Ok(match &scheduled.change {
        Change::Set(entry) => running.programs.get(&entry.program).is_some_and(|runs| {
            let kept = Entry {
                code: entry.code,
                ..runs.clone()
            };
            kept == *entry
        }),
        Change::SetView(view) => running.views.get(&view.name).is_some_and(|lists| {
            let kept = View {
                view: view.view,
                ..lists.clone()
            };
            kept == *view
        }),
        Change::Remove(_)
        | Change::RemoveView(_)
        | Change::SetHook(_)
        | Change::RemoveHook(_)
        | Change::Publish { .. }
        | Change::Rename { .. } => false,
    })
}

/// Whether the account may make this change at all, whenever that is.
fn may_make(ctx: &QueryCtx, scheduled: &Scheduled, account: AccountNumber) -> Result<(), Error> {
    let name = scheduled.change.program();
    if matches!(scheduled.change, Change::SetHook(_) | Change::RemoveHook(_)) {
        return Err(unauthorized(format!(
            "only the validators' vote sets or removes a hook, as on {name}. {}",
            by_a_vote(ctx)
        )));
    }
    if sends_as_other_accounts(ctx, name)? {
        return Err(unauthorized(kept_by_the_vote(ctx, name)));
    }
    let declares = matches!(&scheduled.change, Change::Publish { roles, .. } if !roles.is_empty());
    if declares {
        return Err(unauthorized(format!(
            "only the validators' vote publishes {name} to fill a role. {}",
            by_a_vote(ctx)
        )));
    }
    let sets_code_alone = matches!(scheduled.change, Change::Set(_));
    if !sets_code_alone {
        fills_no_role(ctx, name)?;
    }
    let may_update = lets_update(ctx, account)? == Some(true);
    let updates = may_update && updates_what_runs(ctx, scheduled)?;
    if !updates {
        held_by(ctx, name, account)?;
        if let Some(landing) = scheduled.change.lands() {
            made_in_its_namespace(ctx, landing, account)?;
        }
        is_not_with_the_right(ctx, &scheduled.change)?;
    }
    Ok(())
}

fn by_account(ctx: &QueryCtx, scheduled: &Scheduled, account: AccountNumber) -> Result<(), Error> {
    may_make(ctx, scheduled, account)?;
    let name = scheduled.change.program();
    let earliest = ctx.env().height.checked_add(NOTICE);
    if earliest.is_none_or(|earliest| scheduled.height < earliest) {
        let height = scheduled.height;
        return Err(invalid(format!(
            "a change by an account lands at least {NOTICE} blocks after the block that carries it, and block {height} is nearer than that or gone by. Send the same change by schedule with blocks {NOTICE}, which counts from the block that carries it, so it holds however long a person takes to approve it. Only changes that must share one block name its height, one still {NOTICE} blocks off once the last of them is approved"
        )));
    }
    if let Some(height) = pending_vote_height(ctx, name)? {
        return Err(wrong_state(format!(
            "the validators' vote changes {name} at {height}: wait until it lands or is cancelled"
        )));
    }
    let frees: Option<fn(&Change) -> bool> = match scheduled.change {
        Change::Set(_) | Change::Publish { .. } => {
            Some(|change| matches!(change, Change::RemoveView(_)))
        }
        Change::SetView(_) => Some(|change| matches!(change, Change::Remove(_))),
        _ => None,
    };
    if let Some(frees) = frees
        && matching_change_waits(ctx, name, &[], frees)?
    {
        return Err(wrong_state(format!(
            "{name} is held until an account's removal lands: wait, or cancel it"
        )));
    }
    Ok(())
}

fn pending_vote_height(ctx: &QueryCtx, name: &str) -> Result<Option<u64>, Error> {
    let changes = touching(ctx, name)?.into_iter().map(|(at, _)| at);
    Ok(changes
        .filter(|at| at.1 == name)
        .find(|at| !BY.has(ctx, at))
        .map(|at| at.0))
}

struct Admitted {
    by: Option<AccountNumber>,
    overrules: Vec<At>,
    takes_nothing_out: bool,
}

impl Admitted {
    /// Of a change that is refused, to judge what the others would do beside it.
    const AS_IF: Admitted = Admitted {
        by: None,
        overrules: Vec::new(),
        takes_nothing_out: false,
    };
}

/// What runs and what waits, as an op finds both before it changes either.
#[derive(Clone)]
pub(crate) struct Found {
    live: Roster,
    waiting: Schedule,
}

impl Found {
    pub(crate) fn now(ctx: &QueryCtx) -> Result<Found, Error> {
        Ok(Found {
            live: stored(ctx)?,
            waiting: SCHEDULE.all(ctx)?.into_iter().collect(),
        })
    }

    fn waiting_but(&self, overruled: &[At]) -> Schedule {
        let mut waiting = self.waiting.clone();
        waiting.retain(|at, _| !overruled.contains(at));
        waiting
    }

    fn roster_at(&self, height: u64, overruled: &[At]) -> Roster {
        let mut due = self.waiting_but(overruled);
        due.retain(|at, _| at.0 <= height);
        with(self.live.clone(), &due)
    }

    /// The code under the name a change is for, just before it lands and once all that waits has.
    pub(crate) fn under(&self, scheduled: &Scheduled, overruled: &[At]) -> [Option<BlobId>; 2] {
        let name = scheduled.change.program();
        [scheduled.height, u64::MAX]
            .map(|height| code_under(&self.roster_at(height, overruled), name))
    }

    /// Whether somebody else brought a program from what `step` expects to just what it makes of it.
    fn is_made(&self, step: &Step, height: u64) -> bool {
        let change = &step.change;
        let runs = code_under(&self.live, change.program());
        let moved_there = runs.is_some() && runs != step.expected && runs == change.code();
        moved_there
            && [height, u64::MAX].into_iter().all(|height| {
                let stands = self.roster_at(height, &[]);
                let at = (height, change.program().to_owned());
                let made = Schedule::from([(at, change.clone())]);
                with(stands.clone(), &made) == stands
            })
    }

    /// The same with a change made that was admitted over it.
    fn and(mut self, scheduled: &Scheduled, admitted: &Admitted) -> Found {
        self.waiting = self.waiting_but(&admitted.overrules);
        if !admitted.takes_nothing_out {
            let change = scheduled.change.clone();
            self.waiting.insert(at_of(scheduled), change);
        }
        self
    }

    fn with_each(&self, made: &[(Scheduled, Admitted)]) -> Found {
        made.iter()
            .fold(self.clone(), |found, (scheduled, admitted)| {
                found.and(scheduled, admitted)
            })
    }
}

fn at_of(scheduled: &Scheduled) -> At {
    (scheduled.height, scheduled.change.program().to_owned())
}

/// Whether a change may be made and the schedule still holds with it.
fn judged(
    ctx: &ExecCtx,
    codes: &Codes,
    found: &Found,
    scheduled: &Scheduled,
    expected: Option<BlobId>,
) -> Result<Admitted, Error> {
    let admitted = admit(ctx, codes, found, scheduled, expected)?;
    let wanted = found.clone().and(scheduled, &admitted);
    holds_together(codes, found, &wanted.waiting, &[at_of(scheduled)])?;
    Ok(admitted)
}

/// Whether a change may be made over what it expects, whatever the schedule becomes with it, which
/// `holds_together` judges.
fn admit(
    ctx: &ExecCtx,
    codes: &Codes,
    found: &Found,
    scheduled: &Scheduled,
    expected: Option<BlobId>,
) -> Result<Admitted, Error> {
    let name = scheduled.change.program();
    let overrules = overrules(ctx, name)?;
    not_moved(ctx, scheduled, found.under(scheduled, &overrules), expected)?;
    if let Some(code) = scheduled.change.code() {
        held_code(ctx, code)?;
        runs_at(ctx, codes, name, code, scheduled.height)?;
    }
    let put_up_as_a_view = match &scheduled.change {
        Change::SetView(view) => states(codes, name, view.view)?.id,
        _ => None,
    };
    if let Some(id) = put_up_as_a_view {
        return Err(invalid(format!(
            "this code is a program, written as {id}, and SetView puts up a screen with no program behind it: schedule it as a Set of {id}, which brings its own screen"
        )));
    }
    let env = ctx.env();
    let by = actor(&env, name)?;
    if let Some(account) = by {
        by_account(ctx, scheduled, account)?;
    }
    let in_the_future = scheduled.height > env.height;
    if !in_the_future {
        return Err(invalid(format!(
            "a change lands at a later block than {}",
            env.height
        )));
    }
    let landing = scheduled.change.lands();
    if let Some(id) = landing.filter(|id| !::program::is_id(id)) {
        return Err(invalid(format!(
            "{id:?} is not a program id: a name or owner/name, each name 1..=64 of [a-z0-9_-]"
        )));
    }
    if let Some(id) = landing.filter(|id| ::program::abi::owned_by_the_kernel(id)) {
        return Err(invalid(format!(
            "{id} is under the kernel's owner {}/, whose names are the kernel's own namespaces",
            ::program::abi::KERNEL_OWNER
        )));
    }
    if let Some(id) = landing
        && renamed_away(ctx, id)?
    {
        return Err(retired(id));
    }
    let free = match landing {
        Some(id) => holder_of(ctx, id)?.is_none(),
        None => false,
    };
    let names_no_owner = landing.is_some_and(|id| !id.contains('/'));
    let a_new_id_without_its_owner = free && names_no_owner;
    if a_new_id_without_its_owner {
        let id = landing.unwrap_or_default();
        let code = scheduled.change.code();
        let own = code.and_then(|code| states(codes, id, code).ok()?.id);
        return Err(invalid(match own.filter(|own| own.contains('/')) {
            Some(own) => format!(
                "{id} is a new id, and a new id names its owner. This code was written as {own}, and the programs that call it ask for that id alone: put it up as {own}"
            ),
            None => {
                format!("{id} is a new id, and a new id names its owner: <owner>/{id}")
            }
        }));
    }
    if let Change::Publish { roles, .. } = &scheduled.change {
        declarable(roles)?;
    }
    let beside = found.waiting_but(&overrules);
    let before = found.roster_at(scheduled.height, &overrules);
    let mut after = before.clone();
    apply(&mut after, scheduled.change.clone());
    if let Some(id) = landing.filter(|id| !lists(&before, id)) {
        let renamed_from = match &scheduled.change {
            Change::Rename { from, .. } => Some(from.as_str()),
            _ => None,
        };
        let clash = slug_clash(ctx, id, renamed_from, &after)?;
        if let Some(other) = clash {
            return Err(already_exists(format!(
                "{id} writes as {:?} in a channel id, as {other} does: choose an id no other id writes the same",
                ::program::slug(id)
            )));
        }
    }
    let key = at_of(scheduled);
    let Roster {
        programs,
        views,
        hooks,
        ..
    } = before;
    let gone = by.is_none()
        && matches!(scheduled.change, Change::Remove(_) | Change::RemoveView(_))
        && !programs.contains_key(name)
        && !views.contains_key(name);
    let taken_already = !gone && beside.contains_key(&key);
    if taken_already {
        return Err(already_exists(format!(
            "{} already changes at {}",
            key.1, key.0
        )));
    }
    if let Change::Rename { to, .. } = &scheduled.change {
        let landing_on_it = beside
            .iter()
            .any(|(at, change)| at.1 == *to || change.lands() == Some(to.as_str()));
        if landing_on_it {
            return Err(taken(to));
        }
        if let Some(account) = by {
            held_by(ctx, to, account)?;
        }
    }
    let unhooks = matches!(scheduled.change, Change::Remove(_)) && hooks.contains(name);
    if by.is_some() && unhooks {
        return Err(unauthorized(format!(
            "{name} is a hook at {}: only the validators' vote removes it. {}",
            scheduled.height,
            by_a_vote(ctx)
        )));
    }
    Ok(Admitted {
        by,
        overrules,
        takes_nothing_out: gone,
    })
}

fn put(
    ctx: &ExecCtx,
    codes: &Codes,
    scheduled: Scheduled,
    admitted: Admitted,
) -> Result<(), Error> {
    let env = ctx.env();
    let by = admitted.by;
    let key = at_of(&scheduled);
    let mut overruled = Vec::new();
    for at in admitted.overrules {
        let change = unland(ctx, codes, &at, Why::Overruled)?;
        overruled.push((at, change));
    }
    if admitted.takes_nothing_out {
        return forget(ctx, overruled);
    }
    if !OWNERS.has(ctx, &key.1) {
        let claimed = match (holder_of(ctx, &key.1)?, by) {
            (Some(holder), _) => holder,
            (None, Some(account)) => {
                namespace_holder(ctx, &key.1)?.unwrap_or(Holder::Account(account))
            }
            (None, None) => Holder::Vote,
        };
        OWNERS.put(ctx, &key.1, &claimed);
    }
    if let Change::Rename { to, .. } = &scheduled.change {
        let holder = holder_of(ctx, &key.1)?.unwrap_or(Holder::Vote);
        OWNERS.put(ctx, to, &holder);
    }
    waits(ctx, &key, &scheduled.change, env.height)?;
    if let Some(code) = code_brought(&scheduled.change) {
        laid::declares(ctx, codes, &key.1, code);
    }
    match by {
        Some(account) => BY.put(ctx, &key, &account),
        None => BY.remove(ctx, &key),
    }
    let asked = Asked {
        height: env.height,
        time: env.time,
    };
    ASKED.put(ctx, &key, &asked);
    book_fold(ctx, key.0);
    let pending = Pending {
        height: key.0,
        change: scheduled.change,
        by,
    };
    announced::scheduled(ctx, &pending);
    forget(ctx, overruled)
}

fn waits(ctx: &ExecCtx, at: &At, change: &Change, since: u64) -> Result<(), Error> {
    SCHEDULE.put(ctx, at, change);
    turns::forget(ctx, at);
    held::waits(ctx, at, change)?;
    for name in touched(at, change) {
        TOUCHING.insert(ctx, &(name, at.0, at.1.clone()));
    }
    if let Some(code) = code_brought(change) {
        BRINGS.put(ctx, &(abi::encode(&code), at.clone()), &since);
        WAITING.insert(ctx, &(since, at.clone()));
    }
    Ok(())
}

// Takes a change out of the schedule. What it brought stays held until `forget`, so that whatever
// brings the same code next holds it first.
fn left(ctx: &ExecCtx, at: &At) -> Result<Option<Change>, Error> {
    let change = SCHEDULE.get(ctx, at)?;
    SCHEDULE.remove(ctx, at);
    turns::forget(ctx, at);
    for name in change.iter().flat_map(|change| touched(at, change)) {
        TOUCHING.remove(ctx, &(name, at.0, at.1.clone()));
    }
    if let Some(code) = change.as_ref().and_then(code_brought) {
        let row = (abi::encode(&code), at.clone());
        if let Some(since) = BRINGS.get(ctx, &row)? {
            BRINGS.remove(ctx, &row);
            WAITING.remove(ctx, &(since, at.clone()));
        }
    }
    Ok(change)
}

pub(crate) fn is_brought(ctx: &QueryCtx, code: &BlobId) -> Result<bool, Error> {
    let changes = BRINGS.prefix_of(&abi::encode(code)).limit(1);
    Ok(!BRINGS.scan(ctx, changes)?.is_empty())
}

fn forget(
    ctx: &ExecCtx,
    gone: impl IntoIterator<Item = (At, Option<Change>)>,
) -> Result<(), Error> {
    let mut brought = Vec::new();
    for (at, change) in gone {
        if !SCHEDULE.has(ctx, &at) {
            held::waits_no_more(ctx, &at);
        }
        let Some(code) = change.as_ref().and_then(code_brought) else {
            continue;
        };
        brought.push(code);
        if !is_brought(ctx, &code)? {
            let signed = PREPARED.scan(ctx, PREPARED.prefix_of(&abi::encode(&code)))?;
            signed.iter().for_each(|row| PREPARED.remove(ctx, row));
        }
    }
    laid::forget(ctx, brought)
}

// A kernel older than `Version::Told` does not say what it did with a change, so there a run booked
// at its height takes it in. No change waits on that run: where none is booked, the next op does it.
fn book_fold(ctx: &ExecCtx, height: u64) {
    if tells(ctx, height) {
        return;
    }
    let fold = scheduler_role::Op::Book {
        when: scheduler_role::When::Height(height),
        target: ctx.env().program.clone(),
        payload: abi::encode(&Op::Fold),
        told: None,
    };
    book(ctx, &fold);
}

// The scheduler's refusal undoes nothing: what is booked is upkeep that no change waits on.
pub(crate) fn book(ctx: &ExecCtx, booked: &scheduler_role::Op) {
    if let Ok(scheduler) = ctx.env().role(abi::role::SCHEDULER) {
        ctx.emit(scheduler.clone(), booked, Wanted::Wanted);
    }
}

pub(crate) fn tells(ctx: &QueryCtx, height: u64) -> bool {
    version_at(ctx, height).is_ok_and(|version| version >= Version::Told as u64)
}

// A change scheduled before these rows were kept begins to wait as they begin to be.
fn keep_waiting(ctx: &ExecCtx, height: u64) -> Result<(), Error> {
    if WAITING_KEPT.get(ctx)?.is_some() {
        return Ok(());
    }
    for (at, change) in SCHEDULE.all(ctx)? {
        waits(ctx, &at, &change, height)?;
    }
    WAITING_KEPT.put(ctx, &true);
    Ok(())
}

pub(crate) fn prepared(ctx: &ExecCtx, code: BlobId) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    if !validators_role::validates(ctx, &key)? {
        return Err(unauthorized(
            "only a current validator's node key signs that it prepared a code",
        ));
    }
    if !is_brought(ctx, &code)? {
        return Err(not_found(format!(
            "no change that waits brings {}",
            named(Some(code))
        )));
    }
    let signature = (abi::encode(&code), key);
    if PREPARED.has(ctx, &signature) {
        return Ok(());
    }
    let mut offered = BRINGS.prefix_of(&signature.0);
    offered.end = BRINGS.prefix_of(&(signature.0.clone(), taken_in(ctx)?)).end;
    let changes = BRINGS.scan(ctx, offered)?;
    let was_waiting = changes
        .iter()
        .any(|((_, at), _)| turns::TAKEN_UP.has(ctx, at));
    PREPARED.insert(ctx, &signature);
    if was_waiting {
        TURN.put(ctx, &true);
    }
    Ok(())
}

fn signed_by(ctx: &QueryCtx, code: &BlobId) -> Result<Vec<Vec<u8>>, Error> {
    let signed = PREPARED.scan(ctx, PREPARED.prefix_of(&abi::encode(code)))?;
    Ok(signed.into_iter().map(|(_, key)| key).collect())
}

pub(crate) fn signers(ctx: &QueryCtx, code: &BlobId) -> Result<Option<Vec<Vec<u8>>>, Error> {
    match is_brought(ctx, code)? {
        true => signed_by(ctx, code).map(Some),
        false => Ok(None),
    }
}

pub(crate) fn waiting(ctx: &QueryCtx, after: Option<Place>) -> Result<Vec<Waiting>, Error> {
    let mut rows = WAITING.prefix_of(&());
    if let Some((since, due, program)) = after {
        rows = rows.after(WAITING.key(&(since, (due, program))));
    }
    let rows = WAITING.scan(ctx, rows.limit(LISTED))?.into_iter();
    let waiting = rows.map(|(since, at)| {
        let code = scheduled_code(ctx, &at)?;
        let by = BY.get(ctx, &at)?;
        let place = (since, at.0, at.1);
        Ok(Waiting { place, code, by })
    });
    waiting.collect()
}

fn scheduled_code(ctx: &QueryCtx, at: &At) -> Result<BlobId, Error> {
    let change = SCHEDULE.get(ctx, at)?;
    let code = change.as_ref().and_then(code_brought);
    code.ok_or_else(|| {
        let row = SCHEDULE.key(at);
        corrupt(SCHEDULE.prefix(), &row, "a change that waits brings code")
    })
}

pub(crate) fn preparations(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<(u64, PageResponse<Preparation>), Error> {
    let seated = validators_role::validators(ctx)?;
    let needed = blob::contract::quorum(seated.len()) as u64;
    let rows = WAITING.range(ctx, page)?.try_map(|(_, at)| {
        let code = scheduled_code(ctx, &at)?;
        let signed = signed_by(ctx, &code)?.into_iter();
        Ok(Preparation {
            by: BY.get(ctx, &at)?,
            height: at.0,
            program: at.1,
            code,
            signed: signed.filter(|key| seated.contains(key)).collect(),
        })
    });
    Ok((needed, rows?))
}

fn code_under(roster: &Roster, name: &str) -> Option<BlobId> {
    let program = roster.programs.get(name).map(|entry| entry.code);
    program.or_else(|| roster.views.get(name).map(|view| view.view))
}

fn named(code: Option<BlobId>) -> String {
    code.map_or_else(
        || "nothing".into(),
        |code| format!("code {}", abi::hex(code.digest())),
    )
}

pub(crate) fn schedule_over(
    ctx: &ExecCtx,
    scheduled: Scheduled,
    expected: Option<BlobId>,
) -> Result<(), Error> {
    let at = place_over(ctx, scheduled, expected)?;
    ends_as_it_lands(ctx, &at)
}

fn place_over(ctx: &ExecCtx, scheduled: Scheduled, expected: Option<BlobId>) -> Result<At, Error> {
    match waits_already(ctx, &scheduled.change)? {
        Some(at) => Ok(at),
        None => schedule_unmoved(ctx, scheduled, expected),
    }
}

fn schedule_unmoved(
    ctx: &ExecCtx,
    scheduled: Scheduled,
    expected: Option<BlobId>,
) -> Result<At, Error> {
    let codes = Codes::of(ctx);
    let found = Found::now(ctx)?;
    let admitted = judged(ctx, &codes, &found, &scheduled, expected)?;
    let at = at_of(&scheduled);
    put(ctx, &codes, scheduled, admitted)?;
    Ok(at)
}

fn ends_as_it_lands(ctx: &ExecCtx, at: &At) -> Result<(), Error> {
    let ending = match SCHEDULE.has(ctx, at) {
        true => Ending::later(at, address_of(&ctx.env().program, &at.1)),
        false => Ending::Now,
    };
    Unhindered(ctx).ending(ending)
}

fn not_moved(
    ctx: &ExecCtx,
    scheduled: &Scheduled,
    [before, after]: [Option<BlobId>; 2],
    expected: Option<BlobId>,
) -> Result<(), Error> {
    let name = scheduled.change.program();
    let found = [
        (before, format!("just before block {}", scheduled.height)),
        (
            after,
            "once every change waiting for it has landed".to_owned(),
        ),
    ];
    let Some((code, when)) = found.into_iter().find(|(code, _)| *code != expected) else {
        return Ok(());
    };
    let by = match last_waiting(ctx, name)? {
        Some((at, _)) => who_scheduled(ctx, &at)?,
        None => "Landed says who changed it".to_owned(),
    };
    Err(wrong_state(format!(
        "{name} has {} {when}, not the expected {}: {by}. Read Names again",
        named(code),
        named(expected)
    )))
}

fn who_scheduled(ctx: &QueryCtx, at: &At) -> Result<String, Error> {
    let who = match BY.get(ctx, at)? {
        Some(account) => format!("account {account}"),
        None => "the validators' vote".to_owned(),
    };
    let since = match ASKED.get(ctx, at)? {
        Some(asked) => format!(" at block {}", asked.height),
        None => String::new(),
    };
    Ok(format!(
        "{who} scheduled a change to it{since}, for block {}",
        at.0
    ))
}

fn last_waiting(ctx: &ExecCtx, name: &str) -> Result<Option<(At, Change)>, Error> {
    let overruled = overrules(ctx, name)?;
    let mut waiting = touching(ctx, name)?;
    waiting.retain(|(at, _)| at.1 == name && !overruled.contains(at));
    Ok(waiting.into_iter().max_by_key(|(at, _)| at.0))
}

fn waits_already(ctx: &ExecCtx, change: &Change) -> Result<Option<At>, Error> {
    let name = change.program();
    let last = last_waiting(ctx, name)?.filter(|(_, waits)| waits == change);
    let same = last.map(|(at, _)| at);
    let Some(account) = actor(&ctx.env(), name)? else {
        return Ok(same);
    };
    let may_update = lets_update(ctx, account)? == Some(true);
    let must_hold_it = same.is_some() && !may_update;
    if must_hold_it {
        held_by(ctx, name, account)?;
    }
    Ok(same)
}

fn in_blocks(ctx: &QueryCtx, blocks: u64) -> Result<u64, Error> {
    let now = ctx.env().height;
    now.checked_add(blocks).ok_or_else(|| {
        invalid(format!(
            "in {blocks} blocks from {now} is past the last block"
        ))
    })
}

pub(crate) fn schedule_over_in(
    ctx: &ExecCtx,
    blocks: u64,
    change: Change,
    expected: Option<BlobId>,
) -> Result<(), Error> {
    let height = in_blocks(ctx, blocks)?;
    schedule_over(ctx, Scheduled { height, change }, expected)
}

pub(crate) fn schedule_after(
    ctx: &ExecCtx,
    scheduled: Scheduled,
    expected: Option<BlobId>,
    after: Vec<ProgramId>,
) -> Result<(), Error> {
    let step = Step {
        change: scheduled.change,
        expected,
        after,
    };
    not_after_itself(&step)?;
    let Step {
        change,
        expected,
        after,
    } = step;
    let height = scheduled.height;
    let at = place_over(ctx, Scheduled { height, change }, expected)?;
    turns::say(ctx, &at, after)?;
    ends_as_it_lands(ctx, &at)
}

fn not_after_itself(step: &Step) -> Result<(), Error> {
    let name = step.change.program();
    let lands_after_itself = step.after.iter().any(|program| program == name);
    if lands_after_itself {
        return Err(invalid(format!("{name} cannot land after itself")));
    }
    Ok(())
}

/// One change is made as an op of its own makes it, and refused as that is.
pub(crate) fn schedule(ctx: &ExecCtx, blocks: u64, changes: Vec<Step>) -> Result<(), Error> {
    let alone: Result<[Step; 1], Vec<Step>> = changes.try_into();
    let left_out = match alone {
        Ok([step]) => {
            schedule_alone(ctx, blocks, step)?;
            Vec::new()
        }
        Err(changes) => schedule_several(ctx, blocks, &changes)?,
    };
    ctx.set_return_data(abi::encode(&left_out));
    Ok(())
}

fn schedule_alone(ctx: &ExecCtx, blocks: u64, step: Step) -> Result<(), Error> {
    let height = in_blocks(ctx, blocks)?;
    if Found::now(ctx)?.is_made(&step, height) {
        return Unhindered(ctx).ending(Ending::Now);
    }
    let Step {
        change,
        expected,
        after,
    } = step;
    schedule_after(ctx, Scheduled { height, change }, expected, after)
}

/// The names of the changes it left out.
fn schedule_several(ctx: &ExecCtx, blocks: u64, changes: &[Step]) -> Result<Vec<ProgramId>, Error> {
    let judged = judge_each(ctx, blocks, changes)?;
    if judged.left_out.len() == changes.len() {
        return Err(none_goes_on(judged.left_out));
    }
    let Placed { waits, left_out } = place_each(ctx, judged)?;
    let failed = left_out
        .iter()
        .map(|(name, why)| (WorkWent::Failed, did_not_change(name, &why.message)));
    TOGETHER.ending_beside(&Unhindered(ctx), &waits, failed.collect(), None)?;
    Ok(left_out.into_keys().collect())
}

fn none_goes_on(left_out: BTreeMap<ProgramId, Error>) -> Error {
    let each = left_out.iter();
    let each: Vec<String> = each
        .map(|(name, why)| did_not_change(name, &why.message))
        .collect();
    let Some(first) = left_out.into_values().next() else {
        return invalid("no change to schedule");
    };
    Error::new(
        &first.code,
        format!("none of these changes can be made. {}", each.join("; ")),
    )
}

fn did_not_change(name: &str, why: &str) -> String {
    format!("{name} did not change: {why}")
}

pub(crate) fn schedule_together(
    ctx: &ExecCtx,
    blocks: u64,
    changes: Vec<Step>,
) -> Result<(), Error> {
    ctx.env().authority()?;
    let judged = judge_each(ctx, blocks, &changes)?;
    let Placed { left_out, .. } = place_each(ctx, judged)?;
    let left_out: Vec<ProgramId> = left_out.into_keys().collect();
    ctx.set_return_data(abi::encode(&left_out));
    Ok(())
}

/// The changes of one op: those that wait now, and those it left out, each with why.
struct Placed {
    waits: Vec<At>,
    left_out: BTreeMap<ProgramId, Error>,
}

/// The changes of one op, judged beside each other with nothing kept yet, so that an op of which none can
/// be made is refused before it writes.
struct Judged<'a> {
    codes: Codes<'a>,
    height: u64,
    changes: Vec<Step>,
    left_out: BTreeMap<ProgramId, Error>,
    made: Vec<(Scheduled, Admitted)>,
    needs: Vec<(At, Vec<ProgramId>)>,
}

fn judge_each<'a>(ctx: &'a ExecCtx, blocks: u64, changes: &[Step]) -> Result<Judged<'a>, Error> {
    let height = in_blocks(ctx, blocks)?;
    let mut named = BTreeSet::new();
    for step in changes {
        not_after_itself(step)?;
        let name = step.change.program();
        if !named.insert(name.to_owned()) {
            return Err(invalid(format!("{name} is changed twice in one op")));
        }
    }
    let codes = Codes::of(ctx);
    let found = Found::now(ctx)?;
    let changes: Vec<Step> = (changes.iter())
        .filter(|step| !found.is_made(step, height))
        .cloned()
        .collect();
    each_is_the_senders_to_make(ctx, height, &changes)?;
    let left_out = left_out_of(ctx, &codes, &found, height, &changes)?;
    let mut together = found.clone();
    let mut made = Vec::new();
    let mut needs = Vec::new();
    let stays_in = |step: &&Step| !left_out.contains_key(step.change.program());
    for step in changes.iter().filter(stays_in) {
        let change = step.change.clone();
        if let Some(at) = waits_already(ctx, &change)? {
            needs.push((at, step.after.clone()));
            continue;
        }
        let scheduled = Scheduled { height, change };
        let admitted = admit(ctx, &codes, &together, &scheduled, step.expected)?;
        together = together.and(&scheduled, &admitted);
        needs.push((at_of(&scheduled), step.after.clone()));
        made.push((scheduled, admitted));
    }
    let made_at: Vec<At> = made.iter().map(|(made, _)| at_of(made)).collect();
    holds_together(&codes, &found, &together.waiting, &made_at)?;
    Ok(Judged {
        codes,
        height,
        changes,
        left_out,
        made,
        needs,
    })
}

fn place_each(ctx: &ExecCtx, judged: Judged) -> Result<Placed, Error> {
    let Judged {
        codes,
        height,
        changes,
        left_out,
        made,
        needs,
    } = judged;
    for step in changes {
        if let Some(why) = left_out.get(step.change.program()) {
            leave_out(ctx, &codes, height, step.change.clone(), why)?;
        }
    }
    for (scheduled, admitted) in made {
        put(ctx, &codes, scheduled, admitted)?;
    }
    let mut waits = Vec::new();
    for (at, after) in needs {
        turns::say(ctx, &at, after)?;
        waits.extend(Some(at).filter(|at| SCHEDULE.has(ctx, at)));
    }
    Ok(Placed { waits, left_out })
}

/// What is left out is listed for everybody under its program's name, so one that is not the sender's to
/// make refuses the op whole.
fn each_is_the_senders_to_make(ctx: &ExecCtx, height: u64, changes: &[Step]) -> Result<(), Error> {
    for step in changes {
        let change = step.change.clone();
        if let Some(account) = actor(&ctx.env(), change.program())? {
            may_make(ctx, &Scheduled { height, change }, account)?;
        }
    }
    Ok(())
}

/// The changes of one op that it leaves out, each with why: one that cannot be made now, one that names a
/// change left out as what it needs, and one that could land neither alone nor beside the others.
///
/// They go one at a time, and the rest is judged again without it. So why is what stood in a change's way
/// with all the others beside it, or, where nothing did, the change whose going took what it needs.
fn left_out_of(
    ctx: &ExecCtx,
    codes: &Codes,
    found: &Found,
    height: u64,
    changes: &[Step],
) -> Result<BTreeMap<ProgramId, Error>, Error> {
    let mut left_out = BTreeMap::new();
    let mut refused = Vec::new();
    let mut made = Vec::new();
    for step in changes {
        let change = step.change.clone();
        let scheduled = Scheduled { height, change };
        let admitted = match waits_already(ctx, &step.change) {
            Ok(Some(_)) => continue,
            Ok(None) => admit(ctx, codes, found, &scheduled, step.expected),
            Err(why) => Err(why),
        };
        match admitted {
            Ok(admitted) => made.push((scheduled, admitted)),
            Err(why) => {
                refused.push((step.change.program().to_owned(), why));
                let code = step.change.code();
                if code.is_none_or(|code| held_code(ctx, code).is_ok()) {
                    made.push((scheduled, Admitted::AS_IF));
                }
            }
        }
    }
    let mut refused = refused.into_iter();
    let mut whys: BTreeMap<At, Error> = BTreeMap::new();
    let mut last_out: Option<ProgramId> = None;
    loop {
        leave_out_what_needs_one(changes, &mut left_out);
        made.retain(|(scheduled, _)| !left_out.contains_key(scheduled.change.program()));
        let beside = found.with_each(&made);
        let made_at: Vec<At> = made.iter().map(|(made, _)| at_of(made)).collect();
        let faults = brought(codes, found, &beside.waiting, &made_at)?.into_iter();
        let faults: Vec<Fault> = faults.filter(|fault| fault.beside_all).collect();
        for Fault { at, why, .. } in &faults {
            let went = last_out.as_deref().map(needs_one_left_out);
            whys.entry(at.clone())
                .or_insert_with(|| went.unwrap_or_else(|| why.clone()));
        }
        let next = match refused.next() {
            Some(next) => next,
            None => match brought_alone(codes, found, &made, &faults)? {
                Some((name, fault)) => (name, whys[fault].clone()),
                None => return Ok(left_out),
            },
        };
        last_out = Some(next.0.clone());
        left_out.extend([next]);
    }
}

/// The first of these faults that a change brings with none of the others beside it, and that change.
fn brought_alone<'f>(
    codes: &Codes,
    found: &Found,
    made: &[(Scheduled, Admitted)],
    faults: &'f [Fault],
) -> Result<Option<(ProgramId, &'f At)>, Error> {
    for Fault { at: fault, .. } in faults {
        let is_of_one = made.iter().any(|(one, _)| at_of(one) == *fault);
        for one in made {
            let at = at_of(&one.0);
            if is_of_one && at != *fault {
                continue;
            }
            let alone = found.with_each(std::slice::from_ref(one));
            let alone = brought(codes, found, &alone.waiting, std::slice::from_ref(&at))?;
            if alone.iter().any(|alone| alone.at == *fault) {
                return Ok(Some((at.1, fault)));
            }
        }
    }
    Ok(None)
}

fn leave_out_what_needs_one(changes: &[Step], left_out: &mut BTreeMap<ProgramId, Error>) {
    loop {
        let of_one_left_out = changes.iter().find_map(|step| {
            let name = step.change.program();
            let stands = !left_out.contains_key(name);
            let mut after = step.after.iter().filter(|_| stands);
            let needed = after.find(|needed| left_out.contains_key(*needed))?;
            Some((name.to_owned(), needed.clone()))
        });
        let Some((name, needed)) = of_one_left_out else {
            return;
        };
        left_out.insert(name, needs_one_left_out(&needed));
    }
}

fn needs_one_left_out(needed: &str) -> Error {
    wrong_state(format!(
        "it needs the change of {needed}, which was left out"
    ))
}

/// Lists a change that was never scheduled with why. Nothing is announced: a change of the same program
/// that waits for the same block has not ended.
fn leave_out(
    ctx: &ExecCtx,
    codes: &Codes,
    height: u64,
    change: Change,
    why: &Error,
) -> Result<(), Error> {
    let env = ctx.env();
    let program = change.program().to_owned();
    let now = Asked {
        height: env.height,
        time: env.time,
    };
    let row = Unlanded {
        height,
        ended: now,
        stays: code_under(&stored(ctx)?, &program),
        by: actor(&env, &program)?,
        asked: Some(now),
        source: (change.code())
            .map(|code| provenance(codes, &program, code))
            .transpose()?,
        program,
        change,
        why: Why::Refused(abi::Refusal::new(&why.code, &why.message)),
    };
    list_unlanded(ctx, &row)
}

fn keep_before(ctx: &ExecCtx, before: &Roster, after: &Roster, last: &Landed) -> Result<(), Error> {
    let program = &last.program;
    let [was, is] = [before, after].map(|roster| code_under(roster, program));
    let [had, has] = [before, after].map(|roster| roster.programs.get(program));
    let new_params = had.map(|entry| &entry.params) != has.map(|entry| &entry.params);
    let took_a_role = (after.roles.iter())
        .any(|(role, by)| by == program && before.roles.get(role) != Some(program));
    let ends_the_way_back = new_params || took_a_role;
    let same_code_goes_on = is.is_some() && was == is && !ends_the_way_back;
    if same_code_goes_on {
        return Ok(());
    }
    let kept = BEFORE.get(ctx, program)?;
    let back_to = was.filter(|_| is.is_some() && !ends_the_way_back);
    let Some(was) = back_to.filter(|was| held_code(ctx, *was).is_ok()) else {
        BEFORE.remove(ctx, program);
        return Ok(());
    };
    let taken_back = kept.filter(|kept| !kept.undone).map(|kept| kept.code);
    let before = Before {
        program: program.clone(),
        code: was,
        height: last.height,
        time: last.time,
        undone: taken_back == is,
    };
    BEFORE.put(ctx, program, &before);
    Ok(())
}

pub(crate) fn before(ctx: &QueryCtx, names: &[ProgramId]) -> Result<Vec<Option<Before>>, Error> {
    names.iter().map(|name| BEFORE.get(ctx, name)).collect()
}

pub(crate) fn needs(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Needs>, Error> {
    let rows = NEEDS.range(ctx, page)?;
    Ok(rows.map(|((height, program), after)| Needs {
        height,
        program,
        after: after.into_keys().collect(),
    }))
}

pub(crate) fn schedule_told(
    ctx: &ExecCtx,
    blocks: u64,
    change: Change,
    expected: Option<BlobId>,
    told: Vec<u8>,
) -> Result<(), Error> {
    let hears = ctx.env().sending_program()?;
    let height = in_blocks(ctx, blocks)?;
    let at = (height, change.program().to_owned());
    let scheduled = Scheduled { height, change };
    let placed = schedule_unmoved(ctx, scheduled, expected)?;
    ends_as_it_lands(ctx, &placed)?;
    if SCHEDULE.has(ctx, &at) {
        TOLD.put(ctx, &at, &(hears, told));
    }
    ctx.set_return_data(abi::encode(&height));
    Ok(())
}

/// The waiting changes of a name that whoever acts takes the place of by changing it.
pub(crate) fn overrules(ctx: &QueryCtx, name: &str) -> Result<Vec<At>, Error> {
    let by_an_account = actor(&ctx.env(), name)?.is_some();
    if by_an_account {
        return Ok(Vec::new());
    }
    let changes = touching(ctx, name)?.into_iter().map(|(at, _)| at);
    Ok(changes
        .filter(|at| at.1 == name)
        .filter(|at| BY.has(ctx, at))
        .collect())
}

fn touched(at: &At, change: &Change) -> BTreeSet<ProgramId> {
    let lands = change.lands().map(str::to_owned);
    lands.into_iter().chain([at.1.clone()]).collect()
}

pub(crate) fn touching(ctx: &QueryCtx, name: &str) -> Result<Vec<(At, Change)>, Error> {
    if INDEXED.get(ctx)?.is_none() {
        let changes = SCHEDULE.all(ctx)?.into_iter();
        return Ok(changes
            .filter(|(at, change)| touched(at, change).contains(name))
            .collect());
    }
    let mut changes = Vec::new();
    for (_, height, under) in TOUCHING.scan(ctx, TOUCHING.prefix_of(&name.to_owned()))? {
        let at = (height, under);
        if let Some(change) = SCHEDULE.get(ctx, &at)? {
            changes.push((at, change));
        }
    }
    Ok(changes)
}

fn named_now(ctx: &QueryCtx, id: &str) -> Result<ProgramId, Error> {
    if INDEXED.get(ctx)?.is_some() {
        return NAMES.now(ctx, id);
    }
    let renames = RENAMED.all(ctx)?.into_iter();
    Ok(
        renames.fold(id.to_owned(), |now, ((_, from), to)| match from == now {
            true => to,
            false => now,
        }),
    )
}

fn follow_name(ctx: &ExecCtx, from: &ProgramId, to: &ProgramId) -> Result<(), Error> {
    NAMES.follow(ctx, from, to)?;
    let stored = NAMES.stored(ctx, to)?;
    for name in [from, to] {
        CALLED.insert(ctx, &(stored.clone(), name.clone()));
    }
    Ok(())
}

pub(crate) fn landed_names(ctx: &QueryCtx, name: &ProgramId) -> Result<Vec<ProgramId>, Error> {
    if INDEXED.get(ctx)?.is_some() {
        let called = CALLED.scan(ctx, CALLED.prefix_of(&NAMES.stored(ctx, name)?))?;
        return Ok(called.into_iter().map(|(_, name)| name).collect());
    }
    let renames = RENAMED.all(ctx)?.into_iter();
    let touching = renames.filter(|((_, from), to)| [from, to].contains(&name));
    Ok(touching.flat_map(|((_, from), to)| [from, to]).collect())
}

fn names_of(ctx: &QueryCtx, untold: &Untold, runs_as: &ProgramId) -> Result<Vec<ProgramId>, Error> {
    let mut names = vec![runs_as.clone()];
    let mut read = 0;
    while let Some(name) = names.get(read).cloned() {
        read += 1;
        let changes = touching(ctx, &name)?.into_iter();
        let landed = changes.filter(|(at, _)| untold.landed(at));
        let renames = landed.filter_map(|(_, change)| match change {
            Change::Rename { from, to } => Some([from, to]),
            _ => None,
        });
        for other in renames.flatten().chain(landed_names(ctx, &name)?) {
            if !names.contains(&other) {
                names.push(other);
            }
        }
    }
    let mut called = Vec::with_capacity(names.len());
    for name in names {
        let is_the_same = name == *runs_as || !runs(ctx, &name, untold)?;
        if is_the_same {
            called.push(name);
        }
    }
    Ok(called)
}

fn runs(ctx: &QueryCtx, name: &ProgramId, untold: &Untold) -> Result<bool, Error> {
    let (program, view) = under(ctx, name, untold)?;
    Ok(program.is_some() | view.is_some())
}

fn index_names(ctx: &ExecCtx) -> Result<(), Error> {
    if INDEXED.get(ctx)?.is_some() {
        return Ok(());
    }
    for ((_, from), to) in RENAMED.all(ctx)? {
        follow_name(ctx, &from, &to)?;
    }
    for (at, change) in SCHEDULE.all(ctx)? {
        for name in touched(&at, &change) {
            TOUCHING.insert(ctx, &(name, at.0, at.1.clone()));
        }
    }
    INDEXED.put(ctx, &true);
    Ok(())
}

fn unland(ctx: &ExecCtx, codes: &Codes, at: &At, why: Why) -> Result<Option<Change>, Error> {
    let live = stored(ctx)?;
    unlanded(ctx, codes, at, &live, why.clone())?;
    let ends_another_next = turns::lost(ctx, at)?;
    let change = left(ctx, at)?;
    let waited = at.0 <= taken_in(ctx)?;
    if waited || ends_another_next {
        TURN.put(ctx, &true);
    }
    ended(ctx, codes, at, change.as_ref(), Some(why))?;
    Ok(change)
}

fn unlanded(ctx: &ExecCtx, codes: &Codes, at: &At, live: &Roster, why: Why) -> Result<(), Error> {
    let Some(change) = SCHEDULE.get(ctx, at)? else {
        return Ok(());
    };
    let env = ctx.env();
    let row = Unlanded {
        height: at.0,
        ended: Asked {
            height: env.height,
            time: env.time,
        },
        program: at.1.clone(),
        stays: code_under(live, &at.1),
        by: BY.get(ctx, at)?,
        asked: ASKED.get(ctx, at)?,
        source: (change.code())
            .map(|code| provenance(codes, &at.1, code))
            .transpose()?,
        change,
        why,
    };
    list_unlanded(ctx, &row)
}

fn list_unlanded(ctx: &ExecCtx, row: &Unlanded) -> Result<(), Error> {
    let n = UNLANDED_SO_FAR.get(ctx)?.unwrap_or(0);
    UNLANDED.put(ctx, &newest_first(n), row);
    UNLANDED_SO_FAR.put(ctx, &(n + 1));
    Ok(())
}

fn ended(
    ctx: &ExecCtx,
    codes: &Codes,
    at: &At,
    change: Option<&Change>,
    unlanded: Option<Why>,
) -> Result<(), Error> {
    let told = TOLD.get(ctx, at)?;
    let scheduled_by = BY.get(ctx, at)?;
    BY.remove(ctx, at);
    ASKED.remove(ctx, at);
    TOLD.remove(ctx, at);
    let ended = ChangeEnded {
        height: at.0,
        program: at.1.clone(),
        unlanded,
    };
    if let Some(change) = change {
        announced::ended(ctx, change, scheduled_by, &ended);
        let came = came_to(ctx, codes, at, change, &ended.unlanded);
        let awaits = Unhindered(ctx);
        awaits.end(at, came.clone())?;
        TOGETHER.over(&awaits, at, came)?;
    }
    let Some((hears, told)) = told else {
        return Ok(());
    };
    let Some(runs) = program_at(ctx, &Untold::now(ctx)?, hears)? else {
        return Ok(());
    };
    let payload = [told, abi::encode(&ended)].concat();
    run_apart(ctx, runs.program, payload);
    Ok(())
}

fn came_to(
    ctx: &QueryCtx,
    codes: &Codes,
    at: &At,
    change: &Change,
    unlanded: &Option<Why>,
) -> WorkEnd {
    let name = change.program();
    let height = ctx.env().height;
    let outcome = match unlanded {
        None => WorkEnd::done(match change {
            Change::Set(entry) | Change::Publish { entry, .. } => {
                let lands = format!("{name} runs the new code since block {height}");
                match asked_under_another(ctx, codes, at, entry) {
                    Ok(Some(id)) => format!(
                        "{lands}, but the code was written as {id}: the programs that call it ask for {id} and do not find it under {name}. Unless {name} is meant as a second copy, put the code up as {id}, asking whoever holds that name where you do not, and remove {name}"
                    ),
                    Ok(None) | Err(_) => lands,
                }
            }
            Change::SetView(_) => format!("{name} shows its new view since block {height}"),
            Change::Remove(_) | Change::RemoveView(_) => {
                format!("{name} is gone since block {height}")
            }
            Change::SetHook(_) => format!("{name} is a hook since block {height}"),
            Change::RemoveHook(_) => format!("{name} is no hook since block {height}"),
            Change::Rename { to, .. } => format!("{name} is {to} since block {height}"),
        }),
        Some(Why::Refused(refusal)) => WorkEnd::failed(did_not_change(name, &refusal.sentence)),
        Some(Why::Cancelled { .. }) => {
            WorkEnd::withdrawn(format!("the change of {name} was cancelled"))
        }
        Some(Why::Overruled) => WorkEnd::withdrawn(format!(
            "the change of {name} was overruled by the validators' vote"
        )),
    };
    let runs_as = change.lands().unwrap_or(name);
    outcome.at(address_of(&ctx.env().program, runs_as))
}

fn asked_under_another(
    ctx: &QueryCtx,
    codes: &Codes,
    at: &At,
    entry: &Entry,
) -> Result<Option<ProgramId>, Error> {
    let Some(id) = states(codes, &entry.program, entry.code)?.id else {
        return Ok(None);
    };
    let landed = LANDED.get(ctx, &(newest_first(at.0), at.1.clone()))?;
    let is_new = landed.is_some_and(|landed| landed.before.is_none());
    let found = program_at(ctx, &Untold::now(ctx)?, id.clone())?;
    let here = found.is_some_and(|found| found.program == entry.program);
    Ok((is_new && !here).then_some(id))
}

pub(crate) fn cancel(ctx: &ExecCtx, height: u64, program: ProgramId) -> Result<(), Error> {
    let by = actor(&ctx.env(), &program)?;
    let key = (height, program);
    if !SCHEDULE.has(ctx, &key) {
        if let Some(account) = by {
            held_by(ctx, &key.1, account)?;
        }
        return gone_already(ctx, &key);
    }
    if by.is_some() && !BY.has(ctx, &key) {
        return Err(unauthorized(format!(
            "the validators' vote changes {} at {height}: only the vote cancels it. {}",
            key.1,
            by_a_vote(ctx)
        )));
    }
    if let Some(account) = by {
        held_by(ctx, &key.1, account)?;
    }
    let codes = Codes::of(ctx);
    let found = Found::now(ctx)?;
    let wanted = found.waiting_but(std::slice::from_ref(&key));
    holds_together(&codes, &found, &wanted, &[])?;
    let cancelled = unland(ctx, &codes, &key, Why::Cancelled { by })?;
    forget(ctx, [(key, cancelled)])
}

const OFF: &str = "A program that runs is taken off the network by Schedule with a Remove";

fn gone_already(ctx: &QueryCtx, at: &At) -> Result<(), Error> {
    let (height, name) = at;
    if LANDED.has(ctx, &(newest_first(*height), name.clone())) {
        return Err(wrong_state(format!(
            "the change to {name} at {height} landed: nothing waits there to be cancelled. {OFF}"
        )));
    }
    let newest = UNLANDED.range(ctx, &PageRequest::default())?;
    let ended = newest.items.into_iter().map(|(_, ended)| ended);
    let taken_back = ended
        .filter(|ended| ended.height == *height && ended.program == *name)
        .any(|ended| !matches!(ended.why, Why::Refused(_)));
    match taken_back {
        true => Ok(()),
        false => Err(not_found(format!(
            "{name} does not change at {height}: Changes lists what waits. {OFF}"
        ))),
    }
}

pub(crate) fn fold(ctx: &ExecCtx, height: u64) -> Result<(), Error> {
    index_names(ctx)?;
    laid::what_runs(ctx)?;
    keep_waiting(ctx, height)?;
    let taken = taken_in(ctx)?;
    if taken >= height {
        return Ok(());
    }
    let due = Due::since(ctx, taken, height, |from| first_due(ctx, from))?;
    if let Some(last) = due.before_tellings {
        take_in(ctx, last, None)?;
    }
    FOLDED.put(ctx, &due.through(height));
    Ok(())
}

// Which changes a block lands and who may sign that a code is prepared both rest on what the
// validators' program answers. Beside one that knows no such question this code would write down as
// landed what the kernel had not come to, and no code would land again, that program's next neither.
fn landings_can_go_on(ctx: &ExecCtx) -> Result<(), Error> {
    version_at(ctx, ctx.env().height)?;
    validators_role::validators(ctx)?;
    Ok(())
}

pub(crate) fn upgraded(ctx: &ExecCtx, from: BlobId) -> Result<(), Error> {
    landings_can_go_on(ctx)?;
    let one_a_block = turns::lands_one_a_block(&Codes::of(ctx), &ctx.env().program, from)?;
    if tells(ctx, ctx.env().height) {
        CAME_IN.put(ctx, &one_a_block);
    }
    keys::upgraded(ctx)?;
    held::landed(ctx, &Roster::default(), &stored(ctx)?)?;
    for (at, change) in SCHEDULE.all(ctx)? {
        held::waits(ctx, &at, &change)?;
    }
    laid::anew(ctx)?;
    judged_anew(ctx)
}

// What waits was let in by the rules of the code that ran before. A change these rules refuse ends
// here, and one of this block is the kernel's to land already.
fn judged_anew(ctx: &ExecCtx) -> Result<(), Error> {
    let scheduled: Schedule = SCHEDULE.all(ctx)?.into_iter().collect();
    if scheduled.is_empty() {
        return Ok(());
    }
    let codes = Codes::of(ctx);
    let live = stored(ctx)?;
    let over = made_over(live.clone(), &scheduled);
    let refused = faults(&codes, live, &scheduled, &over)?;
    let still_to_come = |fault: &Fault| fault.at.0 > ctx.env().height;
    let mut gone = Vec::new();
    for Fault { at, why, .. } in refused.into_iter().filter(still_to_come) {
        let why = Why::Refused(::program::kernel::refusal_from(why));
        let change = unland(ctx, &codes, &at, why)?;
        gone.push((at, change));
    }
    forget(ctx, gone)
}

pub(crate) fn told(ctx: &ExecCtx, told: Ask) -> Result<(), Error> {
    ctx.env().kernel()?;
    let height = ctx.env().height;
    fold(ctx, height.saturating_sub(1))?;
    take_in(ctx, height, Some(&told))
}

// What a change that is due comes to. One that waits stays scheduled at its height, which is what
// says that it waits: every other change leaves the schedule as its height is taken in.
enum Fate {
    Lands,
    Waits,
    Ends(Why),
}

fn fate(
    before: &Roster,
    told: Option<&Ask>,
    waited: bool,
    name: &str,
    change: &Change,
) -> Result<Fate, Error> {
    let ends = |refusal: &abi::Refusal| Fate::Ends(Why::Refused(refusal.clone()));
    match told {
        None | Some(Ask::Refused(_)) if waited => Ok(Fate::Waits),
        None => Ok(Fate::Lands),
        Some(Ask::Refused(refusal)) => Ok(ends(refusal)),
        Some(Ask::Landed {
            refused,
            roles,
            waits,
        }) => {
            if let Some((_, refusal)) = refused.iter().find(|(refused, _)| refused == name) {
                return Ok(ends(refusal));
            }
            if waits.iter().any(|waits| waits == name) {
                return Ok(Fate::Waits);
            }
            let stayed = roles
                .iter()
                .find(|(role, _)| would_move(before, role, change));
            Ok(stayed.map_or(Fate::Lands, |(_, refusal)| ends(refusal)))
        }
        Some(other) => Err(::program::kernel_unasked(other)),
    }
}

// Changes in the order they act: height by height, and within one the renames first, as the kernel
// makes them.
fn in_order(changes: &Schedule) -> Vec<(&At, &Change)> {
    let mut order: Vec<(&At, &Change)> = changes.iter().collect();
    order.sort_by_key(|(at, change)| (at.0, !matches!(change, Change::Rename { .. })));
    order
}

// What each change that brings code is made over: the code every change before it leaves under its
// name, which is what whoever scheduled it expected there.
fn made_over(mut roster: Roster, changes: &Schedule) -> MadeOver {
    let mut over = MadeOver::new();
    for (at, change) in in_order(changes) {
        if change.code().is_some() {
            over.insert(at.clone(), code_under(&roster, &at.1));
        }
        apply(&mut roster, change.clone());
    }
    over
}

pub(crate) fn code_brought(change: &Change) -> Option<BlobId> {
    match change {
        Change::Set(entry) | Change::Publish { entry, .. } => Some(entry.code),
        _ => None,
    }
}

fn take_in(ctx: &ExecCtx, height: u64, told: Option<&Ask>) -> Result<(), Error> {
    let taken = taken_in(ctx)?;
    if taken >= height {
        return Ok(());
    }
    FOLDED.put(ctx, &height);
    let came_in = CAME_IN.get(ctx)?;
    if told.is_some() {
        TURN.remove(ctx);
        CAME_IN.remove(ctx);
    }
    let scheduled: Schedule = SCHEDULE.all(ctx)?.into_iter().collect();
    let mut changes = scheduled.clone();
    let mut to_come = changes.split_off(&(height + 1, ProgramId::new()));
    if changes.is_empty() {
        return Ok(());
    }
    let codes = Codes::of(ctx);
    let before = stored(ctx)?;
    let over = made_over(before.clone(), &scheduled);
    let needs = NeedsOf::at(ctx, &codes, &scheduled, height)?;
    let order = Order::of(&before.roles, &needs);
    let came_in = brought_this(ctx, came_in, &scheduled, height);
    let blocks = (height, taken);
    let (next, mut waits) = in_this_block(&codes, &before, &order, &over, blocks, came_in)?;
    let landed_for_certain =
        |at: &At| came_in.is_none_or(|came_in| order.turn_of(at) == order.turn_of(came_in.at));
    let mut lands = Schedule::new();
    let mut ends: BTreeMap<At, Why> = BTreeMap::new();
    for (at, change) in &next {
        match fate(&before, told, at.0 <= taken, &at.1, change)? {
            Fate::Lands if landed_for_certain(at) => {
                lands.insert(at.clone(), change.clone());
            }
            Fate::Lands | Fate::Waits => {
                waits.insert(at.clone(), change.clone());
            }
            Fate::Ends(why) => {
                ends.insert(at.clone(), why);
            }
        }
    }
    let landing = loop {
        let landing = as_landed(&before, &next, &lands);
        let mut left = to_come.clone();
        left.extend(landing.clone());
        left.extend(waits.clone());
        let mut to_land = waits.clone();
        to_land.extend(to_come.clone());
        let mut fallen = needs.needing_what_ended(&scheduled, &to_land, &ends);
        let more_may_fall = !ends.is_empty() && fallen.is_empty();
        if more_may_fall {
            fallen = faults(&codes, before.clone(), &left, &over)?;
            fallen.retain(|fault| came_in.is_none() || !landing.contains_key(&fault.at));
        }
        for Fault { at, why, .. } in &fallen {
            for changes in [&mut lands, &mut waits, &mut to_come] {
                changes.remove(at);
            }
            let why = ::program::kernel::refusal_from(why.clone());
            ends.insert(at.clone(), Why::Refused(why));
        }
        let unready = match waits.is_empty() || !fallen.is_empty() || came_in.is_some() {
            true => Vec::new(),
            false => faults(&codes, before.clone(), &landing, &over)?,
        };
        for Fault { at, .. } in &unready {
            waits.extend(lands.remove_entry(at));
        }
        if fallen.is_empty() && unready.is_empty() {
            break landing;
        }
    };
    let mut after = before.clone();
    let mut newest = BTreeMap::new();
    let mut stopped = Vec::new();
    for (at, change) in in_order(&landing) {
        match change {
            Change::Rename { to, .. } => {
                RENAMED.put(ctx, at, to);
                follow_name(ctx, &at.1, to)?;
            }
            Change::Remove(program) => stopped.push(program.clone()),
            _ => {}
        }
        let landed = landed(ctx, &codes, at, change, &after)?;
        LANDED.put(ctx, &(newest_first(at.0), at.1.clone()), &landed);
        ran::lands(ctx, &landed)?;
        ran::brings(ctx, &landed)?;
        newest.insert(landed.program.clone(), landed);
        apply(&mut after, change.clone());
    }
    write(ctx, &before, &after);
    held::landed(ctx, &before, &after)?;
    laid::landed(ctx, &codes, &before, &after)?;
    for last in newest.values() {
        keep_before(ctx, &before, &after, last)?;
    }
    for (at, why) in &ends {
        unlanded(ctx, &codes, at, &after, why.clone())?;
    }
    waits.extend(to_come);
    turns::met(ctx, &needs, &landing, &waits)?;
    let had_wait = next.keys().all(|at| order.had_wait(at));
    turns::taken_up(ctx, &next, &waits);
    let ended_as = landing.into_keys().map(|at| (at, None));
    let ended_as = ended_as.chain(ends.into_iter().map(|(at, why)| (at, Some(why))));
    let ended_as: BTreeMap<At, Option<Why>> = ended_as.collect();
    let mut gone = Vec::new();
    for (at, why) in ended_as {
        let change = left(ctx, &at)?;
        ended(ctx, &codes, &at, change.as_ref(), why)?;
        gone.push((at, change));
    }
    for program in stopped {
        tell_awaits(ctx, program);
    }
    let still_next = if gone.is_empty() {
        if had_wait {
            return Ok(());
        }
        order.in_turn(height, height).0
    } else {
        let needs = NeedsOf::at(ctx, &codes, &waits, height)?;
        Order::of(&after.roles, &needs).in_turn(height, height).0
    };
    let asked_for_again = came_in.is_some() && next.keys().any(|at| waits.contains_key(at));
    if asked_for_again || still_next.keys().any(|at| !next.contains_key(at)) {
        TURN.put(ctx, &true);
    }
    forget(ctx, gone)
}

fn tell_awaits(ctx: &ExecCtx, program: ProgramId) {
    if let Ok(awaits) = ctx.env().role(abi::role::AWAITS) {
        let stopped = awaits_role::Op::Stopped { program };
        ctx.emit(awaits.clone(), &stopped, Wanted::Wanted);
    }
}

fn would_move(before: &Roster, role: &str, change: &Change) -> bool {
    let filler = before.roles.get(role);
    match change {
        Change::Publish { entry, roles } => {
            let gives_it = roles.iter().any(|given| given == role);
            gives_it && filler != Some(&entry.program)
        }
        Change::Remove(program) => filler == Some(program),
        _ => false,
    }
}

// The changes that land, as they land. A role stays with the program that fills it when the change
// that was to give it to another did not land, whatever that program's own change gives up.
fn as_landed(before: &Roster, next: &Schedule, lands: &Schedule) -> Schedule {
    let given = |landing: bool| {
        let given = next
            .iter()
            .filter(move |(at, _)| lands.contains_key(*at) == landing);
        let given = given.filter_map(|(_, change)| match change {
            Change::Publish { roles, .. } => Some(roles),
            _ => None,
        });
        given.flatten().collect::<BTreeSet<&String>>()
    };
    let taken = given(true);
    let stay: Vec<&String> = given(false).difference(&taken).copied().collect();
    let mut renamed = lands.clone();
    renamed.retain(|_, change| matches!(change, Change::Rename { .. }));
    let filled = with(before.clone(), &renamed).roles;
    let mut landing = lands.clone();
    for change in landing.values_mut() {
        let Change::Publish { entry, roles } = change else {
            continue;
        };
        let still_filled = stay
            .iter()
            .filter(|role| filled.get(**role) == Some(&entry.program));
        roles.extend(still_filled.copied().cloned());
    }
    landing
}

fn landed(
    ctx: &ExecCtx,
    codes: &Codes,
    at: &At,
    change: &Change,
    before: &Roster,
) -> Result<Landed, Error> {
    let code = change.code();
    Ok(Landed {
        height: at.0,
        time: ctx.env().time,
        program: at.1.clone(),
        change: change.clone(),
        before: code_under(before, &at.1),
        by: BY.get(ctx, at)?,
        asked: ASKED.get(ctx, at)?,
        source: (code.map(|code| provenance(codes, &at.1, code))).transpose()?,
    })
}

pub(crate) fn landed_page(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Landed>, Error> {
    Ok(LANDED.range(ctx, page)?.map(|(_, landed)| landed))
}

pub(crate) fn unlanded_page(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Unlanded>, Error> {
    Ok(UNLANDED.range(ctx, page)?.map(|(_, unlanded)| unlanded))
}

fn write(ctx: &ExecCtx, before: &Roster, after: &Roster) {
    write_map(ctx, PROGRAMS, &before.programs, &after.programs);
    write_map(ctx, VIEWS, &before.views, &after.views);
    write_map(ctx, ROLES, &before.roles, &after.roles);
    before
        .hooks
        .difference(&after.hooks)
        .for_each(|hook| HOOKS.remove(ctx, hook));
    after
        .hooks
        .difference(&before.hooks)
        .for_each(|hook| HOOKS.insert(ctx, hook));
}

fn write_map<K, V>(ctx: &ExecCtx, table: Map<K, V>, before: &BTreeMap<K, V>, after: &BTreeMap<K, V>)
where
    K: KeyCodec + Ord,
    V: borsh::BorshSerialize + borsh::BorshDeserialize + PartialEq,
{
    before
        .keys()
        .filter(|key| !after.contains_key(*key))
        .for_each(|key| table.remove(ctx, key));
    after
        .iter()
        .filter(|(key, value)| before.get(*key) != Some(*value))
        .for_each(|(key, value)| table.put(ctx, key, value));
}

fn declarable(roles: &[String]) -> Result<(), Error> {
    let named = roles.iter().find(|role| !::program::is_id(role));
    if let Some(role) = named {
        return Err(invalid(format!(
            "{role:?} is not a role name: a name, or a namespace and a name (crosspond/release), each 1..=64 of [a-z0-9_-]"
        )));
    }
    let unique: BTreeSet<&String> = roles.iter().collect();
    if unique.len() != roles.len() {
        return Err(invalid("a change declares each role once"));
    }
    Ok(())
}

pub(crate) type Schedule = BTreeMap<At, Change>;
type MadeOver = BTreeMap<At, Option<BlobId>>;

// A waiting change that could not land where it waits, and why.
pub(crate) struct Fault {
    pub(crate) at: At,
    pub(crate) why: Error,
    /// Whether it was there with every other change of its block in, or came once one of them was out.
    pub(crate) beside_all: bool,
}

// What a height's changes together leave that no roster may hold, and how to tell the changes that
// brought it from the rest.
struct Broken {
    why: Error,
    by: Box<dyn Fn(&Change) -> bool>,
}

// Refuses the schedule `wanted` when a change in it could not land that would have landed as
// `found` stands: `made`, the changes being made, answer for themselves.
fn holds_together(
    codes: &Codes,
    found: &Found,
    wanted: &Schedule,
    made: &[At],
) -> Result<(), Error> {
    let first = brought(codes, found, wanted, made)?.into_iter().next();
    first.map_or(Ok(()), |fault| Err(fault.why))
}

// What keeps the schedule `wanted` from holding together: the changes of `made` that could not land,
// then those that waited already and would have landed without them.
fn brought(
    codes: &Codes,
    found: &Found,
    wanted: &Schedule,
    made: &[At],
) -> Result<Vec<Fault>, Error> {
    let Found { live, waiting } = found;
    let mut over = made_over(live.clone(), waiting);
    for made in made {
        over.remove(made);
    }
    let faulty = faults(codes, live.clone(), wanted, &over)?;
    let (mut own, mut others): (Vec<Fault>, Vec<Fault>) =
        (faulty.into_iter()).partition(|fault| made.contains(&fault.at));
    if others.is_empty() {
        return Ok(own);
    }
    let already = faults(codes, live.clone(), waiting, &over)?;
    others.retain(|fault| !already.iter().any(|known| known.at == fault.at));
    for Fault { at, why, .. } in &mut others {
        why.message = format!(
            "the change of {} waiting at {} could then not land: {}. Cancel that one first",
            at.1, at.0, why.message
        );
    }
    own.extend(others);
    Ok(own)
}

// Every change of `schedule` that could not land over `roster`, each left out of what the ones
// after it land over.
fn faults(
    codes: &Codes,
    mut roster: Roster,
    schedule: &Schedule,
    over: &MadeOver,
) -> Result<Vec<Fault>, Error> {
    let mut gone = BTreeSet::new();
    let mut found = Vec::new();
    let order = in_order(schedule);
    for due in order.chunk_by(|(one, _), (next, _)| one.0 == next.0) {
        let mut standing = due.to_vec();
        let mut beside_all: Option<BTreeMap<At, Error>> = None;
        let after = loop {
            let mut after = roster.clone();
            let mut stands = Vec::new();
            for (at, change) in standing {
                let why = nothing_to_act_on(&roster, &after, &gone, over, at, change);
                if let Some(why) = why {
                    found.push(Fault {
                        at: at.clone(),
                        why,
                        beside_all: beside_all.is_none(),
                    });
                    continue;
                }
                apply(&mut after, change.clone());
                stands.push((at, change));
            }
            let causes = broken(codes, &roster, &after)?;
            let beside_all = beside_all.get_or_insert_with(|| {
                let whys = stands.iter().filter_map(|(at, change)| {
                    let cause = causes.iter().find(|cause| (cause.by)(change))?;
                    Some(((*at).clone(), cause.why.clone()))
                });
                whys.collect()
            });
            let cause = (causes.into_iter())
                .find(|cause| stands.iter().any(|(_, change)| (cause.by)(change)));
            let Some(Broken { why, by }) = cause else {
                standing = stands;
                break after;
            };
            let (brought, rest): (Vec<_>, Vec<_>) =
                stands.into_iter().partition(|(_, change)| by(change));
            found.extend(brought.into_iter().map(|(at, _)| Fault {
                at: at.clone(),
                why: beside_all.get(at).unwrap_or(&why).clone(),
                beside_all: beside_all.contains_key(at),
            }));
            standing = rest;
        };
        let moved = standing.iter().filter_map(|(at, change)| match change {
            Change::Rename { .. } => Some(at.1.clone()),
            _ => None,
        });
        gone.extend(moved);
        roster = after;
    }
    Ok(found)
}

fn nothing_to_act_on(
    before: &Roster,
    so_far: &Roster,
    gone: &BTreeSet<ProgramId>,
    over: &MadeOver,
    at: &At,
    change: &Change,
) -> Option<Error> {
    let (height, name) = (at.0, at.1.as_str());
    if let Some(id) = change.lands().filter(|id| gone.contains(*id)) {
        return Some(retired(id));
    }
    let found = code_under(so_far, name);
    let made_over = *over.get(at).unwrap_or(&found);
    match change {
        Change::Rename { .. } if !lists(before, name) => Some(not_found(format!(
            "no program or view {name} is listed at {height}"
        ))),
        Change::Rename { to, .. } if lists(before, to) => Some(taken(to)),
        Change::Remove(_) | Change::SetHook(_) if !so_far.programs.contains_key(name) => {
            Some(runs_nowhere(name, height))
        }
        Change::RemoveView(_) if !so_far.views.contains_key(name) => {
            Some(not_found(format!("no view {name} is listed at {height}")))
        }
        Change::RemoveHook(_) if !so_far.hooks.contains(name) => {
            Some(not_found(format!("{name} is no hook at {height}")))
        }
        Change::Set(_) | Change::Publish { .. } | Change::SetView(_) if made_over != found => {
            Some(wrong_state(format!(
                "{name} has {} at {height}, not the {} this change was made over: schedule it again over what is there",
                named(found),
                named(made_over)
            )))
        }
        _ => None,
    }
}

fn taken(to: &str) -> Error {
    already_exists(format!(
        "{to} is listed or has a change waiting: a rename lands on an id nothing takes"
    ))
}

fn runs_nowhere(name: &str, height: u64) -> Error {
    not_found(format!("no program {name} runs at {height}"))
}

fn broken(codes: &Codes, before: &Roster, after: &Roster) -> Result<Vec<Broken>, Error> {
    let twice = after
        .views
        .keys()
        .filter(|name| after.programs.contains_key(*name));
    let mut found: Vec<Broken> = twice
        .map(|name| {
            let name = name.clone();
            Broken {
                why: already_exists(format!(
                    "{name} already names a program or a view: choose a different name or change the existing entry"
                )),
                by: Box::new(move |change| change.lands() == Some(name.as_str())),
            }
        })
        .collect();
    found.extend(unfilled(before, after));
    found.extend(misspoken(codes, before, after)?);
    found.extend(unanswered(codes, before, after)?);
    Ok(found)
}

fn fills(role: &str, before: &Roster, after: &Roster) -> Box<dyn Fn(&Change) -> bool> {
    let fillers: Vec<ProgramId> = [before, after]
        .into_iter()
        .filter_map(|roster| roster.roles.get(role).cloned())
        .collect();
    let role = role.to_owned();
    Box::new(move |change| {
        let declares = matches!(change, Change::Publish { roles, .. } if roles.contains(&role));
        let names_its_filler = fillers
            .iter()
            .any(|filler| filler == change.program() || change.lands() == Some(filler.as_str()));
        declares || names_its_filler
    })
}

fn misspoken(codes: &Codes, before: &Roster, after: &Roster) -> Result<Vec<Broken>, Error> {
    let mut found = Vec::new();
    let protocols = after
        .roles
        .iter()
        .filter(|(role, _)| ::program::crosspond::is_protocol_role(role));
    for (role, program) in protocols {
        let filled = before.roles.get(role);
        let was = filled.and_then(|filler| before.programs.get(filler));
        let is = after.programs.get(program);
        let same_code = is.map(|entry| entry.code) == was.map(|entry| entry.code);
        let Some(is) = is.filter(|_| !same_code) else {
            continue;
        };
        let spoke = match was {
            Some(was) if codes.can_tell(was.code, crosspond::SECTION)? => {
                spoken_by(codes, was, role)?
            }
            _ => Vec::new(),
        };
        let speaks = spoken_by(codes, is, role)?;
        let seated_anew = filled != Some(program);
        let why = match (speaks.starts_with(&spoke), speaks.is_empty() && seated_anew) {
            (false, _) => format!(
                "the change leaves {role} speaking {} versions that do not begin with the {} it speaks now: a protocol role's versions only grow, since another network may send any of them",
                speaks.len(),
                spoke.len()
            ),
            (true, true) => format!(
                "{program} implements none of {role}: its code names no version of that protocol, so it could answer none of its messages. A program takes a protocol role once it implements the protocol"
            ),
            (true, false) => continue,
        };
        found.push(Broken {
            why: invalid(why),
            by: fills(role, before, after),
        });
    }
    Ok(found)
}

// A program that asks a role by a trait which the program filling it speaks no version of. Looked for
// where the asker is new or the role is filled otherwise than it was, by another program or by other
// code of the same one, so a program goes back to code from before a trait while nobody asks it by
// that. An empty role is no fault: whoever asks it is told so.
fn unanswered(codes: &Codes, before: &Roster, after: &Roster) -> Result<Vec<Broken>, Error> {
    let filled_otherwise: BTreeSet<&String> = after
        .roles
        .keys()
        .filter(|role| filled_by_code(before, role) != filled_by_code(after, role))
        .collect();
    let mut found = Vec::new();
    for (asker, entry) in &after.programs {
        let ran = before.programs.get(asker).map(|ran| ran.code);
        let is_new = ran != Some(entry.code);
        let judged = is_new || !filled_otherwise.is_empty();
        if !judged || !codes.can_tell(entry.code, requires::SECTION)? {
            continue;
        }
        let section = codes.says(asker, entry.code, requires::SECTION)?;
        for asks in stated(section)?.asks {
            let role = asks.of;
            let Some(filler) = after.roles.get(&role) else {
                continue;
            };
            let Some(runs) = after.programs.get(filler) else {
                continue;
            };
            if !is_new && !filled_otherwise.contains(&role) {
                continue;
            }
            let speaks = spoken_by(codes, runs, &role)?;
            if asks.versions.iter().any(|version| speaks.contains(version)) {
                continue;
            }
            let why = invalid(match is_new {
                true => format!(
                    "{asker} asks {role} by a trait that {filler}, which fills it, speaks no version of: {filler} implements it first"
                ),
                false => format!(
                    "{asker} asks {role} by a trait that {filler} would then speak no version of: either {filler} implements it, or {asker} is changed with it or taken off first"
                ),
            });
            let asker = asker.clone();
            let by: Box<dyn Fn(&Change) -> bool> = match is_new {
                true => Box::new(move |change| {
                    *change.program() == asker || change.lands() == Some(asker.as_str())
                }),
                false => fills(&role, before, after),
            };
            found.push(Broken { why, by });
        }
    }
    Ok(found)
}

fn filled_by_code(roster: &Roster, role: &str) -> Option<BlobId> {
    let filler = roster.roles.get(role)?;
    roster.programs.get(filler).map(|entry| entry.code)
}

fn spoken_by(
    codes: &Codes,
    entry: &Entry,
    role: &str,
) -> Result<Vec<::program::crosspond::Version>, Error> {
    use ::program::crosspond::{SECTION, Spoken, versions_in};
    let Some(section) = codes.says(&entry.program, entry.code, SECTION)? else {
        return Ok(Vec::new());
    };
    let spoken: Spoken = abi::decode(&section).map_err(::program::kernel::error_from)?;
    Ok(versions_in(spoken, role))
}

pub(crate) fn version_at(ctx: &QueryCtx, height: u64) -> Result<u64, Error> {
    let active = validators_role::in_force(ctx, height)?;
    Ok(active.map_or(abi::began::FIRST, |active| active.version))
}

fn runs_at(
    ctx: &QueryCtx,
    codes: &Codes,
    program: &str,
    code: BlobId,
    height: u64,
) -> Result<(), Error> {
    use ::program::since::SECTION;
    let Some(section) = codes.says(program, code, SECTION)? else {
        return Ok(());
    };
    let needed: u64 = abi::decode(&section).map_err(::program::kernel::error_from)?;
    let running = version_at(ctx, height)?;
    if running < needed {
        return Err(wrong_state(format!(
            "this code needs protocol {needed}, and block {height} runs protocol {running}: the validators vote protocol {needed} first"
        )));
    }
    Ok(())
}

fn unfilled(before: &Roster, after: &Roster) -> Vec<Broken> {
    let unfilled = table(&after.roles).unfilled().map(|role| Broken {
        why: invalid(format!(
            "the change leaves the {role} role, which the kernel calls, unfilled: assign a running program to that role"
        )),
        by: fills(role, before, after),
    });
    let unlisted = after
        .roles
        .iter()
        .filter(|(_, program)| !after.programs.contains_key(*program))
        .map(|(role, program)| Broken {
            why: invalid(format!(
                "the {role} role names {program}, which no entry runs: publish that program or choose a running program for the role"
            )),
            by: fills(role, before, after),
        });
    unfilled.into_iter().chain(unlisted).collect()
}

fn table(roles: &BTreeMap<String, ProgramId>) -> Roles {
    roles
        .iter()
        .map(|(role, program)| (role.clone(), program.clone()))
        .collect()
}

pub(crate) fn roles_at(ctx: &QueryCtx, height: u64) -> Result<Roles, Error> {
    Listed::at(ctx, height)?.roles(ctx)
}

pub(crate) fn offices(ctx: &QueryCtx) -> Result<Roles, Error> {
    let mut filled = filled(ctx)?;
    filled.retain(|filled| filled.office);
    Ok(every_role(filled))
}

/// Every role as it is filled. One whose program's code can't be read stays an office.
pub(crate) fn filled(ctx: &QueryCtx) -> Result<Vec<Filled>, Error> {
    let (_, listed) = Listed::now(ctx)?;
    let runs = listed.programs(ctx)?.into_iter();
    let runs: BTreeMap<ProgramId, Entry> =
        runs.map(|entry| (entry.program.clone(), entry)).collect();
    let codes = Codes::of(ctx);
    let filled = listed.roles(ctx)?;
    let filled = filled.iter().map(|(role, program)| {
        let is_spoken = || {
            let spoken = (runs.get(program)).map(|entry| spoken_by(&codes, entry, role));
            matches!(spoken, Some(Ok(versions)) if !versions.is_empty())
        };
        Filled {
            role: role.to_owned(),
            program: program.clone(),
            office: is_office(role, is_spoken),
        }
    });
    Ok(filled.collect())
}

pub(crate) fn scheduled_page(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Pending>, Error> {
    let PageResponse {
        height,
        items,
        next,
    } = to_land(ctx, page)?;
    let items = items.into_iter().map(|row| pending(ctx, row));
    Ok(PageResponse {
        height,
        items: items.collect::<Result<_, _>>()?,
        next,
    })
}

pub(crate) fn pending(ctx: &QueryCtx, (at, change): (At, Change)) -> Result<Pending, Error> {
    Ok(Pending {
        height: at.0,
        by: BY.get(ctx, &at)?,
        change,
    })
}

pub(crate) fn to_land(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<(At, Change)>, Error> {
    let table = SCHEDULE.key(&());
    let listing = page.listing(ctx, table.clone())?;
    let untold = Untold::now(ctx)?;
    let left_out = untold.turn.as_ref().map_or(0, |turn| turn.len() as u64);
    let ahead = listing.limit().saturating_add(1 + left_out);
    let rows = SCHEDULE.scan(ctx, listing.scan(&table).limit(ahead))?;
    let to_come = rows.into_iter().filter(|(at, _)| !untold.landed(at));
    Ok(PageResponse {
        height: untold.height(),
        ..listing.reply(to_come.map(|row| (SCHEDULE.key(&row.0), row)))
    })
}

pub(crate) fn taken_in(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(FOLDED.get(ctx)?.unwrap_or(0))
}

fn scheduled_by(ctx: &QueryCtx, height: u64) -> Result<Schedule, Error> {
    let due = SCHEDULE.scan(ctx, SCHEDULE.below(&(height + 1)))?;
    Ok(due.into_iter().collect())
}

/// What counts as landed before the kernel says what landed.
pub(crate) struct Untold {
    heights: RangeInclusive<u64>,
    turn: Option<Schedule>,
}

impl Untold {
    pub(crate) fn now(ctx: &QueryCtx) -> Result<Untold, Error> {
        Self::at(ctx, None)
    }

    pub(crate) fn height(&self) -> u64 {
        *self.heights.end()
    }

    pub(crate) fn at(ctx: &QueryCtx, at: Option<u64>) -> Result<Untold, Error> {
        let height = at.unwrap_or(ctx.env().height);
        let is_to_come = height > ctx.env().height;
        if is_to_come {
            return Ok(Untold {
                heights: 0..=height,
                turn: None,
            });
        }
        let taken = taken_in(ctx)?;
        let first = taken.saturating_add(1);
        let due = Due::since(ctx, taken, height, |from| first_due(ctx, from))?;
        let client = !ctx.in_op() && matches!(ctx.env().origin, Origin::Signed(_));
        let through = match at {
            None if client => due.through(height),
            _ => height,
        };
        let some_are_due = due.before_tellings.is_some() || due.needs_word(through).is_some();
        let turn = if some_are_due {
            turn(ctx, height, |mut turn| {
                turn.next
                    .retain(|at, _| at.0 == height || Some(at.0) <= due.before_tellings);
                turn.next
            })?
        } else {
            None
        };
        Ok(Untold {
            heights: first..=through,
            turn,
        })
    }

    fn landed(&self, at: &At) -> bool {
        let has_its_turn = |turn: &Schedule| turn.contains_key(at);
        self.heights.contains(&at.0) && self.turn.as_ref().is_none_or(has_its_turn)
    }
}

fn first_due(ctx: &QueryCtx, from: u64) -> Result<Option<u64>, Error> {
    let mut first = SCHEDULE.prefix_of(&()).limit(1);
    first.start = SCHEDULE.key(&from);
    let rows = SCHEDULE.scan(ctx, first)?;
    Ok(rows.into_iter().next().map(|((due, _), _)| due))
}

/// The last block due without a telling and the first due after it.
struct Due {
    before_tellings: Option<u64>,
    next: Option<u64>,
}

impl Due {
    fn since(
        ctx: &QueryCtx,
        taken: u64,
        height: u64,
        first_from: impl Fn(u64) -> Result<Option<u64>, Error>,
    ) -> Result<Self, Error> {
        let mut before_tellings = None;
        let mut from = taken;
        let mut next = None;
        while from < height {
            next = first_from(from + 1)?;
            let Some(block) = next.filter(|block| *block <= height) else {
                break;
            };
            if version_at(ctx, block)? >= Version::Told as u64 {
                break;
            }
            before_tellings = next.take();
            from = block;
        }
        Ok(Self {
            before_tellings,
            next,
        })
    }

    fn through(&self, height: u64) -> u64 {
        self.needs_word(height).map_or(height, |block| block - 1)
    }

    fn needs_word(&self, height: u64) -> Option<u64> {
        self.next.filter(|block| *block <= height)
    }
}

fn due(ctx: &QueryCtx, at: Option<u64>) -> Result<(u64, Schedule), Error> {
    let height = at.unwrap_or(ctx.env().height);
    let mut due = scheduled_by(ctx, height)?;
    if due.is_empty() {
        return Ok((height, due));
    }
    let untold = Untold::at(ctx, at)?;
    due.retain(|at, _| untold.landed(at));
    Ok((untold.height(), due))
}

pub(crate) fn lands(ctx: &QueryCtx, height: u64) -> Result<Option<u64>, Error> {
    if TURN.get(ctx)?.is_some() {
        return Ok(Some(height));
    }
    let taken = taken_in(ctx)?;
    let now = ctx.env().height == height && taken < height;
    if !now {
        return first_due(ctx, height);
    }
    let due = Due::since(ctx, taken, height, |from| first_due(ctx, from))?;
    let comes_due = due.before_tellings == Some(height) || due.needs_word(height).is_some();
    if comes_due {
        return Ok(Some(height));
    }
    Ok(due.next)
}

pub(crate) fn at(ctx: &QueryCtx, height: u64) -> Result<Vec<Entry>, Error> {
    Listed::at(ctx, height)?.programs(ctx)
}

pub(crate) fn sources(ctx: &QueryCtx, listed: Listed) -> Result<Vec<Built>, Error> {
    let codes = Codes::of(ctx);
    let built = listed.programs(ctx)?.into_iter().map(|entry| {
        Ok(Built {
            source: provenance(&codes, &entry.program, entry.code)?,
            program: entry.program,
            code: entry.code,
        })
    });
    built.collect()
}

pub(crate) fn provenance(codes: &Codes, program: &str, code: BlobId) -> Result<Provenance, Error> {
    let section = codes.section(program, code, ::program::source::SECTION)?;
    Ok(Provenance::from(section))
}

pub(crate) fn sections(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Sectioned>, Error> {
    let (height, listed) = Listed::now(ctx)?;
    let listing = page.listing(ctx, b"sections".to_vec())?;
    let entries = listing.reply(
        listed
            .programs(ctx)?
            .into_iter()
            .map(|entry| (entry.program.as_bytes().to_vec(), entry)),
    );
    let codes = Codes::of(ctx);
    let items = entries
        .items
        .into_iter()
        .map(|entry| {
            Ok(Sectioned {
                layout: codes.layout(&entry.program, entry.code)?,
                program: entry.program,
                code: entry.code,
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(PageResponse {
        height,
        items,
        next: entries.next,
    })
}

pub(crate) fn written(ctx: &QueryCtx, code: BlobId) -> Result<Written, Error> {
    let section = ::program::section::read(ctx, code, requires::SECTION)?;
    Ok(as_written(stated(section)?))
}

/// What a code of a change or of a program that runs states, as [`written`] reads it of any.
pub(crate) fn states(codes: &Codes, program: &str, code: BlobId) -> Result<Written, Error> {
    let section = codes.says(program, code, requires::SECTION)?;
    Ok(as_written(stated(section)?))
}

fn stated(section: Option<Vec<u8>>) -> Result<Stated, Error> {
    section.map_or_else(|| Ok(Stated::default()), |section| requires::read(&section))
}

fn as_written(stated: Stated) -> Written {
    Written {
        id: stated.id,
        programs: stated.programs,
        roles: stated.roles,
    }
}

pub(crate) fn carried(
    ctx: &QueryCtx,
    section: &str,
    page: &PageRequest,
) -> Result<PageResponse<Carried>, Error> {
    let codes = Codes::of(ctx);
    running(ctx, page)?.try_map(|running| {
        Ok(Carried {
            section: codes.section(&running.program, running.code, section)?,
            program: running.program,
        })
    })
}

pub(crate) fn views_at(ctx: &QueryCtx, height: u64) -> Result<Vec<View>, Error> {
    Listed::at(ctx, height)?.views(ctx)
}

pub(crate) fn hooks_at(ctx: &QueryCtx, height: u64) -> Result<Vec<ProgramId>, Error> {
    Listed::at(ctx, height)?.hooks(ctx)
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Roster {
    pub(crate) programs: BTreeMap<ProgramId, Entry>,
    pub(crate) views: BTreeMap<ProgramId, View>,
    pub(crate) hooks: BTreeSet<ProgramId>,
    pub(crate) roles: BTreeMap<String, ProgramId>,
}

fn stored(ctx: &QueryCtx) -> Result<Roster, Error> {
    Ok(Roster {
        programs: PROGRAMS.all(ctx)?.into_iter().collect(),
        views: VIEWS.all(ctx)?.into_iter().collect(),
        hooks: HOOKS.all(ctx)?.into_iter().collect(),
        roles: ROLES.all(ctx)?.into_iter().collect(),
    })
}

fn apply(roster: &mut Roster, change: Change) {
    match change {
        Change::Set(entry) => {
            roster.programs.insert(entry.program.clone(), entry);
        }
        Change::Publish { entry, roles } => {
            let program = entry.program.clone();
            roster.roles.retain(|_, filled| *filled != program);
            for role in roles {
                roster.roles.insert(role, program.clone());
            }
            roster.programs.insert(program, entry);
        }
        Change::Remove(program) => {
            roster.programs.remove(&program);
            roster.hooks.remove(&program);
            roster.roles.retain(|_, filled| *filled != program);
        }
        Change::SetView(view) => {
            roster.views.insert(view.name.clone(), view);
        }
        Change::RemoveView(name) => {
            roster.views.remove(&name);
        }
        Change::SetHook(program) => {
            if roster.programs.contains_key(&program) {
                roster.hooks.insert(program);
            }
        }
        Change::RemoveHook(program) => {
            roster.hooks.remove(&program);
        }
        Change::Rename { from, to } => {
            if let Some(mut entry) = roster.programs.remove(&from) {
                entry.program = to.clone();
                roster.programs.entry(to.clone()).or_insert(entry);
            }
            if let Some(mut view) = roster.views.remove(&from) {
                view.name = to.clone();
                roster.views.entry(to.clone()).or_insert(view);
            }
            if roster.hooks.remove(&from) {
                roster.hooks.insert(to.clone());
            }
            let bound = roster.roles.values_mut();
            for filled in bound.filter(|filled| **filled == from) {
                *filled = to.clone();
            }
        }
    }
}

fn with(mut roster: Roster, changes: &Schedule) -> Roster {
    for (_, change) in in_order(changes) {
        apply(&mut roster, change.clone());
    }
    roster
}

pub(crate) fn roster(ctx: &QueryCtx, height: u64) -> Result<Roster, Error> {
    let (_, changes) = due(ctx, Some(height))?;
    Ok(with(stored(ctx)?, &changes))
}

fn roster_of(ctx: &QueryCtx, name: &str, untold: &Untold) -> Result<Roster, Error> {
    let mut names = vec![name.to_owned()];
    let mut due = Schedule::new();
    let mut read = 0;
    while let Some(name) = names.get(read).cloned() {
        read += 1;
        for (at, change) in touching(ctx, &name)? {
            if !untold.landed(&at) {
                continue;
            }
            let renamed = match &change {
                Change::Rename { from, .. } => Some(from.clone()),
                _ => None,
            };
            let unread = renamed.filter(|from| !names.contains(from));
            names.extend(unread);
            due.insert(at, change);
        }
    }
    let mut roster = Roster {
        programs: BTreeMap::new(),
        views: BTreeMap::new(),
        hooks: BTreeSet::new(),
        roles: BTreeMap::new(),
    };
    for name in names {
        if let Some(entry) = PROGRAMS.get(ctx, &name)? {
            roster.programs.insert(name.clone(), entry);
        }
        if let Some(view) = VIEWS.get(ctx, &name)? {
            roster.views.insert(name, view);
        }
    }
    Ok(with(roster, &due))
}

struct Turn<'a> {
    before: Roster,
    next: Schedule,
    order: Order<'a>,
}

/// The change that brought the code that runs here, where the kernel has not told yet what landed with it.
fn brought_this<'a>(
    ctx: &QueryCtx,
    came_in: Option<bool>,
    waiting: &'a Schedule,
    height: u64,
) -> Option<CameIn<'a>> {
    let one_a_block = came_in?;
    let mut due = waiting.iter().filter(|(at, _)| at.0 <= height);
    let (at, _) =
        due.find(|(at, change)| at.1 == ctx.env().program && code_brought(change).is_some())?;
    Some(CameIn { at, one_a_block })
}

// The changes that the kernel takes in at a height, over what runs, and those that come behind. Where one
// of them brought the code that runs here, the code before asked for them: that one came in, whatever the
// rules here say of it, and beside it are those that these rules would have asked for with it.
fn in_this_block(
    codes: &Codes,
    before: &Roster,
    order: &Order<'_>,
    over: &MadeOver,
    (height, taken): (u64, u64),
    came_in: Option<CameIn<'_>>,
) -> Result<(Schedule, Schedule), Error> {
    let (mut next, mut behind) = order.in_turn(height, taken);
    if let Some(came_in) = came_in {
        next.extend(order.its_turn(came_in.at, &mut behind));
        if !came_in.one_a_block {
            return Ok((next, behind));
        }
    }
    let cannot_stand = |changes: &Schedule| {
        let faults = faults(codes, before.clone(), changes, over)?;
        Ok(faults.into_iter().map(|fault| fault.at).collect())
    };
    for at in order.later(&next, came_in.map(|came_in| came_in.at), cannot_stand)? {
        behind.extend(next.remove_entry(&at));
    }
    Ok((next, behind))
}

fn turn<T>(
    ctx: &QueryCtx,
    height: u64,
    read: impl FnOnce(Turn<'_>) -> T,
) -> Result<Option<T>, Error> {
    let mut waiting: Schedule = SCHEDULE.all(ctx)?.into_iter().collect();
    if waiting.keys().next().is_none_or(|at| at.0 > height) {
        return Ok(None);
    }
    let before = stored(ctx)?;
    let taken = taken_in(ctx)?;
    let due = Due::since(ctx, taken, height.saturating_sub(1), |from| {
        let mut later = waiting.range((from, ProgramId::new())..);
        Ok(later.next().map(|(at, _)| at.0))
    })?;
    let mut earlier = Schedule::new();
    if let Some(last) = due.before_tellings {
        let later = waiting.split_off(&(last + 1, ProgramId::new()));
        earlier = std::mem::replace(&mut waiting, later);
    }
    let folded = due.before_tellings.map(|_| with(before.clone(), &earlier));
    let runs = folded.as_ref().unwrap_or(&before);
    let codes = Codes::of(ctx);
    let over = made_over(runs.clone(), &waiting);
    let needs = NeedsOf::at(ctx, &codes, &waiting, height)?;
    let order = Order::of(&runs.roles, &needs);
    let blocks = (height, taken);
    let came_in = brought_this(ctx, CAME_IN.get(ctx)?, &waiting, height);
    let (mut next, _) = in_this_block(&codes, runs, &order, &over, blocks, came_in)?;
    next.extend(earlier);
    Ok(Some(read(Turn {
        before,
        next,
        order,
    })))
}

/// The programs whose changes the kernel lands as one at a height, each of them in the roster of
/// that height. Of block 0 it asks only whether this code knows the question.
pub(crate) fn as_one(ctx: &QueryCtx, height: u64) -> Result<Vec<Vec<ProgramId>>, Error> {
    let only_asks_whether_it_is_known = height == 0;
    if only_asks_whether_it_is_known {
        return Ok(Vec::new());
    }
    let sets = turn(ctx, height, |turn| {
        let listed = with(turn.before, &turn.next).programs;
        let sets = turn.order.as_one(&turn.next).into_iter().map(|set| {
            let set = set.into_iter();
            set.filter(|program| listed.contains_key(program)).collect()
        });
        sets.filter(|set: &Vec<ProgramId>| set.len() > 1).collect()
    })?;
    Ok(sets.unwrap_or_default())
}

/// The roster at a height: the stored rows as they stand, or with the changes due by then applied.
pub(crate) enum Listed {
    /// Nothing is due by the height, so each answer reads the rows it names.
    Stored,
    /// Changes are due by the height: the roster with them applied, and the renames among them.
    Applied {
        roster: Roster,
        renamed: Vec<(ProgramId, ProgramId)>,
    },
}

impl Listed {
    pub(crate) fn now(ctx: &QueryCtx) -> Result<(u64, Listed), Error> {
        let (height, changes) = due(ctx, None)?;
        Ok((height, Listed::with(ctx, changes)?))
    }

    pub(crate) fn at(ctx: &QueryCtx, height: u64) -> Result<Listed, Error> {
        let (_, changes) = due(ctx, Some(height))?;
        Listed::with(ctx, changes)
    }

    /// The roster the kernel is to bring about by a height: what waits is in it, and what comes
    /// behind that is not yet.
    pub(crate) fn wanted(ctx: &QueryCtx, height: u64) -> Result<Listed, Error> {
        let listed = turn(ctx, height, |turn| Listed::applied(turn.before, &turn.next))?;
        Ok(listed.unwrap_or(Listed::Stored))
    }

    fn with(ctx: &QueryCtx, due: Schedule) -> Result<Listed, Error> {
        if due.is_empty() {
            return Ok(Listed::Stored);
        }
        Ok(Listed::applied(stored(ctx)?, &due))
    }

    fn applied(before: Roster, changes: &Schedule) -> Listed {
        let renamed = changes
            .iter()
            .filter_map(|(at, change)| match change {
                Change::Rename { to, .. } => Some((at.1.clone(), to.clone())),
                _ => None,
            })
            .collect();
        Listed::Applied {
            roster: with(before, changes),
            renamed,
        }
    }

    pub(crate) fn programs(&self, ctx: &QueryCtx) -> Result<Vec<Entry>, Error> {
        match self {
            Listed::Stored => Ok(in_id_order(PROGRAMS.all(ctx)?)),
            Listed::Applied { roster, .. } => Ok(roster.programs.values().cloned().collect()),
        }
    }

    pub(crate) fn views(&self, ctx: &QueryCtx) -> Result<Vec<View>, Error> {
        match self {
            Listed::Stored => Ok(in_id_order(VIEWS.all(ctx)?)),
            Listed::Applied { roster, .. } => Ok(roster.views.values().cloned().collect()),
        }
    }

    pub(crate) fn hooks(&self, ctx: &QueryCtx) -> Result<Vec<ProgramId>, Error> {
        match self {
            Listed::Stored => {
                let hooks: BTreeSet<ProgramId> = HOOKS.all(ctx)?.into_iter().collect();
                Ok(hooks.into_iter().collect())
            }
            Listed::Applied { roster, .. } => Ok(roster.hooks.iter().cloned().collect()),
        }
    }

    pub(crate) fn roles(&self, ctx: &QueryCtx) -> Result<Roles, Error> {
        match self {
            Listed::Stored => Ok(table(&ROLES.all(ctx)?.into_iter().collect())),
            Listed::Applied { roster, .. } => Ok(table(&roster.roles)),
        }
    }

    fn lists(&self, ctx: &QueryCtx, id: &ProgramId) -> bool {
        match self {
            Listed::Stored => {
                let runs = PROGRAMS.has(ctx, id);
                runs || VIEWS.has(ctx, id)
            }
            Listed::Applied { roster, .. } => lists(roster, id),
        }
    }

    pub(crate) fn renames(
        &self,
        ctx: &QueryCtx,
        height: u64,
    ) -> Result<Vec<(ProgramId, ProgramId)>, Error> {
        let renames = through_later_hops(&self.hops(ctx, height)?);
        Ok(renames
            .into_iter()
            .filter(|rename| self.still_holds(ctx, rename))
            .collect())
    }

    fn still_holds(&self, ctx: &QueryCtx, (from, to): &(ProgramId, ProgramId)) -> bool {
        let new_id_is_listed = self.lists(ctx, to);
        new_id_is_listed && !self.lists(ctx, from)
    }

    fn hops(&self, ctx: &QueryCtx, height: u64) -> Result<Vec<(ProgramId, ProgramId)>, Error> {
        let landed = RENAMED.scan(ctx, RENAMED.below(&(height + 1)))?;
        let landed = landed.into_iter().map(|((_, from), to)| (from, to));
        Ok(match self {
            Listed::Stored => landed.collect(),
            Listed::Applied { renamed, .. } => landed.chain(renamed.iter().cloned()).collect(),
        })
    }
}

fn in_id_order<V>(rows: Vec<(ProgramId, V)>) -> Vec<V> {
    let by_id: BTreeMap<ProgramId, V> = rows.into_iter().collect();
    by_id.into_values().collect()
}

fn matching_change_waits(
    ctx: &QueryCtx,
    name: &str,
    overruled: &[At],
    this: fn(&Change) -> bool,
) -> Result<bool, Error> {
    let mut changes = touching(ctx, name)?
        .into_iter()
        .filter(|(at, _)| at.1 == name);
    Ok(changes.any(|(at, change)| !overruled.contains(&at) && this(&change)))
}

fn lists(roster: &Roster, id: &str) -> bool {
    roster.programs.contains_key(id) || roster.views.contains_key(id)
}

fn slug_clash(
    ctx: &QueryCtx,
    id: &str,
    renamed_from: Option<&str>,
    after: &Roster,
) -> Result<Option<ProgramId>, Error> {
    for other in written_as(&::program::slug(id)) {
        let itself = other == id || Some(other.as_str()) == renamed_from;
        if itself {
            continue;
        }
        let taken = lists(after, &other) || OWNERS.has(ctx, &other);
        let taken = taken || lands_on(ctx, &other)?;
        if taken {
            return Ok(Some(other));
        }
    }
    Ok(None)
}

fn lands_on(ctx: &QueryCtx, id: &str) -> Result<bool, Error> {
    let changes = touching(ctx, id)?;
    Ok(changes.iter().any(|(_, change)| change.lands() == Some(id)))
}

fn written_as(slug: &str) -> Vec<ProgramId> {
    let owned = slug.match_indices('-').map(|(at, _)| {
        let (owner, name) = (&slug[..at], &slug[at + 1..]);
        format!("{owner}/{name}")
    });
    [slug.to_owned()].into_iter().chain(owned).collect()
}

pub(crate) fn renames_at(
    ctx: &QueryCtx,
    height: u64,
) -> Result<Vec<(ProgramId, ProgramId)>, Error> {
    Listed::at(ctx, height)?.renames(ctx, height)
}

pub(crate) fn standing(
    ctx: &QueryCtx,
    names: Vec<ProgramId>,
    height: u64,
) -> Result<Vec<Standing>, Error> {
    let by_then = Untold::at(ctx, Some(height))?;
    let now = Untold::now(ctx)?;
    names
        .into_iter()
        .map(|name| standing_under(ctx, name, &by_then, &now))
        .collect()
}

pub(crate) fn standing_under(
    ctx: &QueryCtx,
    name: ProgramId,
    by_then: &Untold,
    now: &Untold,
) -> Result<Standing, Error> {
    let runs_as = named_at(ctx, by_then, name)?;
    let names = names_of(ctx, by_then, &runs_as)?;
    let (program, view) = under(ctx, &runs_as, by_then)?;
    let mut waits = BTreeMap::new();
    for name in &names {
        let changes = touching(ctx, name)?.into_iter();
        waits.extend(changes.filter(|(at, _)| !now.landed(at)));
    }
    let waits = waits.into_iter().map(|row| pending(ctx, row));
    Ok(Standing {
        names,
        program,
        view,
        waits: waits.collect::<Result<_, _>>()?,
    })
}

pub(crate) fn name_label(
    ctx: &QueryCtx,
    shown: &Shown,
    now: &Untold,
    path: &[String],
) -> Result<Option<String>, Error> {
    let Some(asked) = name_in(path).filter(|name| shown.reads(name)) else {
        return Ok(None);
    };
    let name = named_at(ctx, now, asked)?;
    let is_held = shown.reads(&name) && holder_of(ctx, &name)?.is_some();
    Ok(is_held.then(|| without_its_owner(&name).to_owned()))
}

pub(crate) fn without_its_owner(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

pub(crate) fn program_at(
    ctx: &QueryCtx,
    untold: &Untold,
    asked: ProgramId,
) -> Result<Option<Entry>, Error> {
    let entry_of = |id: &ProgramId| -> Result<Option<Entry>, Error> {
        Ok(roster_of(ctx, id, untold)?.programs.remove(id))
    };
    if let Some(entry) = entry_of(&asked)? {
        return Ok(Some(entry));
    }
    entry_of(&runs_as(ctx, untold, asked)?)
}

pub(crate) fn named_at(
    ctx: &QueryCtx,
    untold: &Untold,
    asked: ProgramId,
) -> Result<ProgramId, Error> {
    match runs(ctx, &asked, untold)? {
        true => Ok(asked),
        false => runs_as(ctx, untold, asked),
    }
}

fn runs_as(ctx: &QueryCtx, untold: &Untold, asked: ProgramId) -> Result<ProgramId, Error> {
    let mut id = named_now(ctx, &asked)?;
    let mut last: Option<At> = None;
    loop {
        let changes = touching(ctx, &id)?.into_iter();
        let mut later = changes
            .filter(|(at, _)| untold.landed(at) && at.1 == id)
            .filter(|(at, _)| last.as_ref().is_none_or(|last| at > last));
        let renamed = later.find_map(|(at, change)| match change {
            Change::Rename { to, .. } => Some((at, to)),
            _ => None,
        });
        let Some((at, to)) = renamed else {
            return Ok(id);
        };
        (last, id) = (Some(at), to);
    }
}

pub(crate) fn under(
    ctx: &QueryCtx,
    name: &ProgramId,
    untold: &Untold,
) -> Result<(Option<Entry>, Option<View>), Error> {
    let mut roster = roster_of(ctx, name, untold)?;
    Ok((roster.programs.remove(name), roster.views.remove(name)))
}

pub(crate) fn running(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Running>, Error> {
    let (_, listed) = Listed::now(ctx)?;
    let running = |entry: Entry| Running {
        program: entry.program,
        code: entry.code,
    };
    match listed {
        Listed::Stored => Ok(PROGRAMS.range(ctx, page)?.map(|(_, entry)| running(entry))),
        Listed::Applied { roster, .. } => {
            let listing = page.listing(ctx, PROGRAMS.key(&()))?;
            let rows = roster.programs.into_iter();
            Ok(listing.reply(rows.map(|(id, entry)| (PROGRAMS.key(&id), running(entry)))))
        }
    }
}

pub(crate) fn listed_views(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<View>, Error> {
    let (_, listed) = Listed::now(ctx)?;
    match listed {
        Listed::Stored => Ok(VIEWS.range(ctx, page)?.map(|(_, view)| view)),
        Listed::Applied { roster, .. } => {
            let listing = page.listing(ctx, VIEWS.key(&()))?;
            let rows = roster.views.into_iter();
            Ok(listing.reply(rows.map(|(name, view)| (VIEWS.key(&name), view))))
        }
    }
}

fn through_later_hops(hops: &[(ProgramId, ProgramId)]) -> Vec<(ProgramId, ProgramId)> {
    let runs_as = |at: usize, to: &ProgramId| {
        let later = hops[at + 1..].iter();
        later.fold(to.clone(), |id, (from, to)| match *from == id {
            true => to.clone(),
            false => id,
        })
    };
    hops.iter()
        .enumerate()
        .map(|(at, (from, to))| (from.clone(), runs_as(at, to)))
        .collect()
}
