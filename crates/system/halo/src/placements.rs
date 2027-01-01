//! Nodes and slots: a halo lists itself and tells what its computer can do, the vote says what each program
//! may ask of one, and a slot is a program its computer's owner placed there (`place`), which answers its
//! program's live code in programs.
use std::collections::BTreeSet;

use ::program::kernel::error_from;
use ::program::requires::{self, SECTION, Stated, StatedHalo};
use ::program::{
    Error, ExecCtx, MessageId, Outcome, QueryCtx, Range, Scheme, already_exists, invalid,
    not_found, section, unauthorized, unexpected_reply, wrong_state,
};

use crate::tables::{ACCEPTS, GRANTS, OWNER_GRANTS, SHARES, STARTS_AGAIN, UNRUNNABLE};
use abi::BlobId;
use abi::carrier::halo::{Granted, Held};
use abi::open::Open;
use abi::role::halo::Code;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::{AccountNumber, AsksAccount as _, invite_proven};
use ownership_role::Of;
use scheduler_role::{When, again_next_block};
use store::{Item, Map, Set};

use crate::coordinators::KEY;
use crate::older::OWNERS_SLOTS;
use crate::place::{self, LISTED, OPEN};
use crate::share::MOST_LENT;
use crate::{
    Asking, Capability, Grants, HEARS, Hosting, LONGEST_COMPUTER_NAME, MAX_PAGE, NODES, Node, Op,
    PLACED_FOR, Placement, PlacementId, ProgramGrants, ProgramPlacers, Removed, Running, Runs,
    Slot, TERMS, Unrunnable, Writes, named_by_place,
};
use crate::{folders, gave, logs, may, open_slots, surplus, waiting};

pub(crate) const SLOTS: Map<(Vec<u8>, PlacementId), Slot> = Map::new(abi::role::halo::SLOTS);
pub(crate) const PLACED: Map<(Vec<u8>, PlacementId), Placement> = Map::new("p/");
pub(crate) const NODE_OF: Map<PlacementId, Vec<u8>> = Map::new("i/");
pub(crate) const OWNED: Map<(AccountNumber, Vec<u8>), u64> = Map::new("o/");
pub(crate) const ASKING: Set<(AccountNumber, Vec<u8>)> = Set::new("asking/");
pub(crate) const PLACED_AS: Map<(Vec<u8>, String), PlacementId> = Map::new("a/");
pub(crate) const CODES: Map<String, Code> = Map::new(abi::role::halo::CODES);
pub(crate) const OPTIONAL: Map<String, Vec<Capability>> = Map::new(abi::role::halo::OPTIONAL);
pub(crate) const GRANTS_COPIED_KEY: &str = "rc";
pub(crate) const LACKS: Map<Vec<u8>, Vec<(Capability, String)>> = Map::new("lacks/");
pub(crate) const RUNS: Map<Vec<u8>, Open<Runs>> = Map::new("ru/");
pub(crate) const ACCEPTS_MIGRATED: Item<Vec<u8>> = Item::new("ma");
pub(crate) const PLACERS_OF: Map<String, u64> = Map::new("y/");
pub(crate) const FOLLOWING: Map<String, String> = Map::new("following/");
pub(crate) const NEXT_PLACEMENT: Item<PlacementId> = Item::new("np");
pub(crate) const CLAIMED: Map<u64, Vec<u8>> = Map::new("claimed/");
pub(crate) const NO_ACCOUNT: Map<Vec<u8>, String> = Map::new("no-account/");
pub(crate) const INVITED: Map<Vec<u8>, Invited> = Map::new("invited/");
pub(crate) const BESIDE: Map<Vec<u8>, Vec<u8>> = Map::new("beside/");
/// The invite a node that waits for its owner brought, used up once they claim it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Invited {
    pub(crate) name: String,
    invite: Vec<u8>,
    proof: Vec<u8>,
}

pub(crate) fn seed(
    ctx: &ExecCtx,
    grants: Vec<(String, Grants)>,
    optional: Vec<(String, Vec<Capability>)>,
) {
    for (program, row) in grants {
        GRANTS.put(ctx, &program, &ordered(row));
    }
    for (program, mut offered) in optional {
        offered.sort();
        offered.dedup();
        OPTIONAL.put(ctx, &program, &offered);
    }
}

/// Narrow both copies during a rename. What the vote let the program need and its code can do without now is
/// optional from here on, since that asks for less. The other way stays as voted: only a vote makes what was
/// optional a condition of running, and only a vote adds a power, but for the one a voted shell holds.
pub(crate) fn within(ctx: &ExecCtx, program: &String, asks: &StatedHalo) -> Result<(), Error> {
    let powers = [&asks.grants[..], &asks.optional].concat();
    let before = running_with(ctx, program)?;
    let following = FOLLOWING.get(ctx, program)?;
    for id in std::iter::once(program).chain(following.as_ref()) {
        let offered = optional(ctx, id)?;
        let confined = held_in_a_shell(&gave::asked_for(ctx, id)?, asks);
        let mut stays = offered.clone();
        stays.retain(|power| powers.contains(power));
        if let Some(held) = GRANTS.get(ctx, id)? {
            let mut row = held.clone();
            row.grants.retain(|power| asks.grants.contains(power));
            row.targets.retain(|target| asks.targets.contains(target));
            let needs_no_more = missing(&held.grants, &row.grants);
            stays.extend(missing(&needs_no_more, &stays));
            stays.retain(|power| powers.contains(power));
            stays.sort();
            if row != held {
                GRANTS.put(ctx, id, &row);
            }
        }
        stays.extend(missing(confined.as_slice(), &stays));
        stays.sort();
        if stays != offered {
            write_optional(ctx, id, &stays);
        }
        gave::within(ctx, id, &powers, &asks.targets)?;
    }
    told_of_less(ctx, program, before)
}

/// A network that lets a program run any command lets it run those a computer keeps to its folders, which is
/// less of the same. Code that asks for that beside its shell, or in place of it, waits for no vote: until
/// one came, a computer new to the network would be given the program with no way to run anything. What it
/// does on a computer is still its owner's word.
fn held_in_a_shell(voted: &[Capability], asks: &StatedHalo) -> Option<Capability> {
    let runs_any = voted.contains(&Capability::Shell);
    let asks_for_less = asks.optional.contains(&Capability::Confined);
    (runs_any && asks_for_less).then_some(Capability::Confined)
}

/// No new installation inherits even a slot or folder left under a previous name.
pub(crate) fn uninstalled(ctx: &ExecCtx, program: &String) -> Result<(), Error> {
    let following = FOLLOWING.get(ctx, program)?;
    FOLLOWING.remove(ctx, program);
    for id in std::iter::once(program).chain(following.as_ref()) {
        for (node, slot) in slots_for(ctx, id)? {
            take_slot(ctx, &node, slot, id)?;
        }
        forget_program(ctx, id);
        may::ends(ctx, id)?;
        folders::ends(ctx, id)?;
    }
    Ok(())
}

fn forget_program(ctx: &ExecCtx, program: &String) {
    GRANTS.remove(ctx, program);
    OPTIONAL.remove(ctx, program);
    PLACERS_OF.remove(ctx, program);
    HEARS.remove(ctx, program);
    surplus::UNNAMED.remove(ctx, program);
}

