//! What a computer's owner gave each program placed there, whole (`Given`): its powers, the other programs
//! it may write to as that computer, the folders its commands open and the servers it calls. It is one row a
//! placement, which the owner alone adds to (`Op::PlaceWithin`) and takes from (`Op::TakeBack`), and which
//! names its slot, so that it ends with it. Nothing another program was given is in it.
//!
//! A program's own rows say what the network lets its code ask for, and a computer opens to it what stands
//! in both. What a program needs, a slot of it is always handed. So each write that adds to what it needs,
//! or to what its computer opens, ends at `said_yes`, which refuses it where a slot would then have what its
//! computer's owner never gave it, whichever vote named it.
//!
//! A computer whose core is from before the rows (`Runs::reads_given`) reads its own list in place of them
//! (`may`): it opens each power there to every program that may have it, and all that the power can. So
//! there an owner is told that much, and gives it or nothing.
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};
use abi::BlobId;
use abi::given::{Given, GivenTo};
use abi::role::halo::Opened;
use halo_role::given::{
    beyond, is_nothing, placing_within, shows_whole, with, with_all_that_opens, without, would,
};

use crate::placements::{
    SLOTS, accepts, admitted, followed, grants, missing, node, optional, owned_by_sender,
    owner_grants, placed_at, ran, remove, runs_with, slots_for, slots_under, tell,
};
use crate::tables::{GIVEN, GIVEN_BY_NAME, MAY, PLACED_FOR};
use crate::{Callers, Capability, Node, Open, PlacementId, Removed, Servers, may, placed_with};

/// The powers that every network before the rows gave with a placement and no owner was asked for.
const UNNAMED: [Capability; 2] = [Capability::Submit, Capability::Lane];

pub(crate) fn is_noted(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(GIVEN_BY_NAME.get(ctx)?.is_some())
}

