//! An update of what a network runs, as the one motion its validators vote on (README).
use std::collections::BTreeMap;

use abi::ProgramId;
use crosspond_role::Op as Crosspond;
use halo_role::Op as Halo;
use programs_role::{Change, Holder, NOTICE, Op as Programs, Step};
use validators_role::{CoreUpdate, Motion, Open, Part, WebUpdate};

#[cfg(test)]
mod tests;

/// What is new for a network. `split_off` holds each of `programs` that comes along with another's new
/// code, `powers`, for a program, the halo op that lets its code do more on the computers that run it,
/// and `doors` the crosspond ops that let linked networks reach it by a role it takes on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub core: Option<CoreUpdate>,
    pub web: Option<WebUpdate>,
    pub programs: BTreeMap<ProgramId, Step>,
    pub split_off: BTreeMap<ProgramId, SplitOff>,
    pub powers: BTreeMap<ProgramId, Halo>,
    pub doors: BTreeMap<ProgramId, Vec<Crosspond>>,
}

/// A program an update adds because the new code of `from` leaves to it what `from` did itself before
/// (`program::Program::SPLIT_OFF`), and who holds its name from then on where that is not the vote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitOff {
    pub from: ProgramId,
    pub holder: Option<Holder>,
}

impl SplitOff {
    /// Held as `from` is, by who holds the name of each now: a name nobody holds is the vote's.
    pub fn held_as(from: ProgramId, holds_from: Option<Holder>, holds_it: Option<Holder>) -> Self {
        let holder = holds_from.unwrap_or(Holder::Vote);
        let is_held_so = holds_it.unwrap_or(Holder::Vote) == holder;
        Self {
            from,
            holder: (!is_held_so).then_some(holder),
        }
    }
}

/// Several parts as the one motion they are: a part alone is its own.
pub fn motion_of(parts: Vec<Part>) -> Option<Motion> {
    match parts.as_slice() {
        [] => None,
        [one] => Some(one.motion()),
        _ => Some(Motion::Together(parts)),
    }
}

impl Update {
    /// The motion that carries the update out, none where nothing is new.
    pub fn motion(&self) -> Option<Motion> {
        let core = self.core.as_ref().map(|core| Part::Core(Open::of(core)));
        let web = self.web.map(Part::Web);
        let programs = (!self.programs.is_empty()).then(|| {
            let schedule = Programs::Schedule {
                blocks: NOTICE,
                changes: self.programs.values().cloned().collect(),
            };
            Part::Role {
                role: abi::role::PROGRAMS.to_owned(),
                op: abi::encode(&schedule),
                with: Vec::new(),
            }
        });
        let holders = self.beside(abi::role::PROGRAMS, &self.handed_over());
        let powers = self.beside(abi::role::HALO, &self.powers);
        let doors = self.doors.iter();
        let doors = doors.flat_map(|(program, ops)| ops.iter().map(move |op| (program, op)));
        let doors = self.beside(abi::role::CROSSPOND, doors);
        let parts = core.into_iter().chain(web).chain(programs).chain(holders);
        motion_of(parts.chain(powers).chain(doors).collect())
    }

    fn handed_over(&self) -> BTreeMap<ProgramId, Programs> {
        let own = |(program, split_off): (&ProgramId, &SplitOff)| {
            let own = Programs::Own {
                program: program.clone(),
                holder: split_off.holder.clone()?,
            };
            Some((program.clone(), own))
        };
        self.split_off.iter().filter_map(own).collect()
    }

    fn beside<'a, T: borsh::BorshSerialize + 'a>(
        &self,
        role: &str,
        ops: impl IntoIterator<Item = (&'a ProgramId, &'a T)>,
    ) -> Vec<Part> {
        let parts = ops.into_iter().map(|(program, op)| Part::Role {
            role: role.to_owned(),
            op: abi::encode(op),
            with: self.goes_with(program),
        });
        parts.collect()
    }

    /// The program a part stands or falls with: one the update changes, and none where only its
    /// powers are new.
    fn goes_with(&self, program: &ProgramId) -> Vec<ProgramId> {
        let changes = self.programs.contains_key(program);
        changes.then(|| program.clone()).into_iter().collect()
    }

    /// The roles nobody fills yet that a program the update adds comes to fill.
    fn takes_on(&self, program: &ProgramId) -> Option<&[String]> {
        match &self.programs.get(program)?.change {
            Change::Publish { roles, .. } if !roles.is_empty() => Some(roles),
            _ => None,
        }
    }

    /// `says`, with a line for what each program split off, one for the roles each of those takes on, and
    /// one for each new thing the update lets a program do on the computers it runs on: whoever approves
    /// the vote adds those apps, trusts them with those roles and gives that power too, and reads of it
    /// here.
    pub fn note(&self, says: &str) -> String {
        let mut added: BTreeMap<&ProgramId, Vec<&str>> = BTreeMap::new();
        for (program, SplitOff { from, .. }) in &self.split_off {
            added.entry(from).or_default().push(program);
        }
        let added = added.into_iter().map(|(from, programs)| {
            let programs = programs.join(", ");
            format!(
                "New here: {programs}. The new {from} needs this for what it did itself until now."
            )
        });
        let takes_on = self.split_off.keys().filter_map(|program| {
            let roles = self.takes_on(program)?.join(" and ");
            Some(format!(
                "{program} takes on {roles} here, which no program does yet."
            ))
        });
        let allows = self.powers.values().filter_map(halo_role::allows).flatten();
        let lines = Some(says.trim().to_owned())
            .into_iter()
            .filter(|says| !says.is_empty())
            .chain(added)
            .chain(takes_on)
            .chain(allows.map(|allows| format!("{allows}.")));
        lines.collect::<Vec<_>>().join("\n")
    }
}
