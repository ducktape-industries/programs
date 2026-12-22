use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum ContextKind {
    Summary,
    Post,
    Light,
    Reply,
    Thinking,
    Call,
    Result,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextShare {
    pub kind: ContextKind,
    pub tokens: u64,
    pub frames: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolShare {
    pub tool: String,
    pub tokens: u64,
    pub frames: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FrameShare {
    pub seq: u64,
    pub kind: ContextKind,
    pub tool: Option<String>,
    pub tokens: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextReport {
    pub from: u64,
    pub through: u64,
    pub calls: u64,
    pub measured: u64,
    pub start: u64,
    pub unsent: u64,
    pub other: u64,
    pub kinds: Vec<ContextShare>,
    pub tools: Vec<ToolShare>,
    pub largest: Vec<FrameShare>,
}
