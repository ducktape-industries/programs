//! An update of what a network runs, as the one motion its validators vote on (README).
use std::collections::BTreeMap;

use abi::ProgramId;
use crosspond_contract::Op as Crosspond;
use programs_contract::{NOTICE, Step};
use valset_contract::{CoreUpdate, Motion, Open, Part, WebUpdate};

#[cfg(test)]
mod tests;

/// What is new for a network. `powers` holds, for a program, the halo ops that let its code do more on
/// the computers that run it, and `doors` the crosspond ops that let linked networks reach it by a role
/// it takes on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub core: Option<CoreUpdate>,
    pub web: Option<WebUpdate>,
    pub programs: BTreeMap<ProgramId, Step>,
    pub powers: BTreeMap<ProgramId, Vec<halo_contract::Op>>,
    pub doors: BTreeMap<ProgramId, Vec<Crosspond>>,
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
            let together = programs_contract::Op::ScheduleTogether {
                blocks: NOTICE,
                changes: self.programs.values().cloned().collect(),
            };
            Part::Role {
                role: abi::role::PROGRAMS.to_owned(),
                op: abi::encode(&together),
                with: Vec::new(),
            }
        });
        let powers = beside(self, abi::role::HALO, &self.powers);
        let doors = beside(self, abi::role::CROSSPOND, &self.doors);
        let parts = core.into_iter().chain(web).chain(programs);
        motion_of(parts.chain(powers).chain(doors).collect())
    }

    /// The program a part stands or falls with: one the update changes, and none where only its
    /// powers are new.
    fn goes_with(&self, program: &ProgramId) -> Vec<ProgramId> {
        let changes = self.programs.contains_key(program);
        changes.then(|| program.clone()).into_iter().collect()
    }

    /// `says`, with a line for each new thing the update lets a program do on the computers it runs on:
    /// whoever approves the vote gives that power too, and reads of it here.
    pub fn note(&self, says: &str) -> String {
        let powers = self.powers.values().flatten();
        let allows = powers.filter_map(halo_contract::allows);
        let lines = Some(says.trim().to_owned())
            .into_iter()
            .filter(|says| !says.is_empty())
            .chain(allows.map(|allows| format!("{allows}.")));
        lines.collect::<Vec<_>>().join("\n")
    }
}

fn beside<T: borsh::BorshSerialize>(
    update: &Update,
    role: &str,
    ops: &BTreeMap<ProgramId, Vec<T>>,
) -> Vec<Part> {
    let each = ops.iter().flat_map(|(program, ops)| {
        ops.iter().map(|op| Part::Role {
            role: role.to_owned(),
            op: abi::encode(op),
            with: update.goes_with(program),
        })
    });
    each.collect()
}
