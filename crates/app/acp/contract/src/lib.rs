//! acp's interface: which programs know a coding agent, a person's yes or no to what one asks on their
//! computer, and what that computer says of each turn. harness asks it for a turn, and hands a call's
//! result back, by the `harness-provider` trait.
#![allow(deprecated)]

mod adapters;
mod examples;

use abi::BlobId;
use abi::open::Open;
pub use adapters::{Adapter, Choice, SetUp, Tried};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use harness_provider_trait::{Limit, Plan};
pub use pending_trait::Event;
pub use program::{AccountNumber, ProgramId};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/acp";

/// The name of an agent's model for the one its command chooses itself.
pub const ITS_OWN_CHOICE: &str = "default";

/// The name every agent is given this network's tools under, as an MCP server.
pub const SERVER: &str = "ducktape";

/// How many limits of one plan are kept, and how many letters of a name.
pub const MOST_LIMITS: usize = 50;
pub const LONGEST_NAME: usize = 100;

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

/// What a command told of its person's plan once an answer was over.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Told {
    /// Its product doesn't say, or there is no plan to tell of.
    Unsaid = 0,
    /// It could have told, and what came could not be read.
    Unread = 1,
    Read(Vec<Open<Limit>>) = 2,
}

/// A command that stands open on a computer for one talk of an agent.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct StandsOpen {
    pub agent: AccountNumber,
    pub talk: String,
    /// The name it is approved under.
    pub command: String,
    /// The turn that started it, by whose number its computer knows it.
    pub started_by: u64,
    pub since: u64,
    /// The turn that goes on in it. None: it waits for the next.
    pub turn: Option<u64>,
    /// Its talk is not over, and its agent may run by it still.
    pub goes_on: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Runs a coding agent made elsewhere, any that speaks the Agent Client Protocol, as an agent of this network, on its owner's own computer and with its owner's own sign-in there. Reach for it when somebody wants the coding agent they already pay for to answer here like the others: in rooms, on tasks, with this network's tools. It answers where its owner's computer is on, and waits while it is off. Each such agent is known by a program of its own, its adapter, which the agent's settings name as the provider: Adapters lists them, and SetUp answers the line that installs one and the command to approve. The guide's ## Bring your own agent goes from nothing to its first answer. An agent that runs on a model's key or login is harness's and model's alone, and a product that only wants to act here, with nobody writing to it, comes in by connect."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Answer what an agent's command asks before a step: yes for this one time, or no. Only the person who approved the command it runs by, and a yes only while they manage the agent and in person, or where they agreed ahead to all that whoever has it sent asks. approvals sends it as they press Approve or Decline there.", example = crate::examples::answer)]
    Answer { id: u64, yes: bool } = 2,
    #[tool_op(ends = at_once, description = "From the computer a turn is on, with its own key, before the command is told anything: from here on the turn is never begun again. Refused where its agent may run by that command no more, since the approval was taken back, or the agent was handed on, is paused or answers anyone: send End then, and the turn is asked for anew.", example = crate::examples::began)]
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
    #[tool_op(ends = at_once, description = "From the computer a turn is on: the command waits no longer for a call of a tool, and the agent goes on. Its result is told to the agent once it is there. Refused where the result is here.", example = crate::examples::under_way)]
    UnderWay { id: u64, call: String } = 7,
    #[tool_op(ends = at_once, description = "From the computer a turn is on: it is over, with the last of its events, how many there were, and the HTTP response it is answered with, and its command runs no more. One whose command stays open says StaysOpen in place of this. forgets names a talk whose session the command no longer has. A turn that may not begin any more (Began says when) ends as lost instead, whatever this carries, and is asked for anew.", example = crate::examples::end)]
    End {
        id: u64,
        last: Vec<Event>,
        events: u64,
        answer: Vec<u8>,
        forgets: Option<String>,
    } = 8,
    #[tool_op(ends = at_once, description = "From the computer a turn is on: the approved file has another checksum now, so it doesn't start. Whoever approved it is asked, once for each checksum, to approve the file as it is.", example = crate::examples::changed)]
    Changed { id: u64, sha256: [u8; 32] } = 9,
    #[tool_op(ends = at_once, description = "From a computer: the command that this turn started there runs no more, be it that it was to stop (its turn was taken back, or its talk is over) or that it ended by itself while it stood open between two turns.", example = crate::examples::stopped)]
    Stopped { id: u64 } = 10,
    #[tool_op(ends = at_once, description = "Sent by itself, once a computer stopped running this program: the turns it had end, saying so. Anyone may send it once that computer is gone.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 11,
    #[deprecated(
        note = "send nothing: halo tells acp by itself of a computer that runs it no more or takes less of its work"
    )]
    #[tool_op(ends = at_once, description = "Does nothing. Code of acp on a computer from before halo told it of its computers sent this as it loaded.")]
    Hear = 12,
    #[tool_op(ends = at_once, description = "Turn the program that knows a coding agent, its adapter, on or off. A member of the network's owners group (ownership's Owners) alone. One of acp's own publisher, <publisher>/acp-adapter-<product>, is on wherever it runs and has the holder acp has, with nobody's word. choice on turns on any other, as the code it runs now, which programs' Program answers and you read before: it has a say in which steps pass without a question, and what it answers to SetUp is pasted into a terminal. An update of it is off until an owner turns on its new code. choice off turns any off: messages to the agents whose settings name it wait. choice as_published takes back either. The guide's ## Write an adapter says how one is made.", example = crate::examples::adapt)]
    Adapt { adapter: ProgramId, choice: Choice } = 13,
    #[tool_op(ends = at_once, description = "Say whether what an agent asks before a step is answered yes at once, each time, with nobody asked. It holds for that agent alone and for the command of that name on that computer (node), as long as the same file stands approved there in the same folder. While nobody said so, the person who approved the command gets each question as a card in approvals, which is answered yes at once too while they agreed ahead to whatever the agent asks of them (identity's AgreeAhead). That person, for an agent they manage: a yes in person, so an agent asks them with approvals' AskFrom, and allowed false also through somebody they entrusted with it.", example = crate::examples::allow_questions)]
    AllowQuestions {
        agent: AccountNumber,
        node: Vec<u8>,
        command: String,
        allowed: bool,
    } = 14,
    #[tool_op(ends = at_once, description = "From a computer: take a turn that waits, by a command that the person who manages its agent approved there, or end one that waits in vain, such as of an agent that answers anyone since, with the reason why, or one handed to a computer that may not begin there any more (Began says when), which is asked for anew. Of several computers the first to send it has it, and the agent's later talks begin there alone while such a command stands approved there. Takes says for which it does something.", example = crate::examples::take)]
    Take { id: u64 } = 15,
    #[tool_op(ends = at_once, description = "Go on with what this program's older rows still need of an upgrade. Anyone may send it, and it does nothing where none is left.", example = crate::examples::carry_on)]
    CarryOn = 16,
    #[tool_op(ends = at_once, description = "From a computer, once an answer of an agent there is over: how much of their plan is used, as the command its owner approved under that name told it, and the session it was asked in, which the next look goes on in. Everybody here can read it.", example = crate::examples::left)]
    Left {
        command: String,
        session: Option<String>,
        left: Told,
    } = 17,
    #[tool_op(ends = at_once, description = "Say whether what an agent reads, types and thinks stays on the computer it runs on. While hidden is true each of its steps still shows as it comes, as the kind of step it was (searched, opened something on the web, ran a command), and nothing of what the step held or the agent thought, nor of the notes it writes between steps, is in any op: it never leaves that computer, so nobody can read it on the chain either. Its answer shows whole once it is done instead of as it is written, and a step it asks about first names its kind alone. Its calls of this network's tools and their results are the network's own and show as ever. It holds from the next thing the agent says, in a turn that goes on too, which then stays so to its end. What was said before stays, and nobody can take that back. While nobody said so, all of it shows. Whoever manages the agent.", example = crate::examples::hide_steps)]
    HideSteps { agent: AccountNumber, hidden: bool } = 18,
    #[tool_op(ends = at_once, description = "From the computer a turn is on: it is over, as End says it, and its command stays open, with all it started, until the next turn of the talk goes on in it. kept is what the computer goes on from then. The command is stopped once its talk is over (its conversation is closed), its agent may run by it no more, or the approval is taken back, and by no clock.", example = crate::examples::stays_open)]
    StaysOpen {
        id: u64,
        last: Vec<Event>,
        events: u64,
        answer: Vec<u8>,
        kept: Vec<u8>,
    } = 19,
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
    #[tool_query(description = "What came of calls a turn made, each in the place it is asked in: the blobs its result is in, joined in order, or null while it runs. For the computer the turn is on, whose command waits for them.", example = crate::examples::returned)]
    #[ask(Reply::Returned(Vec<Option<Vec<BlobId>>>))]
    Returned { id: u64, calls: Vec<String> } = 2,
    #[tool_query(description = "The programs that know a coding agent each, its adapters, a page at a time: the program, which an agent's settings name as the provider, the agent's name and maker, what its maker's terms say of using a plan this way, the version and systems it was seen answering on (null where nobody has tried it), what its file is called, how its sign-ins begin, and the code it adapts as, or null and in off why it is off and what ends that. Those of acp's own publisher that run here, and every one an owner chose for.", example = crate::examples::adapters)]
    #[ask(Reply::Adapters(PageResponse<Open<Adapter>>))]
    Adapters { page: PageRequest } = 3,
    #[tool_query(description = "How a person gets a coding agent running in a folder of theirs, by its adapter as Adapters lists it: install, the one line they paste into a terminal of that computer, which fetches the agent in one version, checks each file against its checksum and signs them in where the agent needs it; sign_in, the line that signs them in alone, for when that ran out; and command, as halo's ApproveCommand takes it. Refused with the reason for an agent that no line installs, whose adapter's guide then says what the person approves instead. folder is a new folder's whole path on that computer, of letters, digits, /, _, . and - alone.", example = crate::examples::set_up)]
    #[ask(Reply::SetUp(Open<SetUp>))]
    SetUp { adapter: ProgramId, folder: String } = 4,
    #[tool_query(description = "For which of these turns a computer is to send Take: those whose agent somebody manages who approved a command there that fits what the agent's settings name, unless the agent stays on another computer, those that no command is waited for any more, and those handed to a computer that may not begin there any more (Began says when). The last two any computer ends.", example = crate::examples::takes)]
    #[ask(Reply::Takes(Vec<u64>))]
    Takes { node: Vec<u8>, ids: Vec<u64> } = 5,
    #[tool_query(description = "Whether an open turn is to end though calls of its still run, since whoever asked for it heard something else meanwhile or no longer waits for them. For the computer the turn is on, once the agent has nothing left to say.", example = crate::examples::enough)]
    #[ask(Reply::Enough(bool))]
    Enough { id: u64 } = 6,
    #[tool_query(description = "How much is used of the plan that a person has with their own coding agent, as an agent of theirs here uses it up by its answers, and when each limit is full again. One plan for each computer that may give its next answer, with whose it is and what the product told that computer after the last answer there: used in millionths (340000 is 34%), times in ms, used_since where more was answered after that, unsaid where the product doesn't tell, and not_yet until an answer was given. provider is the one the agent's settings name, which harness's AgentCard says. None where no computer may answer.", example = crate::examples::plans)]
    #[ask(Reply::Plans(Vec<Open<Plan>>))]
    Plans {
        agent: AccountNumber,
        provider: String,
    } = 7,
    #[tool_query(description = "Whether an open turn is to stop for a message that can't wait for its end, asked where nobody has read the answer it is about to write and no step or call of it runs. has_worked says that it took a step or was told of a call, so to stop here loses nothing but what would come next. For the computer the turn is on, which then has the agent stop, and ends the turn with what it used until then.", example = crate::examples::interrupts)]
    #[ask(Reply::Enough(bool))]
    Interrupts { id: u64, has_worked: bool } = 8,
    #[tool_query(description = "Whether what an agent reads, types and thinks stays on the computer it runs on (HideSteps), or shows, as it does while nobody said so.", example = crate::examples::hides_steps)]
    #[ask(Reply::HidesSteps(bool))]
    HidesSteps { agent: AccountNumber } = 9,
    #[tool_query(description = "Which agents run on a computer now, by commands that stand open there: each with its agent and the talk it is in (as harness names it: everywhere, everywhere/<conversation>, or the place a conversation was opened at), the approved command, since when it runs in ms, and the turn that goes on in it, or null while it waits for the next message. Such a command keeps running what its agent started, and takes memory, until its conversation is closed. goes_on is false for one that is about to be stopped, since its talk is over or its agent may not run by it any more.", example = crate::examples::open)]
    #[ask(Reply::Open(PageResponse<Open<StandsOpen>>))]
    Open { node: Vec<u8>, page: PageRequest } = 10,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Returned(Vec<Option<Vec<BlobId>>>) = 2,
    Adapters(PageResponse<Open<Adapter>>) = 3,
    SetUp(Open<SetUp>) = 4,
    Takes(Vec<u64>) = 5,
    Enough(bool) = 6,
    Plans(Vec<Open<Plan>>) = 7,
    HidesSteps(bool) = 8,
    Open(PageResponse<Open<StandsOpen>>) = 9,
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
