//! The `quickchat` program: one row per quickchat (who opened it, its agent, its title and who
//! titled it last), each account's quickchats newest first, and the hooks conversations asks of a
//! quickchat's conversation at `quickchat/<n>`, its agent hearing it whole (README.md).
mod discussed;
mod examples;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;
pub mod view;

pub use ::program::{AccountNumber, Principal};
pub use discussed::{QUICKCHAT, UNTITLED, resource};
pub use program::Quickchat;
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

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
    #[tool_op(description = "Open a quickchat with an agent: the sender opens it and follows its conversation, it takes the next number, and harness binds a conversation of the agent's there, or, for an agent that keeps one conversation, that one hears it. harness's refusal (an account that is no agent) refuses the open. Returns its number. Any account.", returns = u64, example = crate::examples::open)]
    Open { agent: AccountNumber },
    #[tool_op(description = "Name a quickchat. Its opener and its agent alone; a blank title is refused, and so is the agent's once the opener has named it. Writes nothing when unchanged.", example = crate::examples::retitle)]
    Retitle {
        quickchat: QuickchatId,
        title: String,
    },
    #[tool_op(description = "Open a quickchat with an agent and post its first message, in one op: it opens as open does, titled with the first line of that message's text, then conversations posts blocks as the sender under message_id, and a refusal of either (an account that is no agent, a message id already taken) refuses the whole. Returns its number. Any account.", returns = u64, example = crate::examples::ask)]
    Ask {
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<conversations::Block>,
    },
    #[tool_op(description = "Send conversations quickchat's registrations again, as init does: its hooks, its hearing (each quickchat's agent hears it whole) and threads off. init runs only when the program is first admitted, so a Set whose code registers something new is followed by one Register. Anyone.", example = crate::examples::register)]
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
#[ask(Quickchat)]
pub enum Query {
    #[ask(Reply::Quickchat(Option<QuickchatRow>))]
    #[reads(state::QUICKCHATS)]
    #[tool_query(description = "One quickchat by number; null for none.", example = crate::examples::quickchat)]
    Quickchat { quickchat: QuickchatId },
    #[ask(Reply::Quickchats(PageResponse<QuickchatRow>))]
    #[reads(state::QUICKCHATS, state::MINE)]
    #[tool_query(description = "A page of the quickchats an account opened or is the agent of, newest first.", example = crate::examples::mine)]
    Mine {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Titles(Vec<(QuickchatId, Option<String>)>))]
    #[reads(state::QUICKCHATS)]
    #[tool_query(description = "The titles of the quickchats asked, in the order asked: null for one not named yet; one that does not exist is left out.", example = crate::examples::titles)]
    Titles { quickchats: Vec<QuickchatId> },
    #[ask(Reply::Discussable(Option<conversations::Access>))]
    #[reads(state::QUICKCHATS)]
    #[tool_query(description = "For conversations: a quickchat's access, read by its opener and its agent and posted in by them alone; none where there is no such quickchat.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::MayPost(bool))]
    #[reads(state::QUICKCHATS)]
    #[tool_query(description = "For conversations: whether a sender may post in a quickchat, its opener or its agent.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    },
    #[ask(Reply::Label(Option<conversations::Label>))]
    #[reads(state::QUICKCHATS)]
    #[tool_query(description = "For conversations: a quickchat's title, New quickchat until it has one, and its link path, [n].", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Hearing(Option<conversations::Hearing>))]
    #[reads(state::QUICKCHATS)]
    #[tool_query(description = "For conversations: who hears a quickchat by default, its agent at level all, so every message its opener writes there gives the agent the turn without a tag; none where there is no such quickchat.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Quickchat(Option<QuickchatRow>),
    Quickchats(PageResponse<QuickchatRow>),
    Titles(Vec<(QuickchatId, Option<String>)>),
    Discussable(Option<conversations::Access>),
    MayPost(bool),
    Label(Option<conversations::Label>),
    Hearing(Option<conversations::Hearing>),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Open { agent } => (
            "Open a quickchat".to_owned(),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::Retitle { quickchat, title } => (
            format!("Name quickchat {quickchat}"),
            vec![field("title", Value::text(title.clone()))],
        ),
        Op::Ask { agent, .. } => (
            "Ask in a new quickchat".to_owned(),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::Register => ("Register quickchat's hooks".to_owned(), Vec::new()),
    };
    describe::Description { title, fields }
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
