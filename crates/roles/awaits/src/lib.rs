//! What every program asks of whichever program fills the role `awaits`: the answer to a call that waits,
//! and the end of a call brought to whoever asked for it, however long after its first answer it comes.
mod ends;
pub mod examples;
mod several;

use ::program::{Interface, ProgramId};
pub use abi::kernel::awaits::{Answer, Ticket};
pub use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use ends::{Ending, Ends, Unhindered, waiting};
pub use several::{Left, Several};

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// The answer to one call that waits.
    #[tool_op(ends = at_once, description = "Only the program a ticket's call went to sends it, through the kernel: the answer, with the bytes it returns or a refusal. The ticket closes and the caller's frame goes on with it. Where the caller has finished it changes nothing. Sent while the call is still being made, before its caller waits, it fails that frame: return the answer instead.", example = crate::examples::resolve)]
    Resolve { ticket: Ticket, answer: Answer } = 1,
    /// A program is gone, and with it every answer it owes.
    #[tool_op(ends = at_once, description = "Nobody has to send it: programs does as a program is taken away. Every call that program still owes is refused, a page at a time, and each caller hears that it stopped. Refused for a program that runs. Any account.", example = crate::examples::stopped)]
    Stopped { program: ProgramId } = 4,
    /// Has the sender brought the end of a call.
    #[tool_op(ends = at_once, description = "Only a program sends it: bring me the end of this call. Sent just before the call, in the run that makes it, or by any program that learns of a call still open. The end goes to an op of the sender's own, whose start it gives here and whose last field awaits adds (a CallBrought: the call and what came), or to work the sender owes an end of itself, which then ends the same way. A call whose first answer is its end brings nothing, since the caller has it, unless the caller's run was gone by then.", example = crate::examples::hold)]
    Hold { call: AwaitedCall, to: BringTo } = 5,
    /// The answer of this call is not its end.
    #[tool_op(ends = at_once, description = "Only the program that was called sends it, in the run that answers: this answer is not the end. The work goes on under a name of that program's own, which end names; several calls may wait on one piece of work. about is the work's duck:// address without the network, for whoever shows it. A call nobody asked the end of is let be.", example = crate::examples::later)]
    Later {
        ticket: Ticket,
        work: Vec<u8>,
        about: Option<String>,
    } = 6,
    /// The work named so is over, and how it went.
    #[tool_op(ends = at_once, description = "Only the program that said later sends it: the work it named is over, and how it went, in one sentence any reader can show. Every call that waits on it is brought this a block later, each in a run of its own. Work nobody waits on is let be.", example = crate::examples::end)]
    End { work: Vec<u8>, outcome: WorkEnd } = 7,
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
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What waits on a call, or on work that a call went on as.
    #[ask(Reply::Waiting(Option<Open<OpenCall>>))]
    #[tool_query(description = "One call that is not over: who called, the program that owes the answer (target), the height it was made at, parked, whether its caller's run waits on the first answer, and in later, once the called program said that this answer is not the end, the work it goes on as and its address. on is one of: call, by the ticket; work, by the program that does it and the name that program gave it, which answers the call that has waited for its end the longest, for a program that tells its caller another way as well. Null for a call that is over, that was never made, or that was answered while nobody asked for its end.", example = crate::examples::waiting)]
    Waiting { on: Awaited } = 6,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Waiting(Option<Open<OpenCall>>) = 6,
}

/// What somebody waits for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Awaited {
    /// The answer of a call, or its end.
    Call(Ticket),
    /// The end of work, by the name the program that does it gave it.
    Work { target: ProgramId, work: Vec<u8> },
}

/// A call that is not over: its answer is waited for, or its end is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OpenCall {
    pub ticket: Ticket,
    pub caller: ProgramId,
    pub target: ProgramId,
    pub opened: u64,
    /// Whether its caller's run waits on the first answer.
    pub parked: bool,
    /// What it goes on as, once the called program said that its answer is not the end.
    pub later: Option<GoesOnAs>,
}

/// The work a call goes on as, and its address.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct GoesOnAs {
    pub work: Vec<u8>,
    pub about: Option<String>,
}

/// A call: the program called, and the number the kernel gave the call before it ran.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AwaitedCall {
    pub program: ProgramId,
    pub ticket: Ticket,
}

/// Where the end of a held call goes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum BringTo {
    /// The start of an op of the holder's own, whose last field is a [`CallBrought`].
    Me(Vec<u8>),
    /// Work the holder owes an end itself, by the name it gave it: this end is that work's too.
    Work(Vec<u8>),
}

