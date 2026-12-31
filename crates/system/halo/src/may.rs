//! What a computer's owner lets each program do there, power by power, which is part of placing it
//! (`Op::Place`) and ends with its slot. A program's rows say what the network lets its code ask for. Its
//! code is handed a power over one computer only once that computer's owner placed it there with that
//! power, whichever vote named it since.
//!
//! A node hands a slot every grant of its program's row, and each optional one that its computer's own
//! list (`OWNER_GRANTS`) holds, for whichever program the owner put it there. So each write that could
//! add to either ends at `said_yes`, which refuses it where a slot would then be handed what its
//! computer's owner never said yes to. That list is every yes said there taken together, and `keep` writes
//! both.
use crate::tables::{GRANTS, MAY, OWNER_GRANTS};
use ::program::{Error, ExecCtx, QueryCtx, wrong_state};
use store::Item;

use crate::commands;
use crate::placements::{
    FOLLOWING, OPTIONAL, SLOTS, admitted, cut_page, grants, missing, new_node_grants, node,
    optional, owner_grants, page_size, placed_at, remove, runs_with, slots_for, tell,
};
use crate::{
    Callers, Capability, MAX_PAGE, NODES, Node, ProgramMay, Removed, asks_to, over_a_computer,
};

pub(crate) const ALL_SAID: Item<bool> = Item::new("may-noted");

