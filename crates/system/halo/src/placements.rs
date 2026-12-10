//! Nodes and slots: a halo lists itself and tells what its computer can do; its owner says what it
//! runs, which grants it takes and whether the chain places there too, where each program's placers
//! or the vote place within its grants row. A slot answers its program's live code in programs.

use ::program::kernel::error_from;
use ::program::{
    Error, ExecCtx, QueryCtx, Range, already_exists, invalid, not_found, unauthorized, wrong_state,
};
use abi::BlobId;
use abi::carrier::halo::{Granted, Running};
use identity_contract::AccountNumber;
use programs_contract::held_code;
use store::{Item, Map};

use crate::{
    Approved, Capability, Code, Grants, Hosting, MAX_PAGE, Migrated, Moved, Node, Placement,
    PlacementId, ProgramGrants, ProgramPlacers, Slot, Terms,
};

pub const NODES: Map<Vec<u8>, Node> = Map::new("n/");
const SLOTS: Map<(Vec<u8>, PlacementId), Slot> = Map::new(abi::role::halo::SLOTS);
pub(crate) const PLACED: Map<(Vec<u8>, PlacementId), Placement> = Map::new("p/");
pub(crate) const NODE_OF: Map<PlacementId, Vec<u8>> = Map::new("i/");
const OWNED: Map<(AccountNumber, Vec<u8>), u64> = Map::new("o/");
pub(crate) const PLACED_AS: Map<(Vec<u8>, String), PlacementId> = Map::new("a/");
pub const PLACED_FOR: Map<(String, Vec<u8>), PlacementId> = Map::new("g/");
const CODES: Map<String, Code> = Map::new(abi::role::halo::CODES);
const OPTIONAL: Map<String, Vec<Capability>> = Map::new(abi::role::halo::OPTIONAL);
const GRANTS: Map<String, Grants> = Map::new(abi::role::halo::GRANTS);
const GRANTS_COPIED: Item<String> = Item::new("rc");
const ACCEPTS: Map<Vec<u8>, Vec<Capability>> = Map::new("m/");
pub(crate) const ACCEPTS_AS_WRITTEN: Map<Vec<u8>, Vec<u8>> = Map::new("m/");
const ACCEPTS_MIGRATED: Item<Vec<u8>> = Item::new("ma");
const LISTEN_AS_WRITTEN: u8 = 7;
pub const TERMS: Map<PlacementId, Terms> = Map::new("t/");
const PLACERS_KEY: &str = "placers";
pub(crate) const PLACERS: Item<u64> = Item::new(PLACERS_KEY);
pub(crate) const PLACERS_OF: Map<String, u64> = Map::new("y/");
const PLACERS_MOVED_KEY: &str = "mp";
const PLACERS_MOVED: Item<String> = Item::new(PLACERS_MOVED_KEY);
pub(crate) const OWNER_GRANTS: Map<Vec<u8>, Vec<Capability>> = Map::new("w/");
pub(crate) const CHAIN_PLACES: Map<Vec<u8>, bool> = Map::new("h/");
const NODES_SEEDED: Item<Vec<u8>> = Item::new("mo");
const NEXT_PLACEMENT: Item<PlacementId> = Item::new("np");

enum Admitted {
    Owner(AccountNumber),
    Chain(AccountNumber),
}

impl Admitted {
    fn by(&self) -> AccountNumber {
        match self {
            Admitted::Owner(by) => *by,
            Admitted::Chain(by) => *by,
        }
    }
}

pub(crate) fn seed(
    ctx: &ExecCtx,
    codes: Vec<(String, Code)>,
    grants: Vec<(String, Grants)>,
) -> Result<(), Error> {
    for (program, code) in codes {
        CODES.put(ctx, &program, &code);
    }
    for (program, row) in grants {
        GRANTS.put(ctx, &program, &ordered(row));
    }
    Ok(())
}

