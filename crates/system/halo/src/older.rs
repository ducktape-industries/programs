//! What halo took and kept before placing a program was its owner's one yes (`Op::Place`): the ops that the
//! views, the requests and above all the foundings of the release before still send, and the slots it kept
//! as their computer's owner's, which answer every agent that owner has at each call, until an upgrade has
//! written each of their lists out. All of it goes once no network runs that release.
//!
//! Each op does what it did, on the word of the computer's owner alone. The vote puts a program there only
//! where that owner said both what the program may do (`Op::AllowProgram`) and that the network places
//! there (`Op::Attach`).
use ::program::{Error, ExecCtx, QueryCtx, invalid, unexpected_reply};
use identity_contract::{AccountNumber, in_person_or_agreed};
use store::{Item, Map, PageRequest, Set};

use crate::changed::Changed;
use crate::place::{exist, for_its_owner, lets_in, rule, ruled, ruled_whole, stands_with};
use crate::placements::{
    SLOTS, chain_admits, cut_page, held_id, its_owners, listed_node, node, owned_by_sender,
    page_size, runs_there, stands, tell,
};
use crate::{Callers, Capability, Node, PlacementId, Slot, Terms, may, placing};

pub(crate) const FOR_OWNERS: Map<String, bool> = Map::new("for-owners/");
/// The slots that answered their computer's owner, every agent of theirs and whom they lent it to.
pub(crate) const OWNERS_SLOTS: Set<PlacementId> = Set::new("owners-slots/");
pub(crate) const LENT: Set<(AccountNumber, AccountNumber)> = Set::new("lent/");
/// Whether the computer's owner lets the network place there.
pub(crate) const CHAIN_PLACES: Map<Vec<u8>, bool> = Map::new("h/");
pub(crate) const NODES_SEEDED: Item<Vec<u8>> = Item::new("mo");
pub(crate) const SET_ASIDE: Map<PlacementId, Option<Terms>> = Map::new("set-aside/");

pub(crate) fn allow_program(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    add: Vec<Capability>,
    remove: Vec<Capability>,
) -> Result<(), Error> {
    if !add.is_empty() {
        in_person_or_agreed(ctx)?;
    }
    may::settled(ctx)?;
    let listed = owned_by_sender(ctx, &node)?;
    let now = Changed::new(add, remove).on(may::may(ctx, &node, &program)?);
    may::says(ctx, &listed, program, now)
}

pub(crate) fn place_on(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    folder: Option<String>,
) -> Result<(), Error> {
    let listed = listed_node(ctx, &node)?;
    let is_its_owner = listed.owner == Some(ctx.sender_account()?);
    if !is_its_owner && !the_network_may(ctx, &node, &program)? {
        return Err(its_owner_places(ctx, &listed, &program)?);
    }
    if folder.is_some() {
        return Err(invalid(
            "a program is in the folder it had on that computer, called what the program is where it never was there: send folder null",
        ));
    }
    if held_id(ctx, &node, &program)?.is_some() {
        return Ok(());
    }
    runs_there(ctx, &listed, &program)?;
    let ruled = match is_its_owner {
        true => for_its_owner(ctx, &node)?,
        false => Terms::default(),
    };
    stands_with(ctx, &listed, program, None, ruled).map(drop)
}

