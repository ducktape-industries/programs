//! What a computer says its node and its halo counted, kept as figures. Only a member of the network
//! tells: whether anybody's laptop is on is nobody's figure. Every node counts the same blocks, so one
//! computer tells those at a time, and another takes over once it missed a round.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, invalid, unauthorized, wrong_state};
use halo_contract::{Query as Halo, Reply as FromHalo};
use valset_contract::{Query as Valset, Reply as FromValset};

use crate::shelf::{self, Reading, Shelf, Teller, read_as, slot_at};
use crate::state::{LEADS, Place, Slot};
use crate::{
    Count, Counted, Counter, Counts, Told, Whose, Work, part_of, program_in, telling, work,
};

/// A computer by the key it is a member of the network with. Placed code runs and signs under the key of
/// its halo, and a computer that keeps the chain is a member with that of the node beside it.
pub(crate) struct Computer(pub(crate) Vec<u8>);

impl Computer {
    pub(crate) fn of(halo: &[u8], node: Option<Vec<u8>>) -> Self {
        Self(node.unwrap_or_else(|| halo.to_vec()))
    }
}

pub(crate) fn beside_asked(key: &[u8]) -> Halo {
    Halo::Beside { key: key.to_vec() }
}

pub(crate) fn beside_told(answer: FromHalo) -> Result<Option<Vec<u8>>, Error> {
    match answer {
        FromHalo::Beside(other) => Ok(other),
        _ => Err(wrong_state(
            "the halo role answered Beside with another reply",
        )),
    }
}

pub(crate) fn member_asked(Computer(key): &Computer) -> Valset {
    Valset::Membership { key: key.clone() }
}

pub(crate) fn member_told(answer: FromValset) -> Result<bool, Error> {
    match answer {
        FromValset::Membership(held) => Ok(held.is_some()),
        _ => Err(wrong_state(
            "the validators role answered Membership with another reply",
        )),
    }
}

fn beside(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    beside_told(ctx.query(halo, &beside_asked(key))?)
}

fn computer(ctx: &QueryCtx, halo: &[u8]) -> Result<Option<Computer>, Error> {
    if halo_queue::placed_on(ctx, halo)?.is_none() {
        return Ok(None);
    }
    let computer = Computer::of(halo, beside(ctx, halo)?);
    let validators = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let is_member = member_told(ctx.query(validators, &member_asked(&computer))?)?;
    Ok(is_member.then_some(computer))
}

pub(crate) fn tells(ctx: &QueryCtx, key: &[u8]) -> Result<bool, Error> {
    let halo = beside(ctx, key)?.unwrap_or_else(|| key.to_vec());
    Ok(computer(ctx, &halo)?.is_some())
}

pub(crate) fn thing_of(told: &Told, counted: Counted, by: &str) -> String {
    match (&told.program, &told.part, counted.whose()) {
        (_, _, Whose::Its) => by.to_owned(),
        (Some(program), Some(part), _) => part_of(program, part),
        (Some(program), None, _) => program.clone(),
        (None, Some(part), _) => part.clone(),
        (None, None, _) => String::new(),
    }
}

pub(crate) fn shelf_of<'a>(told: &'a Told, counted: Counted, by: &'a str) -> Shelf<'a> {
    let program = told.program.as_deref().unwrap_or_default();
    match counted.whose() {
        Whose::Its => Shelf::Computer(by, counted.counter()),
        Whose::Everyones => Shelf::Together(program, counted.counter()),
        Whose::AnyOnes => Shelf::Alike(program),
    }
}

pub(crate) fn leads(leader: Option<&(Vec<u8>, Slot)>, node: &[u8], slot: Slot) -> bool {
    match leader {
        None => true,
        Some((who, last)) => (who == node) | (last + 1 < slot),
    }
}

fn is_of_another(told: &Told) -> bool {
    let names_another = told.program.is_some() | told.part.is_some();
    let its = |count: &Count| count.of.whose() == Whose::Its;
    names_another & told.counts.iter().any(its)
}

fn tells_of_another(counts: &Counts) -> bool {
    counts.told.iter().any(is_of_another)
}

