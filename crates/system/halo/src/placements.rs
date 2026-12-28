//! Nodes and slots: a halo lists itself and tells what its computer can do; its owner says what it
//! runs, which grants it takes and whether the chain places there too, where each program's placers
//! or the vote place within its grants row. A slot answers its program's live code in programs.
use ::program::kernel::error_from;
use ::program::{
    Error, ExecCtx, MessageId, Outcome, QueryCtx, Range, Scheme, already_exists, invalid,
    not_found, unauthorized, unexpected_reply, wrong_state,
};

use abi::BlobId;
use abi::carrier::halo::{Granted, Held};
use abi::open::Open;
use abi::role::halo::Code;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_contract::tables::{ACCEPTS, GRANTS, OWNER_GRANTS, STARTS_AGAIN, UNRUNNABLE};
use identity_contract::{AccountNumber, AsksAccount as _, invite_proven};
use store::{Item, Map, Set};

use crate::coordinators::KEY;
use crate::owners::{self, FOR_OWNERS, OWNERS_SLOTS};
use crate::{
    Asking, Capability, Grants, HEARS, Hosting, LONGEST_COMPUTER_NAME, MAX_PAGE, NODES, Node, Op,
    PLACED_FOR, Placement, PlacementId, ProgramGrants, ProgramPlacers, Removed, Running, Runs,
    Slot, TERMS, Terms, Unrunnable, Writes, node_label,
};
use crate::{open_slots, waiting};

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
pub(crate) const CHAIN_PLACES: Map<Vec<u8>, bool> = Map::new("h/");
pub(crate) const NODES_SEEDED: Item<Vec<u8>> = Item::new("mo");
pub(crate) const NEXT_PLACEMENT: Item<PlacementId> = Item::new("np");
pub(crate) const CLAIMED: Map<u64, Vec<u8>> = Map::new("claimed/");
pub(crate) const NO_ACCOUNT: Map<Vec<u8>, String> = Map::new("no-account/");
pub(crate) const INVITED: Map<Vec<u8>, Invited> = Map::new("invited/");
pub(crate) const BESIDE: Map<Vec<u8>, Vec<u8>> = Map::new("beside/");
/// The terms a slot had as its owner turned the chain away, until the chain is let back or anyone
/// rules the slot anew.
pub(crate) const SET_ASIDE: Map<PlacementId, Option<Terms>> = Map::new("set-aside/");

/// The invite a node that waits for its owner brought, used up once they claim it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Invited {
    pub(crate) name: String,
    invite: Vec<u8>,
    proof: Vec<u8>,
}

pub(crate) enum Admitted {
    Owner(AccountNumber),
    Chain(AccountNumber),
}

impl Admitted {
    pub(crate) fn by(&self) -> AccountNumber {
        match self {
            Admitted::Owner(by) => *by,
            Admitted::Chain(by) => *by,
        }
    }
}

pub(crate) fn seed(
    ctx: &ExecCtx,
    grants: Vec<(String, Grants)>,
    optional: Vec<(String, Vec<Capability>)>,
) -> Result<(), Error> {
    for (program, row) in grants {
        needs_none_of_an_owners(&program, &row)?;
        GRANTS.put(ctx, &program, &ordered(row));
    }
    for (program, mut offered) in optional {
        offered.sort();
        offered.dedup();
        OPTIONAL.put(ctx, &program, &offered);
    }
    Ok(())
}

fn needs_none_of_an_owners(program: &str, row: &Grants) -> Result<(), Error> {
    let given = its_owners_alone(&row.grants);
    match given.is_empty() {
        true => Ok(()),
        false => Err(invalid(format!(
            "each computer's owner alone gives {} there, so no program needs it of every computer: {program} names it with ChangeOptional and runs without it where it isn't given",
            names(&given)
        ))),
    }
}

