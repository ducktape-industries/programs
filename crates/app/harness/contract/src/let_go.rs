use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Waited {
    Stream { watch: u64 },
    Call { thread: u64, call: String },
    Run { entry: u64 },
}
