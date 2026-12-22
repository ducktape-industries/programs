//! The notifications role's interface: how a program reports whom one of its objects concerns and
//! how strongly, how a reader follows one account's notices and how far it has received them, and
//! the keys a reader watches. Whatever program a network seats at the role speaks it.
pub use abi::AccountNumber;
pub use program::{Cause, Env, ProgramId};
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::Error;

pub const ROLE: &str = "notifications";

pub fn seated(env: impl std::ops::Deref<Target = Env>) -> Option<ProgramId> {
    env.role(ROLE).ok().cloned()
}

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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Transfer {
    pub reason: Reason,
    pub from: AccountNumber,
    pub to: AccountNumber,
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

impl Change {
    pub fn payload(deliver: &[u8], change: &Change) -> Vec<u8> {
        let mut payload = deliver.to_vec();
        payload.extend(abi::encode(change));
        payload
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Relation {
    pub recipient: AccountNumber,
    pub reason: Reason,
    pub detail: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Relations {
    pub source: Source,
    pub revision: u64,
    pub relations: Vec<Relation>,
}

/// How strongly a relation is told to the account it concerns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Strength {
    /// Stands until its source withdraws it: a reader rings, and stops when the withdrawal comes.
    Ring,
    /// A reader may raise a banner or send a push.
    Alert,
    /// A notice only for a reader following as it happens; one catching up later passes it over.
    Present,
    /// Kept among the account's notices in this record and told nowhere: no notification row,
    /// banner or push.
    Quiet,
}

impl Strength {
    pub fn of_act_by(actor: &Actor, addressed: bool) -> Strength {
        match (actor, addressed) {
            (Actor::Account(_) | Actor::Key(_), true) => Strength::Alert,
            _ => Strength::Quiet,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Noted {
    pub recipient: AccountNumber,
    pub reason: Reason,
    pub detail: Vec<u8>,
    pub strength: Option<Strength>,
}

impl Relation {
    pub fn noted(self, strength: Option<Strength>) -> Noted {
        Noted {
            recipient: self.recipient,
            reason: self.reason,
            detail: self.detail,
            strength,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Report {
    pub object: Object,
    pub revision: u64,
    pub actor: Actor,
    pub relations: Vec<Noted>,
    pub transfers: Vec<Transfer>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Notice {
    pub change: Change,
    pub strength: Strength,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// From a program: be handed each change about an account whose script calls it.
    Register { deliver: Vec<u8> } = 2,
    /// From a program, about one of its objects: every account it concerns now and how strongly.
    Report(Report) = 5,
    /// Several reports of the sending program's objects, in order.
    ReportBatch { reports: Vec<Report> } = 6,
    /// From an account: it has received its notices through change `through`; never moves back.
    Received { through: u64 } = 8,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The accounts a program's object concerns at its latest revision; null for one never reported.
    Relations {
        source: Source,
    } = 0,
    /// A page of one account's notices after `after`, oldest first, withdrawals included.
    Notices {
        recipient: AccountNumber,
        after: u64,
        page: PageRequest,
    } = 8,
    /// A page of the notices one account holds now, newest first.
    LiveNotices {
        recipient: AccountNumber,
        page: PageRequest,
    } = 9,
    /// One notice by its number.
    Notice {
        seq: u64,
    } = 10,
    Head = 11,
    /// How far one account has received its notices: the change number it last recorded.
    Received {
        account: AccountNumber,
    } = 12,
    /// Which of these notices of one account still stand: those no later change withdrew.
    Standing {
        recipient: AccountNumber,
        seqs: Vec<u64>,
    } = 13,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Relations(Option<Relations>) = 0,
    Notices(PageResponse<Notice>) = 4,
    Notice(Option<Box<Notice>>) = 5,
    Head(u64) = 6,
    Received(Option<u64>) = 7,
    Standing(Vec<u64>) = 8,
}

pub mod tables {
    use store::{Item, Map, Set};

    use crate::{AccountNumber, Change, Strength};

    pub const SEQ: Item<u64> = Item::new("seq");
    pub const CHANGES: Map<u64, Change> = Map::new("change/");
    pub const NOTICES: Map<(AccountNumber, u64), Strength> = Map::new("notice/");
    pub const LIVE_NOTICES: Set<(AccountNumber, u64)> = Set::new("live-notice/");
    pub const RECEIVED: Map<AccountNumber, u64> = Map::new("received/");

    pub fn newest_first(seq: u64) -> u64 {
        u64::MAX - seq
    }
}
