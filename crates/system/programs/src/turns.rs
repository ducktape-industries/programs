//! Whose turn it is: what each change that waits needs of the others, and so which of them land in a
//! block, which come behind those, and which land as one.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, schema, wrong_state};
use abi::version::Version;
use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use store::{Map, Set};

use crate::laid::Codes;
use crate::rules::{
    ASKED, At, Fault, SCHEDULE, Schedule, code_brought, states, taken_in, tells, version_at,
};
use crate::{Change, Section, Why, Written};

pub(crate) const NEEDS: Map<At, BTreeMap<ProgramId, bool>> = Map::new("needs/");
// The block in which it was last said what a change needs, since that is what was judged against
// the changes that waited then, and against none that came later.
pub(crate) const SAID: Map<At, u64> = Map::new("said/");
// The changes the kernel was to take in once and has wait, for signatures or for room. It is asked
// for them in every block, beside the one whose turn is new.
pub(crate) const TAKEN_UP: Set<At> = Set::new("taken-up/");

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part<'a> {
    Id(&'a str),
    Role(&'a str),
}

// What a change shares with the ones it lands in order with: the ids it names, the roles it gives
// and the roles its program fills.
fn parts<'a>(filled: &'a BTreeMap<String, ProgramId>, change: &'a Change) -> BTreeSet<Part<'a>> {
    let fills = filled
        .iter()
        .filter(|(_, filler)| filler.as_str() == change.program())
        .map(|(role, _)| role);
    let ids = std::iter::once(change.program()).chain(change.lands());
    let roles = given(change).iter().chain(fills);
    ids.map(Part::Id)
        .chain(roles.map(|role| Part::Role(role)))
        .collect()
}

type Holding<'p> = BTreeMap<Part<'p>, Vec<usize>>;

fn that_hold<'p>(holding: &Holding<'p>, parts: impl IntoIterator<Item = Part<'p>>) -> Vec<usize> {
    let held = parts.into_iter().filter_map(|part| holding.get(&part));
    held.flatten().copied().collect()
}

fn by_the_ids_they_name<'a, K: Ord + Copy>(
    changes: impl IntoIterator<Item = (K, &'a At, &'a Change)>,
) -> BTreeMap<&'a str, BTreeSet<K>> {
    let mut by_id: BTreeMap<&str, BTreeSet<K>> = BTreeMap::new();
    for (one, at, change) in changes {
        for id in [at.1.as_str()].into_iter().chain(change.lands()) {
            by_id.entry(id).or_default().insert(one);
        }
    }
    by_id
}

fn given(change: &Change) -> &[String] {
    match change {
        Change::Publish { roles, .. } => roles.as_slice(),
        _ => &[],
    }
}

fn is_for(program: &str, at: &At, change: &Change) -> bool {
    at.1 == program || change.lands() == Some(program)
}

/// The change that brought the code that runs here, which the kernel took in for the code before, and whether
/// that one has it land one new code a block.
#[derive(Clone, Copy)]
pub(crate) struct CameIn<'a> {
    pub(crate) at: &'a At,
    pub(crate) one_a_block: bool,
}

/// Whether a code of this program has the kernel land one new code a block. One that does keeps what the
/// kernel has wait beside that code (`TAKEN_UP`), and one that has all land that is due keeps none of it.
/// One that can't be read is taken for the second, since then all that may have landed is asked for again.
pub(crate) fn lands_one_a_block(codes: &Codes, program: &str, code: BlobId) -> Result<bool, Error> {
    let Section::Read(says) = codes.section(program, code, schema::SECTION)? else {
        return Ok(false);
    };
    let schema = BorshSchemaContainer::try_from_slice(&says);
    Ok(schema.is_ok_and(|schema| schema::keeps(&schema, TAKEN_UP.table().name)))
}

/// Whether changes that need each other land as one under the rules of a version.
pub(crate) fn land_as_one(version: u64) -> bool {
    version >= Version::AsOne as u64
}

