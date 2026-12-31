//! The `quickchat` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
#![allow(deprecated)]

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
    /// The first line of the opener's question, until a peer names it.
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
    pub fn of_a_question(blocks: &[messaging_trait::Block]) -> Option<Self> {
        let text = blocks.iter().find_map(first_line_of)?;
        Some(Title {
            text,
            by: Titler::Question,
        })
    }
}

fn first_line_of(block: &messaging_trait::Block) -> Option<String> {
    let said = messaging_trait::plain_text(std::slice::from_ref(block));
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
    "One light conversation between a person and an agent, opened at once with nothing to set up. Reach for it to put a question to an agent (ask) where a room would be too much, or to go on in the one talk you keep with it (say); a talk others join or find later belongs in a room (chat). Nobody joins one later and only its two are shown it, though its words are public on the chain like every plain message, so no secret goes in it. Answering in one, name it with retitle after your first answer, and again only when what it is about has clearly changed: its person finds it by that title. Once they name it themselves, the name is theirs."
)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Open a quickchat with an agent and say nothing yet, for a sender who writes the first message afterwards; to ask something send ask, which does both. Any account, in its own name alone. It is called New quickchat until your first message gives it a title from its first line or either of you names it. A person's first message there wakes the agent, an agent's only by tagging it. Refused for an account that is no agent; one that does not answer you is not refused, and stays silent. Returns the quickchat's number.", returns = u64, example = crate::examples::open)]
    Open { agent: AccountNumber },
    #[tool_op(ends = at_once, description = "Name a quickchat, by its opener or its agent: a few words of what it is about, in its person's language, since that is how they find it in their list. Refused when blank, and from the agent once the opener has named it. The name it has already changes nothing.", example = crate::examples::retitle)]
    Retitle {
        quickchat: QuickchatId,
        title: String,
    },
    #[tool_op(ends = at_once, description = "Open a quickchat with an agent and put the first question to it, in one op. Any account, in its own name alone. blocks is the message: say in it what it is about, since most agents begin a new conversation there and know nothing else; message_id is one of your own that no message has. It is titled with the message's first line until one of its two names it. Returns the quickchat's number at once, and no answer yet: that comes as a later message at quickchat/<number>, which gives an agent that asked the turn, so whoever asked for someone else tells them once it has come. From an agent the message goes out with the asked agent's tag in front, unless blocks tag it already, since an agent's words wake only whom they tag. Refused whole, with nothing opened, for an account that is no agent harness runs and for a message_id already taken, so the same ask sent twice asks once. An agent that does not answer you is not refused and stays silent: harness Askable lists those that do.", returns = u64, example = crate::examples::ask)]
    Ask {
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<messaging_trait::Block>,
    },
    #[tool_op(ends = at_once, description = "Nobody has to send this: it does nothing. Whoever keeps the conversations asks quickchat about each one as it needs to, so nothing is told ahead; an older sender is not refused. Any account.")]
    #[deprecated(note = "whoever keeps the conversations asks quickchat about each one")]
    Register,
    #[tool_op(ends = at_once, description = "Ask as ask does, where a screen or a program puts the question for somebody and shows them the answer itself, as Tidy up in the sidebar does: the quickchat stands on the agent's list and stays off the asker's own (mine), which holds what they asked themselves. Everything else is as ask has it, the number returned at once and what is refused included. Any account, in its own name alone.", returns = u64, example = crate::examples::ask_aside)]
    AskAside {
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<messaging_trait::Block>,
    },
    #[tool_op(ends = at_once, description = "Say something to an agent in the talk you have going with it, so it knows what was said there before; where none is going this opens one, which goes on until you renew it. An account has one going with each agent, the same on every device. Everything else is as ask has it, the tag an agent's message goes out with and what is refused included: the same message sent twice is said once. To begin afresh send renew first, or ask, whose quickchat stands apart from the one that goes on. Any account, in its own name alone. Returns the quickchat's number.", returns = u64, example = crate::examples::say)]
    Say {
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<messaging_trait::Block>,
    },
    #[tool_op(ends = at_once, description = "The talk you have going with an agent, for whoever writes in it next: it writes nothing where one is going, and opens one with nothing said in it where none is. Your first message there titles it with its first line unless one of you has already named it. Any account, in its own name alone. Refused for an account that is no agent. Returns the quickchat's number.", returns = u64, example = crate::examples::go_on)]
    GoOn { agent: AccountNumber },
    #[tool_op(ends = at_once, description = "End a quickchat as the one you have going with its agent: the next say opens a new one, where the agent knows nothing of this one. Nothing in it is lost: it stays on your list, and what is written there is still answered. For its opener alone. One that is not going, another having taken its place included, changes nothing.", example = crate::examples::renew)]
    Renew { quickchat: QuickchatId },
    #[tool_op(ends = at_once, description = "For quickchat itself after an upgrade: the next page of moving older rows. Nobody has to send it.")]
    CarryOn,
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
    #[tool_query(description = "One quickchat by its number: who opened it and when, its agent, and its title once it has one. Answered to those two; null to anyone else, as for a number no quickchat has. What was said in it is a conversation: conversations Roots, at kind quickchat with the number as id.", example = crate::examples::quickchat)]
    Quickchat { quickchat: QuickchatId },
    #[ask(Reply::Quickchats(PageResponse<QuickchatRow>))]
    #[tool_query(description = "The quickchats an account opened or is the agent of, newest first, each with its title: how to find one again. One asked aside (ask_aside) is on its agent's list alone. Answered to that account; an empty page to anyone else.", example = crate::examples::mine)]
    Mine {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Titles(Vec<(QuickchatId, Option<String>)>))]
    #[tool_query(description = "The titles of several quickchats at once, in the order asked: null for one that has none yet. One that does not exist, or that you neither opened nor are the agent of, is left out.", example = crate::examples::titles)]
    Titles { quickchats: Vec<QuickchatId> },
    #[ask(Reply::Discussable(Option<resource_trait::before::Access>))]
    #[tool_query(description = "For conversations: who reads and who posts in a quickchat, its opener and its agent alone. Null where there is no such quickchat, and to an asker that is neither of them.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post in a quickchat, true for its opener and its agent.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    },
    #[ask(Reply::Label(Option<resource_trait::Label>))]
    #[tool_query(description = "For conversations: a quickchat's title, New quickchat until it has one, and its link path, [n]. Null to an asker that is neither of its two.", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Hearing(Option<resource_trait::Hearing>))]
    #[tool_query(description = "For conversations: who hears a quickchat by default, its agent at level all, so what the person who opened it writes there gives the agent the turn without a tag. Null where there is no such quickchat, and to an asker that is neither of its two.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String },
    #[ask(Reply::Listed(Vec<QuickchatRow>))]
    #[tool_query(description = "Which of several quickchats are on an account's list (mine), each as its row, in the order asked: what turns the hits of a search of the words into quickchats with a title and an agent. One the account asked aside is left out. Answered to that account; nothing to anyone else.", example = crate::examples::listed)]
    Listed {
        account: AccountNumber,
        quickchats: Vec<QuickchatId>,
    },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "What each quickchat a link names (its path, [n]) is called, a page at a time: its title, New quickchat until it has one; null for a path that names no quickchat, and to an asker that is neither of its two. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::LinkThings(::store::things::Things))]
    #[tool_query(description = "The quickchat each link leads into, as a line of a list keeps it for whoever asks, a page at a time: the quickchat and a message in it answer that quickchat by its title, New quickchat until it has one. One the asker neither opened nor is the agent of leaves lists and is not named. Null for a number no quickchat has; a link that names no quickchat leads to no one thing.", example = crate::examples::link_things)]
    LinkThings(::store::things::LinkThings),
    #[ask(Reply::LinksListed(::store::things::Listed))]
    #[tool_query(description = "The quickchats whoever asks opened or is the agent of, newest first, a page at a time, without those they asked aside. Nothing for an asker with no account. Mine answers their rows.", example = crate::examples::links_listed)]
    LinksListed(::store::things::LinksListed),
    #[ask(Reply::Going(Option<QuickchatRow>))]
    #[tool_query(description = "The quickchat an account has going with an agent, where say goes; null where none is. Answered to that account; null to anyone else.", example = crate::examples::going)]
    Going {
        account: AccountNumber,
        agent: AccountNumber,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Quickchat(Option<QuickchatRow>),
    Quickchats(PageResponse<QuickchatRow>),
    Titles(Vec<(QuickchatId, Option<String>)>),
    Discussable(Option<resource_trait::before::Access>),
    MayPost(bool),
    Label(Option<resource_trait::Label>),
    Hearing(Option<resource_trait::Hearing>),
    Listed(Vec<QuickchatRow>),
    LinkPreviews(::store::labels::Labels),
    LinkThings(::store::things::Things),
    LinksListed(::store::things::Listed),
    Going(Option<QuickchatRow>),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Open", "Retitle", "Ask", "Register", "AskAside", "Say", "GoOn", "Renew", "CarryOn"
        ]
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
            "Hearing",
            "Listed",
            "LinkPreviews",
            "LinkThings",
            "LinksListed",
            "Going"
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
            "Hearing",
            "Listed",
            "LinkPreviews",
            "LinkThings",
            "LinksListed",
            "Going"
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
