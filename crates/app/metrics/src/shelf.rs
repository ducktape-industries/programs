//! What was read, kept. A shelf holds what one teller says at once: every total there was until each
//! reading, so that what came over any time is one row less another (`over`). Rows thin out as they age,
//! and nothing is ever folded.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use ::program::{Error, ExecCtx, QueryCtx, Range};
use store::Map;

use crate::packed::{Row, Total, pack, unpack};
use crate::spread::{self, Buckets};
use crate::state::{
    AT, Keeps, LAST_SHELF, ON, PLACES, Place, SAID, SAID_SPREADS, SHELVES, SPREADS, Said, ShelfId,
    Slot,
};
use crate::{Counter, DAY, EACH_FOR, EVERY, HOUR, HOURLY_FOR, THINGS, Takes};

pub(crate) const PER_HOUR: Slot = (HOUR / EVERY) as Slot;
pub(crate) const PER_DAY: Slot = (DAY / EVERY) as Slot;
pub(crate) const EACH: Slot = (EACH_FOR / EVERY) as Slot;
const HOURLY: Slot = (HOURLY_FOR / EVERY) as Slot;
pub(crate) const NEWEST: Slot = Slot::MAX - 1;
pub(crate) const SWEPT_AT_ONCE: u64 = 500;

pub(crate) fn slot_at(time: u64) -> Slot {
    Slot::try_from(time / EVERY).unwrap_or(Slot::MAX)
}

pub(crate) fn time_of(slot: Slot) -> u64 {
    u64::from(slot) * EVERY
}

/// What a shelf is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Shelf<'a> {
    /// A figure made of an answer.
    Figure(&'a str),
    /// What metrics says of its own reading.
    Rounds,
    /// What a computer, by its key in hex, counts of itself.
    Computer(&'a str, Counter),
    /// What a program does on a computer, by that key.
    On(&'a str, &'a str, Counter),
    /// What each computer counts a part of: of a program, or of the network by the empty text.
    Together(&'a str, Counter),
    /// What every node counts alike of a program, or of the network by the empty text.
    Alike(&'a str),
}

impl Shelf<'_> {
    pub(crate) fn key(self) -> (String, String) {
        let (sort, name) = match self {
            Shelf::On(program, name, Counter::Node) => {
                return (format!("node on {program}"), name.to_owned());
            }
            Shelf::On(program, name, Counter::Halo) => {
                return (format!("halo on {program}"), name.to_owned());
            }
            Shelf::Figure(figure) => ("figure", figure),
            Shelf::Rounds => ("rounds", ""),
            Shelf::Computer(name, Counter::Node) => ("node", name),
            Shelf::Computer(name, Counter::Halo) => ("halo", name),
            Shelf::Together(name, Counter::Node) => ("nodes", name),
            Shelf::Together(name, Counter::Halo) => ("halos", name),
            Shelf::Alike(name) => ("alike", name),
        };
        (sort.to_owned(), name.to_owned())
    }

    fn has_one_teller(self) -> bool {
        match self {
            Shelf::Figure(_)
            | Shelf::Rounds
            | Shelf::Computer(..)
            | Shelf::On(..)
            | Shelf::Alike(_) => true,
            Shelf::Together(..) => false,
        }
    }

    fn names_all(self) -> bool {
        match self {
            Shelf::Figure(_) | Shelf::Rounds => true,
            Shelf::Computer(..) | Shelf::On(..) | Shelf::Together(..) | Shelf::Alike(_) => false,
        }
    }
}

/// Which computers told what a program does on them.
pub(crate) struct ToldOn([(Counter, Vec<String>); 2]);

impl ToldOn {
    pub(crate) fn of(ctx: &QueryCtx, program: &str) -> Result<ToldOn, Error> {
        let on = |counter: Counter| {
            let (sort, _) = Shelf::On(program, "", counter).key();
            let shelves = SHELVES.scan(ctx, SHELVES.prefix_of(&sort))?.into_iter();
            let computers = shelves.map(|((_, computer), _)| computer).collect();
            Ok::<_, Error>((counter, computers))
        };
        Ok(ToldOn([on(Counter::Node)?, on(Counter::Halo)?]))
    }

    /// Every shelf the computers fill of a program, by whichever name it runs, in one order.
    pub(crate) fn shelves<'a>(&'a self, program: &'a str) -> Vec<Shelf<'a>> {
        let mut shelves = vec![
            Shelf::Alike(program),
            Shelf::Together(program, Counter::Node),
            Shelf::Together(program, Counter::Halo),
        ];
        for (counter, computers) in &self.0 {
            let on = |by| Shelf::On(program, by, *counter);
            shelves.extend(computers.iter().map(|by| on(by.as_str())));
        }
        shelves
    }
}

/// Who tells a shelf, and since when it counts, by its own clock: a program's own totals have no such
/// time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Teller<'a> {
    pub(crate) by: &'a [u8],
    pub(crate) began: u64,
}

/// One value as it was read: what stands, all there has been, or two totals of which one is told for
/// each of the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Read {
    Standing(u64),
    Growing(u64),
    Mean { sum: u64, count: u64 },
}