pub(crate) fn set_grants(
    ctx: &ExecCtx,
    program: String,
    grants: Option<Grants>,
) -> Result<(), Error> {
    ctx.env()
        .authority()
        .map_err(|_| voted(ctx, "a program's grants are set by the validators' vote"))?;
    gave::settled(ctx)?;
    let placed = slots_for(ctx, &program)?;
    let Some(grants) = grants else {
        if !placed.is_empty() {
            return Err(wrong_state(format!(
                "{program} still runs in placements {}: unplace them before clearing its grants",
                ids(&placed)
            )));
        }
        GRANTS.remove(ctx, &program);
        folders::ends(ctx, &program)?;
        return may::ends(ctx, &program);
    };
    let grants = ordered(grants);
    let needed = GRANTS.get(ctx, &program)?.unwrap_or_default().grants;
    let before = running_with(ctx, &program)?;
    GRANTS.put(ctx, &program, &grants);
    gave::said_yes_wherever_it_runs(ctx, &program)?;
    let mut refusing = Vec::new();
    for (node, _) in placed {
        let taken = takes(ctx, &node, &program)?;
        let idle = !runs(&needed, &taken);
        if idle {
            continue;
        }
        let missing = missing(&grants.grants, &taken);
        if !missing.is_empty() {
            refusing.push(format!(
                "node {} takes no {}",
                abi::hex(&node),
                names(&missing)
            ));
        }
    }
    if !refusing.is_empty() {
        return Err(invalid(format!(
            "{program}'s grants name grants nodes it runs on do not take: {}",
            refusing.join("; ")
        )));
    }
    told_of_less(ctx, &program, before)
}

fn ordered(mut row: Grants) -> Grants {
    row.grants.sort();
    row.grants.dedup();
    row.targets.sort();
    row.targets.dedup();
    row
}

pub(crate) fn grants(ctx: &QueryCtx, program: &str) -> Result<Option<Grants>, Error> {
    GRANTS.get(ctx, &program.to_owned())
}

pub(crate) fn set_optional(
    ctx: &ExecCtx,
    program: String,
    mut grants: Vec<Capability>,
) -> Result<(), Error> {
    ctx.env().authority().map_err(|_| {
        voted(
            ctx,
            "a program's optional halo grants are set by the validators' vote",
        )
    })?;
    gave::settled(ctx)?;
    grants.sort();
    grants.dedup();
    let before = running_with(ctx, &program)?;
    write_optional(ctx, &program, &grants);
    gave::said_yes_wherever_it_runs(ctx, &program)?;
    told_of_less(ctx, &program, before)
}

pub(crate) fn write_optional(ctx: &ExecCtx, program: &String, grants: &Vec<Capability>) {
    match grants.is_empty() {
        true => OPTIONAL.remove(ctx, program),
        false => OPTIONAL.put(ctx, program, grants),
    }
}

pub(crate) fn optional(ctx: &QueryCtx, program: &str) -> Result<Vec<Capability>, Error> {
    Ok(OPTIONAL.get(ctx, &program.to_owned())?.unwrap_or_default())
}

fn granted(ctx: &QueryCtx, slot: Slot) -> Result<Option<Placement>, Error> {
    match rostered(ctx, &slot.program)? {
        Some(code) => granted_at(ctx, slot, code),
        None => Ok(None),
    }
}

fn granted_at(ctx: &QueryCtx, slot: Slot, code: BlobId) -> Result<Option<Placement>, Error> {
    let Some(row) = grants(ctx, &slot.program)? else {
        return Ok(None);
    };
    let taken = takes(ctx, &slot.node, &slot.program)?;
    let idle = !runs(&row.grants, &taken);
    if idle {
        return Ok(None);
    }
    let told = UNRUNNABLE.get(ctx, &(slot.node.clone(), slot.id))?;
    let unrunnable = told.is_some_and(|(told, _)| told == code);
    if unrunnable {
        return Ok(None);
    }
    let offered = optional(ctx, &slot.program)?;
    let grants = row.granted(&offered, &taken);
    Ok(Some(slot.placed(code, grants)))
}

pub(crate) fn rostered(ctx: &QueryCtx, program: &str) -> Result<Option<BlobId>, Error> {
    let Some(programs) = ctx.env().roles.get(abi::role::PROGRAMS).cloned() else {
        return Ok(None);
    };
    let asked = programs_role::Query::Program(program.to_owned());
    match ctx.query(programs, &asked)? {
        programs_role::Reply::Program { entry, .. } => Ok(entry.map(|entry| entry.code)),
        _ => Err(invalid(
            "the programs role answered Program with another reply",
        )),
    }
}

pub(crate) fn stated(ctx: &QueryCtx, program: &str) -> Result<Option<Stated>, Error> {
    let Some(code) = rostered(ctx, program)? else {
        return Ok(None);
    };
    Ok(stated_now(ctx, program, code).ok().flatten())
}

/// `code` is what `rostered` answered in this run. Only the programs role knows what
/// runs under a name. Its optional `sections` feature keeps even the absence of a declaration.
pub(crate) fn stated_now(
    ctx: &QueryCtx,
    program: &str,
    code: BlobId,
) -> Result<Option<Stated>, Error> {
    use programs_role::{PageRequest, Section, ask};

    let asked = ask::Carries {
        programs: vec![program.to_owned()],
        sections: vec![SECTION.to_owned()],
        page: PageRequest::first(1),
    };
    let page = match ctx.ask_role(asked) {
        Err(err) if err.code == ::program::code::UNSUPPORTED => return stated_in(ctx, code),
        answer => answer?,
    };
    let carried = page.items.into_iter().next();
    match carried.and_then(|row| row.sections.into_iter().next()) {
        Some(Section::Read(bytes)) => requires::read(&bytes).map(Some),
        Some(Section::Absent) => Ok(None),
        Some(Section::Unread(why)) => Err(not_found(why)),
        None => Err(not_found(format!("no answer for {program}'s {SECTION}"))),
    }
}

/// Codes that ran before this one, and networks whose programs role has no `sections`.
pub(crate) fn stated_in(ctx: &QueryCtx, code: BlobId) -> Result<Option<Stated>, Error> {
    section::read(ctx, code, SECTION)?
        .as_deref()
        .map(requires::read)
        .transpose()
}

pub(crate) fn admitted(ctx: &QueryCtx, program: &str) -> Result<Grants, Error> {
    grants(ctx, program)?.ok_or_else(|| {
        not_found(format!(
            "{program} has no grants row: the validators' vote sets one with Grants before it is placed"
        ))
    })
}

pub(crate) fn slots_for(
    ctx: &QueryCtx,
    program: &str,
) -> Result<Vec<(Vec<u8>, PlacementId)>, Error> {
    let rows = placed_for(ctx, program, None, None)?;
    Ok(rows.into_iter().map(|((_, node), id)| (node, id)).collect())
}

type PlacedFor = ((String, Vec<u8>), PlacementId);

fn placed_for(
    ctx: &QueryCtx,
    program: &str,
    after: Option<&Vec<u8>>,
    limit: Option<u64>,
) -> Result<Vec<PlacedFor>, Error> {
    let program = program.to_owned();
    let following = FOLLOWING.get(ctx, &program)?;
    let mut rows = Vec::new();
    for id in std::iter::once(program).chain(following) {
        let mut range = PLACED_FOR.prefix_of(&id);
        if let Some(after) = after {
            range = range.after(PLACED_FOR.key(&(id, after.clone())));
        }
        range.limit = limit;
        rows.extend(PLACED_FOR.scan(ctx, range)?);
    }
    rows.sort_by(|((_, one), _), ((_, other), _)| one.cmp(other));
    rows.truncate(limit.map_or(usize::MAX, |limit| limit as usize));
    Ok(rows)
}

/// The slots kept under this very id, none of those a rename has yet to move to it.
pub(crate) fn slots_under(
    ctx: &QueryCtx,
    program: &String,
) -> Result<Vec<(Vec<u8>, PlacementId)>, Error> {
    let rows = PLACED_FOR.scan(ctx, PLACED_FOR.prefix_of(program))?;
    Ok(rows.into_iter().map(|((_, node), id)| (node, id)).collect())
}

fn ids(placed: &[(Vec<u8>, PlacementId)]) -> String {
    let ids: Vec<String> = placed.iter().map(|(_, id)| id.to_string()).collect();
    ids.join(", ")
}

