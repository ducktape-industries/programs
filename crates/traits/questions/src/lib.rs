//! The `questions` trait: a question put to an agent stands in a conversation of the two, whoever keeps
//! such conversations. A screen asks beside what it shows, and is told where the answer comes.
pub use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use messaging_trait::Block;
use program::{Error, ExecCtx, QueryCtx};
pub use resource_trait::Resource;
use serde::{Deserialize, Serialize};

program::within!("questions");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// The conversation a question stands in.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct Opened {
    /// What is said in it is `messaging`'s.
    pub at: Resource,
    /// The rest of the link that opens it on the screen of the program that keeps it.
    pub path: Vec<String>,
}

impl Opened {
    pub fn link(&self, chain: &str) -> Option<String> {
        let path: Vec<&str> = self.path.iter().map(String::as_str).collect();
        ducklink::mint(chain, &self.at.program, &path)
    }
}

/// Which conversation with the agent a question goes to.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Talk {
    /// One of its own, for a question that carries what it is about.
    Own = 0,
    /// One of its own that stays off the list of those the sender opened, since their screen shows the
    /// answer itself.
    Aside = 1,
    /// The one the sender has going with that agent, which knows what was said there before; opened
    /// where none is going.
    Going = 2,
}

/// What an op answers, by whoever sent it ([`opened`]).
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Asks an agent, in the sender's own name. The message id is one no message has, so a question sent
    /// twice is asked once and refused the second time.
    Ask {
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<Block>,
        talk: Talk,
    } = 0,
    /// The conversation the sender has going with an agent, with nothing said in it; opened where none is
    /// going.
    Open { agent: AccountNumber } = 1,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The conversation a question stands in, by its message id; none where none was asked under it.
    #[ask(Reply::Put(Option<Opened>))]
    Put { message_id: String } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Put(Option<Opened>) = 0,
}

pub trait Questions {
    fn ask(
        ctx: &ExecCtx,
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<Block>,
        talk: Talk,
    ) -> Result<Opened, Error>;

    fn open(ctx: &ExecCtx, agent: AccountNumber) -> Result<Opened, Error>;

    fn put(ctx: &QueryCtx, message_id: String) -> Result<Option<Opened>, Error>;
}

pub fn take<Q: Questions>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    let opened = match op {
        Op::Ask {
            agent,
            message_id,
            blocks,
            talk,
        } => Q::ask(ctx, agent, message_id, blocks, talk)?,
        Op::Open { agent } => Q::open(ctx, agent)?,
    };
    ctx.set_return_data(abi::encode(&opened));
    Ok(())
}

pub fn answer<Q: Questions>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    let Query::Put { message_id } = query;
    Q::put(ctx, message_id).map(Reply::Put)
}

/// What an op answered.
pub fn opened(output: &[u8]) -> Option<Opened> {
    abi::decode(output).ok()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