fn says(told: &[Told], is_meant: impl Fn(Whose) -> bool) -> bool {
    let mut counts = told.iter().flat_map(|told| &told.counts);
    counts.any(|count| is_meant(count.of.whose()))
}

fn taken(told: &[Told], leads: bool) -> Vec<Whose> {
    let mut taken = Vec::new();
    if says(told, |whose| whose != Whose::AnyOnes) {
        taken.extend([Whose::Its, Whose::Everyones]);
    }
    if leads {
        taken.push(Whose::AnyOnes);
    }
    taken
}

fn by_shelf<'a>(
    told: &'a [Told],
    counter: Counter,
    by: &'a str,
    taken: &[Whose],
    now: u64,
) -> BTreeMap<Shelf<'a>, Vec<Reading>> {
    let mut shelves: BTreeMap<Shelf, Vec<Reading>> = BTreeMap::new();
    for told in told {
        if let Some(program) = &told.program {
            if taken.contains(&Whose::Everyones) {
                shelves
                    .entry(Shelf::Together(program, counter))
                    .or_default();
            }
            if taken.contains(&Whose::AnyOnes) {
                shelves.entry(Shelf::Alike(program)).or_default();
            }
        }
        for count in &told.counts {
            let is_taken = taken.contains(&count.of.whose());
            if !(is_taken & (count.of.counter() == counter)) {
                continue;
            }
            let reading = Reading {
                figure: count.of.name().to_owned(),
                thing: thing_of(told, count.of, by),
                read: read_as(count.of.takes(), count.total, count.per, now),
            };
            let shelf = shelf_of(told, count.of, by);
            shelves.entry(shelf).or_default().push(reading);
        }
    }
    shelves
}

fn words_read(counter: Counter, taken: &[Whose]) -> impl Iterator<Item = String> {
    let read = Counted::ALL
        .iter()
        .filter(move |counted| (counted.counter() == counter) & taken.contains(&counted.whose()));
    read.map(|counted| counted.name().to_owned())
}

pub(crate) fn tell(ctx: &ExecCtx, node: Option<Counts>, halo: Option<Counts>) -> Result<(), Error> {
    let env = ctx.env();
    let Some(Computer(key)) = computer(ctx, &env.signer()?)? else {
        return Err(unauthorized(
            "only a member computer of the network that metrics is placed on tells what it counted, through metrics' own code there",
        ));
    };
    let of_another = [&node, &halo].map(|counts| counts.as_ref().is_some_and(tells_of_another));
    if of_another.contains(&true) {
        return Err(invalid(
            "what a computer counts of itself names no program and no part: it is told of the one that sends it",
        ));
    }
    let slot = slot_at(env.time);
    let tells_for_all = node
        .as_ref()
        .is_some_and(|node| says(&node.told, |whose| whose == Whose::AnyOnes));
    let leads = tells_for_all & leads(LEADS.get(ctx)?.as_ref(), &key, slot);
    if leads {
        LEADS.put(ctx, &(key.clone(), slot));
    }
    let by = abi::hex(&key);
    let mut read = BTreeSet::new();
    for (counter, counts) in [(Counter::Node, node), (Counter::Halo, halo)] {
        let Some(Counts { began, told }) = counts else {
            continue;
        };
        let teller = Teller { by: &key, began };
        let taken = taken(&told, leads & (counter == Counter::Node));
        let mut is_kept = false;
        for (shelf, readings) in by_shelf(&told, counter, &by, &taken, env.time) {
            is_kept |= shelf::keep(ctx, shelf, teller, readings)?;
        }
        if is_kept {
            read.extend(words_read(counter, &taken));
        }
    }
    telling::read(ctx, &read.into_iter().collect::<Vec<_>>())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &ProgramId, to: &ProgramId) -> Result<(), Error> {
    let called = |mut place: Place| {
        if program_in(&place.thing) == from {
            place.thing = format!("{to}{}", &place.thing[from.len()..]);
        }
        place
    };
    for (stood, now) in Shelf::of_a_program(from)
        .into_iter()
        .zip(Shelf::of_a_program(to))
    {
        if let Some(shelf) = shelf::renamed(ctx, stood, now, called)? {
            work::go_on(ctx, Work::Sweep { shelf });
        }
    }
    Ok(())
}