pub(crate) fn accepts(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<Capability>, Error> {
    let told = ACCEPTS.get(ctx, &node.to_vec())?;
    Ok(told.unwrap_or_else(|| Capability::BY_DEFAULT.to_vec()))
}

pub(crate) fn owner_grants(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<Capability>, Error> {
    match OWNER_GRANTS.get(ctx, &node.to_vec())? {
        Some(grants) => Ok(grants),
        None => {
            let mut told = accepts(ctx, node)?;
            told.retain(|grant| !grant.is_its_owners_alone());
            Ok(told)
        }
    }
}

/// The powers `node` opens to `program` where the vote lets it ask for them: what its owner lets it do, as
/// far as the computer can.
fn takes(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Vec<Capability>, Error> {
    let lets = gave::lets(ctx, node, program)?;
    as_far_as_it_can(ctx, node, lets)
}

fn as_far_as_it_can(
    ctx: &QueryCtx,
    node: &[u8],
    mut powers: Vec<Capability>,
) -> Result<Vec<Capability>, Error> {
    let can = accepts(ctx, node)?;
    powers.retain(|power| can.contains(power));
    Ok(powers)
}

fn placers_of(ctx: &QueryCtx, program: &str) -> Result<Option<u64>, Error> {
    PLACERS_OF.get(ctx, &program.to_owned())
}

/// What is on every computer's own list from the start: what an `Op::Place` has no word for, so that a halo
/// or a computer that reads that list alone goes on as it did.
pub(crate) fn new_node_grants() -> Vec<Capability> {
    (Capability::BY_DEFAULT.into_iter())
        .filter(|grant| !named_by_place(*grant))
        .collect()
}

pub(crate) fn missing<T: Copy + PartialEq>(needs: &[T], held: &[T]) -> Vec<T> {
    (needs.iter())
        .filter(|need| !held.contains(need))
        .copied()
        .collect()
}

fn runs(needs: &[Capability], taken: &[Capability]) -> bool {
    missing(needs, taken).is_empty()
}

fn names(grants: &[Capability]) -> String {
    let names: Vec<&str> = grants.iter().map(|grant| grant.as_str()).collect();
    names.join(", ")
}

pub(crate) fn ask_its_owner(
    ctx: &ExecCtx,
    owner: Option<AccountNumber>,
    what: &str,
) -> Result<String, Error> {
    match owner {
        Some(owner) => ctx.ask_account_to_sign(owner, what),
        None => {
            let claimer = "its owner, once one claimed it,";
            Ok(ctx.env().ask_to_sign(claimer, what))
        }
    }
}

// a refusal ends with the request its reader sends on, so with the owner's where one signs
fn ask_its_owner_or_the_vote(
    ctx: &ExecCtx,
    owner: Option<AccountNumber>,
    what: &str,
) -> Result<String, Error> {
    let asked = ask_its_owner(ctx, owner, what)?;
    let signs = match owner {
        Some(owner) => ctx.why_nobody_signs(owner)?.is_none(),
        None => false,
    };
    if signs {
        return Ok(format!("The validators' vote does it too. {asked}"));
    }
    let vote = ctx.env().ask_to_vote(abi::role::HALO);
    Ok(format!("{asked}. The validators' vote does it too. {vote}"))
}

pub(crate) fn voted(ctx: &ExecCtx, why: &str) -> Error {
    let ask = ctx.env().ask_to_vote(abi::role::HALO);
    unauthorized(format!("{why}. {ask}"))
}

/// Whether `by` says which work that names no computer lands on `program`'s slots.
pub(crate) fn chain_admits(
    ctx: &QueryCtx,
    program: &str,
    by: AccountNumber,
) -> Result<bool, Error> {
    if ctx.env().authority().is_ok() {
        return Ok(true);
    }
    match placers_of(ctx, program)? {
        Some(policy) => ownership_role::lets(ctx, Of::Policy(policy), by),
        None => Ok(false),
    }
}

pub(crate) fn owned_by_sender(ctx: &ExecCtx, key: &[u8]) -> Result<Node, Error> {
    let by = ctx.sender_account()?;
    let listed = listed_node(ctx, key)?;
    match listed.owner == Some(by) {
        true => Ok(listed),
        false => Err(its_owners(ctx, &listed, "this op")?),
    }
}

pub(crate) fn its_owners(ctx: &ExecCtx, node: &Node, what: &str) -> Result<Error, Error> {
    Ok(unauthorized(format!(
        "only node {}'s owner puts programs on it and takes them off, and says what each may do there, whom it answers, who reads what it logs and how much of the computer the network uses. {}",
        abi::hex(&node.key),
        ask_its_owner(ctx, node.owner, what)?
    )))
}

pub(crate) fn set_placers_of(
    ctx: &ExecCtx,
    program: String,
    policy: Option<u64>,
) -> Result<(), Error> {
    let env = ctx.env();
    let by_the_vote = env.authority().is_ok();
    let by_the_program_itself =
        (env.sending_program()).is_ok_and(|sender| sender.as_str() == program);
    let named_by_its_rulers = by_the_vote || by_the_program_itself;
    if !named_by_its_rulers {
        let why =
            format!("{program}'s placers are named by the validators' vote or by {program} itself");
        return Err(voted(ctx, &why));
    }
    match policy {
        Some(policy) => PLACERS_OF.put(ctx, &program, &policy),
        None => PLACERS_OF.remove(ctx, &program),
    }
    Ok(())
}

pub(crate) fn hears(ctx: &ExecCtx, lost: u8) -> Result<(), Error> {
    let program = ctx.env().sending_program()?.to_string();
    HEARS.put(ctx, &program, &lost);
    Ok(())
}

pub(crate) fn runs_with(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
) -> Result<Vec<Capability>, Error> {
    let row = grants(ctx, program)?.unwrap_or_default();
    let taken = takes(ctx, node, program)?;
    if !runs(&row.grants, &taken) {
        return Ok(Vec::new());
    }
    Ok(row.granted(&optional(ctx, program)?, &taken))
}

type RunningWith = Vec<(Vec<u8>, Vec<Capability>)>;

fn running_with(ctx: &QueryCtx, program: &str) -> Result<RunningWith, Error> {
    let mut slots = Vec::new();
    for (node, _) in slots_for(ctx, program)? {
        let with = runs_with(ctx, &node, program)?;
        slots.push((node, with));
    }
    Ok(slots)
}

fn told_of_less(ctx: &ExecCtx, program: &str, before: RunningWith) -> Result<(), Error> {
    for (node, had) in before {
        let has = runs_with(ctx, &node, program)?;
        if !missing(&had, &has).is_empty() {
            tell(ctx, &node, program)?;
        }
    }
    Ok(())
}

pub(crate) fn tell(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<(), Error> {
    hears_next(ctx, program, placed_trait::takes_less(node.to_vec()))?;
    let Some(lost) = HEARS.get(ctx, &program.to_owned())? else {
        return Ok(());
    };
    let fields = abi::encode(&(node.to_vec(), u64::from(MAX_PAGE)));
    hears_next(ctx, program, [vec![lost], fields].concat())
}

fn hears_next(ctx: &ExecCtx, program: &str, payload: Vec<u8>) -> Result<(), Error> {
    let told = scheduler_role::Op::Book {
        when: When::Height(ctx.env().height + 1),
        target: program.into(),
        payload,
        told: None,
    };
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.emit(scheduler, &told, ::program::Reply::None);
    Ok(())
}

pub(crate) fn register(ctx: &ExecCtx, asks: AccountNumber) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    INVITED.remove(ctx, &key);
    let node = row_asking(ctx, key, asks)?;
    listed_as(ctx, &node)
}

pub(crate) fn register_invited(
    ctx: &ExecCtx,
    name: String,
    invite: Vec<u8>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    names_a_computer(&name)?;
    let made = whose(ctx, invite.clone())?;
    invite_proven(ctx, &invite, Scheme::Ed25519, key.clone(), proof.clone())?;
    let node = row_asking(ctx, key.clone(), made.owner)?;
    let is_anothers = node.owner.is_some_and(|owner| owner != made.owner);
    if is_anothers {
        return Err(wrong_state(
            "this computer is another account's already: its owner takes it off the list first",
        ));
    }
    let came_by = Invited {
        name,
        invite,
        proof,
    };
    let waits = made.asks && node.owner.is_none();
    if waits {
        INVITED.put(ctx, &key, &came_by);
        return listed_as(ctx, &node);
    }
    owned_by(ctx, node, made.owner)?;
    used_up(ctx, key, came_by)
}

fn names_a_computer(name: &str) -> Result<(), Error> {
    let is_one = !name.trim().is_empty() && name.len() <= LONGEST_COMPUTER_NAME;
    match is_one {
        true => Ok(()),
        false => Err(invalid(format!(
            "a computer calls itself by 1 to {LONGEST_COMPUTER_NAME} bytes, not {}",
            name.len()
        ))),
    }
}

fn used_up(ctx: &ExecCtx, key: Vec<u8>, came_by: Invited) -> Result<(), Error> {
    INVITED.remove(ctx, &key);
    NO_ACCOUNT.remove(ctx, &key);
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let to = identity_role::Computer::Invited {
        name: came_by.name,
        invite: came_by.invite,
        proof: came_by.proof,
    };
    let told = identity_role::Op::SetComputer { key, to };
    ctx.emit(identity, &told, ::program::Reply::None);
    Ok(())
}

fn whose(ctx: &ExecCtx, invite: Vec<u8>) -> Result<identity_role::NodeInvite, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_role::Query::NodeInvite { key: invite };
    let made = match ctx.query(identity.clone(), &asked)? {
        identity_role::Reply::NodeInvite(made) => made,
        other => return Err(unexpected_reply(&identity, "NodeInvite", &other)),
    };
    let made = made.ok_or_else(|| {
        not_found(
            "no invite for a computer stands under this key: it was used, was withdrawn, ran out or was never made, whoever made it is suspended or revoked, or it lets a person in",
        )
    })?;
    (made.read()).ok_or_else(|| wrong_state("identity answered an invite no build of it wrote"))
}

fn row_asking(ctx: &ExecCtx, key: Vec<u8>, asks: AccountNumber) -> Result<Node, Error> {
    let asks = Some(asks);
    if let Some(listed) = node(ctx, &key)? {
        return Ok(Node { asks, ..listed });
    }
    allows_nothing_yet(ctx, &key);
    Ok(Node {
        key,
        owner: None,
        asks,
        since: ctx.env().height,
    })
}

fn allows_nothing_yet(ctx: &ExecCtx, key: &Vec<u8>) {
    OWNER_GRANTS.put(ctx, key, &new_node_grants());
    OPEN.remove(ctx, key);
}

/// A new owner said yes to nothing that runs there, so the computer comes to them as one that just
/// joined the list.
fn owned_by(ctx: &ExecCtx, node: Node, owner: AccountNumber) -> Result<(), Error> {
    let owned = node.owner == Some(owner);
    if !owned {
        for (_, slot) in SLOTS.scan(ctx, SLOTS.prefix_of(&node.key))? {
            remove(ctx, &node.key, slot.id, &slot.program)?;
        }
        gave::forget(ctx, &node.key)?;
        logs::forget(ctx, &node.key)?;
        allows_nothing_yet(ctx, &node.key);
        SHARES.remove(ctx, &node.key);
        if let Some(before) = node.owner {
            OWNED.remove(ctx, &(before, node.key.clone()));
        }
        OWNED.put(ctx, &(owner, node.key.clone()), &node.since);
    }
    let node = Node {
        owner: Some(owner),
        asks: None,
        ..node
    };
    listed_as(ctx, &node)
}

fn listed_as(ctx: &ExecCtx, now: &Node) -> Result<(), Error> {
    let before = node(ctx, &now.key)?;
    if let Some(waited) = before.as_ref().and_then(waits_for) {
        ASKING.remove(ctx, &(waited, now.key.clone()));
    }
    NODES.put(ctx, &now.key, now);
    match waits_for(now) {
        Some(waited) => {
            ASKING.insert(ctx, &(waited, now.key.clone()));
            waiting::keep_a_place(ctx, &now.key)
        }
        None => waiting::leave_the_place(ctx, &now.key),
    }
}

fn waits_for(node: &Node) -> Option<AccountNumber> {
    node.asks.filter(|_| node.owner.is_none())
}

pub(crate) fn claim(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let listed = listed_node(ctx, &key)?;
    let asked = listed.asks == Some(by);
    let owned = listed.owner == Some(by);
    let may_claim = asked || owned;
    if !may_claim {
        let ask = match listed.asks.or(listed.owner) {
            Some(claimer) => format!(". {}", ctx.ask_account_to_sign(claimer, "this op")?),
            None => String::new(),
        };
        return Err(unauthorized(format!(
            "node {} neither asks account {by} to claim it nor is owned by it: its own Register names who it asks{ask}",
            abi::hex(&key)
        )));
    }
    if asked {
        owned_by(ctx, listed, by)?;
    }
    if let Some(came_by) = INVITED.get(ctx, &key)? {
        return used_up(ctx, key, came_by);
    }
    given_its_account(ctx, key)
}

pub(crate) fn owned_nodes_given_accounts(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = NODES.batch(ctx, after.as_deref(), size)?;
    let owned = (page.rows.into_iter()).filter(|(_, node)| node.owner.is_some());
    for (key, _) in owned {
        let on_no_account = matches!(account_of(ctx, &key), Ok(None));
        if on_no_account {
            given_its_account(ctx, key)?;
        }
    }
    Ok(page.next)
}

fn given_its_account(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let message = node_acts(ctx, key.clone(), identity_role::Computer::Acts)?;
    CLAIMED.put(ctx, &message.seq, &key);
    Ok(())
}

fn node_acts(ctx: &ExecCtx, key: Vec<u8>, to: identity_role::Computer) -> Result<MessageId, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let told = identity_role::Op::SetComputer { key, to };
    Ok(ctx.emit(identity, &told, ::program::Reply::Wanted))
}

pub(crate) fn answered(ctx: &ExecCtx, message: u64, outcome: &Outcome) -> Result<(), Error> {
    let Some(key) = CLAIMED.get(ctx, &message)? else {
        return Ok(());
    };
    CLAIMED.remove(ctx, &message);
    match outcome {
        Outcome::Applied { .. } => NO_ACCOUNT.remove(ctx, &key),
        Outcome::Rejected(refusal) => NO_ACCOUNT.put(ctx, &key, &refusal.message),
    }
    Ok(())
}

pub(crate) fn writes(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Writes>, Error> {
    if node(ctx, key)?.is_none() {
        return Ok(None);
    }
    let (account, why) = match account_of(ctx, key) {
        Ok(Some(account)) => (Some(account), None),
        Ok(None) => (None, NO_ACCOUNT.get(ctx, &key.to_vec())?),
        Err(refusal) => (None, Some(refusal.message)),
    };
    Ok(Some(Writes { account, why }))
}

/// The account `key` acts as, none where no account holds it, refused where the one that does is
/// stopped.
pub(crate) fn account_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_role::Query::OfKey { key: key.to_vec() };
    match ctx.query(identity, &asked)? {
        identity_role::Reply::Number(account) => Ok(account),
        _ => Err(wrong_state("identity answered OfKey with another reply")),
    }
}

pub(crate) fn describe(ctx: &ExecCtx, mut accepted: Vec<Capability>) -> Result<(), Error> {
    let key = claimed_signer(ctx)?;
    accepted.sort();
    accepted.dedup();
    let mut before = Vec::new();
    for (_, program, _) in needs_on(ctx, &key)? {
        let had = runs_with(ctx, &key, &program)?;
        before.push((program, had));
    }
    ACCEPTS.put(ctx, &key, &accepted);
    LACKS.remove(ctx, &key);
    MOST_LENT.remove(ctx, &key);
    for (told, _) in UNRUNNABLE.scan(ctx, UNRUNNABLE.prefix_of(&key))? {
        UNRUNNABLE.remove(ctx, &told);
    }
    for (program, had) in before {
        let has = runs_with(ctx, &key, &program)?;
        if !missing(&had, &has).is_empty() {
            tell(ctx, &key, &program)?;
        }
    }
    Ok(())
}

pub(crate) fn claimed_signer(ctx: &ExecCtx) -> Result<Vec<u8>, Error> {
    let key = ctx.env().signer()?;
    let listed = listed_node(ctx, &key)?;
    if listed.owner.is_none() {
        return Err(wrong_state(
            "no account claimed this node yet: it tells what it can do and what it runs once one has",
        ));
    }
    Ok(key)
}

pub(crate) fn lacks(ctx: &ExecCtx, mut grants: Vec<(Capability, String)>) -> Result<(), Error> {
    let key = claimed_signer(ctx)?;
    grants.sort();
    grants.dedup_by_key(|(grant, _)| *grant);
    match grants.is_empty() {
        true => LACKS.remove(ctx, &key),
        false => LACKS.put(ctx, &key, &grants),
    }
    Ok(())
}

fn why_lacking(ctx: &QueryCtx, node: &Vec<u8>, missing: &[Capability]) -> Result<String, Error> {
    let told = told_lacks(ctx, node)?;
    let why = told
        .iter()
        .filter(|(grant, _)| missing.contains(grant))
        .map(|(grant, why)| format!("; its computer says of {}: {why}", grant.as_str()));
    Ok(why.collect())
}

pub(crate) fn tell_unrunnable(
    ctx: &ExecCtx,
    id: PlacementId,
    code: BlobId,
    why: String,
) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let (node, program) = seated(ctx, id)?.ok_or_else(|| unplaced(id))?;
    if node != key {
        return Err(unauthorized(format!(
            "only the node placement {id} is on tells that it cannot run it"
        )));
    }
    let live = rostered(ctx, &program)? == Some(code);
    if !live {
        return Ok(());
    }
    UNRUNNABLE.put(ctx, &(key.clone(), id), &(code, why));
    tell(ctx, &key, &program)
}