pub(crate) fn may(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Vec<Capability>, Error> {
    let program = program.to_owned();
    let following = FOLLOWING.get(ctx, &program)?;
    for id in std::iter::once(program.clone()).chain(following) {
        if let Some(may) = MAY.get(ctx, &(id, node.to_vec()))? {
            return Ok(may);
        }
    }
    match ALL_SAID.get(ctx)? {
        Some(_) => Ok(Vec::new()),
        None => ran_with(ctx, node, &program),
    }
}

/// What a slot placed before halo kept its owner's yes is handed: the yes it stands on.
fn ran_with(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Vec<Capability>, Error> {
    let placed = placed_at(ctx, program.to_owned(), node.to_vec())?;
    match placed.is_none() || kept_back(ctx, node, program)? {
        true => Ok(Vec::new()),
        false => handed(ctx, node, program),
    }
}

/// Whether the computer's own list lacks something the program needs, so nothing of it ran there.
fn kept_back(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<bool, Error> {
    let needs = grants(ctx, program)?.unwrap_or_default().grants;
    Ok(!missing(&needs, &owner_grants(ctx, node)?).is_empty())
}

fn handed(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Vec<Capability>, Error> {
    let row = grants(ctx, program)?.unwrap_or_default();
    let beside = optional(ctx, program)?;
    Ok(powers(row.granted(&beside, &owner_grants(ctx, node)?)))
}

fn powers(grants: Vec<Capability>) -> Vec<Capability> {
    let over = |grant: &Capability| over_a_computer(*grant);
    let mut powers: Vec<Capability> = grants.into_iter().filter(over).collect();
    powers.sort();
    powers.dedup();
    powers
}

/// What of `does` the vote lets `program` ask for on no computer, so no owner's yes gives it there yet.
pub(crate) fn unasked(
    ctx: &QueryCtx,
    program: &str,
    does: &[Capability],
) -> Result<Vec<Capability>, Error> {
    let mut asks = grants(ctx, program)?.unwrap_or_default().grants;
    asks.extend(optional(ctx, program)?);
    Ok(missing(&powers(does.to_vec()), &asks))
}

/// What `program` would be handed on the node, or is, that its owner has not said yes to.
pub(crate) fn unsaid(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Vec<Capability>, Error> {
    Ok(missing(
        &handed(ctx, node, program)?,
        &may(ctx, node, program)?,
    ))
}

/// Whether `node`'s owner said yes to all that a slot of `program` is handed there.
pub(crate) fn said_yes(ctx: &QueryCtx, node: &Node, program: &str) -> Result<(), Error> {
    let unsaid = unsaid(ctx, &node.key, program)?;
    if unsaid.is_empty() {
        return Ok(());
    }
    Err(wrong_state(format!(
        "{}, as they do by {}",
        nobody_said(&node.key, program, &unsaid),
        with_all_of_it(ctx, &node.key, program)?
    )))
}

/// The placement that lets `program` do there all that it is handed, and answer nobody new.
pub(crate) fn with_all_of_it(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<String, Error> {
    let does = handed(ctx, node, program)?;
    let nobody_new = Callers::Named(Vec::new());
    Ok(crate::placing(&abi::hex(node), program, &does, &nobody_new))
}

/// All that `program` may ask an owner for.
pub(crate) fn asked_for(
    ctx: &QueryCtx,
    program: &str,
    needs: &[Capability],
) -> Result<Vec<Capability>, Error> {
    let beside = optional(ctx, program)?;
    Ok(powers(needs.iter().copied().chain(beside).collect()))
}

/// What placing `program` there takes (`Does::placing`), with what it may do there already.
pub(crate) fn placing(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
) -> Result<Vec<Capability>, Error> {
    let needs = grants(ctx, program)?.unwrap_or_default().grants;
    let beside = optional(ctx, program)?;
    let mut takes = crate::placed_with(&needs, &beside, &owner_grants(ctx, node)?);
    takes.extend(may(ctx, node, program)?);
    Ok(powers(takes))
}

/// What a placement of `program` there names (`Permitted::does`): what it may do where it stands, and what
/// putting it there takes where it does not.
pub(crate) fn named_by_a_place(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
) -> Result<Vec<Capability>, Error> {
    match placed_at(ctx, program.to_owned(), node.to_vec())? {
        Some(_) => may(ctx, node, program),
        None => placing(ctx, node, program),
    }
}

fn nobody_said(node: &[u8], program: &str, unsaid: &[Capability]) -> String {
    let does: Vec<String> = (unsaid.iter())
        .map(|power| asks_to(*power).to_lowercase())
        .collect();
    format!(
        "{program} would {} on node {}, and that computer's owner has not let it",
        does.join("; "),
        abi::hex(node)
    )
}

/// For a write to `program`'s rows: every computer that runs it is asked about at once.
pub(crate) fn said_yes_wherever_it_runs(ctx: &ExecCtx, program: &str) -> Result<(), Error> {
    let mut refusing = Vec::new();
    for (key, _) in slots_for(ctx, program)? {
        let unsaid = unsaid(ctx, &key, program)?;
        if unsaid.is_empty() {
            continue;
        }
        let owner = match node(ctx, &key)?.and_then(|node| node.owner) {
            Some(owner) => format!("account {owner}"),
            None => "its owner".to_owned(),
        };
        refusing.push(format!(
            "{}: {owner} sends {}, or takes {program} off there",
            nobody_said(&key, program, &unsaid),
            with_all_of_it(ctx, &key, program)?
        ));
    }
    match refusing.is_empty() {
        true => Ok(()),
        false => Err(wrong_state(refusing.join("; "))),
    }
}

/// For a write to what a computer takes: every program that runs there is asked about.
pub(crate) fn said_yes_there(ctx: &ExecCtx, node: &Node) -> Result<(), Error> {
    for (_, slot) in SLOTS.scan(ctx, SLOTS.prefix_of(&node.key))? {
        said_yes(ctx, node, &slot.program)?;
    }
    Ok(())
}

/// Until each slot of an earlier build has its owner's yes noted, what it runs with is that yes, so
/// nothing may add to it.
pub(crate) fn settled(ctx: &QueryCtx) -> Result<(), Error> {
    match ALL_SAID.get(ctx)? {
        Some(_) => Ok(()),
        None => Err(wrong_state(
            "halo is still noting what each computer's owner lets each program do, a page at a time since its upgrade: send this again in a later block",
        )),
    }
}

/// The owner's yes to `program` there with `does` besides.
pub(crate) fn adds(
    ctx: &ExecCtx,
    node: &[u8],
    program: &str,
    does: &[Capability],
) -> Result<(), Error> {
    let mut now = may(ctx, node, program)?;
    now.extend(missing(does, &now));
    say(ctx, node, program, now)
}

/// The owner's whole yes to `program` there, of whoever may say it. What it takes back, the computer takes no
/// more unless another program may do it there. A node hands its list to each program that may have it, so
/// where another's yes keeps there what this one lost, this one's slot ends: taking back is never refused.
pub(crate) fn says(
    ctx: &ExecCtx,
    listed: &Node,
    program: String,
    now: Vec<Capability>,
) -> Result<(), Error> {
    let adds = !missing(&now, &may(ctx, &listed.key, &program)?).is_empty();
    if adds {
        admitted(ctx, &program)?;
    }
    let had = runs_with(ctx, &listed.key, &program)?;
    say(ctx, &listed.key, &program, now.clone())?;
    let mut slots = Vec::new();
    if let Some(id) = placed_at(ctx, program.clone(), listed.key.clone())? {
        let needs = powers(grants(ctx, &program)?.unwrap_or_default().grants);
        let lost = missing(&had, &runs_with(ctx, &listed.key, &program)?);
        let has_its_yes =
            missing(&needs, &now).is_empty() && unsaid(ctx, &listed.key, &program)?.is_empty();
        if !has_its_yes {
            remove(ctx, &listed.key, id, &program)?;
            slots.push(id);
        } else if !lost.is_empty() {
            tell(ctx, &listed.key, &program)?;
        }
    }
    if adds {
        said_yes_there(ctx, listed)?;
    }
    let removed = Removed { slots, more: false };
    ctx.set_return_data(abi::encode(&removed));
    Ok(())
}

fn say(ctx: &ExecCtx, node: &[u8], program: &str, now: Vec<Capability>) -> Result<(), Error> {
    let row = (program.to_owned(), node.to_vec());
    if let Some(from) = FOLLOWING.get(ctx, &row.0)? {
        commands::follow(ctx, node, &from, program)?;
        MAY.remove(ctx, &(from, row.1.clone()));
    }
    keep(ctx, &row, powers(now))
}

/// The yes to a program ends with its slot.
pub(crate) fn ends_there(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<(), Error> {
    say(ctx, node, program, Vec::new())
}

/// Every yes said, changed or taken back is written here, and with it what the computer takes. So no approved
/// command outlives the yes it is part of, to come back to life with the next one or to pass to a new owner.
fn keep(ctx: &ExecCtx, row: &(String, Vec<u8>), may: Vec<Capability>) -> Result<(), Error> {
    match may.is_empty() {
        true => MAY.remove(ctx, row),
        false => MAY.put(ctx, row, &may),
    }
    if !may.contains(&Capability::Command) {
        commands::end(ctx, &row.1, &row.0)?;
    }
    takes_what_was_said(ctx, &row.1)
}

/// The computer takes what speaks to the network alone, and what its owner lets some program do there. Before
/// each slot of an earlier build has its yes noted, what it runs with stands on that list alone.
fn takes_what_was_said(ctx: &ExecCtx, node: &Vec<u8>) -> Result<(), Error> {
    if ALL_SAID.get(ctx)?.is_none() {
        return Ok(());
    }
    let mut takes = new_node_grants();
    for (_, may) in said_on(ctx, node)? {
        takes.extend(missing(&may, &takes));
    }
    takes.sort();
    OWNER_GRANTS.put(ctx, node, &takes);
    Ok(())
}

type Said = ((String, Vec<u8>), Vec<Capability>);

/// Each yes said on one computer: only a program with a grants row has one.
fn said_on(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<Said>, Error> {
    let mut said = Vec::new();
    for (program, _) in GRANTS.all(ctx)? {
        let row = (program, node.to_vec());
        if let Some(may) = MAY.get(ctx, &row)? {
            said.push((row, may));
        }
    }
    Ok(said)
}

/// The computer left the list or changed hands, so each yes said there ends.
pub(crate) fn forget(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    for (row, _) in said_on(ctx, node)? {
        keep(ctx, &row, Vec::new())?;
    }
    Ok(())
}

/// End even permissions given before the vote or the first placement, including named commands.
pub(crate) fn within(ctx: &ExecCtx, program: &String, powers: &[Capability]) -> Result<(), Error> {
    for (row, mut yes) in MAY.scan(ctx, MAY.prefix_of(program))? {
        let before = yes.len();
        yes.retain(|power| powers.contains(power));
        if yes.len() != before {
            keep(ctx, &row, yes)?;
        }
    }
    Ok(())
}

pub(crate) fn ends(ctx: &ExecCtx, program: &String) -> Result<(), Error> {
    within(ctx, program, &[])
}

/// One page of what owners said yes to under the id a program had moves to the one it has now.
/// Whether more is left.
pub(crate) fn follow(ctx: &ExecCtx, from: &String, to: &str) -> Result<bool, Error> {
    let page = u64::from(MAX_PAGE);
    let said = MAY.scan(ctx, MAY.prefix_of(from).limit(page))?;
    let left = said.len() as u64 == page;
    for (row, may) in said {
        commands::follow(ctx, &row.1, from, to)?;
        MAY.remove(ctx, &row);
        MAY.put(ctx, &(to.to_owned(), row.1), &may);
    }
    Ok(left)
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<(Vec<ProgramMay>, Option<String>), Error> {
    let mut rows: Vec<ProgramMay> = (said_on(ctx, &node)?.into_iter())
        .map(|((program, _), may)| ProgramMay { program, may })
        .filter(|said| after.as_ref().is_none_or(|after| said.program > *after))
        .take(page_size(limit) as usize + 1)
        .collect();
    let next = cut_page(&mut rows, page_size(limit)).map(|last| last.program.clone());
    Ok((rows, next))
}

pub(crate) fn all_said(ctx: &ExecCtx) {
    ALL_SAID.put(ctx, &true);
}

/// Each yes an earlier build kept with no slot beside it ends, and each computer takes what was said there
/// and nothing else.
pub(crate) fn kept_with_slots(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = NODES.batch(ctx, after.as_deref(), size)?;
    for (node, _) in page.rows {
        for (row, _) in said_on(ctx, &node)? {
            if placed_at(ctx, row.0.clone(), node.clone())?.is_none() {
                keep(ctx, &row, Vec::new())?;
            }
        }
        takes_what_was_said(ctx, &node)?;
    }
    Ok(page.next)
}

/// Each slot an earlier build placed keeps what it runs with, as its owner's yes. It ends where its owner
/// kept back something it needs, and where its owner had said a yes already and an earlier build that ran
/// again since handed it more.
pub(crate) fn note_a_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    if after.is_none() {
        no_shell_beside(ctx)?;
    }
    let page = SLOTS.batch(ctx, after.as_deref(), size)?;
    for (_, slot) in page.rows {
        let runs_with = ran_with(ctx, &slot.node, &slot.program)?;
        let row = (slot.program, slot.node);
        if kept_back(ctx, &row.1, &row.0)? {
            remove(ctx, &row.1, slot.id, &row.0)?;
            continue;
        }
        match MAY.get(ctx, &row)? {
            Some(may) if missing(&runs_with, &may).is_empty() => {}
            Some(_) => remove(ctx, &row.1, slot.id, &row.0)?,
            None if runs_with.is_empty() => {}
            None => MAY.put(ctx, &row, &runs_with),
        }
    }
    if page.next.is_none() {
        all_said(ctx);
    }
    Ok(page.next)
}

/// An optional shell reached its program on every computer whose owner had allowed one to another
/// program, so no slot's yes can stand on it: it goes before any yes is noted.
fn no_shell_beside(ctx: &ExecCtx) -> Result<(), Error> {
    for (program, mut beside) in OPTIONAL.all(ctx)? {
        if !beside.contains(&Capability::Shell) {
            continue;
        }
        beside.retain(|grant| *grant != Capability::Shell);
        match beside.is_empty() {
            true => OPTIONAL.remove(ctx, &program),
            false => OPTIONAL.put(ctx, &program, &beside),
        }
        for (node, _) in slots_for(ctx, &program)? {
            tell(ctx, &node, &program)?;
        }
    }
    Ok(())
}
