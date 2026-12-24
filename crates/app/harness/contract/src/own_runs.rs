use crate::Op;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum OwnRun {
    Call {
        thread: u64,
        call: String,
        made: u64,
    },
    Watch {
        watch: u64,
    },
    Wake {
        thread: u64,
    },
    Report {
        manager: AccountNumber,
    },
    Booked,
    PickUp {
        since: u64,
    },
}

impl OwnRun {
    pub fn op(&self) -> Op {
        match self {
            OwnRun::Call { thread, call, made } => Op::RunCall {
                thread: *thread,
                call: call.clone(),
                made: *made,
            },
            OwnRun::Watch { watch } => Op::Watch { watch: *watch },
            OwnRun::Wake { thread } => Op::Resume { thread: *thread },
            OwnRun::Report { manager } => Op::Report { manager: *manager },
            OwnRun::Booked => Op::RunBooked,
            OwnRun::PickUp { since } => Op::PickUp { since: *since },
        }
    }
}