pub(crate) fn unrunnable(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<PlacementId>,
    limit: Option<u32>,
) -> Result<(Vec<Unrunnable>, Option<PlacementId>), Error> {
    let mut range = UNRUNNABLE.prefix_of(&node);
    if let Some(after) = after {
        range = range.after(UNRUNNABLE.key(&(node, after)));
    }
    let mut rows = UNRUNNABLE.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let next = cut_page(&mut rows, page_size(limit)).map(|((_, id), _)| *id);
    let mut slots = Vec::with_capacity(rows.len());
    for ((_, id), (code, why)) in rows {
        let Some((_, program)) = seated(ctx, id)? else {
            continue;
        };
        let live = rostered(ctx, &program)? == Some(code);
        if live {
            slots.push(Unrunnable {
                id,
                program,
                code,
                why,
            });
        }
    }
    Ok((slots, next))
}

pub(crate) fn told_runs(ctx: &ExecCtx, told: Open<Runs>) -> Result<(), Error> {
    let key = claimed_signer(ctx)?;
    Runs::told(&told).map_err(error_from)?;
    if told.read().is_some_and(|runs| runs.in_app.0) {
        logs::shown_first(ctx, &key)?;
    }
    let read_them_before = gave::reads_rows(ctx, &key)?;
    RUNS.put(ctx, &key, &told);
    let comes_to_read_them = !read_them_before && gave::reads_rows(ctx, &key)?;
    if comes_to_read_them {
        surplus::reads_its_rows(ctx, &key)?;
    }
    Ok(())
}