impl Read {
    fn keeps(self) -> Keeps {
        match self {
            Read::Standing(_) => Keeps::Standing,
            Read::Growing(_) => Keeps::Growing,
            Read::Mean { .. } => Keeps::Mean,
        }
    }

    pub(crate) fn total(self) -> Total {
        match self {
            Read::Standing(sum) => Total { sum, count: 1 },
            Read::Growing(sum) => Total { sum, count: 0 },
            Read::Mean { sum, count } => Total { sum, count },
        }
    }
}

pub(crate) struct Reading {
    pub(crate) figure: String,
    pub(crate) thing: String,
    pub(crate) read: Read,
    pub(crate) spread: Option<Buckets>,
}

impl Reading {
    pub(crate) fn new(figure: &str, thing: String, read: Read) -> Reading {
        Reading {
            figure: figure.to_owned(),
            thing,
            read,
            spread: None,
        }
    }
}

pub(crate) fn read_as(takes: Takes, value: u64, per: Option<u64>, now: u64) -> Read {
    match takes {
        Takes::Standing => Read::Standing(value),
        Takes::Growing => Read::Growing(value),
        Takes::Mean | Takes::Spread => Read::Mean {
            sum: value,
            count: per.unwrap_or(0),
        },
        Takes::Since => Read::Standing(ago(value, now)),
    }
}

pub(crate) fn ago(time: u64, now: u64) -> u64 {
    now.saturating_sub(time).saturating_mul(1_000)
}

pub(crate) fn less(now: Total, before: Total) -> Total {
    Total {
        sum: now.sum.saturating_sub(before.sum),
        count: now.count.saturating_sub(before.count),
    }
}

pub(crate) fn id_of(ctx: &QueryCtx, shelf: Shelf) -> Result<Option<ShelfId>, Error> {
    SHELVES.get(ctx, &shelf.key())
}

fn made(ctx: &ExecCtx, shelf: Shelf) -> Result<ShelfId, Error> {
    if let Some(id) = id_of(ctx, shelf)? {
        return Ok(id);
    }
    let id = LAST_SHELF.get(ctx)?.unwrap_or(0) + 1;
    LAST_SHELF.put(ctx, &id);
    SHELVES.put(ctx, &shelf.key(), &id);
    Ok(id)
}

pub(crate) fn places(ctx: &QueryCtx, id: ShelfId) -> Result<Vec<Place>, Error> {
    Ok(PLACES.get(ctx, &id)?.unwrap_or_default())
}

/// What a teller said last, by figure and thing.
pub(crate) type LastSaid = BTreeMap<(String, String), Total>;

fn by_name(places: Vec<Place>, totals: &[u8]) -> LastSaid {
    let totals = unpack(&places, totals);
    let named = places.into_iter().map(|place| (place.figure, place.thing));
    named.zip(totals).collect()
}

