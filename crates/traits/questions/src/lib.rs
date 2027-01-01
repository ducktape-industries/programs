//! The `questions` trait: a question put to an agent stands in a conversation of the two, whoever keeps
//! such conversations. A screen asks beside what it shows, and is told where the answer comes.
pub use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use messaging_trait::Block;
use program::within::Nothing;
use program::{Error, ExecCtx, QueryCtx, code, invalid};
pub use resource_trait::Resource;
use serde::{Deserialize, Serialize};

program::within!("questions");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// The conversation a question stands in: `messaging` keeps what is said there, and finds it again by the
/// question's message id.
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
    /// Its id alone is the rest of the link that opens it on the screen of the program that keeps it.
    pub at: Resource,
}

impl Opened {
    pub fn link(&self, chain: &str) -> Option<String> {
        ducklink::mint(chain, &self.at.program, &[&self.at.id])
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

/// What `Ask` answers, by whoever sent it ([`opened`]).
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Asks an agent, in the sender's own name. The message id is one no message has, so a question sent
    /// twice is asked once and refused the second time. With no blocks nothing is said, and the conversation
    /// is opened for what the sender writes there next.
    Ask {
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<Block>,
        talk: Talk,
    } = 0,
    /// Names a conversation that is encrypted, as either of its two: `words` are encrypted parts of text under
    /// the key the conversation has now, each by a name that begins with the sender's number. Refused as
    /// `unsupported` by a program that keeps no encrypted names.
    Name { at: Resource, words: String } = 1,
}

pub type Query = Nothing;
pub type Reply = Nothing;

pub trait Questions {
    fn ask(
        ctx: &ExecCtx,
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<Block>,
        talk: Talk,
    ) -> Result<Opened, Error>;

    fn name(_: &ExecCtx, _: Resource, _: String) -> Result<(), Error> {
        let why = "this program keeps no encrypted names";
        Err(Error::new(code::UNSUPPORTED, why))
    }
}

pub fn take<Q: Questions>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Ask {
            agent,
            message_id,
            blocks,
            talk,
        } => {
            if (talk == Talk::Aside) & blocks.is_empty() {
                return Err(invalid("a question asked aside says something"));
            }
            let opened = Q::ask(ctx, agent, message_id, blocks, talk)?;
            ctx.set_return_data(abi::encode(&opened));
            Ok(())
        }
        Op::Name { at, words } => Q::name(ctx, at, words),
    }
}

pub fn answer<Q: Questions>(_: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {}
}

/// What `Ask` answered.
pub fn opened(output: &[u8]) -> Option<Opened> {
    abi::decode(output).ok()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
