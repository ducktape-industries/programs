//! What a person's own devices ask of whatever program fills the role `notifications`, beside what any
//! program asks there by the trait of that name: how far they showed and read what the account was
//! told, one notice finished, and what stands for the account at a glance.
use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use notifications_trait::{Notice, SealedRead, Strength, Told};
pub use notifier_trait::{
    Actor, Change, DEEPEST, Filed, Kind, MOST, Object, Panel, PanelAbout, PanelAt, PanelClear,
    PanelColor, PanelDrawn, PanelFrame, PanelGraph, PanelGroup, PanelInk, PanelMark, PanelPiece,
    PanelPress, PanelRoom, PanelRow, PanelStyle, PanelTime, PanelTone, PanelTongue, PanelWay,
    PanelsFor, Picture, Reason, Said, Sealed, Source, Words,
};
pub use program::{Cause, ProgramId};
pub use store::PageRequest;

pub const ROLE: &str = "notifications";
/// The role whose program carries each notice to its recipient's devices.
pub const CARRIER: &str = "push";

/// Each is the sending account's own device's to send, as that account.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// The device showed the account's notices through this change, which only moves forward.
    Received { through: u64 } = 8,
    /// How far the account has read some places, for its other devices: at most as many rows as a page
    /// that names no limit holds. Refused as stale where a row under one of the names was kept after
    /// number `after`, the newest the device had taken in.
    Read { after: u64, reads: Vec<SealedRead> } = 10,
}

/// What an account was told is answered to that account, and to the program at the role [`CARRIER`],
/// which brings it to the account's devices.
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The number of the newest change, 0 before the first.
    #[ask(Reply::Head(u64))]
    Head = 11,
    /// Through which change a device of the account's showed its notices.
    #[ask(Reply::Received(Option<u64>))]
    Received { account: AccountNumber } = 12,
    /// One notice finished, by the number of its change, for the account it was told: with no words
    /// once nothing is left to say of it.
    #[ask(Reply::Told(Option<Open<Told>>))]
    Told { seq: u64 } = 16,
    /// What stands for an account at a glance, of each program that has something to show.
    #[ask(Reply::Panels(Vec<(ProgramId, Open<Panel>)>))]
    Panels { of: PanelsFor } = 17,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Head(u64) = 6,
    Received(Option<u64>) = 7,
    Told(Option<Open<Told>>) = 11,
    Panels(Vec<(ProgramId, Open<Panel>)>) = 12,
}

pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const BY_ROLE: bool = true;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
}