pub(crate) fn told_last(ctx: &QueryCtx, shelf: Shelf) -> Result<Option<(Slot, LastSaid)>, Error> {
    let Some(id) = id_of(ctx, shelf)? else {
        return Ok(None);
    };
    let Some(said) = SAID.get(ctx, &(id, Vec::new()))? else {
        return Ok(None);
    };
    Ok(Some((said.slot, by_name(places(ctx, id)?, &said.totals))))
}

pub(crate) fn said_from_here(
    ctx: &QueryCtx,
    shelf: Shelf,
    teller: Teller,
) -> Result<LastSaid, Error> {
    let program = ctx.env().program.clone();
    let Some(id) = SHELVES.row_of(ctx, &program, &shelf.key())? else {
        return Ok(BTreeMap::new());
    };
    let said = SAID.row_of(ctx, &program, &(id, seat(shelf, teller.by)))?;
    let Some(said) = said.filter(|said| goes_on(said, teller)) else {
        return Ok(BTreeMap::new());
    };
    let places = PLACES.row_of(ctx, &program, &id)?;
    Ok(by_name(places.unwrap_or_default(), &said.totals))
}

fn goes_on(said: &Said, teller: Teller) -> bool {
    (said.by == teller.by) & (said.began == teller.began)
}

fn seat(shelf: Shelf, by: &[u8]) -> Vec<u8> {
    match shelf.has_one_teller() {
        true => Vec::new(),
        false => by.to_vec(),
    }
}

/// How the buckets of a figure at each thing stood when its teller said them last.
pub(crate) type SpreadsSaid = BTreeMap<(String, String), Buckets>;

pub(crate) fn spreads_said_from_here(
    ctx: &QueryCtx,
    shelf: Shelf,
    teller: Teller,
) -> Result<SpreadsSaid, Error> {
    let program = ctx.env().program.clone();
    let Some(id) = SHELVES.row_of(ctx, &program, &shelf.key())? else {
        return Ok(BTreeMap::new());
    };
    let seat = (id, seat(shelf, teller.by));
    let said = SAID.row_of(ctx, &program, &seat)?;
    if !said.is_some_and(|said| goes_on(&said, teller)) {
        return Ok(BTreeMap::new());
    }
    let places = PLACES.row_of(ctx, &program, &id)?.unwrap_or_default();
    let said = spread::said_from_here(ctx, &seat)?.into_iter();
    let named = said.filter_map(|(place, buckets)| {
        let Place { figure, thing, .. } = places.get(place)?;
        Some(((figure.clone(), thing.clone()), buckets))
    });
    Ok(named.collect())
}

/// How a reading stands to the one its teller said before it. Where it is of a count begun anew, or of another
/// teller's, what was said before is no part of it: neither the totals nor how they spread. `covers` is how many
/// rounds it tells of. Of what every node counts alike it is none where the count began within the round, since
/// the blocks went on before that; what a computer counts of itself lacks nothing then.
struct After {
    said: Vec<Total>,
    is_known: bool,
    is_anew: bool,
    covers: Slot,
}

impl After {
    fn of(shelf: Shelf, said: Option<&Said>, teller: Teller, places: &[Place], now: u64) -> After {
        let nothing = vec![Total::default(); places.len()];
        let began = slot_at(teller.began);
        let is_after = |said: &&Said| {
            let began_since = began >= said.slot;
            (said.by == teller.by) & (goes_on(said, teller) | began_since)
        };
        let Some(said) = said.filter(is_after) else {
            return After {
                said: nothing,
                is_known: false,
                is_anew: true,
                covers: 0,
            };
        };
        let covers = slot_at(now).saturating_sub(said.slot);
        if goes_on(said, teller) {
            return After {
                said: filled(unpack(places, &said.totals), places.len()),
                is_known: true,
                is_anew: false,
                covers,
            };
        }
        let covers = match (shelf, slot_at(now.saturating_sub(teller.began))) {
            (Shelf::Alike(_), 0) => 0,
            (_, counted) => covers.min(counted.saturating_add(1)),
        };
        After {
            said: nothing,
            is_known: true,
            is_anew: true,
            covers,
        }
    }
}

