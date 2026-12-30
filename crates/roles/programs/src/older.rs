//! The ops that scheduled changes before [`Op::Schedule`] did. Votes hold them still, those that passed and
//! those that wait, and whoever tells what a vote is for reads them as the op of now.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSerialize};
use program::ProgramId;

use crate::{Change, Op, Scheduled, Step};

#[derive(BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(crate) enum Older {
    OverIn {
        blocks: u64,
        change: Change,
        expected: Option<BlobId>,
    } = 4,
    After {
        scheduled: Scheduled,
        expected: Option<BlobId>,
        after: Vec<ProgramId>,
    } = 9,
    Together {
        blocks: u64,
        changes: Vec<Step>,
    } = 10,
}

impl Op {
    /// What an op in its bytes does, one of before too; none for one the role does not know. Of a change at a
    /// block it named, what that one needed is not told.
    pub fn read(bytes: &[u8]) -> Option<Op> {
        let older = |_| abi::decode::<Older>(bytes).map(Op::from);
        abi::decode(bytes).or_else(older).ok()
    }
}

impl From<Older> for Op {
    fn from(op: Older) -> Op {
        match op {
            Older::OverIn {
                blocks,
                change,
                expected,
            } => Op::Schedule {
                blocks,
                changes: vec![Step {
                    change,
                    expected,
                    after: Vec::new(),
                }],
            },
            Older::After {
                scheduled,
                expected,
                after: _,
            } => Op::ScheduleOver {
                scheduled,
                expected,
            },
            Older::Together { blocks, changes } => Op::Schedule { blocks, changes },
        }
    }
}