/// What a waiting change needs the new code of.
enum Needed {
    /// What whoever judged it said (`Op::ScheduleAfter`), each with whether it is gone, and the
    /// block in which they last did.
    Said(BTreeMap<ProgramId, bool>, u64),
    /// What its new code cannot run without, where nobody said.
    Required(Written),
}

/// What the changes that wait need, and what the rules of a block make of it.
pub(crate) struct NeedsOf<'a> {
    waiting: &'a Schedule,
    /// Those that wait, in order. Each is named by its place here, so that two compare as numbers.
    ats: Vec<&'a At>,
    of: BTreeMap<At, Needed>,
    said: Vec<BTreeSet<usize>>,
    taken_up: BTreeSet<At>,
    one_a_block: bool,
    land_as_one: bool,
}

impl<'a> NeedsOf<'a> {
    pub(crate) fn at(
        ctx: &QueryCtx,
        codes: &Codes,
        waiting: &'a Schedule,
        height: u64,
    ) -> Result<NeedsOf<'a>, Error> {
        let mut needs = NeedsOf::said(ctx, waiting)?;
        if waiting.len() < 2 {
            return Ok(needs);
        }
        let version = version_at(ctx, height)?;
        needs.land_as_one = land_as_one(version);
        needs.one_a_block = version >= Version::Told as u64;
        let due = waiting.iter().filter(|(at, _)| at.0 <= height);
        let due: Vec<_> = due.filter(|_| needs.one_a_block).collect();
        for (at, change) in due.iter().filter(|_| due.len() > 1) {
            let unsaid = code_brought(change).filter(|_| !needs.of.contains_key(at));
            let code = unsaid.and_then(|code| states(codes, &at.1, code).ok());
            let required = code.map(|code| ((*at).clone(), Needed::Required(code)));
            needs.of.extend(required);
        }
        Ok(needs)
    }

    fn said(ctx: &QueryCtx, waiting: &'a Schedule) -> Result<NeedsOf<'a>, Error> {
        let asked = ASKED.all(ctx)?.into_iter();
        let asked: BTreeMap<At, u64> = asked.map(|(at, asked)| (at, asked.height)).collect();
        let last_said: BTreeMap<At, u64> = SAID.all(ctx)?.into_iter().collect();
        let mut of = BTreeMap::new();
        for (at, said) in NEEDS.all(ctx)? {
            let since = last_said.get(&at).or(asked.get(&at));
            let said = Needed::Said(said, since.copied().unwrap_or_default());
            of.insert(at, said);
        }
        let mut needs = NeedsOf {
            waiting,
            ats: waiting.keys().collect(),
            of,
            said: Vec::new(),
            taken_up: TAKEN_UP.all(ctx)?.into_iter().collect(),
            one_a_block: false,
            land_as_one: false,
        };
        needs.said = needs.whom_each_was_said_to_need(&asked);
        Ok(needs)
    }

    fn whom_each_was_said_to_need(&self, asked: &BTreeMap<At, u64>) -> Vec<BTreeSet<usize>> {
        let waiting = self.waiting.iter().enumerate();
        let by_id = by_the_ids_they_name(waiting.map(|(one, (at, change))| (one, at, change)));
        let asked: Vec<Option<u64>> = self.ats.iter().map(|at| asked.get(at).copied()).collect();
        let bring_what_it_names = |at: &&At| {
            let (named, since) = match self.of.get(*at) {
                Some(Needed::Said(said, since)) => (Some(said.keys()), *since),
                _ => (None, 0),
            };
            let named = named.into_iter().flatten();
            let bring = named.filter_map(|id| by_id.get(id.as_str()));
            (bring.flatten().copied().collect(), since)
        };
        let named: Vec<(BTreeSet<usize>, u64)> = self.ats.iter().map(bring_what_it_names).collect();
        let was_meant = |one: usize, other: usize| {
            let since = named[one].1;
            let waited = |asked: u64| asked <= since;
            self.ats[other].0 <= self.ats[one].0 || asked[other].is_none_or(waited)
        };
        let needs = |one: usize, other: usize| {
            let program = &self.ats[other].1;
            let of_its_program = by_id[program.as_str()].iter();
            let mut of_its_program = of_its_program.filter(|it| self.ats[**it].1 == *program);
            was_meant(one, other)
                || named[other].0.contains(&one) && !of_its_program.any(|it| was_meant(one, *it))
        };
        let said = named.iter().enumerate().map(|(one, (names, _))| {
            let needed = names.iter().copied().filter(|other| needs(one, *other));
            needed.collect()
        });
        said.collect()
    }

    fn place(&self, at: &At) -> Option<usize> {
        self.ats.binary_search_by(|one| (*one).cmp(at)).ok()
    }

    fn lost(&self, at: &At) -> bool {
        match self.of.get(at) {
            Some(Needed::Said(said, _)) => said.values().any(|lost| *lost),
            _ => false,
        }
    }

    fn said_to_need(&self, at: &At, other: &At) -> bool {
        let both = self.place(at).zip(self.place(other));
        both.is_some_and(|(at, other)| self.said[at].contains(&other))
    }

    fn said_by(&self, at: &At) -> impl Iterator<Item = &'a At> {
        let said = self.place(at).map(|at| &self.said[at]);
        said.into_iter().flatten().map(|other| self.ats[*other])
    }

    /// A kernel that lands no two as one takes in one of two that need each other before the other:
    /// the one that takes on a role, which ran without the other until now, while the other may ask
    /// that role as it lands.
    fn goes_first(
        &self,
        filled: &BTreeMap<String, ProgramId>,
        change: &Change,
        at: usize,
        other: usize,
    ) -> bool {
        let mut given = given(change).iter();
        let takes_on_a_role = given.any(|role| filled.get(role) != Some(&self.ats[at].1));
        !self.land_as_one && takes_on_a_role && self.said[other].contains(&at)
    }

    /// The changes of `left` that needed one that ended without landing, and so end too.
    pub(crate) fn needing_what_ended(
        &self,
        scheduled: &Schedule,
        left: &Schedule,
        ends: &BTreeMap<At, Why>,
    ) -> Vec<Fault> {
        let gone = |at: &At| match self.of.get(at)? {
            Needed::Said(said, _) => {
                let ended = self.said_by(at).filter(|need| ends.contains_key(*need));
                let ended: Vec<&At> = ended.collect();
                let brought = |program: &str| {
                    let mut ended = ended.iter();
                    ended.any(|ended| is_for(program, ended, &scheduled[*ended]))
                };
                let mut said = said.iter();
                said.find(|(program, lost)| **lost || brought(program))
            }
            Needed::Required(_) => None,
        };
        let fallen = left.keys().filter_map(|at| {
            let (program, _) = gone(at)?;
            Some(Fault {
                at: at.clone(),
                why: wrong_state(format!(
                    "it needs the change of {program}, which did not land"
                )),
                beside_all: true,
            })
        });
        fallen.collect()
    }

    fn required_by(&self, at: &At) -> Vec<Part<'_>> {
        let Some(Needed::Required(code)) = self.of.get(at) else {
            return Vec::new();
        };
        let programs = code.programs.iter().map(|id| Part::Id(id));
        let roles = code.roles.iter().map(|role| Part::Role(role));
        programs.chain(roles).collect()
    }
}

