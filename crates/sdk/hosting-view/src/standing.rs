//! How the votes stand that would give halo what a program's code states and its row lacks (README).
use abi::open::Open;
use valset_contract::Waiting;

use crate::{Row, motion};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    pub cast: u64,
    pub mine_are_in: bool,
}

impl Row {
    pub fn standing(&self, voices: &[Vec<u8>], motions: &[Waiting]) -> Standing {
        let voters = |op: &halo_contract::Op| {
            let motion = Open::from(motion(op));
            let waiting = motions.iter().find(|held| held.motion == motion);
            waiting.map_or(&[][..], |waiting| waiting.voters.as_slice())
        };
        let each: Vec<&[Vec<u8>]> = self.lacks.iter().map(voters).collect();
        let has_mine = |voters: &&[Vec<u8>]| voices.iter().all(|voice| voters.contains(voice));
        Standing {
            cast: each.iter().map(|voters| voters.len()).min().unwrap_or(0) as u64,
            mine_are_in: !voices.is_empty() && each.iter().all(has_mine),
        }
    }
}
