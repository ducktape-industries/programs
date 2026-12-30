//! What the files_* tools send: each tool's arguments as text, and what a write tool answers.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use text_reads::edits::EditArg;
use text_reads::sought::Mode;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ToolQuery {
    List(ListArgs),
    Read(ReadArgs),
    Find(FindArgs),
    Grep(GrepArgs),
    History(HistoryArgs),
    Diff(DiffArgs),
}

impl ToolQuery {
    /// As `Query::reads_contents` says it of the query a tool sends.
    pub fn reads_contents(&self) -> bool {
        match self {
            ToolQuery::Read(_) | ToolQuery::Grep(_) | ToolQuery::Diff(_) => true,
            ToolQuery::List(_) | ToolQuery::Find(_) | ToolQuery::History(_) => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ListArgs {
    pub path: String,
    pub snapshot: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ReadArgs {
    pub path: String,
    pub snapshot: Option<String>,
    pub offset: Option<u64>,
    pub length: Option<u64>,
    pub lines: Option<(u64, u64)>,
    pub heading: Option<String>,
    pub whole: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FindArgs {
    pub prefix: Option<String>,
    pub extension: Option<String>,
    pub snapshot: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct GrepArgs {
    pub pattern: Option<String>,
    pub patterns: Option<Vec<String>>,
    pub ignore_case: Option<bool>,
    pub prefix: Option<String>,
    pub snapshot: Option<String>,
    pub mode: Option<Mode>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HistoryArgs {
    pub path: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DiffArgs {
    pub path: String,
    pub from: String,
    pub to: String,
    pub lines: Option<(u64, u64)>,
    pub whole: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ToolOp {
    Write(WriteArgs),
    Edit(EditArgs),
    SetList(SetListArgs),
    Remove(RemoveArgs),
    Move(MoveArgs),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WriteArgs {
    pub path: String,
    pub content: Option<String>,
    pub link_to: Option<String>,
    pub executable: Option<bool>,
    pub write: Option<WriteList>,
    pub base: Option<String>,
    pub message: Option<String>,
}

/// `held` is what the file holds now, read outside the block, since no block reads it: files edits
/// it only where it is what the path holds as the edit runs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EditArgs {
    pub path: String,
    pub edits: Vec<EditArg>,
    pub held: Vec<u8>,
    pub base: Option<String>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RemoveArgs {
    pub path: String,
    pub base: Option<String>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MoveArgs {
    pub from: String,
    pub to: String,
    pub base: Option<String>,
    pub message: Option<String>,
}

/// `write` says the whole list, `add` and `remove` change the one that stands, and with none of the
/// three the path keeps no list.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SetListArgs {
    pub path: String,
    pub write: Option<WriteList>,
    pub add: Option<Parties>,
    pub remove: Option<Parties>,
}

/// Who may write a path, said whole; the parties go with `ListedWriteEveryoneReads`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WriteList {
    pub who: Who,
    pub accounts: Option<Vec<u64>>,
    pub programs: Option<Vec<String>>,
    pub groups: Option<Vec<u64>>,
}

/// `Private` is no list files has: whoever looks for one finds it here, and is answered where such a
/// thing is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Who {
    OwnerWritesEveryoneReads,
    ListedWriteEveryoneReads,
    EveryoneWrites,
    Private,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Parties {
    pub accounts: Option<Vec<u64>>,
    pub programs: Option<Vec<String>>,
    pub groups: Option<Vec<u64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolSaid {
    pub json: String,
}