/// Which of `turns` stand together on what runs. One that cannot takes along whoever stands only
/// beside it, so what is left is judged again until nothing falls.
fn standing<'t>(
    next: &Schedule,
    mut turns: Vec<&'t BTreeSet<At>>,
    cannot_stand: &impl Fn(&Schedule) -> Result<BTreeSet<At>, Error>,
) -> Result<Vec<&'t BTreeSet<At>>, Error> {
    loop {
        let changes = turns.iter().copied().flatten();
        let changes = changes.map(|at| (at.clone(), next[at].clone()));
        let cannot = cannot_stand(&changes.collect())?;
        if cannot.is_empty() {
            return Ok(turns);
        }
        turns.retain(|turn| turn.is_disjoint(&cannot));
    }
}

/// How the changes that wait rest on each other, each named by its place among them.
pub(crate) struct Order<'a> {
    needs: &'a NeedsOf<'a>,
    /// What each lands after, or with where that lands after it too.
    after: Vec<BTreeSet<usize>>,
    /// The earlier changes of the same program or role, whose turn has to be over first.
    behind: Vec<BTreeSet<usize>>,
    turns: Vec<usize>,
}

impl<'a> Order<'a> {
    pub(crate) fn of(filled: &BTreeMap<String, ProgramId>, needs: &'a NeedsOf<'a>) -> Order<'a> {
        let ats = &needs.ats;
        let parts: Vec<BTreeSet<Part<'_>>> = needs
            .waiting
            .values()
            .map(|change| parts(filled, change))
            .collect();
        let mut holding = Holding::new();
        for (one, parts) in parts.iter().enumerate() {
            for part in parts {
                holding.entry(*part).or_default().push(one);
            }
        }
        let mut after: Vec<BTreeSet<usize>> = Vec::new();
        let mut behind: Vec<BTreeSet<usize>> = Vec::new();
        for (one, ((at, change), parts)) in needs.waiting.iter().zip(&parts).enumerate() {
            let shares = that_hold(&holding, parts.iter().copied());
            let one_turn = shares.iter().copied().filter(|other| ats[*other].0 == at.0);
            let said = needs.said[one].iter().copied();
            let said = said.filter(|other| !needs.goes_first(filled, change, one, *other));
            let required = that_hold(&holding, needs.required_by(at)).into_iter();
            let required = required.filter(|other| ats[*other].0 <= at.0);
            after.push(one_turn.chain(said).chain(required).collect());
            let earlier = shares.iter().copied().filter(|other| ats[*other].0 < at.0);
            behind.push(earlier.collect());
        }
        let both = after.iter().zip(&behind).enumerate();
        let both = both.map(|(one, (after, behind))| (one, after | behind));
        let sets = programs_contract::sets_in_need(&both.collect()).into_iter();
        let mut turns = vec![0; ats.len()];
        for (turn, set) in sets.enumerate() {
            for one in set {
                turns[one] = turn;
            }
        }
        Order {
            needs,
            after,
            behind,
            turns,
        }
    }

    pub(crate) fn had_wait(&self, at: &At) -> bool {
        self.needs.taken_up.contains(at)
    }

    fn one_turn(&self, one: usize, other: usize) -> bool {
        self.turns[one] == self.turns[other]
    }

    pub(crate) fn turn_of(&self, at: &At) -> Option<usize> {
        self.needs.place(at).map(|one| self.turns[one])
    }

    /// Takes the change at `at`, with those that take its turn with it, out of `behind`.
    pub(crate) fn its_turn(&self, at: &At, behind: &mut Schedule) -> Schedule {
        let its = self.turn_of(at);
        behind
            .extract_if(.., |at, _| self.turn_of(at) == its)
            .collect()
    }

    fn turns_of(&self, next: &Schedule) -> BTreeSet<BTreeSet<At>> {
        let mut turns: BTreeMap<usize, BTreeSet<At>> = BTreeMap::new();
        for at in next.keys() {
            turns
                .entry(self.turn_of(at).unwrap_or_default())
                .or_default()
                .insert(at.clone());
        }
        turns.into_values().collect()
    }

    /// The changes due by `height` whose turn it is, and those that come behind. Those of a height
    /// up to `taken` have been due before.
    pub(crate) fn in_turn(&self, height: u64, taken: u64) -> (Schedule, Schedule) {
        let ats = &self.needs.ats;
        let mut goes: Vec<bool> = ats.iter().map(|at| at.0 <= height).collect();
        loop {
            let rests = |one: &usize| {
                let mut after = self.after[*one].iter();
                let mut before = self.behind[*one].iter();
                self.needs.lost(ats[*one])
                    || after.any(|on| !goes[*on] || !self.one_turn(*one, *on))
                    || before.any(|on| {
                        let goes_first = self.needs.one_a_block || ats[*on].0 <= taken;
                        let its_turn_goes_on = goes_first && !self.one_turn(*one, *on);
                        !goes[*on] || its_turn_goes_on
                    })
            };
            let resting: Vec<usize> = (0..ats.len())
                .filter(|one| goes[*one])
                .filter(rests)
                .collect();
            if resting.is_empty() {
                break;
            }
            for one in resting {
                goes[one] = false;
            }
        }
        let mut next = Schedule::new();
        let mut behind = Schedule::new();
        for ((at, change), goes) in self.needs.waiting.iter().zip(goes) {
            if goes {
                next.insert(at.clone(), change.clone());
            } else if at.0 <= height {
                behind.insert(at.clone(), change.clone());
            }
        }
        (next, behind)
    }

    /// The changes of `next` that leave this block to another. The block that lands a code reads it
    /// from the disk, and nobody gets a block before it is done, so each lands one new code, with
    /// all that takes its turn with it: the first that stands on what runs, without the others.
    /// Where none does, the fewest come together that stand so. What stands not even with all the
    /// others lacks what the kernel has wait, and comes behind it. What brings no code comes with the
    /// last code, since a program may be taken off for what the others bring.
    /// The turn of `came` came in, whatever is judged of it: where it is new it is the one that comes, with
    /// the fewest it stands together with.
    /// `cannot_stand` names those of some changes that no roster may hold.
    pub(crate) fn later(
        &self,
        next: &Schedule,
        came: Option<&At>,
        cannot_stand: impl Fn(&Schedule) -> Result<BTreeSet<At>, Error>,
    ) -> Result<Vec<At>, Error> {
        if !self.needs.one_a_block {
            return Ok(Vec::new());
        }
        let mut new = self.turns_of(next);
        new.retain(|turn| turn.is_disjoint(&self.needs.taken_up));
        let brings_code =
            |turn: &&BTreeSet<At>| turn.iter().any(|at| code_brought(&next[at]).is_some());
        let codes: Vec<&BTreeSet<At>> = new.iter().filter(brings_code).collect();
        let some_wait = next.keys().any(|at| self.had_wait(at));
        let nothing_to_choose = codes.is_empty() || codes.len() == 1 && !some_wait;
        if nothing_to_choose {
            return Ok(Vec::new());
        }
        let came = came.and_then(|came| codes.iter().copied().find(|turn| turn.contains(came)));
        let will_do = |comes: &[&BTreeSet<At>]| match came {
            Some(came) => comes.contains(&came),
            None => !comes.is_empty(),
        };
        let mut comes = Vec::new();
        for turn in codes.iter().filter(|turn| will_do(&[**turn])) {
            comes = standing(next, vec![*turn], &cannot_stand)?;
            if !comes.is_empty() {
                break;
            }
        }
        if comes.is_empty() {
            comes = standing(next, codes.clone(), &cannot_stand)?;
            for turn in codes.iter().rev() {
                let mut without = comes.clone();
                without.retain(|other| other != turn);
                let left = standing(next, without, &cannot_stand)?;
                if will_do(&left) {
                    comes = left;
                }
            }
        }
        let all_come = comes.is_empty() && !some_wait;
        if let Some(came) = came.filter(|_| !all_come && !will_do(&comes)) {
            comes = vec![came];
        }
        let is_last = codes.iter().all(|turn| comes.contains(turn));
        if is_last || all_come {
            return Ok(Vec::new());
        }
        let later = new.iter().filter(|turn| !comes.contains(turn));
        Ok(later.flatten().cloned().collect())
    }

    /// The programs among `next` that land as one: those of changes that bring code and were said to
    /// need one that no order puts before them.
    pub(crate) fn as_one(&self, next: &Schedule) -> Vec<BTreeSet<ProgramId>> {
        if !self.needs.land_as_one {
            return Vec::new();
        }
        let ats = &self.needs.ats;
        let brings = |at: &&At| next.get(*at).and_then(code_brought).is_some();
        let brings: Vec<bool> = ats.iter().map(brings).collect();
        let mut with: BTreeMap<&ProgramId, BTreeSet<&ProgramId>> = BTreeMap::new();
        for (one, said) in self.needs.said.iter().enumerate() {
            let said = said.iter().copied();
            let said = said.filter(|other| brings[one] && brings[*other]);
            let its = &ats[one].1;
            for other in said.filter(|other| *its != ats[*other].1 && self.one_turn(one, *other)) {
                with.entry(its).or_default().insert(&ats[other].1);
                with.entry(&ats[other].1).or_default().insert(its);
            }
        }
        let sets = programs_contract::needing_each_other(&with).into_iter();
        sets.map(|set| set.into_iter().cloned().collect()).collect()
    }
}