/// What `program` was given on `node`. Before it stands there that is the powers its owner said by name.
pub(crate) fn given(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Given, Error> {
    let Some(slot) = placed_at(ctx, program.to_owned(), node.to_vec())? else {
        let powers = may::may(ctx, node, program)?;
        return Ok(Given {
            powers,
            ..Given::default()
        });
    };
    let program = its_id(ctx, node, slot)?.unwrap_or_else(|| program.to_owned());
    match is_noted(ctx)? {
        true => Ok(row_of(ctx, node, &program, slot)?.unwrap_or_default()),
        false => noted(ctx, node, &program, slot),
    }
}

/// The id a slot is kept under, which is the former one while a renamed program's slots still move.
fn its_id(ctx: &QueryCtx, node: &[u8], slot: PlacementId) -> Result<Option<String>, Error> {
    let stands = SLOTS.get(ctx, &(node.to_vec(), slot))?;
    Ok(stands.map(|slot| slot.program))
}

/// A row that names another slot is of one that was taken off since, and nobody's word any more.
fn row_of(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
    slot: PlacementId,
) -> Result<Option<Given>, Error> {
    let row = GIVEN.get(ctx, &(node.to_vec(), program.to_owned()))?;
    let of_the_slot = (row.and_then(|row| row.read())).filter(|row| row.slot == slot);
    Ok(of_the_slot.and_then(|row| row.given.read()))
}

pub(crate) fn reads_rows(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    let told = ran(ctx, node)?.and_then(|told| told.read());
    Ok(told.is_some_and(|runs| runs.reads_given.0))
}

/// The powers `node` opens to `program`, as far as the vote lets it ask for them.
pub(crate) fn lets(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Vec<Capability>, Error> {
    match is_noted(ctx)? && reads_rows(ctx, node)? {
        true => Ok(given(ctx, node, program)?.powers),
        false => owner_grants(ctx, node),
    }
}

/// What a slot of `program` has there without another word of its owner, as its rows stand: what it needs,
/// and each other power that is there for it.
fn handed(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Given, Error> {
    let row = grants(ctx, program)?.unwrap_or_default();
    let beside = optional(ctx, program)?;
    let powers = row.granted(&beside, &lets(ctx, node, program)?);
    let handed = Given {
        powers,
        targets: row.targets,
        ..Given::default()
    };
    Ok(match reads_rows(ctx, node)? {
        true => handed,
        false => with_all_that_opens(handed),
    })
}

/// What `program` would have on the node, or has, that its owner never gave it.
fn unsaid(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Given, Error> {
    Ok(beyond(
        &given(ctx, node, program)?,
        &handed(ctx, node, program)?,
    ))
}

/// Whether the computer's owner gave `program` by its powers' names all that it would have there, which an op
/// of the release before then places it with (`older`).
pub(crate) fn is_said_by_name(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<bool, Error> {
    let said = given(ctx, node, program)?;
    let brings = with(said.clone(), &brought_along(ctx, program, said.powers)?);
    Ok(is_nothing(&beyond(&brings, &handed(ctx, node, program)?)))
}

pub(crate) fn said_yes(ctx: &QueryCtx, node: &Node, program: &str) -> Result<(), Error> {
    let unsaid = unsaid(ctx, &node.key, program)?;
    if is_nothing(&unsaid) {
        return Ok(());
    }
    Err(wrong_state(format!(
        "{}, as they do by {}{}",
        nobody_said(&node.key, program, &unsaid),
        with_all_of_it(ctx, &node.key, program)?,
        why_so_much(ctx, &node.key)?
    )))
}

pub(crate) fn with_all_of_it(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<String, Error> {
    let gives = with(given(ctx, node, program)?, &handed(ctx, node, program)?);
    let nobody_new = Callers::Named(Vec::new());
    Ok(placing_within(
        &abi::hex(node),
        program,
        &gives,
        &nobody_new,
    ))
}

fn why_so_much(ctx: &QueryCtx, node: &[u8]) -> Result<&'static str, Error> {
    Ok(match reads_rows(ctx, node)? {
        true => "",
        false => {
            ". That computer's core is from before a program was held to what its owner gave it: until it is updated it opens all that a power can, every folder and every server inside it too, so no less can be given there"
        }
    })
}

fn nobody_said(node: &[u8], program: &str, unsaid: &Given) -> String {
    format!(
        "{program} would {} on node {}, and that computer's owner has not let it",
        would(unsaid).join("; "),
        abi::hex(node)
    )
}

/// For a write to `program`'s rows: every computer that runs it is asked about at once.
pub(crate) fn said_yes_wherever_it_runs(ctx: &ExecCtx, program: &str) -> Result<(), Error> {
    let mut refusing = Vec::new();
    for (key, _) in slots_for(ctx, program)? {
        let unsaid = unsaid(ctx, &key, program)?;
        if is_nothing(&unsaid) {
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

/// Where a computer reads one list for all that runs on it, a power given to one program there is had by each
/// other that may have it, so every one is asked about.
pub(crate) fn said_yes_there(ctx: &ExecCtx, node: &Node) -> Result<(), Error> {
    if reads_rows(ctx, &node.key)? {
        return Ok(());
    }
    for (_, slot) in SLOTS.scan(ctx, SLOTS.prefix_of(&node.key))? {
        said_yes(ctx, node, &slot.program)?;
    }
    Ok(())
}

/// Until each slot has its row, what it runs with is what it was given, so nothing may add to it.
pub(crate) fn settled(ctx: &QueryCtx) -> Result<(), Error> {
    match may::ALL_SAID.get(ctx)?.is_some() && is_noted(ctx)? {
        true => Ok(()),
        false => Err(wrong_state(
            "halo is still noting what each computer's owner lets each program do, a page at a time since its upgrade: send this again in a later block",
        )),
    }
}

/// `given` as an op carries it, refused where a card could not have shown all of it.
fn read_whole(given: &Open<Given>) -> Result<Given, Error> {
    let read = (given.read()).filter(|read| Open::of(read) == *given);
    let read = read.ok_or_else(|| {
        invalid("it names a part of what a program can be given that this network's halo doesn't know, so no card shows it to the computer's owner: leave that part out, or bring this network's halo up to date first")
    })?;
    shows_whole(&read)?;
    Ok(read)
}

pub(crate) fn asked_by_its_owner(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
    gives: &Open<Given>,
    callers: &Callers,
) -> Result<Given, Error> {
    let gives = read_whole(gives)?;
    let now = with(given(ctx, node, program)?, &gives);
    let opens = as_it_opens(ctx, node, now.clone())?;
    let untold = beyond(&now, &opens);
    if !is_nothing(&untold) {
        return Err(wrong_state(format!(
            "{}, as they do by {}{}",
            nobody_said(node, program, &untold),
            placing_within(&abi::hex(node), program, &opens, callers),
            why_so_much(ctx, node)?
        )));
    }
    let is_confined = now.has(Capability::Confined) && !now.has(Capability::Shell);
    let is_a_promise_it_breaks =
        is_confined && !accepts(ctx, node)?.contains(&Capability::Confined);
    if is_a_promise_it_breaks {
        return Err(invalid(format!(
            "node {} can't hold {program}'s commands to the folders you give, which is what confined promises: update that computer's core, or name shell, and its commands open all that the computer's user can",
            abi::hex(node)
        )));
    }
    Ok(gives)
}

/// What an op that names powers alone gives with `does`: all of what it has no word for, as such an op always
/// did.
pub(crate) fn brought_along(
    ctx: &QueryCtx,
    program: &str,
    mut does: Vec<Capability>,
) -> Result<Given, Error> {
    let asks = asked_for(ctx, program)?;
    does.extend(UNNAMED.into_iter().filter(|power| asks.contains(power)));
    Ok(with_all_that_opens(Given {
        powers: does,
        targets: grants(ctx, program)?.unwrap_or_default().targets,
        ..Given::default()
    }))
}

pub(crate) fn asked_for(ctx: &QueryCtx, program: &str) -> Result<Vec<Capability>, Error> {
    let mut asks = grants(ctx, program)?.unwrap_or_default().grants;
    asks.extend(optional(ctx, program)?);
    asks.sort();
    asks.dedup();
    Ok(asks)
}

/// What of `powers` the vote lets `program` ask for on no computer, so no owner's yes gives it there yet.
pub(crate) fn unasked(
    ctx: &QueryCtx,
    program: &str,
    powers: &[Capability],
) -> Result<Vec<Capability>, Error> {
    let mut unasked = missing(powers, &asked_for(ctx, program)?);
    unasked.sort();
    unasked.dedup();
    Ok(unasked)
}

pub(crate) fn proposed(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Given, Error> {
    let row = grants(ctx, program)?.unwrap_or_default();
    let beside = optional(ctx, program)?;
    let mut powers = placed_with(&row.grants, &beside, &lets(ctx, node, program)?);
    let can_confine = accepts(ctx, node)?.contains(&Capability::Confined);
    let asks_more_than_it_can = powers.contains(&Capability::Confined) && !can_confine;
    if asks_more_than_it_can {
        powers.retain(|power| *power != Capability::Confined);
        if beside.contains(&Capability::Shell) {
            powers.push(Capability::Shell);
        }
    }
    let takes = Given {
        powers,
        targets: row.targets,
        ..Given::default()
    };
    let takes = match reads_rows(ctx, node)? {
        true => takes,
        false => with_all_that_opens(takes),
    };
    Ok(with(given(ctx, node, program)?, &takes))
}

/// What a placement of `program` there names (`Permitted::given`): what it was given where it stands, and
/// what putting it there takes where it does not.
pub(crate) fn named_by_a_place(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Given, Error> {
    match placed_at(ctx, program.to_owned(), node.to_vec())? {
        Some(_) => given(ctx, node, program),
        None => proposed(ctx, node, program),
    }
}

/// The owner's whole word on `program` there from now on, of whoever may say it. A computer that reads one
/// list for all opens what it takes back as long as another program there has it: so where that would go on,
/// this one's slot ends, and taking back is never refused.
pub(crate) fn says(ctx: &ExecCtx, listed: &Node, program: String, now: Given) -> Result<(), Error> {
    let before = given(ctx, &listed.key, &program)?;
    let adds = !is_nothing(&beyond(&before, &now));
    if adds {
        admitted(ctx, &program)?;
    }
    let had = runs_with(ctx, &listed.key, &program)?;
    say(ctx, &listed.key, &program, now)?;
    let mut slots = Vec::new();
    if let Some(id) = placed_at(ctx, program.clone(), listed.key.clone())? {
        let lost = missing(&had, &runs_with(ctx, &listed.key, &program)?);
        if !is_nothing(&unsaid(ctx, &listed.key, &program)?) {
            remove(ctx, &listed.key, id, &program)?;
            slots.push(id);
        } else if !lost.is_empty() {
            tell(ctx, &listed.key, &program)?;
        }
    }
    if adds {
        said_yes_there(ctx, listed)?;
    }
    answer(ctx, slots);
    Ok(())
}

fn answer(ctx: &ExecCtx, slots: Vec<PlacementId>) {
    let removed = Removed { slots, more: false };
    ctx.set_return_data(abi::encode(&removed));
}

pub(crate) fn take_back(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    takes: &Open<Given>,
) -> Result<(), Error> {
    let listed = owned_by_sender(ctx, &node)?;
    settled(ctx)?;
    let takes = read_whole(takes)?;
    let before = given(ctx, &node, &program)?;
    let now = without(before.clone(), &takes);
    if let Some(covered) = still_covered(&now, &takes) {
        return Err(wrong_state(format!(
            "{program} would keep it on node {}: {covered}. Take that back, and give what it is to keep with PlaceWithin in the same request",
            abi::hex(&node)
        )));
    }
    if now == before {
        return Err(wrong_state(format!(
            "{program} was given none of that on node {}: Permits, asked with that key as node, answers what it was given",
            abi::hex(&node)
        )));
    }
    say(ctx, &node, &program, now.clone())?;
    let Some(id) = placed_at(ctx, program.clone(), node.clone())? else {
        answer(ctx, Vec::new());
        return Ok(());
    };
    let needs = grants(ctx, &program)?.unwrap_or_default();
    let needs = Given {
        powers: needs.grants,
        targets: needs.targets,
        ..Given::default()
    };
    let runs_without = is_nothing(&beyond(&now, &needs));
    if !runs_without {
        remove(ctx, &node, id, &program)?;
        answer(ctx, vec![id]);
        return Ok(());
    }
    let stays = unsaid(ctx, &listed.key, &program)?;
    if !is_nothing(&stays) {
        return Err(wrong_state(format!(
            "{program} would still {} there: node {}'s core is from before a program was held to what its owner gave it, and opens all that its powers and those of the other programs there can. Update that computer first, or take {program} off with Unplace",
            would(&stays).join("; "),
            abi::hex(&node)
        )));
    }
    tell(ctx, &node, &program)?;
    answer(ctx, Vec::new());
    Ok(())
}

/// The part of what is left that opens something of `taken` yet.
fn still_covered(left: &Given, taken: &Given) -> Option<String> {
    let folder = taken.folders.iter().find_map(|folder| {
        let read = Opened {
            writable: false,
            ..folder.clone()
        };
        let wider = left.folders.iter().find(|held| held.holds(&read))?;
        Some(format!("{} holds {}", wider.path, folder.path))
    });
    let calls_every = left.servers.read() == Some(Servers::Every);
    let names_one = match taken.servers.read() {
        Some(Servers::These(named)) => !named.is_empty(),
        _ => false,
    };
    let server = (calls_every && names_one)
        .then(|| "it was given every server inside that computer".to_owned());
    folder.or(server)
}

pub(crate) fn say(ctx: &ExecCtx, node: &[u8], program: &str, now: Given) -> Result<(), Error> {
    followed(ctx, node, program)?;
    keep(ctx, node, program, now)
}

/// Every word of an owner is written here: the row, where a slot stands, and beside it its powers, for a halo
/// and for a computer from before the rows.
fn keep(ctx: &ExecCtx, node: &[u8], program: &str, now: Given) -> Result<(), Error> {
    let at = (node.to_vec(), program.to_owned());
    let powers = may::kept_here(now.powers.clone());
    match PLACED_FOR.get(ctx, &(at.1.clone(), at.0.clone()))? {
        Some(slot) => {
            let given = Open::of(&now);
            let size = abi::encode(&given).len();
            if size > Given::BYTES {
                return Err(invalid(format!(
                    "what {program} was given on node {} would be {size} bytes, more than the {} halo keeps: name a folder that holds the others in place of each",
                    abi::hex(node),
                    Given::BYTES
                )));
            }
            GIVEN.put(ctx, &at, &Open::of(&GivenTo { slot, given }));
        }
        None => GIVEN.remove(ctx, &at),
    }
    may::keep(ctx, &(at.1, at.0), powers)
}

pub(crate) fn ends_there(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<(), Error> {
    say(ctx, node, program, Given::default())
}

pub(crate) fn forget(ctx: &ExecCtx, node: &Vec<u8>) -> Result<(), Error> {
    for (at, _) in GIVEN.scan(ctx, GIVEN.prefix_of(node))? {
        GIVEN.remove(ctx, &at);
    }
    may::forget(ctx, node)
}

pub(crate) fn follow(ctx: &ExecCtx, node: &[u8], from: &str, to: &str) -> Result<(), Error> {
    let was = (node.to_vec(), from.to_owned());
    if let Some(row) = GIVEN.get(ctx, &was)? {
        GIVEN.remove(ctx, &was);
        GIVEN.put(ctx, &(was.0, to.to_owned()), &row);
    }
    Ok(())
}

/// What an owner gave ends where the program's code asks for it no longer, wherever it stands.
pub(crate) fn within(
    ctx: &ExecCtx,
    program: &String,
    powers: &[Capability],
    targets: &[String],
) -> Result<(), Error> {
    may::within(ctx, program, powers)?;
    let is_noted = is_noted(ctx)?;
    for (node, slot) in slots_under(ctx, program)? {
        if !is_noted {
            note(ctx, &node, program, slot)?;
            continue;
        }
        let before = row_of(ctx, &node, program, slot)?.unwrap_or_default();
        let left = as_it_opens(ctx, &node, as_asked(before.clone(), powers, targets))?;
        if left != before {
            keep(ctx, &node, program, left)?;
        }
    }
    Ok(())
}

fn as_asked(given: Given, powers: &[Capability], targets: &[String]) -> Given {
    let gone = Given {
        powers: missing(&given.powers, powers),
        ..Given::default()
    };
    let mut asked = given.targets.clone();
    asked.retain(|target| targets.contains(target));
    Given {
        targets: asked,
        ..without(given, &gone)
    }
}

/// A row is never narrower than what its computer opens: a core from before the rows opens all that a power
/// can.
fn as_it_opens(ctx: &QueryCtx, node: &[u8], given: Given) -> Result<Given, Error> {
    Ok(match reads_rows(ctx, node)? {
        true => given,
        false => with_all_that_opens(given),
    })
}

/// As a computer comes to read its rows, the end of that: a power its core before opened with one that the
/// code asks for (`powers`) goes, where the code doesn't ask for it by name. Whatever else the code doesn't
/// ask for is the owner's word ahead of a vote or a version, and stays.
pub(crate) fn no_wider_than_asked(
    ctx: &ExecCtx,
    node: &[u8],
    program: &str,
    slot: PlacementId,
    powers: &[Capability],
) -> Result<(), Error> {
    let Some(before) = row_of(ctx, node, program, slot)? else {
        return Ok(());
    };
    let mut asked = before.powers.clone();
    asked.retain(|power| powers.contains(power));
    let opened = with_all_that_opens(Given {
        powers: asked,
        ..Given::default()
    });
    let unasked = Given {
        powers: missing(&opened.powers, powers),
        ..Given::default()
    };
    let left = without(before.clone(), &unasked);
    if left != before {
        keep(ctx, node, program, left)?;
    }
    Ok(())
}

/// The row of a slot that has none of its own yet: what it has today is what its owner gave it.
///
/// Where it has one, this halo wrote it, one from before the rows ran since, and this one is back. That one
/// went on writing down each power its owner gave and took back by name, so the row takes those as they are
/// now, and what they open where they are new. The rest it could not say: there the row holds, but for what
/// the program now needs and has without anybody's word.
fn noted(ctx: &QueryCtx, node: &[u8], program: &str, slot: PlacementId) -> Result<Given, Error> {
    let needs = grants(ctx, program)?.unwrap_or_default();
    let asks = asked_for(ctx, program)?;
    let at = (program.to_owned(), node.to_vec());
    let said = MAY.get(ctx, &at)?.unwrap_or_default();
    let row = row_of(ctx, node, program, slot)?;
    let unsaid = if row.is_some() { &needs.grants } else { &asks };
    let unsaid = UNNAMED.into_iter().filter(|power| unsaid.contains(power));
    let has = Given {
        powers: said.iter().copied().chain(unsaid).collect(),
        targets: needs.targets.clone(),
        ..Given::default()
    };
    let row = row.unwrap_or_default();
    let taken_back = Given {
        powers: missing(&may::kept_here(row.powers.clone()), &said),
        ..Given::default()
    };
    let left = without(row, &taken_back);
    let new = with_all_that_opens(beyond(&left, &has));
    let now = as_asked(with(left, &new), &asks, &needs.targets);
    as_it_opens(ctx, node, now)
}

fn note(ctx: &ExecCtx, node: &[u8], program: &str, slot: PlacementId) -> Result<(), Error> {
    let now = noted(ctx, node, program, slot)?;
    keep(ctx, node, program, now)
}

pub(crate) fn note_a_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = SLOTS.batch(ctx, after.as_deref(), size)?;
    for (_, slot) in page.rows {
        note(ctx, &slot.node, &slot.program, slot.id)?;
    }
    if page.next.is_none() {
        all_noted(ctx);
    }
    Ok(page.next)
}

/// The rows are this code's from here on, and nobody's while another code runs: a computer reads them where
/// the halo that runs is the one named here.
pub(crate) fn all_noted(ctx: &ExecCtx) {
    let own = ctx.env().program.clone();
    if let Ok(Some(code)) = ctx.code_of(&own) {
        GIVEN_BY_NAME.put(ctx, &code);
    }
}

pub(crate) fn kept_by(ctx: &QueryCtx) -> Result<Option<BlobId>, Error> {
    GIVEN_BY_NAME.get(ctx)
}
