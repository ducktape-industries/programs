//! The `notifier` trait: what the notifications role asks a program about the notices it reported, as
//! they are read. A notice's words are the program's own and are made when someone reads it, so they
//! name people and places as they are called by now, and reporting one costs its program no more
//! than saying whom it concerns.
mod panels;
mod words;

pub use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use panels::{
    Panel, PanelAbout, PanelClear, PanelMark, PanelRoom, PanelRow, PanelsFor, Unanswered,
};
pub use program::Cause;
use program::within::{Nothing, ask_of};
use program::{Error, ExecCtx, Origin, ProgramId, QueryCtx, code, unauthorized};
pub use store::drawn::{
    DEEPEST, MOST, PanelAt, PanelColor, PanelDrawn, PanelFrame, PanelGraph, PanelGroup, PanelInk,
    PanelPiece, PanelPress, PanelStyle, PanelTime, PanelTone, PanelTongue, PanelWay,
};
pub use words::{
    NoticeDrawn as Drawn, NoticeFiled as Filed, NoticePicture as Picture, NoticeSaid as Said,
    NoticeSealed as Sealed, NoticeWords as Words, Reported,
};

program::within!("notifier", of_an_address);

/// The role whose program alone asks for a notice's words, for the one it concerns.
pub const ASKED_BY: &str = "notifications";

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Object {
    kind: String,
    id: String,
}

impl Object {
    pub fn new(kind: impl Into<String>, id: impl Into<String>) -> Result<Object, Error> {
        let object = Object {
            kind: kind.into(),
            id: id.into(),
        };
        object.well_named()?;
        Ok(object)
    }

    pub fn well_named(&self) -> Result<(), Error> {
        let named = |text: &str| !text.is_empty() && !text.contains('/');
        match named(&self.kind) && named(&self.id) {
            true => Ok(()),
            false => Err(program::invalid(format!(
                "an object has a kind and an id, each named and with no '/': kind {:?}, id {:?}",
                self.kind, self.id
            ))),
        }
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn id(&self) -> &str {
        &self.id
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Source {
    pub program: ProgramId,
    pub object: Object,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Actor {
    Account(AccountNumber),
    Key(Vec<u8>),
    Program(ProgramId),
    System,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum Reason {
    Mention,
    Authorship,
    Ownership,
    Assignment,
    Credit,
    Result,
    Report,
    Defined(String),
}

impl store::KeyCodec for Reason {
    fn encode_key(&self, out: &mut Vec<u8>) {
        abi::encode(self).encode_key(out);
    }

    fn decode_key(bytes: &mut &[u8]) -> Option<Self> {
        abi::decode(&Vec::<u8>::decode_key(bytes)?).ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Kind {
    Added,
    Withdrawn,
    TransferredIn { from: AccountNumber },
    TransferredOut { to: AccountNumber },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Change {
    pub seq: u64,
    pub source: Source,
    pub revision: u64,
    pub recipient: AccountNumber,
    pub reason: Reason,
    pub kind: Kind,
    pub detail: Vec<u8>,
    pub actor: Actor,
    pub cause: Cause,
    pub height: u64,
}

impl PartialOrd for Change {
    fn partial_cmp(&self, other: &Change) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Change {
    fn cmp(&self, other: &Change) -> std::cmp::Ordering {
        abi::encode(self).cmp(&abi::encode(other))
    }
}

/// Nothing is done to a program by this trait: it is only asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    Words {
        change: Change,
    } = 0,
    /// What stands for one account at a glance.
    Panels(PanelsFor) = 1,
    /// What waits on one account in the program, the newest first, and nothing else.
    Asks(PanelsFor) = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    /// None where the program has nothing left to say of it.
    Words(Option<Open<Drawn>>) = 0,
    Panels(Vec<Open<Panel>>) = 1,
    Asks(Vec<Open<PanelRow>>) = 2,
}

pub trait Notifier {
    /// Left as it is by a program whose notices the role words plainly.
    fn words(ctx: &QueryCtx, _change: &Change) -> Result<Option<Drawn>, Error> {
        let program = ctx.env().program.clone();
        let sentence = format!("{program} gives its notices no words");
        Err(Error::new(code::UNSUPPORTED, sentence))
    }

    fn panels(_ctx: &QueryCtx, _of: PanelsFor) -> Result<Vec<Panel>, Error> {
        Ok(Vec::new())
    }

    fn asks(_ctx: &QueryCtx, _of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
        Ok(Vec::new())
    }
}

pub fn take<N: Notifier>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<N: Notifier>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    for_the_seat(ctx)?;
    Ok(match query {
        Query::Words { change } => Reply::Words(N::words(ctx, &change)?.map(Open::from)),
        Query::Panels(of) => {
            let panels = N::panels(ctx, of)?.into_iter();
            Reply::Panels(panels.map(Open::from).collect())
        }
        Query::Asks(of) => {
            let asks = N::asks(ctx, of)?.into_iter();
            Reply::Asks(asks.map(Open::from).collect())
        }
    })
}

/// The words `program` gives a notice of its own now, for the notifications role to ask.
pub fn words(
    ctx: &QueryCtx,
    program: &ProgramId,
    change: &Change,
) -> Result<Option<Open<Drawn>>, Error> {
    let change = change.clone();
    match ask_of::<Op>(ctx, program.clone(), &Query::Words { change })? {
        Reply::Words(words) => Ok(words),
        other => Err(program::unexpected_reply(program, "Words", &other)),
    }
}

pub fn panels(
    ctx: &QueryCtx,
    program: &ProgramId,
    of: PanelsFor,
) -> Result<Vec<Open<Panel>>, Error> {
    match ask_of::<Op>(ctx, program.clone(), &Query::Panels(of))? {
        Reply::Panels(panels) => Ok(panels),
        other => Err(program::unexpected_reply(program, "Panels", &other)),
    }
}

pub fn asks(
    ctx: &QueryCtx,
    program: &ProgramId,
    of: PanelsFor,
) -> Result<Vec<Open<PanelRow>>, Error> {
    match ask_of::<Op>(ctx, program.clone(), &Query::Asks(of))? {
        Reply::Asks(asks) => Ok(asks),
        other => Err(program::unexpected_reply(program, "Asks", &other)),
    }
}

pub fn for_the_seat(ctx: &QueryCtx) -> Result<(), Error> {
    let env = ctx.env();
    let asked_by_the_seat = match &env.origin {
        Origin::Root => true,
        Origin::Program(asking) => env.role(ASKED_BY).is_ok_and(|seat| seat == asking),
        Origin::Signed(_) => false,
    };
    match asked_by_the_seat {
        true => Ok(()),
        false => Err(unauthorized(
            "a notice's words are read at the notifications role, by the one it concerns",
        )),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
