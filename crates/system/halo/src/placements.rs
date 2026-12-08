//! Nodes and slots: a halo lists itself and tells the grants its computer accepts; the placement
//! ACL or the vote places a program on it within its grants row, in the folder it names, rules
//! its terms and takes it away; a slot answers its program's live code in programs.

use ::program::kernel::error_from;
use ::program::{Error, ExecCtx, QueryCtx, Range, invalid, not_found, unauthorized, wrong_state};
use abi::BlobId;
use abi::carrier::halo::{Granted, Running};
use identity_contract::AccountNumber;
use programs_contract::held_code;
use store::{Item, Map};

use crate::{
    Approved, Capability, Code, Grants, MAX_PAGE, Migrated, Moved, Node, Placement, PlacementId,
    Slot, Terms,
};

pub const NODES: Map<Vec<u8>, Node> = Map::new("n/");
const SLOTS: Map<(Vec<u8>, PlacementId), Slot> = Map::new(abi::role::halo::SLOTS);
pub(crate) const PLACED: Map<(Vec<u8>, PlacementId), Placement> = Map::new("p/");
pub(crate) const NODE_OF: Map<PlacementId, Vec<u8>> = Map::new("i/");
const OWNED: Map<(AccountNumber, Vec<u8>), u64> = Map::new("o/");
pub(crate) const PLACED_AS: Map<(Vec<u8>, String), PlacementId> = Map::new("a/");
const PLACED_FOR: Map<(String, Vec<u8>), PlacementId> = Map::new("g/");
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
const PLACERS: Item<u64> = Item::new(PLACERS_KEY);
const NEXT_PLACEMENT: Item<PlacementId> = Item::new("np");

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
        let missing = missing(&grants.grants, &accepts(ctx, &node)?);
        if !missing.is_empty() {
            refusing.push(format!(
                "node {} accepts no {}",
                abi::hex(&node),
                names(&missing)
            ));
        }
    }
    if !refusing.is_empty() {
        return Err(invalid(format!(
            "{program}'s grants name grants computers it runs on do not accept: {}",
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
        let missing = missing(&code.grants, &accepts(ctx, &node)?);
        if !missing.is_empty() {
            refusing.push(format!(
                "node {} accepts no {}",
                abi::hex(&node),
                names(&missing)
            ));
        }
    }
    if !refusing.is_empty() {
        return Err(invalid(format!(
            "{program}'s new code needs grants computers it runs on do not accept: {}",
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
    let grants = row.granted(&offered, &accepts(ctx, &slot.node)?);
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

fn placer(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    if ctx.env().authority().is_ok() {
        return ctx.sender_account();
    }
    let by = ctx.sender_account()?;
    let Some(policy) = PLACERS.get(ctx)? else {
        return Err(unauthorized(
            "no placement ACL is named, so only the validators' vote places and unplaces",
        ));
    };
    match admits(ctx, policy, by)? {
        true => Ok(by),
        false => Err(unauthorized(format!(
            "only the accounts the placement ACL (policy {policy}) admits, or the validators' vote, place and unplace"
        ))),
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

pub(crate) fn set_placers(ctx: &ExecCtx, policy: Option<u64>) -> Result<(), Error> {
    ctx.env()
        .authority()
        .map_err(|_| unauthorized("the placement ACL is named by the validators' vote"))?;
    match policy {
        Some(policy) => PLACERS.put(ctx, &policy),
        None => ctx.delete(PLACERS_KEY),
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
        None => Node {
            key,
            owner: None,
            asks: Some(asks),
            since: ctx.env().height,
        },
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
    for (id, program, needs) in needs_on(ctx, &key)? {
        if !missing(&needs, &accepted).is_empty() {
            remove(ctx, &key, id, &program)?;
        }
    }
    ACCEPTS.put(ctx, &key, &accepted);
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
    NODES.remove(ctx, &key);
    Ok(())
}

pub(crate) fn place_on(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    folder: Option<String>,
) -> Result<(), Error> {
    let by = placer(ctx)?;
    listed_node(ctx, &node)?;
    if program.is_empty() {
        return Err(invalid("a slot names the program whose live code it runs"));
    }
    if let Some(folder) = &folder {
        one_folder_name(folder)?;
    }
    let row = admitted(ctx, &program)?;
    let missing = missing(&row.grants, &accepts(ctx, &node)?);
    if !missing.is_empty() {
        return Err(invalid(format!(
            "node {} accepts no {}, which {program}'s grants row names",
            abi::hex(&node),
            names(&missing)
        )));
    }
    let held = PLACED_AS.get(ctx, &(node.clone(), program.clone()))?;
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
        by,
        since: ctx.env().height,
    };
    NODE_OF.put(ctx, &id, &slot.node);
    PLACED_AS.put(ctx, &(slot.node.clone(), slot.program.clone()), &id);
    PLACED_FOR.put(ctx, &(slot.program.clone(), slot.node.clone()), &id);
    SLOTS.put(ctx, &(slot.node.clone(), id), &slot);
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
    placer(ctx)?;
    seated(ctx, id)?.ok_or_else(|| unplaced(id))?;
    let Some(mut terms) = terms else {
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
    TERMS.put(ctx, &id, &terms);
    Ok(())
}

pub(crate) fn terms(ctx: &QueryCtx, id: PlacementId) -> Result<Option<Terms>, Error> {
    TERMS.get(ctx, &id)
}

pub(crate) fn machine(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Vec<Capability>>, Error> {
    ACCEPTS.get(ctx, &key.to_vec())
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
    let unaccepted = missing(&code.grants, &accepts(ctx, &placed.node)?);
    if !unaccepted.is_empty() {
        let why = format!("its computer accepts no {}", names(&unaccepted));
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
        placer(ctx)?;
    }
    remove(ctx, &node, id, &program)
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