fn filled(mut totals: Vec<Total>, places: usize) -> Vec<Total> {
    totals.resize(places, Total::default());
    totals
}

/// The first total that fell, where one that only grows did.
pub(crate) struct Fell {
    pub(crate) thing: String,
    pub(crate) from: u64,
    pub(crate) to: u64,
}

pub(crate) fn fell(
    ctx: &QueryCtx,
    shelf: Shelf,
    readings: &[Reading],
) -> Result<Option<Fell>, Error> {
    let Some((_, said)) = told_last(ctx, shelf)? else {
        return Ok(None);
    };
    let fell = readings.iter().find_map(|reading| {
        let now = match reading.read {
            Read::Standing(_) => return None,
            grows => grows.total(),
        };
        let before = said.get(&(reading.figure.clone(), reading.thing.clone()))?;
        let is_less = (now.sum < before.sum) | (now.count < before.count);
        is_less.then(|| Fell {
            thing: reading.thing.clone(),
            from: before.sum,
            to: now.sum,
        })
    });
    Ok(fell)
}

pub(crate) fn keep(
    ctx: &ExecCtx,
    shelf: Shelf,
    teller: Teller,
    readings: Vec<Reading>,
) -> Result<bool, Error> {
    let now = ctx.env().time;
    let slot = slot_at(now);
    let is_nothing = readings.is_empty() & id_of(ctx, shelf)?.is_none();
    if is_nothing {
        return Ok(false);
    }
    let id = made(ctx, shelf)?;
    let mut places = places(ctx, id)?;
    let seat = (id, seat(shelf, teller.by));
    let last = SAID.get(ctx, &seat)?;
    if last.as_ref().is_some_and(|last| last.slot >= slot) {
        return Ok(false);
    }
    let newest = newest(ctx, id, &places)?;
    let After {
        mut said,
        is_known,
        is_anew,
        covers,
    } = After::of(shelf, last.as_ref(), teller, &places, now);
    if is_anew {
        spread::forget_said(ctx, &seat);
    }
    let mut row = Row {
        covered: covered(ctx, id, slot, covers, newest.as_ref())?,
        totals: newest
            .as_ref()
            .map_or_else(Vec::new, |(_, row)| row.totals.clone()),
    };
    row.totals = filled(row.totals, places.len());
    let mut room = Room::of(shelf, &places, last.map(|last| last.gone), &readings, slot);
    let mut spreads = BTreeMap::new();
    for reading in readings {
        let total = reading.read.total();
        let place = room.place(&mut places, &reading, slot);
        said = filled(said, places.len());
        row.totals = filled(row.totals, places.len());
        let took_over = room.took_over.contains(&place);
        if took_over {
            said[place] = Total::default();
            row.totals[place] = Total::default();
        }
        let before = std::mem::replace(&mut said[place], total);
        let is_known = is_known & !took_over;
        let came = match reading.read {
            Read::Standing(_) => total,
            Read::Growing(_) if is_known & (covers > 0) => less(total, before),
            Read::Mean { .. } if is_known => less(total, before),
            Read::Growing(_) | Read::Mean { .. } => Total::default(),
        };
        let so_far = &mut row.totals[place];
        so_far.sum = so_far.sum.saturating_add(came.sum);
        so_far.count = so_far.count.saturating_add(came.count);
        if let Some(buckets) = reading.spread {
            let is_first = is_known & (before.count == 0);
            spreads.insert(place, spread::Told { buckets, is_first });
        }
    }
    if room.has_changed {
        let figures: BTreeSet<&String> = places.iter().map(|place| &place.figure).collect();
        for figure in figures {
            ON.insert(ctx, &(figure.clone(), id));
        }
        PLACES.put(ctx, &id, &places);
    }
    AT.put(ctx, &(id, slot), &row.pack(&places));
    let said = Said {
        slot,
        by: teller.by.to_vec(),
        began: teller.began,
        totals: pack(&places, &said),
        gone: room.gone(),
    };
    SAID.put(ctx, &seat, &said);
    spread::keep(ctx, &seat, slot, spreads, &room.took_over)?;
    if let Some((before, _)) = newest {
        thin(ctx, AT, id, before, slot, EACH, PER_HOUR)?;
        thin(ctx, AT, id, before, slot, HOURLY, PER_DAY)?;
    }
    Ok(true)
}

