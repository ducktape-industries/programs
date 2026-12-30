//! The roles, the programs that fill them, and which are offices.
use ::program::ProgramId;
use ::program::crosspond::is_protocol_role;
use abi::Roles;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Entry;

/// A role and the program that fills it, and whether the role is an office ([`is_office`]).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Filled {
    pub role: String,
    pub program: ProgramId,
    pub office: bool,
}

pub fn every_role(filled: Vec<Filled>) -> Roles {
    (filled.into_iter())
        .map(|filled| (filled.role, filled.program))
        .collect()
}

const ROLES_THAT_SEND_AS_OTHER_ACCOUNTS: [&str; 1] = [abi::role::CROSSPOND];

/// Whether only the vote changes a program, since it sends as other accounts.
pub fn the_votes_alone(roles: &Roles, program: &str) -> bool {
    let fills = |role: &&str| roles.get(role).is_some_and(|filled| filled == program);
    ROLES_THAT_SEND_AS_OTHER_ACCOUNTS.iter().any(fills)
}

const NAMED_BY_CORE: [&str; 14] = [
    abi::role::PROGRAMS,
    abi::role::VALIDATORS,
    abi::role::IDENTITY,
    abi::role::BLOBS,
    abi::role::AWAITS,
    abi::role::EGRESS,
    abi::role::SCHEDULER,
    abi::role::HALO,
    abi::role::ACCESS,
    abi::role::OWNERSHIP,
    abi::role::CROSSPOND,
    abi::role::SESSIONS,
    abi::role::APPROVALS,
    abi::role::FORGE,
];

/// The roles the apps in use find a program by, beside core's: the frame they draw, the network's logo
/// and the languages they colour.
const NAMED_BY_APPS: [&str; 3] = ["sidebar", "profile", "languages"];

/// Whether a role is an office or only a seat (`docs/roles.md`, "Offices and seats"). `is_spoken`: the
/// code of the program that fills it answers there, by the trait or the protocol of the role's name. It
/// is asked only where the role's name doesn't settle it.
pub fn is_office(role: &str, is_spoken: impl FnOnce() -> bool) -> bool {
    let is_named = NAMED_BY_CORE.contains(&role) || NAMED_BY_APPS.contains(&role);
    is_named || is_protocol_role(role) || !is_spoken()
}

pub fn role_bound(roles: &Roles, program: &str) -> bool {
    roles.iter().any(|(_, filled)| filled == program)
}

pub fn no_program(asked: &str, runs: &[Entry]) -> String {
    let last = |id: &str| id.rsplit('/').next().map(str::to_owned);
    let ids = runs.iter().map(|entry| entry.program.as_str());
    let alike: Vec<&str> = ids.filter(|id| last(id) == last(asked)).collect();
    let said = format!("no program named {asked} runs on this network");
    match alike.as_slice() {
        [] => said,
        [one] => format!("{said}, but {one} does"),
        several => format!("{said}, but {} do", several.join(" and ")),
    }
}