pub(crate) fn set_grants(
    ctx: &ExecCtx,
    program: String,
    grants: Option<Grants>,
) -> Result<(), Error> {
    ctx.env()
        .authority()
        .map_err(|_| voted(ctx, "a program's grants are set by the validators' vote"))?;
    let placed = slots_for(ctx, &program)?;
    let Some(grants) = grants else {
        if !placed.is_empty() {
            return Err(wrong_state(format!(
                "{program} still runs in placements {}: unplace them before clearing its grants",
                ids(&placed)
            )));
        }
        GRANTS.remove(ctx, &program);
        return Ok(());
    };
    needs_none_of_an_owners(&program, &grants)?;
    let grants = ordered(grants);
    let needed = GRANTS.get(ctx, &program)?.unwrap_or_default().grants;
    let mut refusing = Vec::new();
    for (node, _) in placed {
        let taken = takes(ctx, &node)?;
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
    let before = running_with(ctx, &program)?;
    GRANTS.put(ctx, &program, &grants);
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
    grants.sort();
    grants.dedup();
    let mut before = running_with(ctx, &program)?;
    match grants.is_empty() {
        true => OPTIONAL.remove(ctx, &program),
        false => OPTIONAL.put(ctx, &program, &grants),
    }
    for (key, id) in slots_for(ctx, &program)? {
        let Some(on) = node(ctx, &key)? else {
            continue;
        };
        if let Some(slot) = slot_past_its_owner(ctx, &on, id)? {
            remove(ctx, &key, id, &slot.program)?;
            before.retain(|(ran_on, _)| *ran_on != key);
        }
    }
    told_of_less(ctx, &program, before)
}

fn past_its_owner(
    ctx: &QueryCtx,
    node: &Node,
    program: &str,
    by: AccountNumber,
) -> Result<Vec<Capability>, Error> {
    let its_owner_places_it = node.owner == Some(by);
    let allowed = its_owners_alone(&owner_grants(ctx, &node.key)?);
    if its_owner_places_it | allowed.is_empty() {
        return Ok(Vec::new());
    }
    let mut given = optional(ctx, &ctx.runs_as(program)?)?;
    given.retain(|grant| allowed.contains(grant));
    Ok(given)
}

fn slot_past_its_owner(
    ctx: &QueryCtx,
    node: &Node,
    id: PlacementId,
) -> Result<Option<Slot>, Error> {
    let Some(slot) = stands(ctx, id)? else {
        return Ok(None);
    };
    let given = past_its_owner(ctx, node, &slot.program, slot.by)?;
    Ok((!given.is_empty()).then_some(slot))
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
    let taken = takes(ctx, &slot.node)?;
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
    let asked = programs_contract::Query::Program(program.to_owned());
    match ctx.query(programs, &asked)? {
        programs_contract::Reply::Program { entry, .. } => Ok(entry.map(|entry| entry.code)),
        _ => Err(invalid(
            "the programs role answered Program with another reply",
        )),
    }
}

fn admitted(ctx: &QueryCtx, program: &str) -> Result<Grants, Error> {
    grants(ctx, program)?.ok_or_else(|| {
        not_found(format!(
            "{program} has no grants row: the validators' vote sets one with Grants before it is placed"
        ))
    })
}

fn slots_for(ctx: &QueryCtx, program: &str) -> Result<Vec<(Vec<u8>, PlacementId)>, Error> {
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
        None => Ok(without_the_owners_word(accepts(ctx, node)?)),
    }
}