/// How a piece of work ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum WorkWent {
    /// It was done.
    Done,
    /// It could not be done.
    Failed,
    /// It was taken back, by someone who may.
    Withdrawn,
}

/// The end of a piece of work, in words any reader can show without knowing the program.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WorkEnd {
    pub went: WorkWent,
    pub said: String,
    pub link: Option<String>,
    /// What the op the work ran for its caller answered, as that op's own program wrote it.
    pub data: Option<Vec<u8>>,
}

impl WorkEnd {
    fn of(went: WorkWent, said: impl Into<String>) -> WorkEnd {
        WorkEnd {
            went,
            said: said.into(),
            link: None,
            data: None,
        }
    }

    pub fn done(said: impl Into<String>) -> WorkEnd {
        WorkEnd::of(WorkWent::Done, said)
    }

    pub fn failed(said: impl Into<String>) -> WorkEnd {
        WorkEnd::of(WorkWent::Failed, said)
    }

    pub fn withdrawn(said: impl Into<String>) -> WorkEnd {
        WorkEnd::of(WorkWent::Withdrawn, said)
    }

    pub fn at(self, link: impl Into<Option<String>>) -> WorkEnd {
        WorkEnd {
            link: link.into(),
            ..self
        }
    }

    pub fn with(self, data: Vec<u8>) -> WorkEnd {
        WorkEnd {
            data: Some(data),
            ..self
        }
    }

    pub fn of_answer(program: &str, answer: Answer) -> WorkEnd {
        match answer {
            Ok(output) => WorkEnd::done(format!("{program} did it")).with(output),
            Err(refusal) => WorkEnd::failed(refusal.sentence),
        }
    }
}

/// What a holder is brought: the last field of the op its `BringTo::Me` begins.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CallBrought {
    pub call: AwaitedCall,
    pub came: CallCame,
}

/// What has come of a held call.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CallCame {
    /// The first answer, which came once the run that called was gone.
    Answer(Answer),
    /// Its end.
    End(WorkEnd),
}

impl CallBrought {
    pub fn to_op<O: BorshSerialize>(op: impl FnOnce(CallBrought) -> O) -> BringTo {
        let blank = CallBrought {
            call: AwaitedCall {
                program: ProgramId::new(),
                ticket: 0,
            },
            came: CallCame::Answer(Ok(Vec::new())),
        };
        let unsaid = abi::encode(&blank).len();
        let mut start = abi::encode(&op(blank));
        start.truncate(start.len() - unsaid);
        BringTo::Me(start)
    }
}

/// Answering a deferred call: the ticket's answer, sent to the awaits role.
pub trait Resolve {
    fn resolve(
        &self,
        ticket: Ticket,
        answer: Result<Vec<u8>, program::Error>,
    ) -> Result<program::MessageId, program::Error>;
}

impl Resolve for program::ExecCtx {
    fn resolve(
        &self,
        ticket: Ticket,
        answer: Result<Vec<u8>, program::Error>,
    ) -> Result<program::MessageId, program::Error> {
        let answer = answer.map_err(program::kernel::refusal_from);
        let awaits = self.env().role(abi::role::AWAITS)?.clone();
        Ok(self.emit(
            awaits,
            &Op::Resolve { ticket, answer },
            program::Reply::None,
        ))
    }
}

/// The awaits role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::AWAITS);
    const BY_ROLE: bool = true;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
}

#[cfg(test)]
mod tests {
    use super::{AwaitedCall, BringTo, CallBrought, CallCame, Op, WorkEnd};

    #[test]
    fn what_a_holder_is_brought_ends_the_op_it_named() {
        let named = CallBrought::to_op(|brought| (7u8, "a thread".to_owned(), brought));
        let BringTo::Me(mut start) = named else {
            panic!("an op is named by its start");
        };
        let brought = CallBrought {
            call: AwaitedCall {
                program: "forge".into(),
                ticket: 81,
            },
            came: CallCame::End(WorkEnd::done("merged").at("duck://x".to_owned())),
        };
        start.extend(abi::encode(&brought));
        assert_eq!(
            abi::decode::<(u8, String, CallBrought)>(&start).unwrap(),
            (7, "a thread".to_owned(), brought)
        );
    }

    #[test]
    fn the_kernels_own_asks_decode_as_no_op_of_the_roles() {
        let park = abi::kernel::awaits::Ask::Park {
            frame: 1,
            program: "p".into(),
            calls: Vec::new(),
        };
        let close = abi::kernel::awaits::Ask::Close { frame: 1 };
        for ask in [park, close] {
            assert!(abi::decode::<Op>(&abi::encode(&ask)).is_err(), "{ask:?}");
        }
    }
}