/// The node's halo follows the row: a height later than it started at ends it, and its process runs
/// its program anew.
pub(crate) fn start_again(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let listed = listed_node(ctx, &key)?;
    let is_let_in = listed.owner == Some(by) || place::has_a_shell(ctx, &key, by)?;
    if !is_let_in {
        return Err(unauthorized(format!(
            "only node {}'s owner, and whoever they let in by name to a program that has a shell there, have it start again. {}",
            abi::hex(&key),
            ask_its_owner(ctx, listed.owner, "this op")?
        )));
    }
    let told = RUNS.get(ctx, &key)?.and_then(|told| told.read());
    let hears_it = told.is_some_and(|runs| runs.starts_again.0);
    if !hears_it {
        return Err(wrong_state(format!(
            "node {} runs a release whose halo starts again for nobody on the network: only the person at that computer can start it again there",
            abi::hex(&key)
        )));
    }
    STARTS_AGAIN.put(ctx, &key, &ctx.env().height);
    Ok(())
}

pub(crate) fn leave(ctx: &ExecCtx) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let listed = listed_node(ctx, &key)?;
    let removed = unlist_with_its_slots(ctx, listed)?;
    ctx.set_return_data(abi::encode(&removed));
    Ok(())
}

pub(crate) fn unlist(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let listed = listed_node(ctx, &key)?;
    let by_the_vote = ctx.env().authority().is_ok();
    let by_its_owner = !by_the_vote && listed.owner.or(listed.asks) == Some(ctx.sender_account()?);
    let admitted = by_the_vote || by_its_owner;
    if !admitted {
        return Err(unauthorized(format!(
            "only node {}'s owner, the account it asks while it has none, or the validators' vote take it off the list: the node itself leaves with Leave. {}",
            abi::hex(&key),
            ask_its_owner_or_the_vote(ctx, listed.owner, "this op")?
        )));
    }
    let removed = unlist_with_its_slots(ctx, listed)?;
    ctx.set_return_data(abi::encode(&removed));
    Ok(())
}

pub(crate) fn beside(ctx: &ExecCtx, other: Vec<u8>) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let names_another = other.len() == KEY && other != key;
    if !names_another {
        return Err(invalid(format!(
            "a computer's other key is a {KEY}-byte node key that is not the one that signs"
        )));
    }
    let of_this_network = node(ctx, &key)?.is_some() || is_a_member(ctx, &key)?;
    if !of_this_network {
        return Err(unauthorized(
            "only a computer of this network says which other key is its own: this key is neither on halo's list nor a member of valset",
        ));
    }
    BESIDE.put(ctx, &key, &other);
    Ok(())
}

pub(crate) fn other_key(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
    let Some(other) = BESIDE.get(ctx, key)? else {
        return Ok(None);
    };
    let said_back = BESIDE.get(ctx, &other)?.as_ref() == Some(key);
    Ok(said_back.then_some(other))
}

fn forget_other_key(ctx: &ExecCtx, key: &Vec<u8>) -> Result<(), Error> {
    if let Some(other) = other_key(ctx, key)? {
        BESIDE.remove(ctx, &other);
    }
    BESIDE.remove(ctx, key);
    Ok(())
}

pub(crate) fn take_out(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let other = other_key(ctx, &key)?;
    let keys: Vec<Vec<u8>> = [key].into_iter().chain(other).collect();
    let goes_on = ctx.env().sending_program().ok().as_ref() == Some(&ctx.env().program);
    if !goes_on {
        may_take_out(ctx, &keys)?;
        let validators = ctx.env().role(abi::role::VALIDATORS)?.clone();
        for key in &keys {
            forget_other_key(ctx, key)?;
            let taken_out = validators_role::Op::TakenOut { key: key.clone() };
            ctx.emit(validators.clone(), &taken_out, ::program::Reply::None);
        }
    }
    let mut removed = Removed::default();
    for key in keys {
        let Some(listed) = node(ctx, &key)? else {
            continue;
        };
        let page = unlist_with_its_slots(ctx, listed)?;
        if page.more {
            again_next_block(ctx, &Op::TakeOut { node: key })?;
        }
        removed.slots.extend(page.slots);
        removed.more |= page.more;
    }
    ctx.set_return_data(abi::encode(&removed));
    Ok(())
}

