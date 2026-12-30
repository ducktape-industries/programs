//! The `workspace` trait: a tool used on a real computer for an agent, as a command that is run there
//! or a file that is read. Whoever asks names the tool and hands its arguments on as the agent wrote
//! them: which tools there are, what each takes and what it answers is the answering program's alone.
mod answered;
mod carried;

use std::future::Future;

pub use answered::{Answered, PICTURE, Picture, SCREENSHOT, Screenshot, is_picture, is_screenshot};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use carried::{AsAgent, Carried, CarriedAnswer, CarriedQuery, CarriedRequest};
use pending_trait::Delivery;
use program::awaiting::Root;
use program::within::{ask, filled_by};
use program::{AccountNumber, Ctx, Error, ProgramId, QueryCtx, unexpected_reply};
use serde_json::Value;

program::within!("workspace");

/// One use of a tool, for the account that sends it. Its `delivery` says how it is answered, by an
/// `Answered` where that is whole, and is its name in the `pending` trait, which ends it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Call {
    pub tool: String,
    /// The tool's arguments, an object as JSON.
    pub input: Vec<u8>,
    /// The labels a computer has to carry; none is any computer.
    pub labels: Vec<String>,
    /// The one computer that is to be used, by its key.
    pub node: Option<Vec<u8>>,
    pub delivery: Delivery,
    /// How a command acts as the account while it runs; one asked without it acts as nobody.
    pub as_agent: Option<AsAgent>,
    /// The most pixels a side of a picture may have for whoever asked to look at all of it. A tool
    /// that takes a picture makes it no larger, unless the arguments say how large.
    pub longest: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Call(Call) = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The tools there are.
    Tools = 0,
    /// What a call of a tool with these arguments does. Refused as the call would be, where there is
    /// no such tool or it does not take them.
    Does { tool: String, input: Vec<u8> } = 1,
    /// The command that runs as the open call `call`; none where that is over or runs none.
    Command { call: u64 } = 2,
    /// `op`, one of the program's own that an agent wrote, as it is to be sent for a command in it to
    /// act as the agent by `as_agent` alone, whatever it named itself. None where it calls no tool.
    Acting { op: Vec<u8>, as_agent: AsAgent } = 3,
    /// What `output`, the answer to `op`, says to whoever reads it, as JSON. `op` is an op of this
    /// trait or of the program's own, of which the first bytes may be all that was kept. None where
    /// it calls no tool.
    Said { op: Vec<u8>, output: Vec<u8> } = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Tools(Vec<Tool>) = 0,
    Does(Does) = 1,
    Command(Option<Command>) = 2,
    Acting(Option<Vec<u8>>) = 3,
    Said(Option<String>) = 4,
}

/// A tool, and in a few words what an agent that uses it is doing, as "running a command".
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tool {
    pub name: String,
    pub doing: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Does {
    /// The call in a line, for whoever has many of them before them.
    pub about: String,
    /// It goes on for as long as it likes, so its end is heard as a stream's.
    pub goes_on: bool,
    /// It answers a [`Screenshot`], shown to a model and read by nobody else, so its answer is neither
    /// kept nor followed as it comes.
    pub sealed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Command {
    pub agent: AccountNumber,
    /// The computer it runs on, by its key.
    pub node: Vec<u8>,
    /// The program that asked for the call.
    pub asked_by: ProgramId,
}

pub trait Workspace {
    /// A call goes on past its block, so it takes the run's `Ctx`.
    fn call(ctx: &Ctx, call: Call) -> impl Future<Output = Result<(), Error>> + 'static;

    fn tools(ctx: &QueryCtx) -> Result<Vec<Tool>, Error>;

    fn does(ctx: &QueryCtx, tool: String, input: Vec<u8>) -> Result<Does, Error>;

    fn command(ctx: &QueryCtx, call: u64) -> Result<Option<Command>, Error>;

    /// Left as it is by a program none of whose own ops calls a tool.
    fn acting(_: &QueryCtx, _op: Vec<u8>, _by: AsAgent) -> Result<Option<Vec<u8>>, Error> {
        Ok(None)
    }

    fn said(ctx: &QueryCtx, op: Vec<u8>, output: Vec<u8>) -> Result<Option<String>, Error>;
}

pub fn take<T: Workspace>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::Call(call) => Box::pin(T::call(ctx, call)),
    }
}

pub fn answer<T: Workspace>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Tools => T::tools(ctx).map(Reply::Tools),
        Query::Does { tool, input } => T::does(ctx, tool, input).map(Reply::Does),
        Query::Command { call } => T::command(ctx, call).map(Reply::Command),
        Query::Acting { op, as_agent } => T::acting(ctx, op, as_agent).map(Reply::Acting),
        Query::Said { op, output } => T::said(ctx, op, output).map(Reply::Said),
    }
}

pub fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

fn unread(ctx: &QueryCtx, asked: &str, reply: &Reply) -> Error {
    unexpected_reply(&seated(ctx).unwrap_or_default(), asked, reply)
}

pub fn tools(ctx: &QueryCtx) -> Result<Vec<Tool>, Error> {
    match ask::<Op>(ctx, &Query::Tools)? {
        Reply::Tools(tools) => Ok(tools),
        other => Err(unread(ctx, "Tools", &other)),
    }
}

pub fn does(ctx: &QueryCtx, tool: String, input: Vec<u8>) -> Result<Does, Error> {
    match ask::<Op>(ctx, &Query::Does { tool, input })? {
        Reply::Does(does) => Ok(does),
        other => Err(unread(ctx, "Does", &other)),
    }
}

pub fn command(ctx: &QueryCtx, call: u64) -> Result<Option<Command>, Error> {
    match ask::<Op>(ctx, &Query::Command { call })? {
        Reply::Command(command) => Ok(command),
        other => Err(unread(ctx, "Command", &other)),
    }
}

/// `op`, that an agent wrote to the program that is asked by this trait, as [`Query::Acting`] says it
/// is to be sent.
pub fn acting(ctx: &QueryCtx, op: &[u8], as_agent: AsAgent) -> Result<Option<Vec<u8>>, Error> {
    let op = op.to_vec();
    match ask::<Op>(ctx, &Query::Acting { op, as_agent })? {
        Reply::Acting(op) => Ok(op),
        other => Err(unread(ctx, "Acting", &other)),
    }
}

/// None where `program` is another than the one that is asked by this trait, or has no words for it:
/// what the op did stands all the same, and its asker tells it by the op's own schema.
pub fn said(ctx: &QueryCtx, program: &str, op: &[u8], output: &[u8]) -> Option<Value> {
    if !is_seated(ctx, program).ok()? {
        return None;
    }
    let (op, output) = (op.to_vec(), output.to_vec());
    let Reply::Said(said) = ask::<Op>(ctx, &Query::Said { op, output }).ok()? else {
        return None;
    };
    serde_json::from_str(&said?).ok()
}

/// Whether `program` is the one that is asked by this trait.
pub fn is_seated(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    match seated(ctx) {
        Some(seated) => ctx.same_program(program, &seated),
        None => Ok(false),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
