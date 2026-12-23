//! The `halo` program: the lanes halo carries, the nodes that list themselves, what each one's owner
//! lets it run and take, and the slots placed on them, each running its program's live code.
mod coordinators;
mod kept;
mod placements;
mod program;
mod rules;
#[cfg(test)]
mod tests;
mod tools;

pub use halo_contract::*;
pub use program::Halo;
