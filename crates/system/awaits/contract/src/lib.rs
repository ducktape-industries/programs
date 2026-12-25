//! The awaits program's interface: the tickets parked frames wait on, how they are answered, and how
//! the end of a call reaches whoever asked for it, however long after its first answer it comes.
mod ends;
mod several;
pub mod tools;

pub use abi::kernel::awaits::{Answer, Call, FrameId, Ticket, TicketRow, cancelled};
use abi::{ProgramId, Refusal};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use ends::{Ending, Ends, Unhindered};
pub use several::{Left, Several};

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Ticket(Option<TicketRow>))]
    Ticket { ticket: crate::Ticket },
    #[ask(Reply::Tickets(Vec<TicketRow>))]
    Owed {
        target: ProgramId,
        after: Option<crate::Ticket>,
        limit: u32,
    },
    #[ask(Reply::Held(Option<HeldCall>))]
    Held { ticket: crate::Ticket },
    #[ask(Reply::HeldList(Vec<HeldCall>))]
    HeldFrom {
        target: ProgramId,
        after: Option<crate::Ticket>,
        limit: u32,
    },
    #[ask(Reply::Holders(Vec<Holder>))]
    Holders {
        ticket: crate::Ticket,
        after: Option<u32>,
        limit: u32,
    },
    #[ask(Reply::Waited(bool))]
    Waited { target: ProgramId, work: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Ticket(Option<TicketRow>),
    Tickets(Vec<TicketRow>),
    Held(Option<HeldCall>),
    HeldList(Vec<HeldCall>),
    Holders(Vec<Holder>),
    Waited(bool),
}

pub const PROGRAM: &str = "awaits";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Resolve {
        ticket: Ticket,
        answer: Answer,
    } = 1,
    Migrate {
        height: u64,
        first: Option<Ticket>,
        last: Option<Ticket>,
    } = 3,
    Stopped {
        program: ProgramId,
    } = 4,
    Hold {
        call: AwaitedCall,
        to: BringTo,
    } = 5,
    Later {
        ticket: Ticket,
        work: Vec<u8>,
        about: Option<String>,
    } = 6,
    End {
        work: Vec<u8>,
        outcome: WorkEnd,
    } = 7,
    Bring {
        end: EndId,
        after: Option<(Ticket, u32)>,
    } = 8,
}

/// What came of a call, on its way to whoever asked for it.
pub type EndId = u64;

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

/// A call whose end somebody asked for, from the block it was made in until its end is brought.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HeldCall {
    pub ticket: Ticket,
    pub caller: ProgramId,
    pub target: ProgramId,
    pub opened: u64,
    pub parked: bool,
    pub later: Option<EndsLater>,
}

/// What a program said of a call whose first answer is not its end.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EndsLater {
    pub end: EndId,
    pub work: Vec<u8>,
    pub about: Option<String>,
}

/// One program that asked for a call's end; `refused` is why it did not take what it was brought.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Holder {
    pub number: u32,
    pub by: ProgramId,
    pub to: BringTo,
    pub refused: Option<Refusal>,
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
    fn the_kernels_own_asks_decode_as_no_op_of_awaitss() {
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

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-", "Resolve", "-", "Migrate", "Stopped", "Hold", "Later", "End", "Bring"
        ]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::AWAITS);
}
