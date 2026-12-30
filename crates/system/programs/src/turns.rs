//! Whose turn it is: what each change that waits needs of the others, and so which of them land in a
//! block, which come behind those, and which land as one.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, wrong_state};
use abi::version::Version;
use store::{Map, Set};

use crate::laid::Codes;
use crate::rules::{
    ASKED, At, Fault, SCHEDULE, Schedule, code_brought, states, taken_in, tells, version_at,
};
use crate::{Change, Why, Written};

pub(crate) const NEEDS: Map<At, BTreeMap<ProgramId, bool>> = Map::new("needs/");
// The block in which it was last said what a change needs, since that is what was judged against
// the changes that waited then, and against none that came later.
pub(crate) const SAID: Map<At, u64> = Map::new("said/");
// The changes the kernel was to take in once and has wait, for signatures or for room. It is asked
// for them in every block, beside the one whose turn is new.
pub(crate) const TAKEN_UP: Set<At> = Set::new("taken-up/");

#[derive(PartialEq, Eq, PartialOrd, Ord)]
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

fn given(change: &Change) -> &[String] {
    match change {
        Change::Publish { roles, .. } => roles.as_slice(),
        _ => &[],
    }
}

fn is_for(program: &str, at: &At, change: &Change) -> bool {
    at.1 == program || change.lands() == Some(program)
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
pub(crate) struct NeedsOf {
    of: BTreeMap<At, Needed>,
    asked: BTreeMap<At, u64>,
    taken_up: BTreeSet<At>,
    one_a_block: bool,
    land_as_one: bool,
}

impl NeedsOf {
    pub(crate) fn at(
        ctx: &QueryCtx,
        codes: &Codes,
        waiting: &Schedule,
        height: u64,
    ) -> Result<NeedsOf, Error> {
        let mut needs = NeedsOf::said(ctx)?;
        if waiting.len() < 2 {
            return Ok(needs);
        }
        let version = version_at(ctx, height).unwrap_or(abi::began::FIRST);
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

    fn said(ctx: &QueryCtx) -> Result<NeedsOf, Error> {
        let asked = ASKED.all(ctx)?.into_iter();
        let asked: BTreeMap<At, u64> = asked.map(|(at, asked)| (at, asked.height)).collect();
        let last_said: BTreeMap<At, u64> = SAID.all(ctx)?.into_iter().collect();
        let mut of = BTreeMap::new();
        for (at, said) in NEEDS.all(ctx)? {
            let since = last_said.get(&at).or(asked.get(&at));
            let said = Needed::Said(said, since.copied().unwrap_or_default());
            of.insert(at, said);
        }
        Ok(NeedsOf {
            of,
            asked,
            taken_up: TAKEN_UP.all(ctx)?.into_iter().collect(),
            one_a_block: false,
            land_as_one: false,
        })
    }

    /// Whether the kernel had each of `next` wait before. Where nothing lands or ends then either, it
    /// would answer the same if it were asked again.
    pub(crate) fn had_wait(&self, next: &Schedule) -> bool {
        next.keys().all(|at| self.taken_up.contains(at))
    }

    fn lost(&self, at: &At) -> bool {
        match self.of.get(at) {
            Some(Needed::Said(said, _)) => said.values().any(|lost| *lost),
            _ => false,
        }
    }

    fn names(&self, at: &At, other: &At, brought: &Change) -> bool {
        match self.of.get(at) {
            Some(Needed::Said(said, _)) => said.keys().any(|id| is_for(id, other, brought)),
            _ => false,
        }
    }

    /// Whether the change at `at` was said to need what the one at `other` brings: one due no later
    /// or that waited already when that was said, and else one that needs this change too.
    fn said_to_need(&self, waiting: &Schedule, at: &At, other: &At) -> bool {
        if !self.names(at, other, &waiting[other]) {
            return false;
        }
        let mut of_its_program = waiting.keys().filter(|one| one.1 == other.1);
        self.was_meant(at, other)
            || self.names(other, at, &waiting[at])
                && !of_its_program.any(|one| self.was_meant(at, one))
    }

    fn was_meant(&self, at: &At, other: &At) -> bool {
        let since = match self.of.get(at) {
            Some(Needed::Said(_, since)) => since,
            _ => return false,
        };
        let waited = |asked: &u64| asked <= since;
        other.0 <= at.0 || self.asked.get(other).is_none_or(waited)
    }

    /// A kernel that lands no two as one takes in one of two that need each other before the other:
    /// the one that takes on a role, which ran without the other until now, while the other may ask
    /// that role as it lands.
    fn goes_first(
        &self,
        filled: &BTreeMap<String, ProgramId>,
        waiting: &Schedule,
        at: &At,
        other: &At,
    ) -> bool {
        let mut given = given(&waiting[at]).iter();
        let takes_on_a_role = given.any(|role| filled.get(role) != Some(&at.1));
        !self.land_as_one && takes_on_a_role && self.said_to_need(waiting, other, at)
    }

    /// The changes of `left` that needed one that ended without landing, and so end too.
    pub(crate) fn needing_what_ended(
        &self,
        scheduled: &Schedule,
        left: &Schedule,
        ends: &BTreeMap<At, Why>,
    ) -> Vec<Fault> {
        let brought = |at: &At, program: &str| {
            let mut ended = ends.keys();
            ended.any(|ended| {
                is_for(program, ended, &scheduled[ended]) && self.said_to_need(scheduled, at, ended)
            })
        };
        let gone = |at: &At| match self.of.get(at)? {
            Needed::Said(said, _) => {
                let mut said = said.iter();
                said.find(|(program, lost)| **lost || brought(at, program))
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

    fn requires(&self, at: &At, other: &At, brought: &BTreeSet<Part<'_>>) -> bool {
        let Some(Needed::Required(code)) = self.of.get(at) else {
            return false;
        };
        let programs = code.programs.iter().map(|id| Part::Id(id));
        let roles = code.roles.iter().map(|role| Part::Role(role));
        let required: BTreeSet<Part<'_>> = programs.chain(roles).collect();
        other.0 <= at.0 && !required.is_disjoint(brought)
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
        let mut changes = next.clone();
        changes.retain(|at, _| turns.iter().any(|turn| turn.contains(at)));
        let cannot = cannot_stand(&changes)?;
        if cannot.is_empty() {
            return Ok(turns);
        }
        turns.retain(|turn| turn.is_disjoint(&cannot));
    }
}

/// How the changes that wait rest on each other.
pub(crate) struct Order<'a> {
    waiting: &'a Schedule,
    needs: &'a NeedsOf,
    /// What each lands after, or with where that lands after it too.
    after: BTreeMap<&'a At, BTreeSet<&'a At>>,
    /// The earlier changes of the same program or role, whose turn has to be over first.
    behind: BTreeMap<&'a At, BTreeSet<&'a At>>,
    /// Both of these, through as many others as lie between.
    every: BTreeMap<&'a At, BTreeSet<&'a At>>,
}

impl<'a> Order<'a> {
    pub(crate) fn of(
        filled: &BTreeMap<String, ProgramId>,
        waiting: &'a Schedule,
        needs: &'a NeedsOf,
    ) -> Order<'a> {
        let parts: BTreeMap<&At, BTreeSet<Part<'_>>> = waiting
            .iter()
            .map(|(at, change)| (at, parts(filled, change)))
            .collect();
        let shares = |at: &At, other: &At| !parts[at].is_disjoint(&parts[other]);
        let lands_after = |at: &At, other: &At| {
            let one_turn = at.0 == other.0 && shares(at, other);
            let said = needs.said_to_need(waiting, at, other);
            let said = said && !needs.goes_first(filled, waiting, at, other);
            one_turn || said || needs.requires(at, other, &parts[other])
        };
        let comes_behind = |at: &At, other: &At| other.0 < at.0 && shares(at, other);
        let each = |rests: &dyn Fn(&At, &At) -> bool| {
            let on = |at: &'a At| waiting.keys().filter(|other| rests(at, other)).collect();
            waiting.keys().map(|at| (at, on(at))).collect()
        };
        let after: BTreeMap<&At, BTreeSet<&At>> = each(&lands_after);
        let behind: BTreeMap<&At, BTreeSet<&At>> = each(&comes_behind);
        let mut both = after.clone();
        for (at, behind) in &behind {
            both.entry(at).or_default().extend(behind);
        }
        Order {
            waiting,
            needs,
            after,
            behind,
            every: programs_contract::all_needed(&both),
        }
    }

    fn one_turn(&self, at: &At, other: &At) -> bool {
        self.every[at].contains(other) && self.every[other].contains(at)
    }

    /// The changes due by `height` whose turn it is, and those that come behind. Those of a height
    /// up to `taken` have been due before.
    pub(crate) fn in_turn(&self, height: u64, taken: u64) -> (Schedule, Schedule) {
        let mut next = self.waiting.clone();
        next.retain(|at, _| at.0 <= height);
        let mut behind = Schedule::new();
        loop {
            let rests = |at: &&At| {
                let mut after = self.after[*at].iter();
                let mut before = self.behind[*at].iter();
                self.needs.lost(at)
                    || after.any(|on| !next.contains_key(*on) || !self.one_turn(at, on))
                    || before.any(|on| {
                        let its_turn_goes_on = on.0 <= taken && !self.one_turn(at, on);
                        !next.contains_key(*on) || its_turn_goes_on
                    })
            };
            let resting: Vec<At> = next.keys().filter(rests).cloned().collect();
            if resting.is_empty() {
                return (next, behind);
            }
            behind.extend(resting.iter().filter_map(|at| next.remove_entry(at)));
        }
    }

    /// The changes of `next` that leave this block to another. The block that lands a code reads it
    /// from the disk, and nobody gets a block before it is done, so each lands one new code, with
    /// all that takes its turn with it: the first that stands on what runs, without the others.
    /// Where none does, the fewest come together that stand so. What stands not even with all the
    /// others lacks what the kernel has wait, and comes behind it. What brings no code comes with the
    /// last code, since a program may be taken off for what the others bring.
    /// `cannot_stand` names those of some changes that no roster may hold.
    pub(crate) fn later(
        &self,
        next: &Schedule,
        cannot_stand: impl Fn(&Schedule) -> Result<BTreeSet<At>, Error>,
    ) -> Result<Vec<At>, Error> {
        if !self.needs.one_a_block {
            return Ok(Vec::new());
        }
        let turn = |at: &At| -> BTreeSet<At> {
            let with = next.keys().filter(|other| self.one_turn(at, other));
            with.chain([at]).cloned().collect()
        };
        let mut new: BTreeSet<BTreeSet<At>> = next.keys().map(turn).collect();
        new.retain(|turn| turn.is_disjoint(&self.needs.taken_up));
        let brings_code =
            |turn: &&BTreeSet<At>| turn.iter().any(|at| code_brought(&next[at]).is_some());
        let codes: Vec<&BTreeSet<At>> = new.iter().filter(brings_code).collect();
        let some_wait = next.keys().any(|at| self.needs.taken_up.contains(at));
        let nothing_to_choose = codes.is_empty() || codes.len() == 1 && !some_wait;
        if nothing_to_choose {
            return Ok(Vec::new());
        }
        let mut comes = Vec::new();
        for turn in &codes {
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
                if !left.is_empty() {
                    comes = left;
                }
            }
        }
        let is_last = codes.iter().all(|turn| comes.contains(turn));
        let nothing_to_wait_for = comes.is_empty() && !some_wait;
        if is_last || nothing_to_wait_for {
            return Ok(Vec::new());
        }
        let later = new.iter().filter(|turn| !comes.contains(turn));
        Ok(later.flatten().cloned().collect())
    }

    /// The programs among `next` that land as one: those of changes that bring code and were said to
    /// need one that no order puts before them.
    pub(crate) fn as_one(&self, next: &Schedule) -> Vec<BTreeSet<ProgramId>> {
        let mut with: BTreeMap<ProgramId, BTreeSet<ProgramId>> = BTreeMap::new();
        if !self.needs.land_as_one {
            return Vec::new();
        }
        let brings = next
            .iter()
            .filter(|(_, change)| code_brought(change).is_some());
        let brings: Vec<&At> = brings.map(|(at, _)| at).collect();
        for &at in &brings {
            let said = brings.iter().filter(|other| {
                at.1 != other.1 && self.needs.said_to_need(self.waiting, at, other)
            });
            for &other in said.filter(|other| self.one_turn(at, other)) {
                for (one, other) in [(at, other), (other, at)] {
                    with.entry(one.1.clone())
                        .or_default()
                        .insert(other.1.clone());
                }
            }
        }
        programs_contract::needing_each_other(&with)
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
    let needs = NeedsOf::said(ctx)?;
    let taken = taken_in(ctx)?;
    let mut ends_next = false;
    for (at, mut said) in NEEDS.all(ctx)? {
        if !needs.said_to_need(&waiting, &at, ended) {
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
    needs: &NeedsOf,
    scheduled: &Schedule,
    landed: &Schedule,
    left: &Schedule,
) -> Result<(), Error> {
    for at in left.keys() {
        let Some(mut said) = NEEDS.get(ctx, at)? else {
            continue;
        };
        let was = said.len();
        said.retain(|program, _| {
            let mut landed = landed.iter();
            let mut to_come = left.iter();
            !landed.any(|(other, change)| is_for(program, other, change))
                || to_come.any(|(other, change)| {
                    is_for(program, other, change) && needs.said_to_need(scheduled, at, other)
                })
        });
        if said.len() < was {
            NEEDS.put(ctx, at, &said);
        }
    }
    Ok(())
}