fn covered(
    ctx: &QueryCtx,
    id: ShelfId,
    slot: Slot,
    covers: Slot,
    newest: Option<&(Slot, Row)>,
) -> Result<Slot, Error> {
    let Some((at, row)) = newest else {
        return Ok(0);
    };
    if *at < slot {
        return Ok(row.covered + covers.min(slot - at));
    }
    let before = until(ctx, id, slot.saturating_sub(1), &[])?;
    let reached = before.map_or(0, |(at, before)| before.covered + covers.min(slot - at));
    Ok(reached.max(row.covered))
}

/// Which place each thing has on a shelf. One new to it takes a place of its own, or on a full shelf
/// takes over that of the thing gone longest, and nobody knows whether it was there before.
struct Room {
    at: BTreeMap<(String, String), usize>,
    unnamed: BTreeMap<usize, Slot>,
    took_over: BTreeSet<usize>,
    has_changed: bool,
}

impl Room {
    fn of(
        shelf: Shelf,
        places: &[Place],
        gone: Option<Vec<(u32, Slot)>>,
        readings: &[Reading],
        slot: Slot,
    ) -> Room {
        let at: BTreeMap<(String, String), usize> = (0..)
            .zip(places)
            .map(|(at, place)| ((place.figure.clone(), place.thing.clone()), at))
            .collect();
        let mut unnamed = BTreeMap::new();
        if shelf.names_all() {
            unnamed.extend((0..places.len()).map(|place| (place, slot)));
            let gone = gone.unwrap_or_default().into_iter();
            unnamed.extend(gone.map(|(place, since)| (place as usize, since)));
            for reading in readings {
                if let Some(place) = at.get(&(reading.figure.clone(), reading.thing.clone())) {
                    unnamed.remove(place);
                }
            }
        }
        Room {
            at,
            unnamed,
            took_over: BTreeSet::new(),
            has_changed: false,
        }
    }

    fn place(&mut self, places: &mut Vec<Place>, reading: &Reading, slot: Slot) -> usize {
        let series = (reading.figure.clone(), reading.thing.clone());
        if let Some(place) = self.at.get(&series) {
            return *place;
        }
        self.has_changed = true;
        let keeps = reading.read.keeps();
        let longest = self.unnamed.iter().min_by_key(|(_, since)| **since);
        let longest = longest.map(|(at, _)| *at);
        let at = longest.filter(|_| places.len() >= THINGS);
        let at = at.unwrap_or(places.len());
        let took_over = at < places.len();
        let place = Place {
            figure: reading.figure.clone(),
            thing: reading.thing.clone(),
            keeps,
            from: match (took_over, keeps) {
                (false, _) => 0,
                (true, Keeps::Standing) => slot,
                (true, Keeps::Growing | Keeps::Mean) => slot + 1,
            },
        };
        if took_over {
            self.unnamed.remove(&at);
            self.took_over.insert(at);
            places[at] = place;
        } else {
            places.push(place);
        }
        self.at.insert(series, at);
        at
    }

    fn gone(&self) -> Vec<(u32, Slot)> {
        let gone = self.unnamed.iter();
        gone.map(|(place, since)| (*place as u32, *since)).collect()
    }
}