pub(crate) fn set_grants(
    ctx: &ExecCtx,
    program: String,
    grants: Option<Grants>,
) -> Result<(), Error> {
    ctx.env()
        .authority()
        .map_err(|_| unauthorized("a program's grants are set by the validators' vote"))?;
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
    let grants = ordered(grants);
    let mut refusing = Vec::new();
    for (node, _) in placed {
        let missing = missing(&grants.grants, &takes(ctx, &node)?);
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
    GRANTS.put(ctx, &program, &grants);
    Ok(())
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

pub(crate) fn set_code(ctx: &ExecCtx, program: String, code: Option<Code>) -> Result<(), Error> {
    ctx.env()
        .authority()
        .map_err(|_| unauthorized("a program's halo code is set by the validators' vote"))?;
    let placed = slots_for(ctx, &program)?;
    let Some(mut code) = code else {
        if !placed.is_empty() {
            return Err(wrong_state(format!(
                "{program} still runs in placements {}: unplace them before clearing its code",
                ids(&placed)
            )));
        }
        if unmoved(ctx)? {
            return Err(wrong_state(format!(
                "placements kept in the old shape have not all moved to slots: Migrate them before clearing {program}'s code"
            )));
        }
        CODES.remove(ctx, &program);
        return Ok(());
    };
    code.grants.sort();
    code.grants.dedup();
    held_code(ctx, code.code)?;
    let mut refusing = Vec::new();
    for (node, _) in placed {
        let missing = missing(&code.grants, &takes(ctx, &node)?);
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
            "{program}'s new code needs grants nodes it runs on do not take: {}",
            refusing.join("; ")
        )));
    }
    CODES.put(ctx, &program, &code);
    Ok(())
}

pub(crate) fn set_optional(
    ctx: &ExecCtx,
    program: String,
    mut grants: Vec<Capability>,
) -> Result<(), Error> {
    ctx.env().authority().map_err(|_| {
        unauthorized("a program's optional halo grants are set by the validators' vote")
    })?;
    grants.sort();
    grants.dedup();
    if grants.is_empty() {
        OPTIONAL.remove(ctx, &program);
        return Ok(());
    }
    OPTIONAL.put(ctx, &program, &grants);
    Ok(())
}

pub(crate) fn optional(ctx: &QueryCtx, program: &str) -> Result<Vec<Capability>, Error> {
    Ok(OPTIONAL.get(ctx, &program.to_owned())?.unwrap_or_default())
}

fn granted(ctx: &QueryCtx, slot: Slot) -> Result<Option<Placement>, Error> {
    let Some(row) = grants(ctx, &slot.program)? else {
        return Ok(None);
    };
    let Some(code) = rostered(ctx, &slot.program)? else {
        return Ok(None);
    };
    let offered = optional(ctx, &slot.program)?;
    let grants = row.granted(&offered, &takes(ctx, &slot.node)?);
    Ok(Some(slot.placed(code, grants)))
}

