//! The awaits program's interface: what the awaits role is asked (`awaits_role`), at the role's tags, and
//! beside it what it books for itself and what lists its open calls and who asked for their ends.
pub mod tools;

pub use abi::kernel::awaits::{Call, FrameId, TicketRow, cancelled};
use abi::{ProgramId, Refusal};
pub use awaits_role::{
    Answer, Awaited, AwaitedCall, BringTo, CallBrought, CallCame, Ending, Ends, GoesOnAs, Left,
    Open, OpenCall, Resolve, Several, Ticket, Unhindered, WorkEnd, WorkWent, waiting,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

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
    #[ask(Reply::Waiting(Option<Open<OpenCall>>))]
    Waiting { on: Awaited },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Ticket(Option<TicketRow>),
    Tickets(Vec<TicketRow>),
    Held(Option<HeldCall>),
    HeldList(Vec<HeldCall>),
    Holders(Vec<Holder>),
    Waited(bool),
    Waiting(Option<Open<OpenCall>>),
}

/// What came of a call, on its way to whoever asked for it.
pub type EndId = u64;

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

pub const PROGRAM: &str = "awaits";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Resolve {
        ticket: Ticket,
        answer: Answer,
    } = 1,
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

/// One program that asked for a call's end; `refused` is why it did not take what it was brought.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Holder {
    pub number: u32,
    pub by: ProgramId,
    pub to: BringTo,
    pub refused: Option<Refusal>,
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-", "Resolve", "-", "-", "Stopped", "Hold", "Later", "End", "Bring"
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
