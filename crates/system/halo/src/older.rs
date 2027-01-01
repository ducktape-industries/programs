//! What an earlier halo kept beside a slot's own terms: that it answers its computer's owner, every agent of
//! theirs and whom they lent their computers to, without naming one of them. Nothing makes such a slot any
//! more. An upgrade writes each one's list out, a slot a run, and until its turn it goes on answering them,
//! so nobody loses the use of a computer in between. Then it lets go of the rows.
use ::program::{Error, ExecCtx, QueryCtx, invalid};
use identity_role::{AccountNumber, Which, under};
use store::{Item, Map, PageRequest, Set};

use crate::place::{rule, ruled};
use crate::placements::{node, stands};
use crate::{Node, PlacementId, Slot, Terms};

pub(crate) const FOR_OWNERS: Map<String, bool> = Map::new("for-owners/");
pub(crate) const OWNERS_SLOTS: Set<PlacementId> = Set::new("owners-slots/");
pub(crate) const LENT: Set<(AccountNumber, AccountNumber)> = Set::new("lent/");
/// Whether the computer's owner let the network place there.
pub(crate) const CHAIN_PLACES: Map<Vec<u8>, bool> = Map::new("h/");
pub(crate) const NODES_SEEDED: Item<Vec<u8>> = Item::new("mo");
pub(crate) const SET_ASIDE: Map<PlacementId, Option<Terms>> = Map::new("set-aside/");

/// What answers each op that said a part of it beside a placement.
pub(crate) fn refused() -> Error {
    invalid(
        "a computer takes what its owner placed programs there with, and nothing beside: PlaceWithin puts one there and says what it may do and whom it answers, TakeBack takes part of that away, and Unplace takes the program off with all of it. The validators' vote sends a computer the work that names none with SendWork",
    )
}

/// Whether the slot answers `account` as its computer's owner, an agent of theirs or one they lent it to.
pub(crate) fn answers(ctx: &QueryCtx, slot: &Slot, account: AccountNumber) -> Result<bool, Error> {
    if !OWNERS_SLOTS.has(ctx, &slot.id) {
        return Ok(false);
    }
    match node(ctx, &slot.node)?.and_then(|node| node.owner) {
        Some(owner) => Ok(!under(ctx, &the_first(ctx, owner)?, account)?.is_empty()),
        None => Ok(false),
    }
}

fn the_first(ctx: &QueryCtx, owner: AccountNumber) -> Result<Vec<AccountNumber>, Error> {
    let lent = LENT.scan(ctx, LENT.prefix_of(&owner))?;
    let lent = lent.into_iter().map(|(_, account)| account);
    Ok(std::iter::once(owner).chain(lent).collect())
}

/// The owner, whom they lent their computers to, and the agents that act for one of them now. An agent
/// somebody handed to one of them who never said that they want it acts for none, and is not among them.
fn those_let_in(ctx: &QueryCtx, owner: AccountNumber) -> Result<Vec<AccountNumber>, Error> {
    let first = the_first(ctx, owner)?;
    let mut let_in = first.clone();
    let mut asked = 0;
    while let Some(manager) = let_in.get(asked).copied() {
        asked += 1;
        for agent in managed(ctx, manager)? {
            if let_in.contains(&agent) {
                continue;
            }
            if !under(ctx, &first, agent)?.is_empty() {
                let_in.push(agent);
            }
        }
    }
    Ok(let_in)
}

fn managed(ctx: &QueryCtx, by: AccountNumber) -> Result<Vec<AccountNumber>, Error> {
    let mut managed = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let which = Which::ManagedBy(by);
        let listed = ctx
            .ask_role(identity_role::ask::Find { which, page })?
            .accounts;
        let known = listed.items.iter().filter_map(|account| account.read());
        managed.extend(known.map(|account| account.number));
        match listed.next {
            Some(next) => after = Some(next),
            None => return Ok(managed),
        }
    }
}

/// Whom the slot answers by name, where its terms name `callers`: whom it answers as its computer's owner's
/// too.
pub(crate) fn answered_by_name(
    ctx: &QueryCtx,
    node: &Node,
    id: PlacementId,
    callers: Option<Vec<AccountNumber>>,
) -> Result<Option<Vec<AccountNumber>>, Error> {
    let (Some(named), Some(owner)) = (&callers, node.owner) else {
        return Ok(callers);
    };
    if !OWNERS_SLOTS.has(ctx, &id) {
        return Ok(callers);
    }
    let mut all = [&named[..], &those_let_in(ctx, owner)?].concat();
    all.sort();
    all.dedup();
    Ok(Some(all))
}

/// The slot names each account it answered as its computer's owner's.
pub(crate) fn written_out(ctx: &ExecCtx, id: PlacementId) -> Result<(), Error> {
    if !OWNERS_SLOTS.has(ctx, &id) {
        return Ok(());
    }
    let Some(slot) = stands(ctx, id)? else {
        OWNERS_SLOTS.remove(ctx, &id);
        return Ok(());
    };
    let ruled = ruled(ctx, id)?;
    let callers = match node(ctx, &slot.node)? {
        Some(node) => answered_by_name(ctx, &node, id, ruled.callers)?,
        None => ruled.callers,
    };
    OWNERS_SLOTS.remove(ctx, &id);
    let now = Terms { callers, ..ruled };
    rule(ctx, &slot.node, id, &slot.program, now)
}

pub(crate) fn lists_written_out(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = OWNERS_SLOTS.batch(ctx, after.as_deref(), size)?;
    for (id, ()) in page.rows {
        written_out(ctx, id)?;
    }
    Ok(page.next)
}

pub(crate) fn rows_let_go(ctx: &ExecCtx, after: Option<Vec<u8>>, size: u64) -> Option<Vec<u8>> {
    let tables = [
        FOR_OWNERS.table().name,
        NODES_SEEDED.table().name,
        SET_ASIDE.table().name,
        LENT.table().name,
        CHAIN_PLACES.table().name,
    ];
    moves::clear(ctx, &tables, after, size)
}
