//! What a computer's owner decides there, and nobody else: which programs run on it and what each may do
//! (`Op::PlaceWithin`, `Op::Unplace`; `given` keeps it), whom each answers (`Op::ChangeTerms`), and whether
//! the whole computer is open to everyone in the network (`Op::OpenMachine`). Which slots get the work that
//! names no computer is the network's: a slot's labels, and whether it is reserved for those who name one.
//!
//! `TERMS` always holds whom a slot answers now, since every program that hands out work reads it there. On
//! an open computer that is everyone, so the owner's own list waits in `LISTED` until it is open no longer.
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};
use halo_role::given::with;
use identity_role::{AccountNumber, RequireAccount as _, in_person_or_agreed};
use store::{Map, Set};

use crate::placements::{
    NEXT_PLACEMENT, SLOTS, admitted, chain_admits, held_id, missing, numbered, owned_by_sender,
    remove, runs_there, seat, seated, stands, tell, unplaced, voted,
};
use crate::{
    Callers, Capability, Given, Node, Open, Placed, PlacementId, Slot, TERMS, Terms, folders, gave,
    logs, node_label, older, open_slots,
};

/// The computers whose owner opened them to everyone in the network.
pub(crate) const OPEN: Set<Vec<u8>> = Set::new("open-to-everyone/");
/// The owner's list of each slot on an open computer, but for one that answers everyone by itself.
pub(crate) const LISTED: Map<PlacementId, Vec<AccountNumber>> = Map::new("listed/");

/// By its powers' names alone, which brings along all that no name says.
pub(crate) fn place(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    does: Vec<Capability>,
    callers: Callers,
) -> Result<(), Error> {
    let listed = may_place(ctx, &node, &program, &callers)?;
    let gives = gave::brought_along(ctx, &program, does.clone())?;
    puts(ctx, listed, program, gives, &does, callers)
}

pub(crate) fn place_within(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    gives: &Open<Given>,
    callers: Callers,
) -> Result<(), Error> {
    let listed = may_place(ctx, &node, &program, &callers)?;
    let gives = gave::asked_by_its_owner(ctx, &node, &program, gives, &callers)?;
    let does = gives.powers.clone();
    puts(ctx, listed, program, gives, &does, callers)
}

/// Whether the sender puts `program` there for `callers` now.
fn may_place(ctx: &ExecCtx, node: &[u8], program: &str, callers: &Callers) -> Result<Node, Error> {
    let listed = owned_by_sender(ctx, node)?;
    in_person_or_agreed(ctx)?;
    gave::settled(ctx)?;
    admitted(ctx, program)?;
    if let Callers::Named(named) = callers {
        exist(ctx, named)?;
    }
    Ok(listed)
}

/// The program has there what it had and what `gives` adds, and answers `callers` besides whoever it did.
fn puts(
    ctx: &ExecCtx,
    listed: Node,
    program: String,
    gives: Given,
    named: &[Capability],
    callers: Callers,
) -> Result<(), Error> {
    let node = listed.key.clone();
    let held = held_id(ctx, &node, &program)?;
    let ruled = match held {
        Some(id) => ruled_whole(ctx, id)?,
        None => for_its_owner(ctx, &node)?,
    };
    let callers = ruled.callers.and_then(|list| match callers {
        Callers::Everyone => None,
        Callers::Named(named) => Some([list, named].concat()),
    });
    let ruled = Terms { callers, ..ruled };
    let now = with(gave::given(ctx, &node, &program)?, &gives);
    let waits_for_vote = gave::unasked(ctx, &program, named)?;
    let slot = stands_with(ctx, &listed, program.clone(), held, ruled, now)?;
    logs::keeps(ctx, node, program)?;
    let placed = Placed {
        slot,
        waits_for_vote,
    };
    ctx.set_return_data(abi::encode(&placed));
    Ok(())
}

/// The terms of a slot nobody but its computer's owner calls yet, and only by naming that computer.
pub(crate) fn for_its_owner(ctx: &ExecCtx, node: &[u8]) -> Result<Terms, Error> {
    Ok(Terms {
        labels: vec![node_label(node)],
        reserved: true,
        callers: Some(vec![ctx.sender_account()?]),
    })
}

