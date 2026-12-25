//! Whose answer harness waits for, and the work an agent's call started that goes on after its first
//! answer, kept until the program that took the call says how it ended.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

/// Whose call it was: a tool call of a conversation, `at` naming which of the ops sent under it, or
/// a booked run.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Waiter {
    Call { thread: u64, call: String, at: u64 },
    Run { entry: u64 },
}

impl Waiter {
    pub fn call(thread: u64, call: &str, at: u64) -> Waiter {
        let call = call.to_owned();
        Waiter::Call { thread, call, at }
    }

    pub fn name(&self) -> Vec<u8> {
        abi::encode(self)
    }
}

/// A call whose work goes on, by the kernel's number for it: who made it, the program that owes its
/// end, the work's own address where the program named one, and the conversation that hears it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UnderWay {
    pub ticket: u64,
    pub program: String,
    pub waiter: Waiter,
    pub agent: AccountNumber,
    pub conversation: Option<u64>,
    pub tool: Option<String>,
    pub about: Option<String>,
    pub since: u64,
}

/// How much of an agent's work goes on, and the newest of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UnderWayOf {
    pub count: u64,
    pub newest: Option<UnderWay>,
}
