use crate::Op;
use abi::BlobId;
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
    /// The next page of the answers a conversation at rest owes, from below one that was looked at.
    OwedBelow {
        thread: u64,
        below: u64,
    },
    /// Ends one answer a conversation was asked for again and gave no more.
    Unanswered {
        thread: u64,
        owed: u64,
    },
    /// Tells of the answers that are over a page at a time, where more ended at once.
    AnswersOver,
    /// Tells where more answers are waited for that the model refused the turn, a place a run.
    Refused {
        thread: u64,
        owed: Vec<u64>,
        no_answer_comes: bool,
    },
    /// The next page of the conversations that wait to ask a provider that answers again.
    AskSooner {
        provider: String,
        after: Vec<u8>,
    },
    /// Reads what one program's code declares, for the list in every agent's system prompt.
    ListProgram {
        program: String,
        code: BlobId,
    },
    /// Says to an agent the next page of what was said to it while it heard nothing.
    Unheard {
        agent: AccountNumber,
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
            OwnRun::OwedBelow { .. }
            | OwnRun::Unanswered { .. }
            | OwnRun::AnswersOver
            | OwnRun::Refused { .. }
            | OwnRun::AskSooner { .. }
            | OwnRun::ListProgram { .. }
            | OwnRun::Unheard { .. } => Op::Own { run: self.clone() },
        }
    }

    /// The run an op of harness's own is, however old the code that booked it.
    pub fn of(op: &Op) -> Option<OwnRun> {
        Some(match op {
            Op::RunCall { thread, call, made } => OwnRun::Call {
                thread: *thread,
                call: call.clone(),
                made: *made,
            },
            Op::Watch { watch } => OwnRun::Watch { watch: *watch },
            Op::Resume { thread } => OwnRun::Wake { thread: *thread },
            Op::Report { manager } => OwnRun::Report { manager: *manager },
            Op::RunBooked => OwnRun::Booked,
            Op::PickUp { since } => OwnRun::PickUp { since: *since },
            Op::Own { run } => run.clone(),
            _ => return None,
        })
    }
}
