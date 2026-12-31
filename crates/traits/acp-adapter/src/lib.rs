//! The `acp-adapter` trait: what one coding agent does its own way where the Agent Client Protocol leaves
//! it open, and how a person gets it running on their computer. An agent's settings name its adapter, and
//! whoever speaks the protocol with the agent goes by that one's word. An adapter does nothing, keeps
//! nothing and reads nothing of the network: it answers from the question alone, on the computer the agent
//! runs on or on chain.
mod about;
mod named;
pub mod node;
mod set_up;
mod whole;

/// Written by each adapter, as a field of [`Opening`] or [`About`] that came later.
pub use abi::open::{Later, Open};
pub use about::{About, SHORTEST_LINE, Tried, files_in_a_line};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
/// Written into each adapter by [`program!`], so that whoever writes one links this crate alone.
pub use harness_provider_trait;
pub use harness_provider_trait::{Lasts, Limit, Reads};
pub use model_wire::time::unix_ms;
pub use named::Named;
use program::within::{Nothing, Sealed, ask_of};
use program::{Error, ProgramId, QueryCtx, unexpected_reply};
pub use serde_json::{Value, json};
pub use set_up::{Fetch, Line, SetUp, System, alone, at_home};

program::within!("acp-adapter", of_an_address);

/// The role of the program that speaks the Agent Client Protocol on a network, and so takes the turns of
/// every agent an adapter knows.
pub const SPOKEN_BY: &str = acp_trait::NAME;

/// Nothing: an adapter is asked, never told.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

/// A value of the Agent Client Protocol as its JSON, whole and as the agent wrote it.
pub type Json = Vec<u8>;

/// An agent that has just been started, and what it is to be told of its place.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hello {
    /// Its answer to `initialize`.
    pub initialized: Json,
    /// The words for its system prompt.
    pub system: String,
}

/// How a session of an agent begins.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opening {
    /// The mode in which it asks before a step, by its id. It is chosen where the session offers it and
    /// stands in another.
    pub asks_first: Option<String>,
    /// The `_meta` a session is begun with: the system words, where the agent takes them there and has
    /// no `systemPrompt` of the protocol's.
    pub meta: Option<Json>,
    /// It takes a further `session/prompt` while it works as more to hear in the turn that goes on, and the
    /// turn ends as the last of them is answered. One that offers `_session/steering` is told by that.
    pub takes_prompts_meanwhile: Later<bool>,
    /// The words it is asked with how much of its person's plan is left, which it answers by itself, without
    /// its model. What it answers is read by `Left`. None: it can't be asked, or has the protocol's `quota`,
    /// which goes before this.
    pub asks_left: Later<Option<String>>,
    /// The `usage` of its answer to a prompt sums every prompt since its command opened the session, where
    /// others tell of that prompt alone. The protocol leaves it open.
    pub sums_usage: Later<bool>,
}

/// A step an agent tells of, or asks a person about.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Step {
    /// The name the agent was given the network's tools under.
    pub server: String,
    /// The `tool_call`, its update, or the `toolCall` of a question, as it came.
    pub step: Json,
}

/// The call of one of the network's tools that a step is, and nothing beside it. A step answered so is
/// never asked about, since the network itself decides what that call may do.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Called {
    pub tool: String,
    /// The arguments it is called with, an object. None: the step showed no input at all.
    pub arguments: Option<Json>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    About = 0,
    /// How a person gets the agent running in a folder of theirs, given by its whole path. The network's
    /// tools stand for it under the name `server`.
    SetUp {
        folder: String,
        server: String,
    } = 1,
    /// Whether this is the agent the adapter knows, and how its session begins.
    Opens(Hello) = 2,
    /// Which of the network's tools a step calls.
    Calls(Step) = 3,
    /// What the agent's answer to `Opening::asks_left` says, given word for word.
    Left(String) = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    About(Open<About>) = 0,
    SetUp(Open<SetUp>) = 1,
    /// None: another agent.
    Opens(Option<Open<Opening>>) = 2,
    /// None: a step of the agent's own.
    Calls(Option<Called>) = 3,
    /// None: the adapter can't read it.
    Left(Option<Vec<Open<Limit>>>) = 4,
}

/// One coding agent's ways. A program that implements it answers the trait through [`answer`].
pub trait Adapter {
    fn about() -> About;

    /// `folder` is a whole path of plain letters. What the agent is made of goes under its `bin`, and
    /// what it writes under its `home`.
    fn set_up(folder: &str, server: &str) -> Result<SetUp, Error>;

    /// `initialized` is what an agent answered to `initialize`. None unless it can be no other agent.
    fn opens(initialized: &Value, system: &str) -> Option<Opening>;

    /// Which tool of `server` a step calls. None wherever the step says more than that call, or anything
    /// the adapter can't read: it is the agent's own then, and the person is asked about it. A title counts
    /// only where the agent writes it and not its model.
    fn calls(step: &Value, server: &str) -> Option<Called>;

    /// The limits of its person's plan, out of what the agent answered to `Opening::asks_left`. None wherever
    /// they can't be read: nobody is shown a guess.
    fn left(_answer: &str) -> Option<Vec<Limit>> {
        None
    }
}

pub fn take<T: Adapter>(_ctx: &program::Ctx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<T: Adapter>(_ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::About => Reply::About(Open::of(&T::about())),
        Query::SetUp { folder, server } => {
            Reply::SetUp(Open::of(&T::set_up(set_up::plain(&folder)?, &server)?))
        }
        Query::Opens(hello) => Reply::Opens(
            T::opens(&read(&hello.initialized)?, &hello.system).map(|opening| Open::of(&opening)),
        ),
        Query::Calls(step) => Reply::Calls(T::calls(&read(&step.step)?, &step.server)),
        Query::Left(answer) => {
            let limits = T::left(&answer);
            Reply::Left(limits.map(|limits| limits.iter().map(Open::of).collect()))
        }
    })
}

/// The program that speaks the protocol with the agents adapters know.
pub fn acp(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(SPOKEN_BY)?.clone())
}

/// The bytes that ask an adapter, for whoever runs its code beside itself (`QUERY_HERE`).
pub fn asked(query: &Query) -> Vec<u8> {
    Sealed::of::<Op>(query).bytes()
}

pub fn about(ctx: &QueryCtx, adapter: ProgramId) -> Result<Option<About>, Error> {
    match ask_of::<Op>(ctx, adapter, &Query::About)? {
        Reply::About(about) => Ok(about.read()),
        other => Err(unexpected_reply(NAME, "About", &other)),
    }
}

/// None: what it answered is of a later kind than this trait knows.
pub fn set_up(
    ctx: &QueryCtx,
    adapter: ProgramId,
    folder: String,
    server: String,
) -> Result<Option<SetUp>, Error> {
    match ask_of::<Op>(ctx, adapter, &Query::SetUp { folder, server })? {
        Reply::SetUp(set_up) => Ok(set_up.read()),
        other => Err(unexpected_reply(NAME, "SetUp", &other)),
    }
}

/// The object `value` as the arguments of a call.
pub fn arguments(value: &Value) -> Option<Json> {
    value
        .is_object()
        .then(|| serde_json::to_vec(value).expect("a JSON value is written"))
}

fn read(json: &[u8]) -> Result<Value, Error> {
    serde_json::from_slice(json)
        .map_err(|error| program::invalid(format!("the agent's words are no JSON: {error}")))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