/// Whether the vote, or an account it let place `program`, is the sender, and the computer's owner said that
/// the network places there and what this program may do.
fn the_network_may(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<bool, Error> {
    let its_owner_said_so =
        network_places(ctx, node)? && may::unsaid(ctx, node, program)?.is_empty();
    Ok(its_owner_said_so && chain_admits(ctx, program, ctx.sender_account()?)?)
}

pub(crate) fn network_places(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    Ok(CHAIN_PLACES.get(ctx, &node.to_vec())?.unwrap_or(false))
}

pub(crate) fn place_for(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    callers: Option<Vec<AccountNumber>>,
) -> Result<(), Error> {
    let listed = listed_node(ctx, &node)?;
    if listed.owner != Some(ctx.sender_account()?) {
        return Err(its_owner_places(ctx, &listed, &program)?);
    }
    runs_there(ctx, &listed, &program)?;
    let held = held_id(ctx, &node, &program)?;
    let ruled = match held {
        Some(id) => ruled_whole(ctx, id)?,
        None => for_its_owner(ctx, &node)?,
    };
    let for_its_owner = callers.is_none();
    match &callers {
        Some(named) => lets_in(ctx, ruled.callers.as_deref(), Some(named))?,
        None => in_person_or_agreed(ctx)?,
    }
    let callers = Some(callers.unwrap_or_default());
    let id = stands_with(
        ctx,
        &listed,
        program.clone(),
        held,
        Terms { callers, ..ruled },
    )?;
    if for_its_owner {
        OWNERS_SLOTS.insert(ctx, &id);
        tell(ctx, &node, &program)?;
    }
    Ok(())
}

/// The refusal of a placement somebody else sends, with the op that asks its owner for it for everyone.
fn its_owner_places(ctx: &ExecCtx, listed: &Node, program: &str) -> Result<Error, Error> {
    let does = may::placing(ctx, &listed.key, program)?;
    let place = placing(&abi::hex(&listed.key), program, &does, &Callers::Everyone);
    its_owners(ctx, listed, &format!("{place} in its place"))
}

/// The network places there from now on, or no longer: then what everyone used there is its owner's alone.
pub(crate) fn attach(ctx: &ExecCtx, node: Vec<u8>, attached: bool) -> Result<(), Error> {
    owned_by_sender(ctx, &node)?;
    if attached {
        in_person_or_agreed(ctx)?;
    }
    CHAIN_PLACES.put(ctx, &node, &attached);
    if attached {
        return Ok(());
    }
    for (_, slot) in SLOTS.scan(ctx, SLOTS.prefix_of(&node))? {
        let ruled = ruled_whole(ctx, slot.id)?;
        let callers = match ruled.callers {
            Some(named) => Some(named),
            None => for_its_owner(ctx, &node)?.callers,
        };
        let ruled = Terms { callers, ..ruled };
        rule(ctx, &node, slot.id, &slot.program, ruled)?;
    }
    Ok(())
}

pub(crate) fn allow() -> Result<(), Error> {
    Err(invalid(
        "a computer takes what its owner placed programs there with, and nothing beside: Place names what one may do there, and Unplace takes it off with all of that",
    ))
}

/// Whoever is added is answered, with the agents that act for them, wherever a slot answers the sender's.
pub(crate) fn lend_to(
    ctx: &ExecCtx,
    add: Vec<AccountNumber>,
    remove: Vec<AccountNumber>,
) -> Result<(), Error> {
    if !remove.is_empty() {
        return Err(invalid(
            "whom a program answers is said for one computer at a time: ChangeTerms takes an account off the slot that lists it",
        ));
    }
    in_person_or_agreed(ctx)?;
    exist(ctx, &add)?;
    let owner = ctx.sender_account()?;
    for account in add {
        LENT.insert(ctx, &(owner, account));
    }
    Ok(())
}

/// Whom an owner lent their computers to. Code that lands beside this one notes by it whom a slot that
/// answers them for it answered.
pub(crate) fn lent_to(
    ctx: &QueryCtx,
    owner: AccountNumber,
    after: Option<AccountNumber>,
    limit: Option<u32>,
) -> Result<(Vec<AccountNumber>, Option<AccountNumber>), Error> {
    let mut range = LENT.prefix_of(&owner);
    if let Some(after) = after {
        range = range.after(LENT.key(&(owner, after)));
    }
    let rows = LENT.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut accounts: Vec<AccountNumber> = rows.into_iter().map(|(_, account)| account).collect();
    let next = cut_page(&mut accounts, page_size(limit)).copied();
    Ok((accounts, next))
}

/// Whether the slot answers `account` as its computer's owner, an agent of theirs or one they lent it to.
pub(crate) fn answers(ctx: &QueryCtx, slot: &Slot, account: AccountNumber) -> Result<bool, Error> {
    if !OWNERS_SLOTS.has(ctx, &slot.id) {
        return Ok(false);
    }
    match node(ctx, &slot.node)?.and_then(|node| node.owner) {
        Some(owner) => act_for(ctx, account, the_first(ctx, owner)?),
        None => Ok(false),
    }
}

fn the_first(ctx: &QueryCtx, owner: AccountNumber) -> Result<Vec<AccountNumber>, Error> {
    let lent = LENT.scan(ctx, LENT.prefix_of(&owner))?;
    let lent = lent.into_iter().map(|(_, account)| account);
    Ok(std::iter::once(owner).chain(lent).collect())
}

fn act_for(
    ctx: &QueryCtx,
    account: AccountNumber,
    any_of: Vec<AccountNumber>,
) -> Result<bool, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::ActsFor { account, any_of };
    match ctx.query(identity.clone(), &asked)? {
        identity_contract::Reply::ActsFor(acts) => Ok(acts),
        other => Err(unexpected_reply(&identity, "ActsFor", &other)),
    }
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
            if !let_in.contains(&agent) && act_for(ctx, agent, first.clone())? {
                let_in.push(agent);
            }
        }
    }
    Ok(let_in)
}

fn managed(ctx: &QueryCtx, by: AccountNumber) -> Result<Vec<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut managed = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let asked = identity_contract::Query::Managed { by, page };
        let page = match ctx.query(identity.clone(), &asked)? {
            identity_contract::Reply::Accounts(page) => page,
            other => return Err(unexpected_reply(&identity, "Managed", &other)),
        };
        managed.extend(page.items.into_iter().map(|account| account.number));
        match page.next {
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
    ];
    moves::clear(ctx, &tables, after, size)
}