/// Keeps what the change that waits at `at` was said to need, in place of what was said of it before.
pub(crate) fn say(ctx: &ExecCtx, at: &At, after: Vec<ProgramId>) -> Result<(), Error> {
    let lands_in_turn = tells(ctx, at.0) && SCHEDULE.has(ctx, at);
    if !lands_in_turn {
        return Ok(());
    }
    let said = after.into_iter().map(|program| (program, false));
    NEEDS.put(ctx, at, &said.collect());
    SAID.put(ctx, at, &ctx.env().height);
    Ok(())
}

pub(crate) fn forget(ctx: &ExecCtx, at: &At) {
    NEEDS.remove(ctx, at);
    SAID.remove(ctx, at);
    TAKEN_UP.remove(ctx, at);
}

/// Keeps which of the changes the kernel was to take in, `next`, still wait.
pub(crate) fn taken_up(ctx: &ExecCtx, next: &Schedule, waits: &Schedule) {
    for at in next.keys().filter(|at| waits.contains_key(*at)) {
        TAKEN_UP.insert(ctx, at);
    }
}

/// The change at `ended` leaves the schedule and will not land: what needed it has lost it. Whether
/// that is one whose height has gone by, which ends in the next block.
pub(crate) fn lost(ctx: &ExecCtx, ended: &At) -> Result<bool, Error> {
    let waiting: Schedule = SCHEDULE.all(ctx)?.into_iter().collect();
    let Some(change) = waiting.get(ended) else {
        return Ok(false);
    };
    let needs = NeedsOf::said(ctx, &waiting)?;
    let taken = taken_in(ctx)?;
    let mut ends_next = false;
    for (at, mut said) in NEEDS.all(ctx)? {
        if !needs.said_to_need(&at, ended) {
            continue;
        }
        for (program, lost) in &mut said {
            *lost |= is_for(program, ended, change);
        }
        NEEDS.put(ctx, &at, &said);
        ends_next |= at.0 <= taken;
    }
    Ok(ends_next)
}

/// Those of `left` no longer need what `landed` brought, unless another change they need is still
/// to bring it.
pub(crate) fn met(
    ctx: &ExecCtx,
    needs: &NeedsOf<'_>,
    landed: &Schedule,
    left: &Schedule,
) -> Result<(), Error> {
    if landed.is_empty() {
        return Ok(());
    }
    let brought = by_the_ids_they_name(landed.iter().map(|(at, change)| (at, at, change)));
    let coming = by_the_ids_they_name(left.iter().map(|(at, change)| (at, at, change)));
    for at in left.keys() {
        let Some(mut said) = NEEDS.get(ctx, at)? else {
            continue;
        };
        let was = said.len();
        said.retain(|program, _| {
            let still_to_come = || {
                let mut to_come = coming.get(program.as_str()).into_iter().flatten();
                to_come.any(|other| needs.said_to_need(at, other))
            };
            !brought.contains_key(program.as_str()) || still_to_come()
        });
        if said.len() < was {
            NEEDS.put(ctx, at, &said);
        }
    }
    Ok(())
}