pub(crate) fn thin(
    ctx: &ExecCtx,
    rows: Map<(ShelfId, Slot), Vec<u8>>,
    id: ShelfId,
    before: Slot,
    now: Slot,
    age: Slot,
    step: Slot,
) -> Result<(), Error> {
    let from = |slot: Slot| slot.saturating_sub(age) / step * step;
    let (from, to) = (from(before), from(now));
    if from == to {
        return Ok(());
    }
    let aged = Range::new(rows.key(&(id, from)), Some(rows.key(&(id, to))));
    let mut left = None;
    for (key, _) in rows.scan(ctx, aged)? {
        let of = key.1 / step;
        match left == Some(of) {
            true => rows.remove(ctx, &key),
            false => left = Some(of),
        }
    }
    Ok(())
}

fn until(
    ctx: &QueryCtx,
    id: ShelfId,
    slot: Slot,
    places: &[Place],
) -> Result<Option<(Slot, Row)>, Error> {
    let end = AT.key(&(id, slot.saturating_add(1)));
    let last = Range::new(AT.key(&id), Some(end)).reverse().limit(1);
    let row = AT.scan(ctx, last)?.pop();
    Ok(row.map(|((_, slot), row)| (slot, Row::unpack(places, &row))))
}

fn newest(ctx: &QueryCtx, id: ShelfId, places: &[Place]) -> Result<Option<(Slot, Row)>, Error> {
    until(ctx, id, NEWEST, places)
}

pub(crate) fn breaks_off(ctx: &ExecCtx, shelf: Shelf) -> Result<(), Error> {
    match id_of(ctx, shelf)? {
        Some(id) => counts_anew(ctx, id),
        None => Ok(()),
    }
}

pub(crate) fn counts_anew(ctx: &ExecCtx, id: ShelfId) -> Result<(), Error> {
    for (key, _) in SAID.scan(ctx, SAID.prefix_of(&id))? {
        SAID.remove(ctx, &key);
        SAID_SPREADS.remove(ctx, &key);
    }
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, shelf: Shelf) -> Result<Option<ShelfId>, Error> {
    let Some(id) = id_of(ctx, shelf)? else {
        return Ok(None);
    };
    SHELVES.remove(ctx, &shelf.key());
    for place in places(ctx, id)? {
        ON.remove(ctx, &(place.figure, id));
    }
    Ok(Some(id))
}

fn is_let_go(ctx: &QueryCtx, id: ShelfId, places: &[Place]) -> bool {
    let is_found = |place: &Place| ON.has(ctx, &(place.figure.clone(), id));
    !places.iter().any(is_found)
}

pub(crate) fn sweep(ctx: &ExecCtx, id: ShelfId) -> Result<bool, Error> {
    if !is_let_go(ctx, id, &places(ctx, id)?) {
        return Ok(false);
    }
    let mut is_all = true;
    for kept in [AT, SPREADS] {
        let rows = kept.scan(ctx, kept.prefix_of(&id).limit(SWEPT_AT_ONCE))?;
        is_all &= (rows.len() as u64) < SWEPT_AT_ONCE;
        for (key, _) in rows {
            kept.remove(ctx, &key);
        }
    }
    if is_all {
        counts_anew(ctx, id)?;
        PLACES.remove(ctx, &id);
    }
    Ok(!is_all)
}

pub(crate) fn renamed(
    ctx: &ExecCtx,
    shelf: Shelf,
    under: Shelf,
    called: impl Fn(Place) -> Place,
) -> Result<Option<ShelfId>, Error> {
    let Some(id) = id_of(ctx, shelf)? else {
        return Ok(None);
    };
    let of_another = let_go(ctx, under)?;
    SHELVES.remove(ctx, &shelf.key());
    SHELVES.put(ctx, &under.key(), &id);
    let places = places(ctx, id)?;
    for place in &places {
        ON.remove(ctx, &(place.figure.clone(), id));
    }
    let places: Vec<Place> = places.into_iter().map(called).collect();
    for place in &places {
        ON.insert(ctx, &(place.figure.clone(), id));
    }
    PLACES.put(ctx, &id, &places);
    counts_anew(ctx, id)?;
    Ok(of_another)
}

