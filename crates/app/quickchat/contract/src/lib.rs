//! The `quickchat` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod discussed;
pub mod examples;
pub mod view;

pub use ::program::{AccountNumber, Principal};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use discussed::{QUICKCHAT, UNTITLED, resource};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/quickchat";

pub type QuickchatId = u64;

/// Who gave a quickchat its title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Titler {
    /// The person who opened the quickchat.
    Opener,
    /// The quickchat's agent.
    Agent,
    /// The first line of the message the quickchat was asked with, until a peer names it.
    Question,
}

/// A quickchat's title and who gave it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Title {
    pub text: String,
    pub by: Titler,
}

impl Title {
    /// What a quickchat asked with `blocks` is called until a peer names it: their first line. Whoever
    /// shows one it just asked, before reading it, titles it by this too.
    pub fn of_a_question(blocks: &[conversations_contract::Block]) -> Option<Self> {
        let text = blocks.iter().find_map(first_line_of)?;
        Some(Title {
            text,
            by: Titler::Question,
        })
    }
}

fn first_line_of(block: &conversations_contract::Block) -> Option<String> {
    let said = conversations_contract::plain_text(std::slice::from_ref(block));
    let line = said.lines().map(str::trim).find(|line| !line.is_empty());
    line.map(str::to_owned)
}

/// The block a quickchat was opened in and its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stamp {
    pub height: u64,
    pub time: u64,
}

/// One quickchat: its number, who opened it and when, its agent, and its title once it has one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct QuickchatRow {
    pub id: QuickchatId,
    pub opener: AccountNumber,
    pub agent: AccountNumber,
    pub opened: Stamp,
    pub title: Option<Title>,
}

impl QuickchatRow {
    pub fn shown_title(&self) -> &str {
        match &self.title {
            Some(title) => &title.text,
            None => UNTITLED,
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "The quickest way for a person to talk with one agent, with no room to set up. Quickchats: a light conversation between one person and one agent, opened at once with no room to name. Each quickchat's row holds who opened it, its agent and its title, which one asked with a first message takes from that message's first line; its messages are its conversation at quickchat/<n>, which those two alone read and write, with no threads. An agent answering in a quickchat names it with retitle after its first answer, and renames it only when the topic has clearly changed; once the person renames it, only the person does."
)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Open a quickchat with an agent: the sender opens it and follows its conversation, it takes the next number, and harness binds a conversation of the agent's there, or, for an agent that keeps one conversation, that one hears it. harness's refusal (an account that is no agent) refuses the open. Nothing is asked yet: a person's first message there wakes the agent, and an agent's wakes it only by tagging it (`<@N>` in harness's post), so an agent that has something to ask sends ask instead. Returns its number. Any account.", returns = u64, example = crate::examples::open)]
    Open { agent: AccountNumber },
    #[tool_op(ends = at_once, description = "Name a quickchat. Its opener and its agent alone; a blank title is refused, and so is the agent's once the opener has named it. Writes nothing when unchanged.", example = crate::examples::retitle)]
    Retitle {
        quickchat: QuickchatId,
        title: String,
    },
    #[tool_op(ends = at_once, description = "Open a quickchat with an agent and post its first message, in one op: it opens as open does, titled with the first line of that message's text, then conversations posts blocks as the sender under message_id, and a refusal of either (an account that is no agent, a message id already taken) refuses the whole. The agent has the turn at once and answers there: an agent's own message wakes another only by tagging it, so where the sender is no person ask puts the agent's tag in front of the message, unless blocks tag the agent already. What comes back at once is the number alone: the answer is a later message there, which gives an agent that asked the turn, so whoever asked for someone else tells them once it has come. Returns its number. Any account.", returns = u64, example = crate::examples::ask)]
    Ask {
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<conversations_contract::Block>,
    },
    #[tool_op(ends = at_once, description = "Send conversations quickchat's registrations again, as init does: its hooks, its hearing (each quickchat's agent hears it whole) and threads off. init runs only when the program is first admitted, so a Set whose code registers something new is followed by one Register. Any account.", example = crate::examples::register)]
    Register,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Quickchat(Option<QuickchatRow>))]
    #[tool_query(description = "One quickchat by number, answered to its opener, its agent and the chain; null for none, and to anyone else.", example = crate::examples::quickchat)]
    Quickchat { quickchat: QuickchatId },
    #[ask(Reply::Quickchats(PageResponse<QuickchatRow>))]
    #[tool_query(description = "A page of the quickchats an account opened or is the agent of, newest first, answered to that account and the chain; an empty page to anyone else.", example = crate::examples::mine)]
    Mine {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Titles(Vec<(QuickchatId, Option<String>)>))]
    #[tool_query(description = "The titles of the quickchats asked, in the order asked: null for one not named yet; one that does not exist, or that the asker neither opened nor is the agent of, is left out.", example = crate::examples::titles)]
    Titles { quickchats: Vec<QuickchatId> },
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: a quickchat's access, read by its opener and its agent and posted in by them alone; none where there is no such quickchat, and to an asker that is neither of them nor conversations.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post in a quickchat, its opener or its agent.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    },
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations, its opener and its agent: a quickchat's title, New quickchat until it has one, and its link path, [n]; null to anyone else.", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Hearing(Option<conversations_contract::Hearing>))]
    #[tool_query(description = "For conversations: who hears a quickchat by default, its agent at level all, so every message a person who opened it writes there gives the agent the turn without a tag; none where there is no such quickchat, and to an asker that is neither of its peers nor conversations.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Quickchat(Option<QuickchatRow>),
    Quickchats(PageResponse<QuickchatRow>),
    Titles(Vec<(QuickchatId, Option<String>)>),
    Discussable(Option<conversations_contract::Access>),
    MayPost(bool),
    Label(Option<conversations_contract::Label>),
    Hearing(Option<conversations_contract::Hearing>),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        ["Open", "Retitle", "Ask", "Register"]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Quickchat",
            "Mine",
            "Titles",
            "Discussable",
            "MayPost",
            "Label",
            "Hearing"
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Quickchat",
            "Quickchats",
            "Titles",
            "Discussable",
            "MayPost",
            "Label",
            "Hearing"
        ]
    );
    assert_eq!(
        describe::variants::<Titler>(),
        ["Opener", "Agent", "Question"]
    );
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