fn may_take_out(ctx: &ExecCtx, keys: &[Vec<u8>]) -> Result<(), Error> {
    let mut is_here = false;
    let mut owners = Vec::new();
    for key in keys {
        let listed = node(ctx, key)?;
        is_here |= listed.is_some() || is_a_member(ctx, key)?;
        owners.extend(listed.and_then(|listed| listed.owner));
    }
    if !is_here {
        return Err(not_found(
            "no computer of this network has that key: Nodes lists those halo knows, valset's Members those that keep the chain",
        ));
    }
    let by_itself = (ctx.env().signer()).is_ok_and(|signer| keys.contains(&signer));
    let by_its_owner = (ctx.sender_account()).is_ok_and(|by| owners.contains(&by));
    let by_the_vote = ctx.env().authority().is_ok();
    let admitted = by_itself || by_its_owner || by_the_vote;
    if admitted {
        return Ok(());
    }
    Err(unauthorized(format!(
        "only computer {}'s own key, its owner or the validators' vote take it out of the network. {}",
        abi::hex(&keys[0]),
        ask_its_owner_or_the_vote(ctx, owners.first().copied(), "this op")?
    )))
}

fn is_a_member(ctx: &QueryCtx, key: &[u8]) -> Result<bool, Error> {
    Ok(validators_role::computer(ctx, key)?.is_some_and(|computer| computer.is_a_member()))
}

fn unlist_with_its_slots(ctx: &ExecCtx, listed: Node) -> Result<Removed, Error> {
    let key = listed.key;
    let page = u64::from(MAX_PAGE);
    let mut slots: Vec<Slot> = (SLOTS.scan(ctx, SLOTS.prefix_of(&key).limit(page + 1))?)
        .into_iter()
        .map(|(_, slot)| slot)
        .collect();
    let more = cut_page(&mut slots, MAX_PAGE).is_some();
    for slot in &slots {
        take_slot(ctx, &slot.node, slot.id, &slot.program)?;
    }
    let removed = Removed {
        slots: slots.iter().map(|slot| slot.id).collect(),
        more,
    };
    if more {
        for slot in &slots {
            tell(ctx, &key, &slot.program)?;
        }
        return Ok(removed);
    }
    if let Some(owner) = listed.owner {
        OWNED.remove(ctx, &(owner, key.clone()));
    }
    waiting::leave_the_place(ctx, &key)?;
    forget(ctx, key.clone())?;
    tell_it_is_gone(ctx, &key)?;
    node_acts(ctx, key, identity_role::Computer::Stopped)?;
    Ok(removed)
}

pub(crate) fn forget(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    if let Some(waited) = node(ctx, &key)?.as_ref().and_then(waits_for) {
        ASKING.remove(ctx, &(waited, key.clone()));
    }
    ACCEPTS.remove(ctx, &key);
    LACKS.remove(ctx, &key);
    MOST_LENT.remove(ctx, &key);
    SHARES.remove(ctx, &key);
    gave::forget(ctx, &key)?;
    logs::forget(ctx, &key)?;
    folders::forget(ctx, &key)?;
    RUNS.remove(ctx, &key);
    STARTS_AGAIN.remove(ctx, &key);
    OWNER_GRANTS.remove(ctx, &key);
    OPEN.remove(ctx, &key);
    NO_ACCOUNT.remove(ctx, &key);
    INVITED.remove(ctx, &key);
    NODES.remove(ctx, &key);
    forget_other_key(ctx, &key)
}

fn tell_it_is_gone(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    let may_run = GRANTS.all(ctx)?.into_iter().map(|(program, _)| program);
    let named_an_op = HEARS.all(ctx)?.into_iter().map(|(program, _)| program);
    for program in may_run.chain(named_an_op).collect::<BTreeSet<_>>() {
        if rostered(ctx, &program)?.is_some() {
            tell(ctx, node, &program)?;
        }
    }
    Ok(())
}

/// Whether the computer can run `program` as its owner now lets it.
pub(crate) fn runs_there(ctx: &QueryCtx, listed: &Node, program: &str) -> Result<(), Error> {
    let row = admitted(ctx, program)?;
    gave::said_yes(ctx, listed, program)?;
    let missing = missing(&row.grants, &takes(ctx, &listed.key, program)?);
    if missing.is_empty() {
        return Ok(());
    }
    Err(invalid(format!(
        "node {} cannot do {}, which {program} needs{}",
        abi::hex(&listed.key),
        names(&missing),
        why_lacking(ctx, &listed.key, &missing)?
    )))
}

pub(crate) fn held_id(
    ctx: &ExecCtx,
    node: &[u8],
    program: &str,
) -> Result<Option<PlacementId>, Error> {
    followed(ctx, node, program)?;
    PLACED_AS.get(ctx, &(node.to_vec(), program.to_owned()))
}

pub(crate) fn numbered(ctx: &ExecCtx, held: Option<PlacementId>) -> Result<PlacementId, Error> {
    if let Some(id) = held {
        return Ok(id);
    }
    let id = NEXT_PLACEMENT.get(ctx)?.unwrap_or(0);
    NEXT_PLACEMENT.put(ctx, &(id + 1));
    Ok(id)
}

pub(crate) fn seat(ctx: &ExecCtx, slot: &Slot) {
    NODE_OF.put(ctx, &slot.id, &slot.node);
    PLACED_AS.put(ctx, &(slot.node.clone(), slot.program.clone()), &slot.id);
    PLACED_FOR.put(ctx, &(slot.program.clone(), slot.node.clone()), &slot.id);
    SLOTS.put(ctx, &(slot.node.clone(), slot.id), slot);
}

