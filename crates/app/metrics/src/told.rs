//! What a computer says its node and its halo counted, kept as figures. Only one that is the network's
//! own tells: whether anybody's laptop is on is nobody's figure, and what a computer says of itself its
//! owner can change. Every node counts the same blocks, so one computer tells those at a time, and another
//! takes over once it missed a round.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, code, invalid, unauthorized};
use halo_queue::{computer_of, slot_on};
use halo_role::{Working, ask};
use validators_role::Computer as Known;

use crate::shelf::{self, Reading, Shelf, Teller, ToldOn, read_as, slot_at};
use crate::spread::Buckets;
use crate::state::{LEADS, Place, Slot};
use crate::{
    Count, Counted, Counter, Counts, Spreads, Tally, Told, Whose, Work, part_of, program_in,
    telling, work,
};

/// A computer that is the network's own, by the key [`halo_role::computer`] names it by.
pub(crate) struct Computer(pub(crate) Vec<u8>);

impl Computer {
    /// Its members are, and each computer it sends metrics' own work, which halo's `SendWork` does by the
    /// vote and never by the computer's owner: one that answers its agents or sends its notices need not
    /// keep the chain.
    pub(crate) fn of(key: Vec<u8>, known: Option<Known>, slot: &Working) -> Option<Self> {
        let is_a_member = known.is_some_and(|known| known.is_a_member());
        let works_for_the_network = !slot.terms.reserved;
        (is_a_member | works_for_the_network).then_some(Self(key))
    }
}

fn computer(ctx: &QueryCtx, halo: &[u8]) -> Result<Option<Computer>, Error> {
    let Some(slot) = slot_on(ctx, halo)? else {
        return Ok(None);
    };
    let key = computer_of(ctx, halo)?;
    let known = validators_role::computer(ctx, &key)?;
    Ok(Computer::of(key, known, &slot))
}

/// The halo of a computer known by its node's key, none too where the halo role keeps no such pairs.
fn halo_beside(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    match ctx.ask_role(ask::Beside { key: key.to_vec() }) {
        Err(refused) if refused.code == code::UNSUPPORTED => Ok(None),
        answer => answer,
    }
}

pub(crate) fn tells(ctx: &QueryCtx, key: &[u8]) -> Result<bool, Error> {
    let halo = halo_beside(ctx, key)?.unwrap_or_else(|| key.to_vec());
    Ok(computer(ctx, &halo)?.is_some())
}

pub(crate) fn thing_of(told: &Told, counted: Counted, by: &str) -> String {
    let thing = match (&told.program, &told.part) {
        (Some(program), Some(part)) => part_of(program, part),
        (Some(program), None) => program.clone(),
        (None, Some(part)) => part.clone(),
        (None, None) => String::new(),
    };
    match counted.whose() {
        Whose::Its => by.to_owned(),
        Whose::OnIt => part_of(&thing, by),
        Whose::Everyones | Whose::AnyOnes => thing,
    }
}

pub(crate) fn shelf_of<'a>(told: &'a Told, counted: Counted, by: &'a str) -> Shelf<'a> {
    let program = told.program.as_deref().unwrap_or_default();
    match counted.whose() {
        Whose::Its => Shelf::Computer(by, counted.counter()),
        Whose::OnIt => Shelf::On(program, by, counted.counter()),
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
        taken.extend([Whose::Its, Whose::OnIt, Whose::Everyones]);
    }
    if leads {
        taken.push(Whose::AnyOnes);
    }
    taken
}

/// How the means that were told spread, by what they are of.
type Spread<'a> = BTreeMap<(Counted, Option<&'a str>, Option<&'a str>), Buckets>;

fn spread(spreads: &[Spreads]) -> Spread<'_> {
    let spreads = spreads.iter().map(|spread| {
        let of = (spread.of, spread.program.as_deref(), spread.part.as_deref());
        (of, spread.buckets.iter().copied().collect())
    });
    spreads.collect()
}

/// A program named with nothing new stands as it did, on the shelves of what is added up and of what is
/// alike. What it does on one computer is no part of that: a halo that counts it says so each time, by
/// what waits, and one that doesn't would otherwise read as one on which nothing is asked.
fn by_shelf<'a>(
    told: &'a [Told],
    spread: &Spread,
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
            let of = (count.of, told.program.as_deref(), told.part.as_deref());
            let read = read_as(count.of.takes(), count.total, count.per, now);
            let reading = Reading {
                spread: spread.get(&of).cloned(),
                ..Reading::new(count.of.name(), thing_of(told, count.of, by), read)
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

pub(crate) fn tell(ctx: &ExecCtx, tally: Tally) -> Result<(), Error> {
    let Tally {
        node,
        halo,
        spreads,
    } = tally;
    let spread = spread(&spreads);
    let env = ctx.env();
    let Some(Computer(key)) = computer(ctx, &env.signer()?)? else {
        return Err(unauthorized(
            "only a computer that metrics is placed on, and that is a member of the network or gets metrics' work from it (halo's SendWork), tells what it counted, through metrics' own code there",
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
        for (shelf, readings) in by_shelf(&told, &spread, counter, &by, &taken, env.time) {
            is_kept |= shelf::keep(ctx, shelf, teller, readings)?;
        }
        if is_kept {
            read.extend(words_read(counter, &taken));
        }
    }
    telling::read(ctx, &read.into_iter().collect::<Vec<_>>())
}

pub(crate) fn under_its_name(thing: String, from: &ProgramId, to: &ProgramId) -> String {
    match program_in(&thing) == from {
        true => format!("{to}{}", &thing[from.len()..]),
        false => thing,
    }
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &ProgramId, to: &ProgramId) -> Result<(), Error> {
    let called = |place: Place| Place {
        thing: under_its_name(place.thing, from, to),
        ..place
    };
    let computers = ToldOn::of(ctx, from)?;
    let shelves = computers.shelves(from).into_iter();
    for (stood, now) in shelves.zip(computers.shelves(to)) {
        if let Some(shelf) = shelf::renamed(ctx, stood, now, called)? {
            work::go_on(ctx, Work::Sweep { shelf });
        }
    }
    Ok(())
}