/// The program stands on its owner's computer as the owner now rules it and with all they gave it: in the
/// slot it held, or in a new one. What it is given is the slot's, so the slot is there first, and a refusal
/// undoes both.
pub(crate) fn stands_with(
    ctx: &ExecCtx,
    listed: &Node,
    program: String,
    held: Option<PlacementId>,
    ruled: Terms,
    now: Given,
) -> Result<PlacementId, Error> {
    let by = ctx.sender_account()?;
    let stood = match held {
        Some(id) => stands(ctx, id)?,
        None => None,
    };
    let is_new = stood.is_none();
    let slot = match stood {
        Some(slot) => Slot { by, ..slot },
        None => Slot {
            id: numbered(ctx, held)?,
            node: listed.key.clone(),
            folder: folders::taken_up(ctx, &listed.key, &program)?,
            program,
            by,
            since: ctx.env().height,
        },
    };
    seat(ctx, &slot);
    gave::say(ctx, &slot.node, &slot.program, now)?;
    runs_there(ctx, listed, &slot.program)?;
    gave::said_yes_there(ctx, listed)?;
    match is_new {
        true => write(ctx, &slot.node, slot.id, &slot.program, ruled)?,
        false => rule(ctx, &slot.node, slot.id, &slot.program, ruled)?,
    }
    Ok(slot.id)
}

pub(crate) fn exist(ctx: &ExecCtx, accounts: &[AccountNumber]) -> Result<(), Error> {
    for account in accounts {
        ctx.require_account(*account)?;
    }
    Ok(())
}

pub(crate) fn open_machine(ctx: &ExecCtx, node: Vec<u8>, open: bool) -> Result<(), Error> {
    owned_by_sender(ctx, &node)?;
    if open {
        in_person_or_agreed(ctx)?;
    }
    match open {
        true => OPEN.insert(ctx, &node),
        false => OPEN.remove(ctx, &node),
    }
    for (_, slot) in SLOTS.scan(ctx, SLOTS.prefix_of(&node))? {
        let ruled = ruled_whole(ctx, slot.id)?;
        rule(ctx, &node, slot.id, &slot.program, ruled)?;
    }
    Ok(())
}

/// A slot that gets no such work is wanted by a label, and by its computer's own where it has none.
pub(crate) fn send_work(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    sends: bool,
) -> Result<(), Error> {
    let Some(id) = held_id(ctx, &node, &program)? else {
        return Err(wrong_state(format!(
            "{program} is not on computer {}: its owner puts it there first, with PlaceWithin",
            abi::hex(&node)
        )));
    };
    let mut terms = ruled_whole(ctx, id)?;
    terms.reserved = !sends;
    if terms.reserved && terms.labels.is_empty() {
        terms.labels.push(node_label(&node));
    }
    set_terms(ctx, id, terms)
}

/// Whom the slot answers now, and which calls it takes of theirs.
pub(crate) fn answers(ctx: &QueryCtx, id: PlacementId) -> Result<Terms, Error> {
    Ok(TERMS.get(ctx, &id)?.unwrap_or_default())
}

/// The slot's terms with its owner's own list, whether or not the computer is open to everyone.
pub(crate) fn ruled(ctx: &QueryCtx, id: PlacementId) -> Result<Terms, Error> {
    let answers = answers(ctx, id)?;
    Ok(match LISTED.get(ctx, &id)? {
        Some(list) => Terms {
            callers: Some(list),
            ..answers
        },
        None => answers,
    })
}

/// As `ruled`, for whoever is about to write it.
pub(crate) fn ruled_whole(ctx: &ExecCtx, id: PlacementId) -> Result<Terms, Error> {
    older::written_out(ctx, id)?;
    ruled(ctx, id)
}

/// The slot's terms are `ruled` from now on, and its program hears of it where that changes whom it answers.
pub(crate) fn rule(
    ctx: &ExecCtx,
    node: &[u8],
    id: PlacementId,
    program: &str,
    ruled: Terms,
) -> Result<(), Error> {
    let before = answers(ctx, id)?;
    write(ctx, node, id, program, ruled)?;
    match answers(ctx, id)? == before {
        true => Ok(()),
        false => tell(ctx, node, program),
    }
}

