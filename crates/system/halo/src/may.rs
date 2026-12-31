//! What each computer's owner let a program do there by its powers alone, as halo kept it before a row of
//! `given` held all of it. The powers a row gives are written here beside it, but for the two that every
//! network before the rows gave unasked (`Capability::Submit`, `Capability::Lane`), and so is each
//! computer's own list, every yes said there taken together. A halo from before the rows reads both, and so
//! does a computer whose core is from before them. A yes said before its program stands there is only here.
use ::program::{Error, ExecCtx, QueryCtx};
use store::Item;

use crate::commands;
use crate::gave;
use crate::placements::{
    FOLLOWING, OPTIONAL, SLOTS, cut_page, grants, missing, new_node_grants, optional, owner_grants,
    page_size, placed_at, remove, slots_for, tell,
};
use crate::tables::{GIVEN, GRANTS, MAY, OWNER_GRANTS};
use crate::{Capability, MAX_PAGE, NODES, ProgramMay, named_by_place};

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
    Ok(kept_here(row.granted(&beside, &owner_grants(ctx, node)?)))
}

pub(crate) fn kept_here(powers: Vec<Capability>) -> Vec<Capability> {
    let mut powers = powers;
    powers.retain(|power| !matches!(power, Capability::Submit | Capability::Lane));
    powers.sort();
    powers.dedup();
    powers
}

/// Every yes said, changed or taken back is written here, and with it what the computer takes. So no approved
/// command outlives the yes it is part of, to come back to life with the next one or to pass to a new owner.
pub(crate) fn keep(
    ctx: &ExecCtx,
    row: &(String, Vec<u8>),
    may: Vec<Capability>,
) -> Result<(), Error> {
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

/// For a program whose slot is not noted yet.
pub(crate) fn adds(
    ctx: &ExecCtx,
    node: &[u8],
    program: &str,
    power: Capability,
) -> Result<(), Error> {
    let mut now = may(ctx, node, program)?;
    now.push(power);
    keep(ctx, &(program.to_owned(), node.to_vec()), kept_here(now))
}

/// The computer left the list or changed hands, so each yes said there ends.
pub(crate) fn forget(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    for (row, _) in said_on(ctx, node)? {
        keep(ctx, &row, Vec::new())?;
    }
    Ok(())
}

/// Ends even what was said before the vote or the first placement, with the commands approved for it. What
/// stands beside a row follows that row.
pub(crate) fn within(ctx: &ExecCtx, program: &String, powers: &[Capability]) -> Result<(), Error> {
    for (row, mut yes) in MAY.scan(ctx, MAY.prefix_of(program))? {
        let has_a_row = GIVEN.has(ctx, &(row.1.clone(), row.0.clone()));
        let follows_its_row = has_a_row && gave::is_noted(ctx)?;
        if follows_its_row {
            continue;
        }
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
    for ((_, node), _) in said {
        follow_there(ctx, &node, from, to)?;
    }
    Ok(left)
}

pub(crate) fn follow_there(ctx: &ExecCtx, node: &[u8], from: &str, to: &str) -> Result<(), Error> {
    commands::follow(ctx, node, from, to)?;
    let was = (from.to_owned(), node.to_vec());
    if let Some(may) = MAY.get(ctx, &was)? {
        MAY.remove(ctx, &was);
        MAY.put(ctx, &(to.to_owned(), was.1), &may);
    }
    Ok(())
}

/// The powers of each yes that an `Op::Place` says by name. `given` has all of it.
pub(crate) fn listed(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<(Vec<ProgramMay>, Option<String>), Error> {
    let mut rows: Vec<ProgramMay> = (said_on(ctx, &node)?.into_iter())
        .map(|((program, _), mut may)| {
            may.retain(|power| named_by_place(*power));
            ProgramMay { program, may }
        })
        .filter(|said| !said.may.is_empty())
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
