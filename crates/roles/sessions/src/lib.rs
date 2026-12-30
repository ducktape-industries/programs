//! What an app asks of whatever program fills the role `sessions`, for a person who joins a room of a
//! program's own that runs off chain: which computer leads it, and why none does.
pub use abi::session::{Failure, Row, Session};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::Nothing;

pub const ROLE: &str = "sessions";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// How a session stands, or none where it was never declared.
    #[ask(Reply::Session(Option<Row>))]
    Session(crate::Session) = 0,
    /// Why the last node to lead a session could not run the code its program runs now, while no
    /// node leads it.
    #[ask(Reply::Failure(Option<Failure>))]
    Failure(crate::Session) = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Session(Option<Row>) = 0,
    Failure(Option<Failure>) = 4,
}

pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Nothing;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const BY_ROLE: bool = true;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
}