fn write(
    ctx: &ExecCtx,
    node: &[u8],
    id: PlacementId,
    program: &str,
    ruled: Terms,
) -> Result<(), Error> {
    let ruled = in_order(ruled);
    let is_open = OPEN.has(ctx, &node.to_vec());
    let waits = ruled.callers.as_ref().filter(|_| is_open);
    let answers = match waits {
        Some(list) => {
            LISTED.put(ctx, &id, list);
            Terms {
                callers: None,
                ..ruled
            }
        }
        None => {
            LISTED.remove(ctx, &id);
            ruled
        }
    };
    match answers == Terms::default() {
        true => TERMS.remove(ctx, &id),
        false => TERMS.put(ctx, &id, &answers),
    }
    open_slots::note(ctx, program, id)
}

fn in_order(mut terms: Terms) -> Terms {
    terms.labels.sort();
    terms.labels.dedup();
    if let Some(callers) = terms.callers.as_mut() {
        callers.sort();
        callers.dedup();
    }
    terms
}

pub(crate) fn set_terms(ctx: &ExecCtx, id: PlacementId, now: Terms) -> Result<(), Error> {
    let (node, program) = seated(ctx, id)?.ok_or_else(|| unplaced(id))?;
    let before = in_order(ruled_whole(ctx, id)?);
    let now = in_order(now);
    if now.callers != before.callers {
        owned_by_sender(ctx, &node)?;
        lets_in(ctx, before.callers.as_deref(), now.callers.as_deref())?;
    }
    let same_work = now.labels == before.labels && now.reserved == before.reserved;
    if !same_work && !chain_admits(ctx, &program, ctx.sender_account()?)? {
        return Err(voted(
            ctx,
            &format!(
                "which work that names no computer lands in placement {id}, by its labels and reserved, is said by {program}'s placers (PlacersOf) or the validators' vote (SendWork): its computer's owner says whom it answers, with ChangeTerms, which leaves both as they are"
            ),
        ));
    }
    let nobody_can_name_it = now.reserved && now.labels.is_empty();
    if nobody_can_name_it {
        return Err(invalid(
            "a reserved slot names at least one label a want may name it by",
        ));
    }
    rule(ctx, &node, id, &program, now)
}

/// Whoever a slot answers besides those it did may do there what its program does, so its owner lets them in
/// having read who they are.
pub(crate) fn lets_in(
    ctx: &ExecCtx,
    before: Option<&[AccountNumber]>,
    now: Option<&[AccountNumber]>,
) -> Result<(), Error> {
    let Some(before) = before else {
        return exist(ctx, now.unwrap_or_default());
    };
    let added = now.map(|now| missing(now, before));
    if added.as_ref().is_some_and(Vec::is_empty) {
        return Ok(());
    }
    in_person_or_agreed(ctx)?;
    exist(ctx, &added.unwrap_or_default())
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
    let gives_it_up = by_its_node || ctx.sent_by_program(&program)?;
    if !gives_it_up {
        owned_by_sender(ctx, &node)?;
    }
    remove(ctx, &node, id, &program)
}

/// Whether the owner let `account` in by name to a program that has a shell there, with which it could do
/// anything there that it asks halo for.
pub(crate) fn has_a_shell(
    ctx: &QueryCtx,
    node: &Vec<u8>,
    account: AccountNumber,
) -> Result<bool, Error> {
    for (_, slot) in SLOTS.scan(ctx, SLOTS.prefix_of(node))? {
        if !gave::given(ctx, node, &slot.program)?.has(Capability::Shell) {
            continue;
        }
        let named = ruled(ctx, slot.id)?.callers.unwrap_or_default();
        if named.contains(&account) || older::answers(ctx, &slot, account)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn takes_call(
    ctx: &QueryCtx,
    id: PlacementId,
    labels: &[String],
    caller: Option<AccountNumber>,
) -> Result<bool, Error> {
    let Some(slot) = stands(ctx, id)? else {
        return Ok(false);
    };
    let answers = answers(ctx, id)?;
    if answers.takes(labels, caller) {
        return Ok(true);
    }
    let whoever_calls = Terms {
        callers: None,
        ..answers
    };
    match caller.filter(|_| whoever_calls.takes(labels, None)) {
        Some(caller) => older::answers(ctx, &slot, caller),
        None => Ok(false),
    }
}