pub(crate) fn after(ctx: &QueryCtx, id: ShelfId) -> Result<Option<ShelfId>, Error> {
    let mut last = PLACES.key(&id);
    loop {
        let next = PLACES.batch(ctx, Some(&last), 1)?.rows.pop();
        let Some((id, places)) = next else {
            return Ok(None);
        };
        if !is_let_go(ctx, id, &places) {
            return Ok(Some(id));
        }
        last = PLACES.key(&id);
    }
}

pub(crate) fn computers(ctx: &QueryCtx) -> Result<BTreeMap<String, Slot>, Error> {
    let mut computers = BTreeMap::new();
    for counter in [Counter::Node, Counter::Halo] {
        let (sort, _) = Shelf::Computer("", counter).key();
        for ((_, computer), id) in SHELVES.scan(ctx, SHELVES.prefix_of(&sort))? {
            let Some(said) = SAID.get(ctx, &(id, Vec::new()))? else {
                continue;
            };
            let last = computers.entry(computer).or_insert(said.slot);
            *last = said.slot.max(*last);
        }
    }
    Ok(computers)
}

pub(crate) fn gone(ctx: &QueryCtx, id: ShelfId) -> Result<BTreeSet<usize>, Error> {
    let said = SAID.get(ctx, &(id, Vec::new()))?;
    let gone = said.map(|said| said.gone).unwrap_or_default().into_iter();
    Ok(gone.map(|(place, _)| place as usize).collect())
}

/// What a place was over a time, and of a mean how many that is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Over {
    pub(crate) value: u64,
    pub(crate) of: u64,
}

/// What came to a place between two of its rows, and how many slots of that time were read: nobody
/// knows of a time that goes back past the first reading.
struct Between {
    keeps: Keeps,
    came: Total,
    read: Option<Slot>,
}

impl Between {
    fn mean(&self) -> Option<Over> {
        let mean = self.came.sum.checked_div(self.came.count);
        mean.map(|value| Over {
            value,
            of: self.came.count,
        })
    }

    fn over(&self, span: Slot) -> Option<Over> {
        if self.keeps != Keeps::Growing {
            return self.mean();
        }
        let asked = u128::from(self.came.sum) * u128::from(span);
        let value = asked.checked_div(u128::from(self.read?))?;
        Some(Over {
            value: u64::try_from(value).unwrap_or(u64::MAX),
            of: 1,
        })
    }

    fn most(&self) -> Option<u64> {
        match self.keeps {
            Keeps::Growing => Some(self.came.sum),
            Keeps::Standing | Keeps::Mean => self.mean().map(|mean| mean.value),
        }
    }
}

type Reached = Option<Rc<(Slot, Row)>>;
type Spread = Option<Rc<(Slot, Vec<u8>)>>;

/// Reads shelves, each row once however many figures stand on it.
pub(crate) struct Shelves<'a> {
    ctx: &'a QueryCtx,
    places: RefCell<BTreeMap<ShelfId, Rc<Vec<Place>>>>,
    rows: RefCell<BTreeMap<(ShelfId, Slot), Reached>>,
    spreads: RefCell<BTreeMap<(ShelfId, Slot), Spread>>,
}