fn takes(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<Capability>, Error> {
    let can = accepts(ctx, node)?;
    let allowed = owner_grants(ctx, node)?;
    Ok(allowed
        .into_iter()
        .filter(|grant| can.contains(grant))
        .collect())
}

fn chain_places(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    Ok(CHAIN_PLACES.get(ctx, &node.to_vec())?.unwrap_or(true))
}

fn placers_of(ctx: &QueryCtx, program: &str) -> Result<Option<u64>, Error> {
    PLACERS_OF.get(ctx, &program.to_owned())
}

fn new_node_grants() -> Vec<Capability> {
    let mut grants = without_the_owners_word(Capability::BY_DEFAULT.to_vec());
    grants.retain(|grant| *grant != Capability::Shell);
    grants
}

fn without_the_owners_word(mut grants: Vec<Capability>) -> Vec<Capability> {
    grants.retain(|grant| !grant.is_its_owners_alone());
    grants
}

fn its_owners_alone(grants: &[Capability]) -> Vec<Capability> {
    let mut given = grants.to_vec();
    given.retain(|grant| grant.is_its_owners_alone());
    given
}

pub(crate) fn terms_for(node: &[u8], callers: Vec<AccountNumber>) -> Terms {
    in_order(Terms {
        labels: vec![node_label(node)],
        reserved: true,
        callers: Some(callers),
    })
}

pub(crate) fn missing(needs: &[Capability], accepted: &[Capability]) -> Vec<Capability> {
    (needs.iter())
        .filter(|grant| !accepted.contains(grant))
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

fn admit(ctx: &ExecCtx, node: &Node, program: &str) -> Result<Admitted, Error> {
    match acts_as(ctx, node, program)? {
        Some(acting) => Ok(acting),
        None => Err(not_admitted(ctx, node, program)?),
    }
}

fn acts_as(ctx: &ExecCtx, node: &Node, program: &str) -> Result<Option<Admitted>, Error> {
    let by = ctx.sender_account()?;
    let by_the_chain = match chain_places(ctx, &node.key)? {
        true => chain_admits(ctx, program, by)?,
        false => false,
    };
    if by_the_chain {
        return Ok(Some(Admitted::Chain(by)));
    }
    Ok((node.owner == Some(by)).then_some(Admitted::Owner(by)))
}

fn not_admitted(ctx: &ExecCtx, node: &Node, program: &str) -> Result<Error, Error> {
    Ok(match chain_places(ctx, &node.key)? {
        true => unauthorized(format!(
            "only node {}'s owner, {program}'s placers or the validators' vote place, unplace and rule terms of {program} there; a slot its owner places takes the owner's calls alone, and one the vote places everyone's. {}",
            abi::hex(&node.key),
            ask_its_owner_or_the_vote(ctx, node.owner)?
        )),
        false => unauthorized(format!(
            "node {} does not let the chain place on it: only its owner places, unplaces and rules terms there until the owner turns that on with Attach. {}",
            abi::hex(&node.key),
            ask_its_owner(ctx, node.owner, "this op")?
        )),
    })
}

// A computer whose owner lets the network place on it is asked for to work for everyone, which only
// the vote's slot does, so there the request at the end is the vote's. A shell stays the owner's to
// lend: the vote's slot would let every agent run commands on that computer.
fn not_to_place(ctx: &ExecCtx, node: &Node, program: &str) -> Result<Error, Error> {
    let row = grants(ctx, program)?.unwrap_or_default();
    let lends_a_shell = row.grants.contains(&Capability::Shell);
    if lends_a_shell || !chain_places(ctx, &node.key)? {
        return not_admitted(ctx, node, program);
    }
    Ok(unauthorized(format!(
        "only node {}'s owner, {program}'s placers or the validators' vote place {program} there. A slot its owner places takes the owner's calls alone, and is asked for so: {}. A slot the vote places takes everyone's, and is asked for so: {}",
        abi::hex(&node.key),
        ask_its_owner(ctx, node.owner, "this op")?,
        ctx.env().ask_to_vote(abi::role::HALO)
    )))
}

fn ask_its_owner(ctx: &ExecCtx, owner: Option<AccountNumber>, what: &str) -> Result<String, Error> {
    match owner {
        Some(owner) => ctx.ask_account_to_sign(owner, what),
        None => {
            let claimer = "its owner, once one claimed it,";
            Ok(ctx.env().ask_to_sign(claimer, what))
        }
    }
}

// a refusal ends with the request its reader sends on, so with the owner's where one signs
fn ask_its_owner_or_the_vote(ctx: &ExecCtx, owner: Option<AccountNumber>) -> Result<String, Error> {
    let asked = ask_its_owner(ctx, owner, "this op")?;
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

fn chain_admits(ctx: &QueryCtx, program: &str, by: AccountNumber) -> Result<bool, Error> {
    if ctx.env().authority().is_ok() {
        return Ok(true);
    }
    match placers_of(ctx, program)? {
        Some(policy) => admits(ctx, policy, by),
        None => Ok(false),
    }
}

fn admits(ctx: &QueryCtx, policy: u64, account: AccountNumber) -> Result<bool, Error> {
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership_contract::Query::Admits { policy, account };
    let answer = ctx.query_raw(ownership, abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        ownership_contract::Reply::Admits(admits) => Ok(admits),
        _ => Err(wrong_state("ownership answered Admits with another reply")),
    }
}

fn owned_by_sender(ctx: &ExecCtx, key: &[u8]) -> Result<Node, Error> {
    let by = ctx.sender_account()?;
    let listed = listed_node(ctx, key)?;
    match listed.owner == Some(by) {
        true => Ok(listed),
        false => Err(its_owners(ctx, &listed, "", "this op")?),
    }
}

fn its_owners(ctx: &ExecCtx, node: &Node, said: &str, what: &str) -> Result<Error, Error> {
    Ok(unauthorized(format!(
        "only node {}'s owner says which grants it takes and whether the chain places on it. {said}{}",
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

fn runs_with(
    ctx: &QueryCtx,
    program: &str,
    taken: &[Capability],
) -> Result<Vec<Capability>, Error> {
    let row = grants(ctx, program)?.unwrap_or_default();
    if !runs(&row.grants, taken) {
        return Ok(Vec::new());
    }
    Ok(row.granted(&optional(ctx, program)?, taken))
}

type RunningWith = Vec<(Vec<u8>, Vec<Capability>)>;

fn running_with(ctx: &QueryCtx, program: &str) -> Result<RunningWith, Error> {
    let mut slots = Vec::new();
    for (node, _) in slots_for(ctx, program)? {
        let with = runs_with(ctx, program, &takes(ctx, &node)?)?;
        slots.push((node, with));
    }
    Ok(slots)
}

fn told_of_less(ctx: &ExecCtx, program: &str, before: RunningWith) -> Result<(), Error> {
    for (node, had) in before {
        let has = runs_with(ctx, program, &takes(ctx, &node)?)?;
        if !missing(&had, &has).is_empty() {
            tell(ctx, &node, program)?;
        }
    }
    Ok(())
}

/// Whom a slot answers: whoever its terms take, and, where they may, its computer's owner and every
/// agent of theirs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Answers {
    pub(crate) terms: Option<Terms>,
    pub(crate) for_its_owner: bool,
}

pub(crate) fn answers(ctx: &QueryCtx, id: PlacementId) -> Result<Answers, Error> {
    Ok(Answers {
        terms: TERMS.get(ctx, &id)?,
        for_its_owner: OWNERS_SLOTS.has(ctx, &id),
    })
}

pub(crate) fn ruled_to(
    ctx: &ExecCtx,
    program: &str,
    id: PlacementId,
    answers: &Answers,
) -> Result<(), Error> {
    match &answers.terms {
        Some(terms) => TERMS.put(ctx, &id, terms),
        None => TERMS.remove(ctx, &id),
    }
    match answers.for_its_owner {
        true => OWNERS_SLOTS.insert(ctx, &id),
        false => OWNERS_SLOTS.remove(ctx, &id),
    }
    SET_ASIDE.remove(ctx, &id);
    open_slots::note(ctx, program, id)
}

pub(crate) fn rule(
    ctx: &ExecCtx,
    node: &[u8],
    id: PlacementId,
    program: &str,
    now: Answers,
) -> Result<(), Error> {
    let before = answers(ctx, id)?;
    ruled_to(ctx, program, id, &now)?;
    let same = before.for_its_owner == now.for_its_owner
        && before.terms.unwrap_or_default() == now.terms.unwrap_or_default();
    match same {
        true => Ok(()),
        false => tell(ctx, node, program),
    }
}

fn tell(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<(), Error> {
    match HEARS.get(ctx, &program.to_owned())? {
        Some(lost) => tell_by(ctx, node, program, lost),
        None => Ok(()),
    }
}

fn tell_by(ctx: &ExecCtx, node: &[u8], program: &str, lost: u8) -> Result<(), Error> {
    let fields = abi::encode(&(node.to_vec(), u64::from(MAX_PAGE)));
    let told = scheduler_contract::Op::Schedule {
        height: ctx.env().height + 1,
        target: program.into(),
        payload: [vec![lost], fields].concat(),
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
    let becomes_theirs = node.owner.is_none();
    owned_by(ctx, node, made.owner)?;
    if becomes_theirs {
        owners::started(ctx, &key, made.owner)?;
    }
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
    let told = identity_contract::Op::NodeInvited {
        key,
        name: came_by.name,
        invite: came_by.invite,
        proof: came_by.proof,
    };
    ctx.emit(identity, &told, ::program::Reply::None);
    Ok(())
}

fn whose(ctx: &ExecCtx, invite: Vec<u8>) -> Result<identity_contract::NodeInvite, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::NodeInvite { key: invite };
    let made = match ctx.query(identity.clone(), &asked)? {
        identity_contract::Reply::NodeInvite(made) => made,
        other => return Err(unexpected_reply(&identity, "NodeInvite", &other)),
    };
    let made = made.ok_or_else(|| {
        not_found(
            "no invite for a computer stands under this key: it was used, withdrawn or never made, whoever made it is suspended or revoked, or it lets a person in",
        )
    })?;
    (made.read()).ok_or_else(|| wrong_state("identity answered an invite no build of it wrote"))
}

fn row_asking(ctx: &ExecCtx, key: Vec<u8>, asks: AccountNumber) -> Result<Node, Error> {
    let asks = Some(asks);
    if let Some(listed) = node(ctx, &key)? {
        return Ok(Node { asks, ..listed });
    }
    OWNER_GRANTS.put(ctx, &key, &new_node_grants());
    CHAIN_PLACES.put(ctx, &key, &false);
    Ok(Node {
        key,
        owner: None,
        asks,
        since: ctx.env().height,
    })
}

fn owned_by(ctx: &ExecCtx, node: Node, owner: AccountNumber) -> Result<(), Error> {
    let owned = node.owner == Some(owner);
    if !owned {
        if let Some(before) = node.owner {
            OWNED.remove(ctx, &(before, node.key.clone()));
            gives_no_more(ctx, &node.key)?;
        }
        for (id, _, _) in needs_on(ctx, &node.key)? {
            SET_ASIDE.remove(ctx, &id);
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

fn gives_no_more(ctx: &ExecCtx, key: &Vec<u8>) -> Result<(), Error> {
    let before = takes(ctx, key)?;
    let allowed = without_the_owners_word(owner_grants(ctx, key)?);
    OWNER_GRANTS.put(ctx, key, &allowed);
    told_there_of_less(ctx, key, &before)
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
        owners::started(ctx, &key, by)?;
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
    let message = node_acts(ctx, key.clone(), true)?;
    CLAIMED.put(ctx, &message.seq, &key);
    Ok(())
}

fn node_acts(ctx: &ExecCtx, key: Vec<u8>, active: bool) -> Result<MessageId, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let told = identity_contract::Op::NodeAccount { key, active };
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
fn account_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::OfKey { key: key.to_vec() };
    match ctx.query(identity, &asked)? {
        identity_contract::Reply::Number(account) => Ok(account),
        _ => Err(wrong_state("identity answered OfKey with another reply")),
    }
}

pub(crate) fn describe(ctx: &ExecCtx, mut accepted: Vec<Capability>) -> Result<(), Error> {
    let key = claimed_signer(ctx)?;
    accepted.sort();
    accepted.dedup();
    let before = takes(ctx, &key)?;
    ACCEPTS.put(ctx, &key, &accepted);
    LACKS.remove(ctx, &key);
    for (told, _) in UNRUNNABLE.scan(ctx, UNRUNNABLE.prefix_of(&key))? {
        UNRUNNABLE.remove(ctx, &told);
    }
    told_there_of_less(ctx, &key, &before)
}

fn told_there_of_less(ctx: &ExecCtx, key: &[u8], before: &[Capability]) -> Result<(), Error> {
    let now = takes(ctx, key)?;
    for (_, program, _) in needs_on(ctx, key)? {
        let had = runs_with(ctx, &program, before)?;
        let has = runs_with(ctx, &program, &now)?;
        if !missing(&had, &has).is_empty() {
            tell(ctx, key, &program)?;
        }
    }
    Ok(())
}

fn claimed_signer(ctx: &ExecCtx) -> Result<Vec<u8>, Error> {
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

fn how_it_takes(ctx: &QueryCtx, node: &Vec<u8>, missing: &[Capability]) -> Result<String, Error> {
    let mut kept_back = accepts(ctx, node)?;
    kept_back.retain(|grant| missing.contains(grant));
    let allow = match kept_back.is_empty() {
        true => String::new(),
        false => format!(
            "; its owner lets it take {} with ChangeAllowed",
            names(&kept_back)
        ),
    };
    Ok(allow + &why_lacking(ctx, node, missing)?)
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
    RUNS.put(ctx, &key, &told);
    Ok(())
}

pub(crate) fn allow(
    ctx: &ExecCtx,
    node: Vec<u8>,
    mut grants: Vec<Capability>,
) -> Result<(), Error> {
    grants.sort();
    grants.dedup();
    let listed = listed_node(ctx, &node)?;
    let before = takes(ctx, &listed.key)?;
    if listed.owner != Some(ctx.sender_account()?) {
        return Err(whole_list(ctx, &listed, &before, &grants)?);
    }
    OWNER_GRANTS.put(ctx, &listed.key, &grants);
    let now = takes(ctx, &listed.key)?;
    let mut slots = Vec::new();
    for (id, program, needs) in needs_on(ctx, &listed.key)? {
        let past_them = slot_past_its_owner(ctx, &listed, id)?.is_some();
        let stays = runs(&needs, &grants) && !past_them;
        if !stays {
            remove(ctx, &listed.key, id, &program)?;
            slots.push(id);
            continue;
        }
        let had = runs_with(ctx, &program, &before)?;
        let has = runs_with(ctx, &program, &now)?;
        if !missing(&had, &has).is_empty() {
            tell(ctx, &listed.key, &program)?;
        }
    }
    let removed = Removed { slots, more: false };
    ctx.set_return_data(abi::encode(&removed));
    Ok(())
}

/// A refusal the sender carries to the owner to sign says what else its list would do there, and
/// where the list adds something, asks for the op that adds it and does nothing else.
fn whole_list(
    ctx: &ExecCtx,
    node: &Node,
    before: &[Capability],
    grants: &[Capability],
) -> Result<Error, Error> {
    let names = |grants: Vec<Capability>| -> Vec<&'static str> {
        grants.iter().map(|grant| grant.as_str()).collect()
    };
    let taken_back = names(missing(before, grants));
    if taken_back.is_empty() {
        return its_owners(ctx, node, "", "this op");
    }
    let said = format!(
        "Allow replaces the whole list, so this one would take back {} there: ChangeAllowed adds or takes back what it names and leaves the rest. ",
        taken_back.join(", ")
    );
    let added = names(missing(grants, before));
    let what = match added.is_empty() {
        true => "this op".to_owned(),
        false => format!(
            r#"{{"change_allowed":{{"node":"{}","add":{added:?},"remove":[]}}}} in its place"#,
            abi::hex(&node.key)
        ),
    };
    its_owners(ctx, node, &said, &what)
}

pub(crate) fn attach(ctx: &ExecCtx, node: Vec<u8>, attached: bool) -> Result<(), Error> {
    let listed = owned_by_sender(ctx, &node)?;
    let was_on = chain_places(ctx, &listed.key)?;
    CHAIN_PLACES.put(ctx, &listed.key, &attached);
    for (id, program, _) in needs_on(ctx, &listed.key)? {
        match attached {
            true => take_up(ctx, &listed.key, id, &program)?,
            false => set_aside(ctx, &listed.key, id, &program, was_on)?,
        }
    }
    Ok(())
}

fn take_up(ctx: &ExecCtx, node: &[u8], id: PlacementId, program: &str) -> Result<(), Error> {
    let Some(terms) = SET_ASIDE.get(ctx, &id)? else {
        return Ok(());
    };
    let now = Answers {
        terms,
        ..answers(ctx, id)?
    };
    rule(ctx, node, id, program, now)
}

fn set_aside(
    ctx: &ExecCtx,
    node: &[u8],
    id: PlacementId,
    program: &str,
    was_on: bool,
) -> Result<(), Error> {
    let Answers {
        terms,
        for_its_owner,
    } = answers(ctx, id)?;
    let aside = match was_on {
        true => Some(terms),
        false => SET_ASIDE.get(ctx, &id)?,
    };
    let named = match for_its_owner {
        true => Vec::new(),
        false => vec![ctx.sender_account()?],
    };
    let now = Answers {
        terms: Some(terms_for(node, named)),
        for_its_owner,
    };
    rule(ctx, node, id, program, now)?;
    if let Some(aside) = aside {
        SET_ASIDE.put(ctx, &id, &aside);
    }
    Ok(())
}

/// The node's halo follows the row: a height later than it started at ends it, and its process runs
/// its program anew.
pub(crate) fn start_again(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let listed = listed_node(ctx, &key)?;
    let is_let_in = match listed.owner {
        Some(owner) => owners::lets_in(ctx, owner, by)?,
        None => false,
    };
    if !is_let_in {
        return Err(unauthorized(format!(
            "only node {}'s owner, every agent of theirs and whoever they lend their computers to (LendTo) have it start again. {}",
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
            ask_its_owner_or_the_vote(ctx, listed.owner)?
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
            let taken_out = valset_contract::Op::TakenOut { key: key.clone() };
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
            book_itself(ctx, &Op::TakeOut { node: key })?;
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
        ask_its_owner_or_the_vote(ctx, owners.first().copied())?
    )))
}

fn is_a_member(ctx: &QueryCtx, key: &[u8]) -> Result<bool, Error> {
    let validators = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let asked = valset_contract::Query::Membership { key: key.to_vec() };
    match ctx.query(validators, &asked)? {
        valset_contract::Reply::Membership(held) => Ok(held.is_some()),
        _ => Err(wrong_state(
            "the validators role answered Membership with another reply",
        )),
    }
}

fn book_itself(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    let next = scheduler_contract::Op::Schedule {
        height: ctx.env().height + 1,
        target: ctx.env().program.clone(),
        payload: abi::encode(op),
    };
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.emit(scheduler, &next, ::program::Reply::None);
    Ok(())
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
        take_slot(ctx, &slot.node, slot.id, &slot.program);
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
    node_acts(ctx, key, false)?;
    Ok(removed)
}

pub(crate) fn forget(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    if let Some(waited) = node(ctx, &key)?.as_ref().and_then(waits_for) {
        ASKING.remove(ctx, &(waited, key.clone()));
    }
    ACCEPTS.remove(ctx, &key);
    LACKS.remove(ctx, &key);
    RUNS.remove(ctx, &key);
    STARTS_AGAIN.remove(ctx, &key);
    OWNER_GRANTS.remove(ctx, &key);
    CHAIN_PLACES.remove(ctx, &key);
    NO_ACCOUNT.remove(ctx, &key);
    INVITED.remove(ctx, &key);
    NODES.remove(ctx, &key);
    forget_other_key(ctx, &key)
}

fn tell_it_is_gone(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    for (program, lost) in HEARS.all(ctx)? {
        if rostered(ctx, &program)?.is_some() {
            tell_by(ctx, node, &program, lost)?;
        }
    }
    Ok(())
}

pub(crate) fn may_place(
    ctx: &ExecCtx,
    node: &[u8],
    program: &str,
) -> Result<(Node, Admitted), Error> {
    let listed = listed_node(ctx, node)?;
    if program.is_empty() {
        return Err(invalid("a slot names the program whose live code it runs"));
    }
    let Some(acting) = acts_as(ctx, &listed, program)? else {
        return Err(not_to_place(ctx, &listed, program)?);
    };
    let given = past_its_owner(ctx, &listed, program, acting.by())?;
    match given.is_empty() {
        true => Ok((listed, acting)),
        false => Err(unauthorized(format!(
            "node {}'s owner allows {} there, which {program} is offered and only a program they place themselves has, so the owner alone places it: {}",
            abi::hex(&listed.key),
            names(&given),
            ask_its_owner(ctx, listed.owner, "this op")?
        ))),
    }
}

pub(crate) fn place_on(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    folder: Option<String>,
) -> Result<(), Error> {
    let (_, acting) = may_place(ctx, &node, &program)?;
    if let Some(folder) = &folder {
        one_folder_name(folder)?;
    }
    node_takes(ctx, &node, &program)?;
    let held = held_id(ctx, &node, &program)?;
    if let Some(id) = held {
        let stands = SLOTS.get(ctx, &(node.clone(), id))?;
        if stands.is_some_and(|slot| slot.folder == folder) {
            return Ok(());
        }
    }
    let slot = Slot {
        id: numbered(ctx, held)?,
        node,
        program,
        folder,
        by: acting.by(),
        since: ctx.env().height,
    };
    seat(ctx, &slot);
    match acting {
        Admitted::Owner(owner) if held.is_none() => {
            let its_owners = Answers {
                terms: Some(terms_for(&slot.node, vec![owner])),
                for_its_owner: false,
            };
            ruled_to(ctx, &slot.program, slot.id, &its_owners)
        }
        _ => open_slots::note(ctx, &slot.program, slot.id),
    }
}

pub(crate) fn node_takes(ctx: &ExecCtx, node: &Vec<u8>, program: &str) -> Result<(), Error> {
    let row = admitted(ctx, program)?;
    let missing = missing(&row.grants, &takes(ctx, node)?);
    if missing.is_empty() {
        return Ok(());
    }
    Err(invalid(format!(
        "node {} takes no {} (its owner's grants within what its computer can do), which {program}'s grants row names{}",
        abi::hex(node),
        names(&missing),
        how_it_takes(ctx, node, &missing)?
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

fn one_folder_name(folder: &str) -> Result<(), Error> {
    let separated = folder.contains(['/', '\\']);
    let relative = ["", ".", ".."].contains(&folder);
    match separated || relative {
        false => Ok(()),
        true => Err(invalid(format!(
            "folder {folder:?} is not one folder name: a slot's folder sits under its computer's own root"
        ))),
    }
}

pub(crate) fn set_terms(ctx: &ExecCtx, id: PlacementId, now: Answers) -> Result<(), Error> {
    let (node, program) = seated(ctx, id)?.ok_or_else(|| unplaced(id))?;
    let listed = listed_node(ctx, &node)?;
    let now = Answers {
        terms: now.terms.map(in_order),
        ..now
    };
    let acting = acts_as(ctx, &listed, &program)?;
    let by_the_chain = matches!(acting, Some(Admitted::Chain(_)));
    let ruled = ruled(ctx, id)?;
    let within_its_owners_say = by_the_chain || only_callers_change(&ruled, &now);
    if !within_its_owners_say {
        return Err(the_chains_to_rule(ctx, &node, &ruled)?);
    }
    if acting.is_none() {
        return Err(not_admitted(ctx, &listed, &program)?);
    }
    let unnamed =
        (now.terms.as_ref()).is_some_and(|terms| terms.reserved && terms.labels.is_empty());
    if unnamed {
        return Err(invalid(
            "a reserved slot names at least one label a want may name it by",
        ));
    }
    rule(ctx, &node, id, &program, now)
}

pub(crate) fn in_order(mut terms: Terms) -> Terms {
    terms.labels.sort();
    terms.labels.dedup();
    if let Some(callers) = terms.callers.as_mut() {
        callers.sort();
        callers.dedup();
    }
    terms
}

fn only_callers_change(ruled: &Terms, asked: &Answers) -> bool {
    let answers_its_owner = asked.for_its_owner;
    asked.terms.as_ref().is_some_and(|asked| {
        let named = asked.callers.as_ref().map(Vec::len);
        let names_callers = named.is_some_and(|named| named > 0 || answers_its_owner);
        asked.labels == ruled.labels && asked.reserved == ruled.reserved && names_callers
    })
}

pub(crate) fn ruled(ctx: &QueryCtx, id: PlacementId) -> Result<Terms, Error> {
    Ok(TERMS.get(ctx, &id)?.unwrap_or_default())
}

// what the owner may not change is asked of the vote, since a request to the owner would only fail
fn the_chains_to_rule(ctx: &ExecCtx, node: &[u8], ruled: &Terms) -> Result<Error, Error> {
    let why = format!(
        "a node's owner changes only a slot's callers, to one or more accounts, as ChangeTerms does and leaves the rest: its labels {:?}, reserved {} and calls from anyone are the chain's to rule, on a node that lets the chain place",
        ruled.labels, ruled.reserved
    );
    Ok(match chain_places(ctx, node)? {
        true => voted(ctx, &why),
        false => unauthorized(why),
    })
}

pub(crate) fn terms(ctx: &QueryCtx, id: PlacementId) -> Result<Option<Terms>, Error> {
    TERMS.get(ctx, &id)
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
    Ok(Some(Hosting {
        chain_places: chain_places(ctx, key)?,
        allowed: owner_grants(ctx, key)?,
        takes: takes(ctx, key)?,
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

pub(crate) fn owners_seeded(ctx: &ExecCtx, size: u64) -> Result<bool, Error> {
    let mut range = Range::prefix(NODES.prefix());
    if let Some(after) = NODES_SEEDED.get(ctx)? {
        range = range.after(NODES.key(&after));
    }
    let rows = NODES.scan(ctx, range.limit(size))?;
    let left = rows.len() as u64 == size;
    let last = rows.last().map(|(key, _)| key.clone());
    for (key, _) in rows {
        let unseeded = OWNER_GRANTS.get(ctx, &key)?.is_none();
        if unseeded {
            OWNER_GRANTS.put(ctx, &key, &owner_grants(ctx, &key)?);
        }
        let unswitched = CHAIN_PLACES.get(ctx, &key)?.is_none();
        if unswitched {
            CHAIN_PLACES.put(ctx, &key, &true);
        }
    }
    if let Some(last) = last {
        NODES_SEEDED.put(ctx, &last);
    }
    Ok(left)
}

fn remove(ctx: &ExecCtx, node: &[u8], id: PlacementId, program: &str) -> Result<(), Error> {
    take_slot(ctx, node, id, program);
    tell(ctx, node, program)
}

fn take_slot(ctx: &ExecCtx, node: &[u8], id: PlacementId, program: &str) {
    PLACED_AS.remove(ctx, &(node.to_vec(), program.to_owned()));
    PLACED_FOR.remove(ctx, &(program.to_owned(), node.to_vec()));
    TERMS.remove(ctx, &id);
    OWNERS_SLOTS.remove(ctx, &id);
    SET_ASIDE.remove(ctx, &id);
    NODE_OF.remove(ctx, &id);
    SLOTS.remove(ctx, &(node.to_vec(), id));
    UNRUNNABLE.remove(ctx, &(node.to_vec(), id));
    open_slots::forget(ctx, program, id);
}

pub(crate) fn unplace(ctx: &ExecCtx, id: PlacementId) -> Result<(), Error> {
    let Some((node, program)) = seated(ctx, id)? else {
        let gone_already = id < NEXT_PLACEMENT.get(ctx)?.unwrap_or(0);
        return match gone_already {
            true => Ok(()),
            false => Err(unplaced(id)),
        };
    };
    let by_its_node = ctx.env().signer().is_ok_and(|key| key == node);
    if !by_its_node {
        let listed = listed_node(ctx, &node)?;
        admit(ctx, &listed, &program)?;
    }
    remove(ctx, &node, id, &program)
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
    if let Some(starts) = FOR_OWNERS.get(ctx, &from)? {
        FOR_OWNERS.put(ctx, &to, &starts);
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
    let left = slots.len() as u64 == u64::from(MAX_PAGE);
    for ((_, node), id) in slots {
        follow_slot(ctx, &from, &to, node, id)?;
    }
    if left {
        return book_itself(ctx, &Op::Follow { program: to });
    }
    GRANTS.remove(ctx, &from);
    OPTIONAL.remove(ctx, &from);
    PLACERS_OF.remove(ctx, &from);
    HEARS.remove(ctx, &from);
    FOR_OWNERS.remove(ctx, &from);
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
    let moved = Slot {
        program: to,
        folder: Some(slot.folder.clone().unwrap_or(from)),
        ..slot
    };
    SLOTS.put(ctx, &(node, id), &moved);
    Ok(())
}

fn followed(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<(), Error> {
    let Some(from) = FOLLOWING.get(ctx, &program.to_owned())? else {
        return Ok(());
    };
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
        || HEARS.get(ctx, &program)?.is_some()
        || FOR_OWNERS.get(ctx, &program)?.is_some();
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
            starts: came_by.is_some(),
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

fn listed_node(ctx: &QueryCtx, key: &[u8]) -> Result<Node, Error> {
    node(ctx, key)?
        .ok_or_else(|| not_found("no node is listed under that key: Nodes lists the keys, and a computer's own halo lists it once it runs"))
}

fn unplaced(id: PlacementId) -> Error {
    not_found(format!(
        "no placement {id}: Placements lists those of a node"
    ))
}
