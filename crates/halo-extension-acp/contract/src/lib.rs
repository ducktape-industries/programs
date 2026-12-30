//! acp's interface: which agent runs on which computer by which approved command, a person's yes or no
//! to what it asks there, and what the computer says of each turn. harness asks it for a turn, and hands
//! a call's result back, by the `model` trait.
mod examples;

use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use pending_trait::Event;
pub use program::AccountNumber;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/acp";

/// The name of an agent's model for the one its command chooses itself.
pub const ITS_OWN_CHOICE: &str = "default";

/// Where an agent runs: a computer, and the name its owner approved a command there under for this
/// program (halo's `ApproveCommand`).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tie {
    pub node: Vec<u8>,
    pub command: String,
    /// Each question the command asks before a step is answered yes, that once, and nobody is asked.
    pub questions_allowed: bool,
    /// The person who approved the command and tied the agent to it. While somebody else manages the
    /// agent, it doesn't run.
    pub by: AccountNumber,
    /// The block the agent came to this command in: what it remembers is no older.
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tied {
    pub agent: AccountNumber,
    pub tie: Tie,
}

/// A talk by the name its asker's requests carry, and the session the command keeps it in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Talk {
    pub name: String,
    pub session: String,
}

/// What a command asks before a step: the step in one line, and what it would do.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Question {
    pub title: String,
    pub shows: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Runs an agent made elsewhere (Antigravity, Claude Code, Codex, Cursor, Gemini CLI, any that speaks the Agent Client Protocol) as an agent of this network, on its owner's own computer and with its owner's own sign-in there. Reach for it when somebody wants the coding agent they already pay for to answer here like the others: in rooms, on tasks, with this network's tools. It answers where its owner's computer is on, and waits while it is off. The guide's ## Bring your own agent goes from nothing to its first answer. An agent that runs on a model's key or login is harness's and model's alone, and a product that only wants to act here, with nobody writing to it, comes in by connect."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Say which command, on which computer, an agent runs by; sent again, it takes the place of what stood. command is the name the computer's person approved it under for this program (halo's ApproveCommand, which comes first; approvals takes both in one request). questions_allowed true answers yes, each time and at once, whatever the command asks before a step; false asks the person who sends this, in approvals, and is a yes at once too while they agreed ahead to whatever the agent asks of them (identity's AgreeAhead). On another computer or command the agent remembers none of its talks. The person who approved the command, in person and for an agent they manage themselves: nobody they entrusted with this op (identity's Entrust) sends it as them, so an agent asks them with approvals' AskFrom, which goes through at once where they agreed ahead to all that agent asks.", example = crate::examples::tie)]
    Tie {
        agent: AccountNumber,
        node: Vec<u8>,
        command: String,
        questions_allowed: bool,
    } = 0,
    #[tool_op(ends = at_once, description = "Have an agent run by no command any more. What it is doing goes on to its end; its next message is refused. The agent's manager.", example = crate::examples::untie)]
    Untie { agent: AccountNumber } = 1,
    #[tool_op(ends = at_once, description = "Answer what an agent's command asks before a step: yes for this one time, or no. Only the person who let the agent run on their computer (Tie), and a yes only while they manage it and in person, or where they agreed ahead to all that whoever has it sent asks. approvals sends it as they press Approve or Decline there.", example = crate::examples::answer)]
    Answer { id: u64, yes: bool } = 2,
    #[tool_op(ends = at_once, description = "From the computer a turn is on, with its own key, before the command is told anything: from here on the turn is never begun again.", example = crate::examples::began)]
    Began { id: u64, talk: Talk } = 3,
    #[tool_op(ends = at_once, description = "From the computer a turn is on: what its answer says as it forms, in the words of the harness wire.", example = crate::examples::events)]
    Events(Vec<Event>) = 4,
    #[tool_op(ends = at_once, description = "From the computer a turn is on: the command asks something before a step. kept is what the computer goes on from once the answer is there.", example = crate::examples::asks)]
    Asks {
        id: u64,
        question: Question,
        kept: Vec<u8>,
    } = 5,
    #[tool_op(ends = at_once, description = "From the computer a turn is on, before it tells the command a person's answer.", example = crate::examples::goes_on)]
    GoesOn { id: u64 } = 6,
    #[tool_op(ends = at_once, description = "From the computer a turn is on: the command waits no longer for a call of a tool. Its result goes to the agent with its next message. Refused where the result is here.", example = crate::examples::under_way)]
    UnderWay { id: u64, call: String } = 7,
    #[tool_op(ends = at_once, description = "From the computer a turn is on: it is over, with the last of its events, how many there were, and the HTTP response it is answered with. forgets names a talk whose session the command no longer has.", example = crate::examples::end)]
    End {
        id: u64,
        last: Vec<Event>,
        events: u64,
        answer: Vec<u8>,
        forgets: Option<String>,
    } = 8,
    #[tool_op(ends = at_once, description = "From the computer a turn is on: the approved file has another checksum now, so it doesn't start. The person who tied the agent is asked, once for each checksum, to approve the file as it is.", example = crate::examples::changed)]
    Changed { id: u64, sha256: [u8; 32] } = 9,
    #[tool_op(ends = at_once, description = "From a computer: the command of a turn that was taken back runs no more.", example = crate::examples::stopped)]
    Stopped { id: u64 } = 10,
    #[tool_op(ends = at_once, description = "From halo, as a computer stops running this program: the turns it had end, saying so. Anyone may send it once that computer is gone.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 11,
    #[tool_op(ends = at_once, description = "From this program's own part on a computer, as it loads: be told when a computer stops running it.", example = crate::examples::hear)]
    Hear = 12,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[tool_query(description = "Where an agent runs: the computer, its command's name there, whether its questions are allowed at once, and who tied it; null for an agent that runs by no command.", example = crate::examples::tied)]
    #[ask(Reply::Tied(Option<Tie>))]
    Tied { agent: AccountNumber } = 0,
    #[tool_query(description = "Every agent that runs by a command and where, by its number, a page at a time.", example = crate::examples::ties)]
    #[ask(Reply::Ties(PageResponse<Tied>))]
    Ties { page: PageRequest } = 1,
    #[tool_query(description = "What came of calls a turn made, each in the place it is asked in: the blobs its result is in, joined in order, or null while it runs. For the computer the turn is on, whose command waits for them.", example = crate::examples::returned)]
    #[ask(Reply::Returned(Vec<Option<Vec<BlobId>>>))]
    Returned { id: u64, calls: Vec<String> } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Tied(Option<Tie>) = 0,
    Ties(PageResponse<Tied>) = 1,
    Returned(Vec<Option<Vec<BlobId>>>) = 2,
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
