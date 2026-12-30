//! What a computer's owner lets each program do there, power by power (`Op::AllowProgram`). A
//! program's rows say what the network lets its code ask for. Its code is handed a power over one
//! computer only once that computer's owner said yes to that program and that power, whoever placed it
//! there and whichever vote named the power since.
//!
//! A node hands a slot every grant of its program's row, and each optional one that its computer's own
//! list (`OWNER_GRANTS`) holds, for whichever program the owner put it there. So each write that could
//! add to either ends at `said_yes`, which refuses it where a slot would then be handed what its
//! computer's owner never said yes to.
use ::program::{Error, ExecCtx, QueryCtx, wrong_state};
use halo_contract::tables::{GRANTS, MAY, OWNER_GRANTS};
use identity_contract::AccountNumber;
use store::Item;

use crate::commands;
use crate::placements::{
    FOLLOWING, OPTIONAL, SLOTS, admitted, ask_its_owner, cut_page, grants, missing, node, optional,
    owned_by_sender, owner_grants, page_size, placed_at, remove, runs_with, slots_for, stands,
    tell,
};
use crate::{
    Capability, MAX_PAGE, Node, ProgramMay, Removed, Slot, asks_to, letting, over_a_computer,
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

/// What `program` would be handed on the node, or is, that its owner has not said yes to.
pub(crate) fn unsaid(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Vec<Capability>, Error> {
    Ok(missing(
        &handed(ctx, node, program)?,
        &may(ctx, node, program)?,
    ))
}

/// What a slot of `program` that `by` placed would be handed though nobody but the computer's owner gives
/// it (`Capability::is_its_owners_alone`): a yes to that reaches only what the owner placed there too.
/// Judged by what the owner said and never by what the computer told so far, so one that tells more
/// later gives nobody more.
fn past_its_owner(
    ctx: &QueryCtx,
    node: &Node,
    program: &str,
    by: AccountNumber,
) -> Result<Vec<Capability>, Error> {
    if node.owner == Some(by) {
        return Ok(Vec::new());
    }
    let mut past = handed(ctx, &node.key, program)?;
    past.retain(|power| power.is_its_owners_alone());
    Ok(past)
}

/// Whether `node`'s owner said yes to all that a slot of `program` would be handed there, `by` having
/// placed it.
pub(crate) fn said_yes(
    ctx: &ExecCtx,
    node: &Node,
    program: &str,
    by: AccountNumber,
) -> Result<(), Error> {
    let sender = ctx.sender_account().ok();
    let by_its_owner = sender.is_some() && sender == node.owner;
    let past = past_its_owner(ctx, node, program, by)?;
    if !past.is_empty() {
        let ask = match by_its_owner {
            true => "Place it yourself first (PlaceFor) for it to do that".to_owned(),
            false => {
                let its = asked_of_its_owner(ctx, &node.key, program)?;
                ask_its_owner(ctx, node.owner, &its)?
            }
        };
        let another_placed = another_placed(&node.key, program, &past);
        return Err(wrong_state(format!("{another_placed}. {ask}")));
    }
    let unsaid = unsaid(ctx, &node.key, program)?;
    if unsaid.is_empty() {
        return Ok(());
    }
    let its = letting(&abi::hex(&node.key), program, &unsaid);
    let ask = match by_its_owner {
        true => format!("Say so first: {its}"),
        false => ask_its_owner(ctx, node.owner, &its)?,
    };
    let nobody_said = nobody_said(&node.key, program, &unsaid);
    Err(wrong_state(format!("{nobody_said}. {ask}")))
}

/// What a node's owner is asked to sign where only they may have `program` run there: the op refused,
/// after their yes to what the program does there.
pub(crate) fn asked_of_its_owner(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
) -> Result<String, Error> {
    let unsaid = unsaid(ctx, node, program)?;
    Ok(match unsaid.is_empty() {
        true => "this op".to_owned(),
        false => format!(
            "{} and then this op, in one request",
            letting(&abi::hex(node), program, &unsaid)
        ),
    })
}

/// All that `program` may ask the owner for there. What nobody but the owner gives is left out where
/// somebody else placed it: their yes would end that slot and hand it nothing.
pub(crate) fn asked_for(
    ctx: &QueryCtx,
    node: &Node,
    program: &str,
    needs: &[Capability],
) -> Result<Vec<Capability>, Error> {
    let beside = optional(ctx, program)?;
    let mut asks = powers(needs.iter().copied().chain(beside).collect());
    let slot = match placed_at(ctx, program.to_owned(), node.key.clone())? {
        Some(id) => stands(ctx, id)?,
        None => None,
    };
    if slot.is_some_and(|slot| node.owner != Some(slot.by)) {
        asks.retain(|power| !power.is_its_owners_alone());
    }
    Ok(asks)
}

fn nobody_said(node: &[u8], program: &str, unsaid: &[Capability]) -> String {
    let would = would(node, program, unsaid);
    format!("{would}, and that computer's owner has not said yes to it")
}

fn another_placed(node: &[u8], program: &str, past: &[Capability]) -> String {
    let would = would(node, program, past);
    format!("{would}, which only a program that computer's owner placed there themselves does")
}

fn would(node: &[u8], program: &str, does: &[Capability]) -> String {
    let does: Vec<String> = (does.iter())
        .map(|power| asks_to(*power).to_lowercase())
        .collect();
    format!(
        "{program} would {} on node {}",
        does.join("; "),
        abi::hex(node)
    )
}

/// For a write to `program`'s rows: every computer that runs it is asked about at once.
pub(crate) fn said_yes_wherever_it_runs(ctx: &ExecCtx, program: &str) -> Result<(), Error> {
    let mut refusing = Vec::new();
    for (key, id) in slots_for(ctx, program)? {
        let (Some(node), Some(slot)) = (node(ctx, &key)?, stands(ctx, id)?) else {
            continue;
        };
        let owner = match node.owner {
            Some(owner) => format!("account {owner}"),
            None => "its owner".to_owned(),
        };
        let past = past_its_owner(ctx, &node, program, slot.by)?;
        if !past.is_empty() {
            let another_placed = another_placed(&key, program, &past);
            refusing.push(format!(
                "{another_placed}: {owner} places it themselves first (PlaceFor)"
            ));
            continue;
        }
        let unsaid = unsaid(ctx, &key, program)?;
        if unsaid.is_empty() {
            continue;
        }
        refusing.push(format!(
            "{}: {owner} sends {}, or takes {program} off there",
            nobody_said(&key, program, &unsaid),
            letting(&abi::hex(&key), program, &unsaid)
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
        said_yes(ctx, node, &slot.program, slot.by)?;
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

/// The owner's whole yes to `program` there. What it adds, the computer takes from now on, what speaks
/// to the network alone too. What it takes back, the computer takes no more unless another program may
/// do it there. A node hands its list to each program that may have it, so where another's yes keeps
/// there what this one lost, this one's slot ends: taking back is never refused. A slot that somebody else
/// placed ends too, where the yes is to what only the owner's own placement has.
pub(crate) fn set(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    now: Vec<Capability>,
) -> Result<(), Error> {
    settled(ctx)?;
    let listed = owned_by_sender(ctx, &node)?;
    says(ctx, &listed, program, now)
}

/// The whole yes to `program` there, of whoever may say it.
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
    let slot = match placed_at(ctx, program.clone(), listed.key.clone())? {
        Some(id) => stands(ctx, id)?,
        None => None,
    };
    if let Some(Slot { id, by, .. }) = slot {
        let needs = powers(grants(ctx, &program)?.unwrap_or_default().grants);
        let lost = missing(&had, &runs_with(ctx, &listed.key, &program)?);
        let has_its_yes = missing(&needs, &now).is_empty()
            && unsaid(ctx, &listed.key, &program)?.is_empty()
            && past_its_owner(ctx, listed, &program, by)?.is_empty();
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

/// Writes the yes, and with it what the computer takes.
pub(crate) fn say(
    ctx: &ExecCtx,
    node: &[u8],
    program: &str,
    now: Vec<Capability>,
) -> Result<(), Error> {
    let before = may(ctx, node, program)?;
    let row = (program.to_owned(), node.to_vec());
    if let Some(from) = FOLLOWING.get(ctx, &row.0)? {
        commands::follow(ctx, node, &from, program)?;
        MAY.remove(ctx, &(from, row.1.clone()));
    }
    keep(ctx, &row, powers(now.clone()))?;
    let anyone: Vec<Capability> = (said_on(ctx, node)?.into_iter())
        .flat_map(|(_, may)| may)
        .collect();
    let taken_back = match ALL_SAID.get(ctx)? {
        Some(_) => missing(&before, &anyone),
        None => Vec::new(),
    };
    let mut takes = owner_grants(ctx, node)?;
    takes.retain(|grant| !taken_back.contains(grant));
    takes.extend(missing(&now, &takes));
    takes.sort();
    OWNER_GRANTS.put(ctx, &row.1, &takes);
    Ok(())
}

/// Every yes said, changed or taken back is written here, so no approved command outlives the yes it is
/// part of, to come back to life with the next one or to pass to a new owner.
fn keep(ctx: &ExecCtx, row: &(String, Vec<u8>), may: Vec<Capability>) -> Result<(), Error> {
    match may.is_empty() {
        true => MAY.remove(ctx, row),
        false => MAY.put(ctx, row, &may),
    }
    match may.contains(&Capability::Command) {
        true => Ok(()),
        false => commands::end(ctx, &row.1, &row.0),
    }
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

/// The computer takes `grants` and nothing else, so no program may do there what is left out.
pub(crate) fn narrow(ctx: &ExecCtx, node: &[u8], grants: &[Capability]) -> Result<(), Error> {
    for (row, mut may) in said_on(ctx, node)? {
        let had = may.len();
        may.retain(|power| grants.contains(power));
        if may.len() < had {
            keep(ctx, &row, may)?;
        }
    }
    Ok(())
}

/// The computer left the list or changed hands, so each yes said there ends.
pub(crate) fn forget(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    for (row, _) in said_on(ctx, node)? {
        keep(ctx, &row, Vec::new())?;
    }
    Ok(())
}

/// The vote took the program's row off, so whatever runs under that name later asks each owner anew.
pub(crate) fn ends(ctx: &ExecCtx, program: &String) -> Result<(), Error> {
    for (row, _) in MAY.scan(ctx, MAY.prefix_of(program))? {
        keep(ctx, &row, Vec::new())?;
    }
    Ok(())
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