fn rostered(ctx: &QueryCtx, program: &str) -> Result<Option<BlobId>, Error> {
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

pub(crate) fn code(ctx: &QueryCtx, program: &str) -> Result<Option<Code>, Error> {
    CODES.get(ctx, &program.to_owned())
}

fn approved(ctx: &QueryCtx, program: &str) -> Result<Code, Error> {
    code(ctx, program)?.ok_or_else(|| {
        not_found(format!(
            "no halo code is approved for {program}: the validators' vote approves it with Code first"
        ))
    })
}

pub(crate) fn codes(
    ctx: &QueryCtx,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<(Vec<Approved>, Option<String>), Error> {
    let mut range = Range::prefix(CODES.prefix());
    if let Some(after) = &after {
        range = range.after(CODES.key(after));
    }
    let rows = CODES.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut codes: Vec<Approved> = (rows.into_iter())
        .map(|(program, code)| Approved { program, code })
        .collect();
    let next = cut_page(&mut codes, page_size(limit)).map(|last| last.program.clone());
    Ok((codes, next))
}

fn slots_for(ctx: &QueryCtx, program: &str) -> Result<Vec<(Vec<u8>, PlacementId)>, Error> {
    let rows = PLACED_FOR.scan(ctx, PLACED_FOR.prefix_of(&program.to_owned()))?;
    Ok(rows.into_iter().map(|((_, node), id)| (node, id)).collect())
}

fn ids(placed: &[(Vec<u8>, PlacementId)]) -> String {
    let ids: Vec<String> = placed.iter().map(|(_, id)| id.to_string()).collect();
    ids.join(", ")
}

fn accepts(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<Capability>, Error> {
    let told = ACCEPTS.get(ctx, &node.to_vec())?;
    Ok(told.unwrap_or_else(|| Capability::BY_DEFAULT.to_vec()))
}

fn owner_grants(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<Capability>, Error> {
    match OWNER_GRANTS.get(ctx, &node.to_vec())? {
        Some(grants) => Ok(grants),
        None => accepts(ctx, node),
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
    if let Some(policy) = PLACERS_OF.get(ctx, &program.to_owned())? {
        return Ok(Some(policy));
    }
    PLACERS.get(ctx)
}

fn new_node_grants() -> Vec<Capability> {
    (Capability::BY_DEFAULT.into_iter())
        .filter(|grant| *grant != Capability::Shell)
        .collect()
}

pub fn node_label(node: &[u8]) -> String {
    format!("node={}", abi::hex(node))
}

fn owners_terms(node: &[u8], owner: AccountNumber) -> Terms {
    Terms {
        labels: vec![node_label(node)],
        reserved: true,
        callers: Some(vec![owner]),
    }
}

fn missing(needs: &[Capability], accepted: &[Capability]) -> Vec<Capability> {
    (needs.iter())
        .filter(|grant| !accepted.contains(grant))
        .copied()
        .collect()
}

fn names(grants: &[Capability]) -> String {
    let names: Vec<&str> = grants.iter().map(|grant| grant.as_str()).collect();
    names.join(", ")
}

fn admit(ctx: &ExecCtx, node: &Node, program: &str) -> Result<Admitted, Error> {
    let by = ctx.sender_account()?;
    let attached = chain_places(ctx, &node.key)?;
    let by_the_chain = match attached {
        true => chain_admits(ctx, program, by)?,
        false => false,
    };
    if by_the_chain {
        return Ok(Admitted::Chain(by));
    }
    if node.owner == Some(by) {
        return Ok(Admitted::Owner(by));
    }
    Err(match attached {
        true => unauthorized(format!(
            "only node {}'s owner, {program}'s placers or the validators' vote place, unplace and rule terms of {program} there",
            abi::hex(&node.key)
        )),
        false => unauthorized(format!(
            "node {} does not let the chain place on it: only its owner places, unplaces and rules terms there until the owner turns that on with Attach",
            abi::hex(&node.key)
        )),
    })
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
        false => Err(unauthorized(format!(
            "only node {}'s owner says which grants it takes and whether the chain places on it",
            abi::hex(key)
        ))),
    }
}

pub(crate) fn retired_placers() -> Result<(), Error> {
    Err(invalid(
        "placers are named per program now: PlacersOf names one program's, by the validators' vote or that program itself",
    ))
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
        return Err(unauthorized(format!(
            "{program}'s placers are named by the validators' vote or by {program} itself"
        )));
    }
    match policy {
        Some(policy) => PLACERS_OF.put(ctx, &program, &policy),
        None => PLACERS_OF.remove(ctx, &program),
    }
    Ok(())
}

pub(crate) fn register(ctx: &ExecCtx, asks: AccountNumber) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let node = match node(ctx, &key)? {
        Some(listed) => Node {
            asks: Some(asks),
            ..listed
        },
        None => {
            OWNER_GRANTS.put(ctx, &key, &new_node_grants());
            CHAIN_PLACES.put(ctx, &key, &false);
            Node {
                key,
                owner: None,
                asks: Some(asks),
                since: ctx.env().height,
            }
        }
    };
    NODES.put(ctx, &node.key, &node);
    Ok(())
}

pub(crate) fn claim(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let listed = listed_node(ctx, &key)?;
    if listed.asks != Some(by) {
        return Err(unauthorized(format!(
            "node {} does not ask account {by} to claim it: its own Register names who it asks",
            abi::hex(&key)
        )));
    }
    if listed.owner != Some(by) {
        if let Some(owner) = listed.owner {
            OWNED.remove(ctx, &(owner, key.clone()));
        }
        OWNED.put(ctx, &(by, key.clone()), &listed.since);
    }
    let node = Node {
        owner: Some(by),
        asks: None,
        ..listed
    };
    NODES.put(ctx, &node.key, &node);
    Ok(())
}

pub(crate) fn describe(ctx: &ExecCtx, mut accepted: Vec<Capability>) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    listed_node(ctx, &key)?;
    accepted.sort();
    accepted.dedup();
    ACCEPTS.put(ctx, &key, &accepted);
    drop_untaken(ctx, &key)
}

pub(crate) fn allow(
    ctx: &ExecCtx,
    node: Vec<u8>,
    mut grants: Vec<Capability>,
) -> Result<(), Error> {
    let listed = owned_by_sender(ctx, &node)?;
    grants.sort();
    grants.dedup();
    OWNER_GRANTS.put(ctx, &listed.key, &grants);
    drop_untaken(ctx, &listed.key)
}

pub(crate) fn attach(ctx: &ExecCtx, node: Vec<u8>, attached: bool) -> Result<(), Error> {
    let listed = owned_by_sender(ctx, &node)?;
    CHAIN_PLACES.put(ctx, &listed.key, &attached);
    if attached {
        return Ok(());
    }
    let owner = ctx.sender_account()?;
    for (id, _, _) in needs_on(ctx, &listed.key)? {
        TERMS.put(ctx, &id, &owners_terms(&listed.key, owner));
    }
    Ok(())
}

fn drop_untaken(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    let taken = takes(ctx, node)?;
    for (id, program, needs) in needs_on(ctx, node)? {
        if !missing(&needs, &taken).is_empty() {
            remove(ctx, node, id, &program)?;
        }
    }
    Ok(())
}

pub(crate) fn leave(ctx: &ExecCtx) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let listed = listed_node(ctx, &key)?;
    let page = u64::from(MAX_PAGE);
    let slots = SLOTS.scan(ctx, SLOTS.prefix_of(&key).limit(page + 1))?;
    let mut more = slots.len() as u64 > page;
    for (_, slot) in slots.into_iter().take(MAX_PAGE as usize) {
        remove(ctx, &slot.node, slot.id, &slot.program)?;
    }
    if !more {
        let old = PLACED.scan(ctx, PLACED.prefix_of(&key).limit(page + 1))?;
        more = old.len() as u64 > page;
        for (_, placed) in old.into_iter().take(MAX_PAGE as usize) {
            remove(ctx, &placed.node, placed.id, &placed.program)?;
        }
    }
    if more {
        return Ok(());
    }
    if let Some(owner) = listed.owner {
        OWNED.remove(ctx, &(owner, key.clone()));
    }
    ACCEPTS.remove(ctx, &key);
    OWNER_GRANTS.remove(ctx, &key);
    CHAIN_PLACES.remove(ctx, &key);
    NODES.remove(ctx, &key);
    Ok(())
}

