//! A change to what runs under a name, and what came of it.
use ::program::{AccountNumber, ProgramId};
use abi::kernel::programs::Entry;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::runs::{Provenance, View};

/// What a change does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Change {
    Set(Entry),
    Remove(ProgramId),
    /// A view with no program behind it, listed under its name.
    SetView(View),
    RemoveView(ProgramId),
    SetHook(ProgramId),
    RemoveHook(ProgramId),
    Publish {
        entry: Entry,
        roles: Vec<String>,
    },
    Rename {
        from: ProgramId,
        to: ProgramId,
    },
}

/// What a change does to a program, told apart as a person tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does<'a> {
    Updates,
    Adds,
    Removes,
    RenamesTo(&'a str),
    /// The program then hears of every frame.
    Hooks,
    Unhooks,
}

/// A change by what it does, for whoever tells a person of it: each of these is to be said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Doing<'a> {
    pub program: &'a str,
    pub does: Does<'a>,
    /// All the roles the program fills from then on, where the change settles that.
    pub fills: Option<&'a [String]>,
    pub code: Option<abi::BlobId>,
}

impl Change {
    /// What the change does to a name that runs code already, or runs none.
    pub fn doing(&self, runs: bool) -> Doing<'_> {
        let brings_code = match runs {
            true => Does::Updates,
            false => Does::Adds,
        };
        let does = match self {
            Change::Set(_) | Change::Publish { .. } | Change::SetView(_) => brings_code,
            Change::Remove(_) | Change::RemoveView(_) => Does::Removes,
            Change::Rename { to, .. } => Does::RenamesTo(to),
            Change::SetHook(_) => Does::Hooks,
            Change::RemoveHook(_) => Does::Unhooks,
        };
        let fills = match self {
            Change::Publish { roles, .. } => Some(roles.as_slice()),
            _ => None,
        };
        Doing {
            program: self.program(),
            does,
            fills: fills.filter(|roles| runs || !roles.is_empty()),
            code: self.code(),
        }
    }

    /// What the change does, in words: `Set`, `Remove`, `Set view`, `Remove view`.
    pub fn verb(&self) -> &'static str {
        match self {
            Change::Set(_) => "Set",
            Change::Remove(_) => "Remove",
            Change::SetView(_) => "Set view",
            Change::RemoveView(_) => "Remove view",
            Change::SetHook(_) => "Set hook",
            Change::RemoveHook(_) => "Remove hook",
            Change::Publish { .. } => "Publish",
            Change::Rename { .. } => "Rename",
        }
    }

    /// The code a set lands; a removal has none.
    pub fn code(&self) -> Option<abi::BlobId> {
        match self {
            Change::Set(entry) | Change::Publish { entry, .. } => Some(entry.code),
            Change::SetView(view) => Some(view.view),
            Change::Remove(_)
            | Change::RemoveView(_)
            | Change::SetHook(_)
            | Change::RemoveHook(_)
            | Change::Rename { .. } => None,
        }
    }

    pub fn program(&self) -> &str {
        match self {
            Change::Set(entry) | Change::Publish { entry, .. } => &entry.program,
            Change::SetView(view) => &view.name,
            Change::Remove(program)
            | Change::RemoveView(program)
            | Change::SetHook(program)
            | Change::RemoveHook(program) => program,
            Change::Rename { from, .. } => from,
        }
    }

    pub fn lands(&self) -> Option<&str> {
        match self {
            Change::Set(entry) | Change::Publish { entry, .. } => Some(&entry.program),
            Change::SetView(view) => Some(&view.name),
            Change::Rename { to, .. } => Some(to),
            Change::Remove(_)
            | Change::RemoveView(_)
            | Change::SetHook(_)
            | Change::RemoveHook(_) => None,
        }
    }

    pub fn names(&self) -> Vec<ProgramId> {
        let named = self.program();
        let lands = self.lands().filter(|lands| *lands != named);
        [Some(named), lands]
            .into_iter()
            .flatten()
            .map(str::to_owned)
            .collect()
    }
}

/// A change and the block it is for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Scheduled {
    pub height: u64,
    pub change: Change,
}

/// One of several changes scheduled together: `expected` is the code its name runs, and `after` the
/// programs whose new code it cannot do its work without.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Step {
    pub change: Change,
    pub expected: Option<abi::BlobId>,
    pub after: Vec<ProgramId>,
}

/// A change still to land.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pending {
    pub height: u64,
    pub change: Change,
    pub by: Option<AccountNumber>,
}

/// The block something was done in, and that block's time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub height: u64,
    pub time: u64,
}

/// Why a change ended without landing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Why {
    /// By the kernel, or as it could no longer stand once another had not landed.
    Refused(abi::Refusal),
    Cancelled {
        by: Option<AccountNumber>,
    },
    /// The vote changed its name instead.
    Overruled,
}

/// How a change ended, as it is announced: `unlanded` is none once it landed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ChangeEnded {
    pub height: u64,
    pub program: ProgramId,
    pub unlanded: Option<Why>,
}

/// Which changes are asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Which {
    Waiting,
    Landed,
    Unlanded,
}

/// One change, whoever made it: for which block, and what came of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Course {
    pub height: u64,
    pub change: Change,
    /// None for the vote.
    pub by: Option<AccountNumber>,
    pub asked: Option<Asked>,
    /// What its code was built from, once the change is over.
    pub source: Option<Provenance>,
    pub came: Came,
}

impl From<Course> for Pending {
    fn from(course: Course) -> Self {
        Pending {
            height: course.height,
            change: course.change,
            by: course.by,
        }
    }
}

/// What came of a change.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Came {
    /// It waits, for the new code of these programs too.
    Waits { after: Vec<ProgramId> },
    /// It went live, over the code `before`.
    Landed {
        time: u64,
        before: Option<abi::BlobId>,
    },
    /// It ended without, and its name kept the code `stays`.
    Unlanded {
        ended: Asked,
        stays: Option<abi::BlobId>,
        why: Why,
    },
}

#[cfg(test)]
mod tests {
    use super::Change;

    #[test]
    fn change_variants_only_append() {
        assert_eq!(
            describe::variants::<Change>(),
            [
                "Set",
                "Remove",
                "SetView",
                "RemoveView",
                "SetHook",
                "RemoveHook",
                "Publish",
                "Rename"
            ]
        );
    }
}
