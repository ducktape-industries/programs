//! Computers as halo tells of them, and what their owners and the network do about what runs there (README): the
//! reader's own (`computer.rs`), anybody's as everyone may read it (`seen.rs`), and what the network agrees to in
//! the same act (`network.rs`).
pub(crate) use program::requires::WorksFor;
use view::methods::Submitted;
use view::prelude::*;
use vote_view::{RoleVote, Undone};

mod computer;
mod network;
mod seen;
#[cfg(test)]
mod tests;

pub(crate) use computer::{
    Able, Answers, AtWork, Computer, Computers, Does, Unsent, answer, answer_log, ask_for_work,
    computers, keep_logs, lets, limit_use, open_to_everyone, read_no_more, switch_off, switch_on,
    take, take_out, turn_away,
};
pub(crate) use network::{Says, motion};
pub(crate) use seen::{Runs, Seen, listed, listed_beside, seen};

fn kept(sent: &Result<Submitted, Error>) -> Result<(), Undone> {
    Undone::of(sent).map_or(Ok(()), Err)
}

fn stopped(voted: Result<RoleVote, Undone>) -> Option<Undone> {
    match voted {
        Ok(RoleVote::Applied) => None,
        Ok(waiting) => Some(waiting.into()),
        Err(undone) => Some(undone),
    }
}