pub(crate) fn place_on(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    folder: Option<String>,
) -> Result<(), Error> {
    let listed = listed_node(ctx, &node)?;
    if program.is_empty() {
        return Err(invalid("a slot names the program whose live code it runs"));
    }
    let acting = admit(ctx, &listed, &program)?;
    if let Some(folder) = &folder {
        one_folder_name(folder)?;
    }
    let row = admitted(ctx, &program)?;
    let missing = missing(&row.grants, &takes(ctx, &node)?);
    if !missing.is_empty() {
        return Err(invalid(format!(
            "node {} takes no {} (its owner's grants within what its computer can do), which {program}'s grants row names",
            abi::hex(&node),
            names(&missing)
        )));
    }
    let held = PLACED_AS.get(ctx, &(node.clone(), program.clone()))?;
    let fresh = held.is_none();
    let id = match held {
        Some(id) => {
            PLACED.remove(ctx, &(node.clone(), id));
            id
        }
        None => {
            let id = NEXT_PLACEMENT.get(ctx)?.unwrap_or(0);
            NEXT_PLACEMENT.put(ctx, &(id + 1));
            id
        }
    };
    let slot = Slot {
        id,
        node,
        program,
        folder,
        by: acting.by(),
        since: ctx.env().height,
    };
    NODE_OF.put(ctx, &id, &slot.node);
    PLACED_AS.put(ctx, &(slot.node.clone(), slot.program.clone()), &id);
    PLACED_FOR.put(ctx, &(slot.program.clone(), slot.node.clone()), &id);
    SLOTS.put(ctx, &(slot.node.clone(), id), &slot);
    let owners = match acting {
        Admitted::Owner(owner) if fresh => Some(owner),
        _ => None,
    };
    if let Some(owner) = owners {
        TERMS.put(ctx, &id, &owners_terms(&slot.node, owner));
    }
    Ok(())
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

pub(crate) fn set_terms(ctx: &ExecCtx, id: PlacementId, terms: Option<Terms>) -> Result<(), Error> {
    let (node, program) = seated(ctx, id)?.ok_or_else(|| unplaced(id))?;
    let listed = listed_node(ctx, &node)?;
    let acting = admit(ctx, &listed, &program)?;
    let Some(mut terms) = terms else {
        if let Admitted::Owner(_) = acting {
            return Err(owners_terms_refused());
        }
        TERMS.remove(ctx, &id);
        return Ok(());
    };
    terms.labels.sort();
    terms.labels.dedup();
    if let Some(callers) = terms.callers.as_mut() {
        callers.sort();
        callers.dedup();
    }
    let unnamed = terms.reserved && terms.labels.is_empty();
    if unnamed {
        return Err(invalid(
            "a reserved slot names at least one label a want may name it by",
        ));
    }
    if let Admitted::Owner(_) = acting {
        only_callers_change(ctx, id, &terms)?;
    }
    TERMS.put(ctx, &id, &terms);
    Ok(())
}

fn only_callers_change(ctx: &QueryCtx, id: PlacementId, asked: &Terms) -> Result<(), Error> {
    let ruled = TERMS.get(ctx, &id)?.unwrap_or_default();
    let same_labels = asked.labels == ruled.labels;
    let same_reserved = asked.reserved == ruled.reserved;
    let names_callers = (asked.callers.as_ref()).is_some_and(|callers| !callers.is_empty());
    match same_labels & same_reserved & names_callers {
        true => Ok(()),
        false => Err(owners_terms_refused()),
    }
}

fn owners_terms_refused() -> Error {
    unauthorized(
        "a node's owner changes only a slot's callers, to one or more accounts: its labels, whether it is reserved and calls from anyone are the chain's to rule, on a node that lets the chain place",
    )
}

pub(crate) fn terms(ctx: &QueryCtx, id: PlacementId) -> Result<Option<Terms>, Error> {
    TERMS.get(ctx, &id)
}

pub(crate) fn machine(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Vec<Capability>>, Error> {
    ACCEPTS.get(ctx, &key.to_vec())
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

pub(crate) fn migrate(ctx: &ExecCtx, limit: u32) -> Result<(), Error> {
    let size = u64::from(page_size(Some(limit)));
    let rows = PLACED.scan(ctx, Range::prefix(PLACED.prefix()).limit(size))?;
    let placed_all = (rows.len() as u64) < size;
    let mut migrated = Vec::with_capacity(rows.len());
    for (_, placed) in rows {
        let moved = moved(ctx, &placed)?;
        match moved {
            Moved::Unplaced { .. } => remove(ctx, &placed.node, placed.id, &placed.program)?,
            Moved::Same | Moved::Recoded { .. } => {
                let slot = Slot {
                    id: placed.id,
                    node: placed.node.clone(),
                    program: placed.program.clone(),
                    folder: placed.folder.clone(),
                    by: placed.by,
                    since: placed.since,
                };
                PLACED.remove(ctx, &(slot.node.clone(), slot.id));
                PLACED_FOR.put(ctx, &(slot.program.clone(), slot.node.clone()), &slot.id);
                SLOTS.put(ctx, &(slot.node.clone(), slot.id), &slot);
            }
        }
        migrated.push(Migrated {
            id: placed.id,
            node: placed.node,
            program: placed.program,
            moved,
        });
    }
    if placed_all {
        accepts_without_listen(ctx, size)?;
        grants_from_codes(ctx, size)?;
        placers_per_program(ctx, size)?;
        owners_seeded(ctx, size)?;
    }
    ctx.set_return_data(abi::encode(&migrated));
    Ok(())
}

fn grants_from_codes(ctx: &ExecCtx, size: u64) -> Result<(), Error> {
    let mut range = Range::prefix(CODES.prefix());
    if let Some(after) = GRANTS_COPIED.get(ctx)? {
        range = range.after(CODES.key(&after));
    }
    let rows = CODES.scan(ctx, range.limit(size))?;
    let last = rows.last().map(|(program, _)| program.clone());
    for (program, code) in rows {
        if GRANTS.get(ctx, &program)?.is_none() {
            let row = Grants {
                grants: code.grants,
                targets: Vec::new(),
            };
            GRANTS.put(ctx, &program, &row);
        }
    }
    if let Some(last) = last {
        GRANTS_COPIED.put(ctx, &last);
    }
    Ok(())
}

fn accepts_without_listen(ctx: &ExecCtx, size: u64) -> Result<(), Error> {
    let mut range = Range::prefix(ACCEPTS_AS_WRITTEN.prefix());
    if let Some(after) = ACCEPTS_MIGRATED.get(ctx)? {
        range = range.after(ACCEPTS_AS_WRITTEN.key(&after));
    }
    let rows = ACCEPTS_AS_WRITTEN.scan(ctx, range.limit(size))?;
    let last = rows.last().map(|(node, _)| node.clone());
    for (node, written) in rows {
        if !written.contains(&LISTEN_AS_WRITTEN) {
            continue;
        }
        let kept: Vec<Capability> = (written.iter())
            .filter_map(|told| abi::decode::<Capability>(&[*told]).ok())
            .collect();
        ACCEPTS.put(ctx, &node, &kept);
    }
    if let Some(last) = last {
        ACCEPTS_MIGRATED.put(ctx, &last);
    }
    Ok(())
}

fn placers_per_program(ctx: &ExecCtx, size: u64) -> Result<(), Error> {
    let Some(policy) = PLACERS.get(ctx)? else {
        return Ok(());
    };
    let mut range = Range::prefix(CODES.prefix());
    if let Some(after) = PLACERS_MOVED.get(ctx)? {
        range = range.after(CODES.key(&after));
    }
    let rows = CODES.scan(ctx, range.limit(size))?;
    let moved_every_program = (rows.len() as u64) < size;
    let last = rows.last().map(|(program, _)| program.clone());
    for (program, _) in rows {
        let unnamed = PLACERS_OF.get(ctx, &program)?.is_none();
        if unnamed {
            PLACERS_OF.put(ctx, &program, &policy);
        }
    }
    if let Some(last) = last {
        PLACERS_MOVED.put(ctx, &last);
    }
    if moved_every_program {
        ctx.delete(PLACERS_KEY);
        ctx.delete(PLACERS_MOVED_KEY);
    }
    Ok(())
}

fn owners_seeded(ctx: &ExecCtx, size: u64) -> Result<(), Error> {
    let mut range = Range::prefix(NODES.prefix());
    if let Some(after) = NODES_SEEDED.get(ctx)? {
        range = range.after(NODES.key(&after));
    }
    let rows = NODES.scan(ctx, range.limit(size))?;
    let last = rows.last().map(|(key, _)| key.clone());
    for (key, _) in rows {
        let unseeded = OWNER_GRANTS.get(ctx, &key)?.is_none();
        if unseeded {
            OWNER_GRANTS.put(ctx, &key, &accepts(ctx, &key)?);
        }
        let unswitched = CHAIN_PLACES.get(ctx, &key)?.is_none();
        if unswitched {
            CHAIN_PLACES.put(ctx, &key, &true);
        }
    }
    if let Some(last) = last {
        NODES_SEEDED.put(ctx, &last);
    }
    Ok(())
}

fn moved(ctx: &QueryCtx, placed: &Placement) -> Result<Moved, Error> {
    let program = &placed.program;
    let Some(code) = code(ctx, program)? else {
        let why = format!("no halo code is approved for {program}");
        return Ok(Moved::Unplaced { why });
    };
    let widened = missing(&code.grants, &placed.grants);
    if !widened.is_empty() {
        let why = format!(
            "{program}'s approved code needs {}, which this placement was not given",
            names(&widened)
        );
        return Ok(Moved::Unplaced { why });
    }
    let untaken = missing(&code.grants, &takes(ctx, &placed.node)?);
    if !untaken.is_empty() {
        let why = format!("its node takes no {}", names(&untaken));
        return Ok(Moved::Unplaced { why });
    }
    match code.code == placed.code {
        true => Ok(Moved::Same),
        false => Ok(Moved::Recoded { from: placed.code }),
    }
}

fn unmoved(ctx: &QueryCtx) -> Result<bool, Error> {
    let first = PLACED.scan(ctx, Range::prefix(PLACED.prefix()).limit(1))?;
    Ok(!first.is_empty())
}

fn remove(ctx: &ExecCtx, node: &[u8], id: PlacementId, program: &str) -> Result<(), Error> {
    PLACED_AS.remove(ctx, &(node.to_vec(), program.to_owned()));
    PLACED_FOR.remove(ctx, &(program.to_owned(), node.to_vec()));
    TERMS.remove(ctx, &id);
    NODE_OF.remove(ctx, &id);
    SLOTS.remove(ctx, &(node.to_vec(), id));
    PLACED.remove(ctx, &(node.to_vec(), id));
    Ok(())
}

pub(crate) fn unplace(ctx: &ExecCtx, id: PlacementId) -> Result<(), Error> {
    let (node, program) = seated(ctx, id)?.ok_or_else(|| unplaced(id))?;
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
    if unmoved(ctx)? {
        return Err(wrong_state(format!(
            "placements kept in the old shape have not all moved to slots: Migrate them before {from} is renamed"
        )));
    }
    if let Some(code) = CODES.get(ctx, &from)? {
        CODES.remove(ctx, &from);
        CODES.put(ctx, &to, &code);
    }
    if let Some(row) = GRANTS.get(ctx, &from)? {
        GRANTS.remove(ctx, &from);
        GRANTS.put(ctx, &to, &row);
    }
    if let Some(grants) = OPTIONAL.get(ctx, &from)? {
        OPTIONAL.remove(ctx, &from);
        OPTIONAL.put(ctx, &to, &grants);
    }
    if let Some(policy) = PLACERS_OF.get(ctx, &from)? {
        PLACERS_OF.remove(ctx, &from);
        PLACERS_OF.put(ctx, &to, &policy);
    }
    for (node, id) in slots_for(ctx, &from)? {
        PLACED_FOR.remove(ctx, &(from.clone(), node.clone()));
        PLACED_FOR.put(ctx, &(to.clone(), node.clone()), &id);
        PLACED_AS.remove(ctx, &(node.clone(), from.clone()));
        PLACED_AS.put(ctx, &(node.clone(), to.clone()), &id);
        let Some(slot) = SLOTS.get(ctx, &(node.clone(), id))? else {
            continue;
        };
        let moved = Slot {
            program: to.clone(),
            folder: Some(slot.folder.clone().unwrap_or_else(|| from.clone())),
            ..slot
        };
        SLOTS.put(ctx, &(node, id), &moved);
    }
    Ok(())
}

fn keeps(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let program = program.to_owned();
    let row = CODES.get(ctx, &program)?.is_some()
        || GRANTS.get(ctx, &program)?.is_some()
        || OPTIONAL.get(ctx, &program)?.is_some()
        || PLACERS_OF.get(ctx, &program)?.is_some();
    Ok(row || !slots_for(ctx, &program)?.is_empty())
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

pub(crate) fn running(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<PlacementId>,
    limit: Option<u32>,
) -> Result<(Vec<Running>, Option<PlacementId>), Error> {
    let unmoved = PLACED.scan(ctx, PLACED.prefix_of(&node).limit(1))?;
    if !unmoved.is_empty() {
        return Err(wrong_state(
            "placements on this node are kept in the old shape: Migrate moves them to slots first",
        ));
    }
    let mut range = SLOTS.prefix_of(&node);
    if let Some(after) = after {
        range = range.after(SLOTS.key(&(node.clone(), after)));
    }
    let rows = SLOTS.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut slots: Vec<Slot> = rows.into_iter().map(|(_, slot)| slot).collect();
    let next = cut_page(&mut slots, page_size(limit)).map(|last| last.id);
    let mut running = Vec::with_capacity(slots.len());
    for slot in slots {
        let code = approved(ctx, &slot.program)?;
        running.push(Running { slot, code });
    }
    Ok((running, next))
}

pub(crate) fn slots(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<PlacementId>,
    limit: Option<u32>,
) -> Result<(Vec<Granted>, Option<PlacementId>), Error> {
    let unmoved = PLACED.scan(ctx, PLACED.prefix_of(&node).limit(1))?;
    if !unmoved.is_empty() {
        return Err(wrong_state(
            "placements on this node are kept in the old shape: Migrate moves them to slots first",
        ));
    }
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

pub(crate) fn placements(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<PlacementId>,
    limit: Option<u32>,
) -> Result<(Vec<Placement>, Option<PlacementId>), Error> {
    let size = page_size(limit);
    let bound = u64::from(size) + 1;
    let (mut slots, mut old) = (SLOTS.prefix_of(&node), PLACED.prefix_of(&node));
    if let Some(after) = after {
        slots = slots.after(SLOTS.key(&(node.clone(), after)));
        old = old.after(PLACED.key(&(node.clone(), after)));
    }
    let mut held: Vec<(PlacementId, Option<Placement>)> = Vec::new();
    for (_, slot) in SLOTS.scan(ctx, slots.limit(bound))? {
        held.push((slot.id, granted(ctx, slot)?));
    }
    let unmoved = PLACED.scan(ctx, old.limit(bound))?;
    held.extend(
        unmoved
            .into_iter()
            .map(|(_, placed)| (placed.id, Some(placed))),
    );
    held.sort_by_key(|(id, _)| *id);
    let next = cut_page(&mut held, size).map(|(id, _)| *id);
    let answered = held.into_iter().filter_map(|(_, placement)| placement);
    Ok((answered.collect(), next))
}

pub(crate) fn slots_of(
    ctx: &QueryCtx,
    program: String,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<(Vec<Placement>, Option<Vec<u8>>), Error> {
    let size = page_size(limit);
    let mut range = PLACED_FOR.prefix_of(&program);
    if let Some(after) = after {
        range = range.after(PLACED_FOR.key(&(program.clone(), after)));
    }
    let mut rows = PLACED_FOR.scan(ctx, range.limit(u64::from(size) + 1))?;
    let next = cut_page(&mut rows, size).map(|((_, node), _)| node.clone());
    let mut admitted = Vec::new();
    for (_, id) in rows {
        if let Some(placement) = held(ctx, id)? {
            admitted.push(placement);
        }
    }
    Ok((admitted, next))
}

pub(crate) fn slot_of(
    ctx: &QueryCtx,
    program: String,
    node: Vec<u8>,
) -> Result<Option<Placement>, Error> {
    match PLACED_FOR.get(ctx, &(program, node))? {
        Some(id) => held(ctx, id),
        None => Ok(None),
    }
}

pub fn slots_key(program: &str) -> Vec<u8> {
    PLACED_FOR.key(&program.to_owned())
}

pub(crate) fn placement(ctx: &QueryCtx, id: PlacementId) -> Result<Option<Placement>, Error> {
    held(ctx, id)
}

fn held(ctx: &QueryCtx, id: PlacementId) -> Result<Option<Placement>, Error> {
    let Some(node) = NODE_OF.get(ctx, &id)? else {
        return Ok(None);
    };
    if let Some(slot) = SLOTS.get(ctx, &(node.clone(), id))? {
        return granted(ctx, slot);
    }
    PLACED.get(ctx, &(node, id))
}

fn seated(ctx: &QueryCtx, id: PlacementId) -> Result<Option<(Vec<u8>, String)>, Error> {
    let Some(node) = NODE_OF.get(ctx, &id)? else {
        return Ok(None);
    };
    if let Some(slot) = SLOTS.get(ctx, &(node.clone(), id))? {
        return Ok(Some((node, slot.program)));
    }
    let placed = PLACED.get(ctx, &(node.clone(), id))?;
    Ok(placed.map(|placed| (node, placed.program)))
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
    for (_, placed) in PLACED.scan(ctx, PLACED.prefix_of(&node.to_vec()))? {
        needs.push((placed.id, placed.program, placed.grants));
    }
    Ok(needs)
}

fn page_size(limit: Option<u32>) -> u32 {
    limit.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE)
}

fn cut_page<T>(rows: &mut Vec<T>, size: u32) -> Option<&T> {
    let size = size as usize;
    let more = rows.len() > size;
    rows.truncate(size);
    if more { rows.last() } else { None }
}

fn listed_node(ctx: &QueryCtx, key: &[u8]) -> Result<Node, Error> {
    node(ctx, key)?
        .ok_or_else(|| not_found("no node is listed under that key: it registers itself first"))
}

fn unplaced(id: PlacementId) -> Error {
    not_found(format!("no placement {id}"))
}