impl<'a> Shelves<'a> {
    pub(crate) fn new(ctx: &'a QueryCtx) -> Shelves<'a> {
        Shelves {
            ctx,
            places: RefCell::default(),
            rows: RefCell::default(),
            spreads: RefCell::default(),
        }
    }

    pub(crate) fn places(&self, id: ShelfId) -> Result<Rc<Vec<Place>>, Error> {
        if let Some(places) = self.places.borrow().get(&id) {
            return Ok(places.clone());
        }
        let read = Rc::new(places(self.ctx, id)?);
        self.places.borrow_mut().insert(id, read.clone());
        Ok(read)
    }

    fn until(&self, id: ShelfId, slot: Slot) -> Result<Reached, Error> {
        if let Some(row) = self.rows.borrow().get(&(id, slot)) {
            return Ok(row.clone());
        }
        let places = self.places(id)?;
        let row = until(self.ctx, id, slot, &places)?.map(Rc::new);
        self.rows.borrow_mut().insert((id, slot), row.clone());
        Ok(row)
    }

    fn spread_until(&self, id: ShelfId, slot: Slot) -> Result<Spread, Error> {
        if let Some(row) = self.spreads.borrow().get(&(id, slot)) {
            return Ok(row.clone());
        }
        let row = spread::until(self.ctx, id, slot)?.map(Rc::new);
        self.spreads.borrow_mut().insert((id, slot), row.clone());
        Ok(row)
    }

    pub(crate) fn has_a_spread(&self, id: ShelfId, place: usize) -> Result<bool, Error> {
        let newest = self.spread_until(id, NEWEST)?;
        let held = newest.and_then(|row| spread::at(&row.1, place));
        Ok(held.is_some_and(|held| !held.is_empty()))
    }

    pub(crate) fn under(
        &self,
        id: ShelfId,
        place: usize,
        percentile: u8,
        from: Slot,
        to: Slot,
    ) -> Result<Option<Over>, Error> {
        let own = self.places(id)?[place].from;
        let row_of_its_own = |slot: Slot| {
            let row = self.spread_until(id, slot)?;
            Ok::<_, Error>(row.filter(|row| row.0 >= own))
        };
        let Some(end) = row_of_its_own(to)? else {
            return Ok(None);
        };
        let start = row_of_its_own(from)?;
        let before = start.and_then(|start| spread::at(&start.1, place));
        let now = spread::at(&end.1, place);
        Ok(now.and_then(|now| spread::under(&now, before.as_ref(), percentile)))
    }

    pub(crate) fn newest(&self, id: ShelfId) -> Result<Option<Slot>, Error> {
        let row = self.until(id, NEWEST)?;
        Ok(row.map(|row| row.0))
    }

    pub(crate) fn something_came(
        &self,
        id: ShelfId,
        place: usize,
        from: Slot,
        to: Slot,
    ) -> Result<bool, Error> {
        let at = |slot: Slot| {
            let row = self.until(id, slot)?;
            let total = row.and_then(|row| row.1.totals.get(place).copied());
            Ok::<_, Error>(total.unwrap_or_default())
        };
        Ok(at(from)? != at(to)?)
    }

    fn between(
        &self,
        id: ShelfId,
        place: usize,
        from: Slot,
        to: Slot,
    ) -> Result<Option<Between>, Error> {
        let places = self.places(id)?;
        let Place {
            keeps, from: own, ..
        } = &places[place];
        let is_its_own = |row: &Rc<(Slot, Row)>| row.0 >= *own;
        let total = |row: &Rc<(Slot, Row)>| row.1.totals.get(place).copied();
        let Some(end) = self.until(id, to)?.filter(is_its_own) else {
            return Ok(None);
        };
        let Some(now) = total(&end) else {
            return Ok(None);
        };
        let start = self.until(id, from.max(own.saturating_sub(1)))?;
        let before = start.as_ref().filter(|start| is_its_own(start));
        Ok(Some(Between {
            keeps: *keeps,
            came: less(now, before.and_then(total).unwrap_or_default()),
            read: start.map(|start| end.1.covered - start.1.covered),
        }))
    }

    pub(crate) fn over(
        &self,
        id: ShelfId,
        place: usize,
        from: Slot,
        to: Slot,
    ) -> Result<Option<Over>, Error> {
        let between = self.between(id, place, from, to)?;
        Ok(between.and_then(|between| between.over(to - from)))
    }

    pub(crate) fn most(
        &self,
        id: ShelfId,
        place: usize,
        from: Slot,
        to: Slot,
    ) -> Result<Option<u64>, Error> {
        let between = self.between(id, place, from, to)?;
        Ok(between.and_then(|between| between.most()))
    }
}