pub(crate) fn machine(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Vec<Capability>>, Error> {
    ACCEPTS.get(ctx, &key.to_vec())
}

pub(crate) fn ran(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Open<Runs>>, Error> {
    RUNS.get(ctx, &key.to_vec())
}

pub(crate) fn running(
    ctx: &QueryCtx,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<(Vec<Running>, Option<Vec<u8>>), Error> {
    let mut range = Range::prefix(RUNS.prefix());
    if let Some(after) = &after {
        range = range.after(RUNS.key(after));
    }
    let rows = RUNS.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut running: Vec<Running> = (rows.into_iter())
        .map(|(node, runs)| Running { node, runs })
        .collect();
    let next = cut_page(&mut running, page_size(limit)).map(|last| last.node.clone());
    Ok((running, next))
}

pub(crate) fn hosting(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Hosting>, Error> {
    let Some(node) = node(ctx, key)? else {
        return Ok(None);
    };
    let mut allowed = owner_grants(ctx, key)?;
    allowed.retain(|power| !matches!(power, Capability::Abroad | Capability::Upload));
    Ok(Some(Hosting {
        chain_places: false,
        takes: as_far_as_it_can(ctx, key, allowed.clone())?,
        allowed,
        node,
    }))
}

pub(crate) fn placers(
    ctx: &QueryCtx,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<(Vec<ProgramPlacers>, Option<String>), Error> {
    let mut range = Range::prefix(PLACERS_OF.prefix());
    if let Some(after) = &after {
        range = range.after(PLACERS_OF.key(after));
    }
    let rows = PLACERS_OF.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut placers: Vec<ProgramPlacers> = (rows.into_iter())
        .map(|(program, policy)| ProgramPlacers { program, policy })
        .collect();
    let next = cut_page(&mut placers, page_size(limit)).map(|last| last.program.clone());
    Ok((placers, next))
}

pub(crate) fn grants_of(
    ctx: &QueryCtx,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<(Vec<ProgramGrants>, Option<String>), Error> {
    let mut range = Range::prefix(GRANTS.prefix());
    if let Some(after) = &after {
        range = range.after(GRANTS.key(after));
    }
    let rows = GRANTS.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut rows: Vec<ProgramGrants> = (rows.into_iter())
        .map(|(program, grants)| ProgramGrants { program, grants })
        .collect();
    let next = cut_page(&mut rows, page_size(limit)).map(|last| last.program.clone());
    Ok((rows, next))
}

pub(crate) fn unslotted_taken_away(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = PLACED.batch(ctx, after.as_deref(), size)?;
    for (_, placed) in page.rows {
        remove(ctx, &placed.node, placed.id, &placed.program)?;
        PLACED.remove(ctx, &(placed.node.clone(), placed.id));
    }
    Ok(page.next)
}

pub(crate) fn codes_dropped(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let next = moves::clear(ctx, &[CODES.prefix()], after, size);
    if next.is_none() {
        ctx.delete(GRANTS_COPIED_KEY);
        ACCEPTS_MIGRATED.remove(ctx);
    }
    Ok(next)
}

pub(crate) fn remove(
    ctx: &ExecCtx,
    node: &[u8],
    id: PlacementId,
    program: &str,
) -> Result<(), Error> {
    take_slot(ctx, node, id, program)?;
    tell(ctx, node, program)
}

fn take_slot(ctx: &ExecCtx, node: &[u8], id: PlacementId, program: &str) -> Result<(), Error> {
    PLACED_AS.remove(ctx, &(node.to_vec(), program.to_owned()));
    PLACED_FOR.remove(ctx, &(program.to_owned(), node.to_vec()));
    TERMS.remove(ctx, &id);
    LISTED.remove(ctx, &id);
    OWNERS_SLOTS.remove(ctx, &id);
    NODE_OF.remove(ctx, &id);
    let at = (node.to_vec(), id);
    if let Some(slot) = SLOTS.get(ctx, &at)? {
        folders::leave(ctx, slot);
    }
    SLOTS.remove(ctx, &at);
    UNRUNNABLE.remove(ctx, &at);
    open_slots::forget(ctx, program, id);
    logs::ends_there(ctx, node, program)?;
    gave::ends_there(ctx, node, program)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let (from, to) = (from.to_owned(), to.to_owned());
    if !keeps(ctx, &from)? {
        return Ok(());
    }
    if keeps(ctx, &to)? {
        return Err(already_exists(format!(
            "halo already keeps rows for {to}, so {from}'s are not moved over them"
        )));
    }
    if let Some(former) = FOLLOWING.get(ctx, &from)? {
        return Err(wrong_state(format!(
            "halo is still moving slots from {former} to {from}: rename {from} once it has"
        )));
    }
    if let Some(row) = GRANTS.get(ctx, &from)? {
        GRANTS.put(ctx, &to, &row);
    }
    if let Some(grants) = OPTIONAL.get(ctx, &from)? {
        OPTIONAL.put(ctx, &to, &grants);
    }
    if let Some(policy) = PLACERS_OF.get(ctx, &from)? {
        PLACERS_OF.put(ctx, &to, &policy);
    }
    if let Some(lost) = HEARS.get(ctx, &from)? {
        HEARS.put(ctx, &to, &lost);
    }
    if let Some(code) = surplus::UNNAMED.get(ctx, &from)? {
        surplus::UNNAMED.put(ctx, &to, &code);
    }
    FOLLOWING.put(ctx, &to, &from);
    follow(ctx, to)
}

pub(crate) fn follow(ctx: &ExecCtx, to: String) -> Result<(), Error> {
    let Some(from) = FOLLOWING.get(ctx, &to)? else {
        return Ok(());
    };
    let page = PLACED_FOR.prefix_of(&from).limit(u64::from(MAX_PAGE));
    let slots = PLACED_FOR.scan(ctx, page)?;
    let slots_left = slots.len() as u64 == u64::from(MAX_PAGE);
    for ((_, node), id) in slots {
        follow_slot(ctx, &from, &to, node, id)?;
    }
    let may_left = may::follow(ctx, &from, &to)?;
    let folders_left = folders::follow(ctx, &from, &to)?;
    if slots_left || may_left || folders_left {
        return again_next_block(ctx, &Op::Follow { program: to });
    }
    forget_program(ctx, &from);
    FOLLOWING.remove(ctx, &to);
    Ok(())
}

fn follow_slot(
    ctx: &ExecCtx,
    from: &str,
    to: &str,
    node: Vec<u8>,
    id: PlacementId,
) -> Result<(), Error> {
    let (from, to) = (from.to_owned(), to.to_owned());
    PLACED_FOR.remove(ctx, &(from.clone(), node.clone()));
    PLACED_FOR.put(ctx, &(to.clone(), node.clone()), &id);
    PLACED_AS.remove(ctx, &(node.clone(), from.clone()));
    PLACED_AS.put(ctx, &(node.clone(), to.clone()), &id);
    let Some(slot) = SLOTS.get(ctx, &(node.clone(), id))? else {
        return Ok(());
    };
    open_slots::forget(ctx, &from, id);
    open_slots::note(ctx, &to, id)?;
    logs::follow(ctx, &node, &from, &to)?;
    gave::follow(ctx, &node, &from, &to)?;
    may::follow_there(ctx, &node, &from, &to)?;
    let moved = Slot {
        program: to,
        folder: Some(slot.folder.clone().unwrap_or(from)),
        ..slot
    };
    SLOTS.put(ctx, &(node, id), &moved);
    Ok(())
}

/// All that is kept of a renamed program on this one computer is under its id now, before anything there is
/// said of it.
pub(crate) fn followed(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<(), Error> {
    let Some(from) = FOLLOWING.get(ctx, &program.to_owned())? else {
        return Ok(());
    };
    folders::follow_there(ctx, &from, program, node)?;
    may::follow_there(ctx, node, &from, program)?;
    match PLACED_FOR.get(ctx, &(from.clone(), node.to_owned()))? {
        Some(id) => follow_slot(ctx, &from, program, node.to_owned(), id),
        None => Ok(()),
    }
}

fn keeps(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let program = program.to_owned();
    let row = GRANTS.get(ctx, &program)?.is_some()
        || OPTIONAL.get(ctx, &program)?.is_some()
        || PLACERS_OF.get(ctx, &program)?.is_some()
        || HEARS.get(ctx, &program)?.is_some();
    Ok(row || !placed_for(ctx, &program, None, Some(1))?.is_empty())
}

pub(crate) fn node(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Node>, Error> {
    NODES.get(ctx, &key.to_vec())
}

pub(crate) fn nodes(
    ctx: &QueryCtx,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<(Vec<Node>, Option<Vec<u8>>), Error> {
    let mut range = Range::prefix(NODES.prefix());
    if let Some(after) = &after {
        range = range.after(NODES.key(after));
    }
    let rows = NODES.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut nodes: Vec<Node> = rows.into_iter().map(|(_, node)| node).collect();
    let next = cut_page(&mut nodes, page_size(limit)).map(|last| last.key.clone());
    Ok((nodes, next))
}

pub(crate) fn nodes_of(
    ctx: &QueryCtx,
    owner: AccountNumber,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<(Vec<Node>, Option<Vec<u8>>), Error> {
    let mut range = OWNED.prefix_of(&owner);
    if let Some(after) = after {
        range = range.after(OWNED.key(&(owner, after)));
    }
    let rows = OWNED.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut nodes = Vec::with_capacity(rows.len());
    for ((_, key), _) in rows {
        nodes.push(listed_node(ctx, &key)?);
    }
    let next = cut_page(&mut nodes, page_size(limit)).map(|last| last.key.clone());
    Ok((nodes, next))
}

type AskingPage = (Vec<Open<Asking>>, Option<Vec<u8>>);

pub(crate) fn asking(
    ctx: &QueryCtx,
    account: AccountNumber,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<AskingPage, Error> {
    let mut range = ASKING.prefix_of(&account);
    if let Some(after) = after {
        range = range.after(ASKING.key(&(account, after)));
    }
    let mut keys = ASKING.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let next = cut_page(&mut keys, page_size(limit)).map(|(_, last)| last.clone());
    let mut nodes = Vec::with_capacity(keys.len());
    for (_, key) in keys {
        let came_by = INVITED.get(ctx, &key)?;
        nodes.push(Open::of(&Asking {
            since: listed_node(ctx, &key)?.since,
            starts: false,
            name: came_by.map(|came_by| came_by.name),
            key,
        }));
    }
    Ok((nodes, next))
}

pub(crate) fn askings_noted(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = NODES.batch(ctx, after.as_deref(), size)?;
    for (key, node) in page.rows {
        if let Some(waited) = waits_for(&node) {
            ASKING.insert(ctx, &(waited, key));
        }
    }
    Ok(page.next)
}

pub(crate) fn told_lacks(
    ctx: &QueryCtx,
    key: &Vec<u8>,
) -> Result<Vec<(Capability, String)>, Error> {
    Ok(LACKS.get(ctx, key)?.unwrap_or_default())
}

pub(crate) fn slots(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<PlacementId>,
    limit: Option<u32>,
) -> Result<(Vec<Granted>, Option<PlacementId>), Error> {
    let mut range = SLOTS.prefix_of(&node);
    if let Some(after) = after {
        range = range.after(SLOTS.key(&(node.clone(), after)));
    }
    let rows = SLOTS.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut slots: Vec<Slot> = rows.into_iter().map(|(_, slot)| slot).collect();
    let next = cut_page(&mut slots, page_size(limit)).map(|last| last.id);
    let mut granted = Vec::with_capacity(slots.len());
    for slot in slots {
        if let Some(grants) = grants(ctx, &slot.program)? {
            granted.push(Granted { slot, grants });
        }
    }
    Ok((granted, next))
}

pub(crate) fn held_slots(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<PlacementId>,
    limit: Option<u32>,
) -> Result<(Vec<Held>, Option<PlacementId>), Error> {
    let size = page_size(limit);
    let mut range = SLOTS.prefix_of(&node);
    if let Some(after) = after {
        range = range.after(SLOTS.key(&(node, after)));
    }
    let mut rows = Vec::new();
    for entry in ctx.scan(range.limit(u64::from(size) + 1)) {
        let (_, id) = SLOTS.key_of(&entry.key)?;
        rows.push((id, Open::<Slot>::carried(entry.value)));
    }
    let next = cut_page(&mut rows, size).map(|(id, _)| *id);
    let mut held = Vec::with_capacity(rows.len());
    for (id, slot) in rows {
        let Some(read) = slot.read() else {
            return Err(::program::corrupt(
                "slots/",
                &id.to_be_bytes(),
                "a slot no build of halo wrote",
            ));
        };
        if let Some(grants) = ctx.get(GRANTS.key(&read.program)) {
            let grants = Open::carried(grants);
            held.push(Held { id, slot, grants });
        }
    }
    Ok((held, next))
}

pub(crate) fn placements(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<PlacementId>,
    limit: Option<u32>,
) -> Result<(Vec<Placement>, Option<PlacementId>), Error> {
    let size = page_size(limit);
    let mut range = SLOTS.prefix_of(&node);
    if let Some(after) = after {
        range = range.after(SLOTS.key(&(node.clone(), after)));
    }
    let rows = SLOTS.scan(ctx, range.limit(u64::from(size) + 1))?;
    let mut slots: Vec<Slot> = rows.into_iter().map(|(_, slot)| slot).collect();
    let next = cut_page(&mut slots, size).map(|last| last.id);
    let mut placements = Vec::with_capacity(slots.len());
    for slot in slots {
        if let Some(placement) = granted(ctx, slot)? {
            placements.push(placement);
        }
    }
    Ok((placements, next))
}

pub(crate) fn slots_of(
    ctx: &QueryCtx,
    program: String,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<(Vec<Placement>, Option<Vec<u8>>), Error> {
    let size = page_size(limit);
    let mut rows = placed_for(ctx, &program, after.as_ref(), Some(u64::from(size) + 1))?;
    let next = cut_page(&mut rows, size).map(|((_, node), _)| node.clone());
    let mut admitted = Vec::new();
    let Some(code) = rostered(ctx, &program)? else {
        return Ok((admitted, next));
    };
    for ((_, node), id) in rows {
        if let Some(slot) = SLOTS.get(ctx, &(node, id))? {
            admitted.extend(granted_at(ctx, slot, code)?);
        }
    }
    Ok((admitted, next))
}

pub(crate) fn slot_of(
    ctx: &QueryCtx,
    program: String,
    node: Vec<u8>,
) -> Result<Option<Placement>, Error> {
    match placed_at(ctx, program, node)? {
        Some(id) => held(ctx, id),
        None => Ok(None),
    }
}

pub(crate) fn placed_slot(
    ctx: &QueryCtx,
    program: String,
    node: Vec<u8>,
) -> Result<Option<Slot>, Error> {
    match placed_at(ctx, program, node)? {
        Some(id) => stands(ctx, id),
        None => Ok(None),
    }
}

pub(crate) fn placed_at(
    ctx: &QueryCtx,
    program: String,
    node: Vec<u8>,
) -> Result<Option<PlacementId>, Error> {
    let following = FOLLOWING.get(ctx, &program)?;
    for program in std::iter::once(program).chain(following) {
        if let Some(id) = PLACED_FOR.get(ctx, &(program, node.clone()))? {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

pub(crate) fn placement(ctx: &QueryCtx, id: PlacementId) -> Result<Option<Placement>, Error> {
    held(ctx, id)
}

fn held(ctx: &QueryCtx, id: PlacementId) -> Result<Option<Placement>, Error> {
    match stands(ctx, id)? {
        Some(slot) => granted(ctx, slot),
        None => Ok(None),
    }
}

pub(crate) fn seated(ctx: &QueryCtx, id: PlacementId) -> Result<Option<(Vec<u8>, String)>, Error> {
    Ok(stands(ctx, id)?.map(|slot| (slot.node, slot.program)))
}

pub(crate) fn stands(ctx: &QueryCtx, id: PlacementId) -> Result<Option<Slot>, Error> {
    match NODE_OF.get(ctx, &id)? {
        Some(node) => SLOTS.get(ctx, &(node, id)),
        None => Ok(None),
    }
}

fn needs_on(
    ctx: &QueryCtx,
    node: &[u8],
) -> Result<Vec<(PlacementId, String, Vec<Capability>)>, Error> {
    let mut needs = Vec::new();
    for (_, slot) in SLOTS.scan(ctx, SLOTS.prefix_of(&node.to_vec()))? {
        let row = grants(ctx, &slot.program)?.unwrap_or_default();
        needs.push((slot.id, slot.program, row.grants));
    }
    Ok(needs)
}

pub(crate) fn page_size(limit: Option<u32>) -> u32 {
    limit.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE)
}

pub(crate) fn cut_page<T>(rows: &mut Vec<T>, size: u32) -> Option<&T> {
    let size = size as usize;
    let more = rows.len() > size;
    rows.truncate(size);
    if more { rows.last() } else { None }
}

pub(crate) fn listed_node(ctx: &QueryCtx, key: &[u8]) -> Result<Node, Error> {
    node(ctx, key)?
        .ok_or_else(|| not_found("no node is listed under that key: Nodes lists the keys, and a computer's own halo lists it once it runs"))
}

pub(crate) fn unplaced(id: PlacementId) -> Error {
    not_found(format!(
        "no placement {id}: Placements lists those of a node"
    ))
}
