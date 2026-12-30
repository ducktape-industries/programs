//! The identity program's interface: what an account is and how others read it, the ops the kernel
//! and crosspond send it and the queries it answers.
mod acting;
mod entrusted;
mod ephemeral;
pub mod examples;
mod guards;
mod invites;
#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
pub mod name;
pub mod view;

use std::collections::BTreeSet;

use abi::ProgramId;
pub use abi::carrier::crosspond::LinkId;
pub use abi::kernel::identity::{
    Admission, CONSENT_NAMESPACE, Consent, Founder, Founding, Genesis, INVITE_NAMESPACE, InviteUse,
};
use abi::open::{Later, Open};
pub use abi::{AccountNumber, FOREIGN};
pub use acting::{account_of, asker, by_itself, name_and_number, nobody_signs_for};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use entrusted::{
    AgreedAhead, AgreedWith, DoneFor, Entrusted, Holder, NamedOp, SentAt, WholeOp, agreed_to,
    entrusted_by, had_it_sent, in_person, in_person_or_agreed,
};
pub use ephemeral::{
    EPHEMERAL_NAMESPACE, EphemeralKey, EphemeralUse, ListedKey, Opens, Rights, ephemeral_proven,
};
pub use guards::{
    PASSKEY_LABEL, RECOVERY_KEY_LABEL, by_guard, counts, guarded, is_a_passkey, is_by_guard,
    may_count, unguarded,
};
pub use invites::invite_proven;
use program::{BlobId, Scheme};
pub use program::{Ownership, Party};
pub use store::{PageRequest, PageResponse, PageRows};

pub const USER_CREATED_KIND: &str = "user-created";

/// The event of a `user-created` activity: the account a person of this network made.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UserCreated {
    pub account: AccountNumber,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Kind {
    User,
    Program {
        manager: AccountNumber,
        category: Category,
        standing: Standing,
        script: Option<Script>,
    },
    System(ProgramId),
    Foreign {
        link: abi::carrier::crosspond::LinkId,
        account: AccountNumber,
    },
}

impl Kind {
    /// What an account of this kind is; none for another network's, which its card says
    /// (`Query::Being`), and for a program account of a category this reader does not know.
    pub fn being(&self) -> Option<Being> {
        match self {
            Self::User => Some(Being::Person),
            Self::Program {
                category: Category::Agent,
                standing,
                ..
            } => Some(Being::Agent {
                standing: *standing,
            }),
            Self::System(_)
            | Self::Program {
                category: Category::Resource | Category::Computer,
                ..
            } => Some(Being::Program),
            Self::Program { .. } | Self::Foreign { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Script {
    pub calls: ProgramId,
    pub config: String,
}

abi::words! {
    /// What a program account is for.
    pub enum Category {
        /// It speaks and works as itself.
        Agent = 0,
        /// It is a resource's: the program that keeps the resource acts as it.
        Resource = 1,
        /// It is a computer's of this network, which acts as it with its own key.
        Computer = 2,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    Active,
    Suspended,
    Revoked,
}

impl Standing {
    /// The kind of activity announced at an account as it comes to stand so.
    pub fn kind(self) -> &'static str {
        match self {
            Standing::Active => "resumed",
            Standing::Suspended => "suspended",
            Standing::Revoked => "revoked",
        }
    }
}

/// The event of such an activity: whose standing moved, and to what.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct StandingMoved {
    pub account: AccountNumber,
    pub now: Standing,
}

/// The kind of activity announced at a program account as another account comes to manage it.
pub const HANDED_OVER_KIND: &str = "handed-over";

/// The event of a `handed-over` activity: the account, and who manages it now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HandedOver {
    pub account: AccountNumber,
    pub manager: AccountNumber,
}

/// The kind of activity announced at an account as a key leaves it that could open what its devices
/// share: one of a device that was in a device group, one its recovery words let in, or the words' own.
pub const OPENERS_LEFT_KIND: &str = "openers-left";

/// The event of an `openers-left` activity: the account, the height, and each program whose device
/// group the key could open, with the newest generation of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OpenersLeft {
    pub account: AccountNumber,
    pub height: u64,
    pub programs: Vec<(ProgramId, u64)>,
}

/// The kind of activity announced at an account each time what `Query::KeysGone` answers for it rises.
pub const KEY_GONE_KIND: &str = "key-gone";

/// The event of a `key-gone` activity.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyGone {
    pub account: AccountNumber,
}

/// What an account is, told to whoever meets it on its own network or another. It may gain kinds,
/// so it stands in an [`Open`], which a reader without the kind still carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Nature {
    /// A person holding their own keys.
    Person,
    /// An agent, a program account, with its standing.
    Agent { standing: Standing },
    /// A program's own account.
    Program,
    /// A computer's account, with its standing.
    Node { standing: Standing },
    /// The account of a resource a program keeps, with its standing.
    Resource { standing: Standing },
}

/// What a network tells the networks linked to it of one of its accounts. It crosses in an
/// [`Open`], so it may gain fields at its end.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Crossing {
    pub name: String,
    pub avatar: Option<BlobId>,
    pub updated_at: u64,
    pub nature: Open<Nature>,
    pub keys: Later<Vec<RoleKey>>,
}

/// The live MLS key an account sits under in the groups of the program that fills a protocol's
/// role. A linked network's program for that protocol may go by another id, so the role names it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RoleKey {
    pub role: String,
    pub mls_signature_key: [u8; 32],
}

impl Crossing {
    pub fn home_card(&self) -> Option<HomeCard> {
        let nature = self.nature.read()?;
        Some(HomeCard {
            name: self.name.clone(),
            avatar: self.avatar,
            updated_at: self.updated_at,
            being: nature.into(),
        })
    }
}

impl From<HomeCard> for Crossing {
    fn from(card: HomeCard) -> Crossing {
        Crossing {
            name: card.name,
            avatar: card.avatar,
            updated_at: card.updated_at,
            nature: Open::of(&card.being.into()),
            keys: Later::default(),
        }
    }
}

impl From<Nature> for Being {
    fn from(nature: Nature) -> Being {
        match nature {
            Nature::Person => Being::Person,
            Nature::Agent { standing } => Being::Agent { standing },
            Nature::Program | Nature::Node { .. } | Nature::Resource { .. } => Being::Program,
        }
    }
}

impl From<Being> for Nature {
    fn from(being: Being) -> Nature {
        match being {
            Being::Person => Nature::Person,
            Being::Agent { standing } => Nature::Agent { standing },
            Being::Program => Nature::Program,
        }
    }
}

/// What a list of a network's accounts sorts them into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Sort {
    Person,
    Agent,
    /// A program's own account, and a program account that is neither an agent nor a computer's.
    Program,
    /// A linked network's user.
    Linked,
    /// A computer's account.
    Computer,
}

impl Sort {
    pub const ALL: [Sort; 5] = [
        Sort::Person,
        Sort::Agent,
        Sort::Program,
        Sort::Linked,
        Sort::Computer,
    ];

    pub fn of(kind: &Kind) -> Sort {
        match kind {
            Kind::User => Sort::Person,
            Kind::Program {
                category: Category::Agent,
                ..
            } => Sort::Agent,
            Kind::Program {
                category: Category::Computer,
                ..
            } => Sort::Computer,
            Kind::Program { .. } | Kind::System(_) => Sort::Program,
            Kind::Foreign { .. } => Sort::Linked,
        }
    }
}

/// [`Nature`] as readers built before it know it: these three kinds, with a computer and a resource
/// told as programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Being {
    /// A person holding their own keys.
    Person,
    /// An agent, a program account, with its standing.
    Agent { standing: Standing },
    /// A program's own account.
    Program,
}

impl Being {
    /// Whether an account of this kind has devices that share keys among them.
    pub fn has_devices(&self) -> bool {
        matches!(self, Self::Person | Self::Agent { .. })
    }
}

/// [`Crossing`] as networks built before it read it, its shape never to change.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HomeCard {
    pub name: String,
    pub avatar: Option<BlobId>,
    pub updated_at: u64,
    pub being: Being,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Profile {
    pub number: AccountNumber,
    pub name: String,
    pub kind: Kind,
}

/// The name this program runs under.
pub const PROGRAM: &str = "identity";

pub const MOST_KEYS_AGREEING_TO_REMOVE_A_SENIOR_KEY: usize = 2;

pub fn agreements_needed_to_remove_a_senior_key(keys_held: usize) -> usize {
    keys_held
        .saturating_sub(1)
        .min(MOST_KEYS_AGREEING_TO_REMOVE_A_SENIOR_KEY)
}

pub const ASKING_PLACES: u64 = 32 * 32 * 32;

pub const ANSWERS_A_REQUEST_TAKES: u32 = 1024;

/// One side's message of the SPAKE2 exchange between a device that asks to join and one that lets it.
pub const HELLO_BYTES: usize = 33;

pub const LONGEST_SEALED_CONSENT: usize = 4 + 48 + 8 + 8 + 4 + 16_224 + 16;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Key {
    pub scheme: Scheme,
    pub key: Vec<u8>,
    pub label: Option<String>,
    pub added_at: u64,
}

/// One account: what it shows ([`Card`]) and who acts as it ([`Control`]).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Account {
    pub number: AccountNumber,
    pub card: Card,
    pub control: Control,
}

/// A resource as the program that keeps it names it; it has one account at most, for good.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ResourceAddress {
    pub program: ProgramId,
    pub kind: String,
    pub id: String,
}

/// What a screen shows of an account: no keys, and nothing it takes another question to read. It
/// crosses in an [`Open`], so it may gain fields at its end.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Face {
    pub number: AccountNumber,
    pub name: String,
    pub avatar: Option<BlobId>,
    pub kind: Kind,
    pub revoked: bool,
    pub being: Option<Being>,
    pub answers: Option<Ownership>,
    pub looks: Later<Vec<Open<Shown>>>,
    /// What this network calls the network a linked one's account is of, as crosspond says it.
    pub home: Later<Option<String>>,
}

impl Face {
    /// The account's name as every reader says it: nobody of a linked network goes by a name that
    /// somebody of this one could have, so theirs comes after their network's.
    pub fn called(&self) -> String {
        match self.network() {
            Some(network) => format!("{network}/{}", self.name),
            None => self.name.clone(),
        }
    }

    pub fn is_somebody(&self) -> bool {
        match Sort::of(&self.kind) {
            Sort::Person | Sort::Agent => true,
            Sort::Linked => self.being != Some(Being::Program),
            Sort::Program | Sort::Computer => false,
        }
    }

    /// What the network a linked one's account is of is called here, or its link's number where
    /// crosspond calls it nothing.
    pub fn network(&self) -> Option<String> {
        let Kind::Foreign { link, .. } = self.kind else {
            return None;
        };
        Some(
            self.home
                .0
                .clone()
                .unwrap_or_else(|| format!("link {link}")),
        )
    }
}

impl From<Profile> for Face {
    fn from(profile: Profile) -> Face {
        let revoked = matches!(
            &profile.kind,
            Kind::Program { standing, .. } if *standing == Standing::Revoked
        );
        Face {
            number: profile.number,
            name: profile.name,
            avatar: None,
            revoked,
            being: profile.kind.being(),
            kind: profile.kind,
            answers: None,
            looks: Later::default(),
            home: Later::default(),
        }
    }
}

/// What an account shows of itself.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Card {
    pub name: String,
    pub avatar: Option<BlobId>,
    pub bio: Option<String>,
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Status {
    pub text: String,
    pub set_by: Vec<Party>,
}

abi::words! {
    /// What an account is seen at, for each of which it may show a picture of its own.
    pub enum Look {
        /// It has no work.
        Asleep = 0,
        /// It is at work.
        Working = 1,
        /// At work a moment on: shown in turn with Working for as long as the work goes on.
        WorkingOn = 2,
        /// It waits for a person's answer.
        Asking = 3,
        /// It has just finished.
        Glad = 4,
        /// Its work failed and does not go on.
        Stuck = 5,
    }
}

/// The picture an account shows for a look. It crosses in an [`Open`], as [`Face`] does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shown {
    pub look: Look,
    pub picture: BlobId,
}

/// A face the network lends an account that set no picture: one for everywhere, and one for each look
/// it has a picture of.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct StandIn {
    pub avatar: BlobId,
    pub looks: Vec<Shown>,
}

/// An account that has a status, in a list of them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stated {
    pub account: AccountNumber,
    pub status: Status,
}

/// A key's recorded agreement to remove a senior key of its account.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RemovalAgreement {
    pub removed: Vec<u8>,
    pub agreeing: Vec<u8>,
}

/// A key that reads as its account and signs nothing for it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ReaderKey {
    pub account: AccountNumber,
    pub scheme: Scheme,
    pub key: Vec<u8>,
    pub label: Option<String>,
    pub added_at: u64,
    pub added_by: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum DeviceKind {
    Person,
    Node,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DeviceEntry {
    pub program: ProgramId,
    pub agreement_key: [u8; 32],
    pub mls_signature_key: [u8; 32],
    pub signature: Vec<u8>,
    pub added_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Device {
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub kind: DeviceKind,
    pub entries: Vec<DeviceEntry>,
}

impl Device {
    pub fn entry_for(
        &self,
        ctx: &::program::QueryCtx,
        program: &str,
    ) -> Result<Option<&DeviceEntry>, ::program::Error> {
        let mut serving: Option<&DeviceEntry> = None;
        for entry in &self.entries {
            let newer = serving.is_none_or(|held| entry.added_at >= held.added_at);
            if newer && ctx.same_program(&entry.program, program)? {
                serving = Some(entry);
            }
        }
        Ok(serving)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DeviceLeaf {
    pub key: Vec<u8>,
    pub mls_signature_key: [u8; 32],
    pub added: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AccountMlsKey {
    pub generation: u64,
    pub epoch: u64,
    pub mls_signature_key: [u8; 32],
    pub sealed: Vec<u8>,
    pub retired: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DeviceGroup {
    pub generation: u64,
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub leaves: Vec<Option<DeviceLeaf>>,
    pub behind: bool,
    pub account_key: Option<AccountMlsKey>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AccountLeaf {
    pub generation: u64,
    pub epoch: u64,
    pub behind: bool,
    pub mls_signature_key: Option<[u8; 32]>,
    pub acts: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SharedSecret {
    pub generation: u64,
    pub epoch: u64,
    pub sealed: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RecoveryKey {
    pub key: Vec<u8>,
    pub scheme: String,
    pub sealing_key: Vec<u8>,
    pub published_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RecoverySeal {
    pub program: ProgramId,
    pub generation: u64,
    pub epoch: u64,
    pub sealed: Vec<u8>,
}

pub fn device_group_key(program: &str, account: AccountNumber, generation: u64) -> String {
    format!("devices/{program}/{account}/{generation}")
}

pub fn device_group_of(key: &str) -> Option<(ProgramId, AccountNumber, u64)> {
    let (rest, generation) = key.strip_prefix("devices/")?.rsplit_once('/')?;
    let (program, account) = rest.rsplit_once('/')?;
    let read = (
        program.to_owned(),
        account.parse().ok()?,
        generation.parse().ok()?,
    );
    (device_group_key(&read.0, read.1, read.2) == key).then_some(read)
}

pub fn device_group_id(
    chain_id: &[u8],
    program: &str,
    account: AccountNumber,
    generation: u64,
) -> Vec<u8> {
    abi::encode(&(
        chain_id.to_vec(),
        device_group_key(program, account, generation),
    ))
}

pub const DEVICE_ENTRY_PURPOSE: &str = "device-entry/v1";

pub fn device_entry_message(
    chain_id: &[u8],
    account: AccountNumber,
    key: &[u8],
    agreement_key: &[u8; 32],
    mls_signature_key: &[u8; 32],
) -> Vec<u8> {
    abi::encode(&(
        chain_id.to_vec(),
        account,
        key.to_vec(),
        *agreement_key,
        *mls_signature_key,
    ))
}

pub fn device_entry_statement(
    program: &str,
    chain_id: &[u8],
    account: AccountNumber,
    key: &[u8],
    agreement_key: &[u8; 32],
    mls_signature_key: &[u8; 32],
) -> Vec<u8> {
    let message = device_entry_message(chain_id, account, key, agreement_key, mls_signature_key);
    ::program::view_sign::statement(program, DEVICE_ENTRY_PURPOSE, &message)
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Control {
    /// A user: their own keys, which they add and remove; none once revoked.
    User { keys: Vec<Key> },
    Program {
        manager: AccountNumber,
        category: Category,
        life: Life,
        script: Option<Script>,
    },
    /// A program's own account: the program alone acts as it.
    System { program: ProgramId },
    Foreign {
        link: LinkId,
        account: AccountNumber,
    },
}

/// Whether a program account acts. Suspended keeps its keys, so resuming
/// issues none again; revoked is final and keeps none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Life {
    Active { keys: Vec<Key> },
    Suspended { keys: Vec<Key> },
    Revoked,
}

impl Life {
    pub fn standing(&self) -> Standing {
        match self {
            Life::Active { .. } => Standing::Active,
            Life::Suspended { .. } => Standing::Suspended,
            Life::Revoked => Standing::Revoked,
        }
    }
}

impl Account {
    /// The keys that act as this account: none for a system account or a
    /// revoked program account.
    pub fn keys(&self) -> &[Key] {
        match &self.control {
            Control::User { keys } => keys,
            Control::Program {
                life: Life::Active { keys } | Life::Suspended { keys },
                ..
            } => keys,
            Control::Program {
                life: Life::Revoked,
                ..
            }
            | Control::System { .. }
            | Control::Foreign { .. } => &[],
        }
    }

    pub fn revoked(&self) -> bool {
        match &self.control {
            Control::User { keys } => keys.is_empty(),
            Control::Program { life, .. } => *life == Life::Revoked,
            Control::System { .. } | Control::Foreign { .. } => false,
        }
    }

    pub fn holds(&self, key: &[u8]) -> bool {
        self.keys().iter().any(|held| held.key == key)
    }

    /// What this account is, as the identity role says it.
    pub fn kind(&self) -> Kind {
        match &self.control {
            Control::User { .. } => Kind::User,
            Control::Program {
                manager,
                category,
                life,
                script,
            } => Kind::Program {
                manager: *manager,
                category: *category,
                standing: life.standing(),
                script: script.clone(),
            },
            Control::System { program } => Kind::System(program.clone()),
            Control::Foreign { link, account } => Kind::Foreign {
                link: *link,
                account: *account,
            },
        }
    }

    /// What this account is, as [`Kind::being`] says it.
    pub fn being(&self) -> Option<Being> {
        self.kind().being()
    }

    pub fn nature(&self) -> Option<Nature> {
        let (category, life) = match &self.control {
            Control::User { .. } => return Some(Nature::Person),
            Control::System { .. } => return Some(Nature::Program),
            Control::Foreign { .. } => return None,
            Control::Program { category, life, .. } => (category, life),
        };
        let standing = life.standing();
        match category {
            Category::Agent => Some(Nature::Agent { standing }),
            Category::Resource => Some(Nature::Resource { standing }),
            Category::Computer => Some(Nature::Node { standing }),
            Category::Other(_) => None,
        }
    }

    pub fn crossing(&self) -> Option<Crossing> {
        let nature = self.nature()?;
        Some(Crossing {
            name: self.card.name.clone(),
            avatar: self.card.avatar,
            updated_at: self.card.updated_at,
            nature: Open::of(&nature),
            keys: Later::default(),
        })
    }

    /// How others show this account.
    pub fn profile(&self) -> Profile {
        Profile {
            number: self.number,
            name: self.card.name.clone(),
            kind: self.kind(),
        }
    }

    /// Its face as its own record says it, with no picture where it set none: what a screen shows
    /// is `Faces`' answer, which has the one the network lends.
    pub fn face(&self) -> Face {
        Face {
            number: self.number,
            name: self.card.name.clone(),
            avatar: self.card.avatar,
            kind: self.kind(),
            revoked: self.revoked(),
            being: self.being(),
            answers: None,
            looks: Later::default(),
            home: Later::default(),
        }
    }
}

/// A request to join as it was made: its number, no other's ever, and the place it stands at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub request: u64,
    pub place: u64,
}

/// A key that asks to join an account, and how many answers its request took of those it takes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asking {
    pub request: u64,
    pub key: Vec<u8>,
    pub scheme: Scheme,
    pub hello: Vec<u8>,
    pub answered: u32,
    pub takes: u32,
}

/// What a device answers one that asks to join: its half of the exchange, and a sealed [`Consent`].
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskingAnswer {
    pub hello: Vec<u8>,
    pub sealed: Vec<u8>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Who is who here, and who acts as each account: people, agents, programs, computers. Reach for it to make somebody an agent, invite a person or add their computer, turn a name into an account's number, see who manages an agent, choose whom an agent answers, pause, hand on or end one, set a name, picture, bio or status, block somebody, take a lost device off an account, show one thing here, such as a page, to somebody with no account, or see to everything when somebody leaves. What is a person's own (their name, keys, blocks, invites) they sign themselves. What an agent is told, its model and why it is silent are harness's; who may change a thing, and teams, are ownership's; getting somebody's signature is approvals'; letting people in from outside, or anyone at all, is valset's guide, ## Opening the network to the public. Most uses begin with Named, which finds an account by its name. The guide goes step by step: ## Make an agent, ## Pause, hand on or end an agent, ## Invites, ## Show one thing to somebody with no account, ## Add a computer, ## When somebody leaves, ## When an op on an account is refused."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// A user's account, holding the signing key.
    #[tool_op(ends = at_once, description = "Make a person's account for the signing key, which must be on no account yet and becomes the new account's first key. A new device sends it, never an agent for somebody: ## Invites in the guide is how a person comes in. Refused on a network that answers its own accounts and computers alone (valset's QueryPolicy says Closed), where CreateInvited takes its place. Returns the new account's number.", returns = AccountNumber, example = examples::create)]
    Create { name: String, scheme: Scheme } = 1,
    #[tool_op(ends = at_once, description = "Make an agent's account: a program account that you manage, with no key and nothing that runs it. It answers nobody until SetScript names the program that runs it and its settings file; the guide's ## Make an agent leads there and up to the check that it runs. One you make for a person is yours until SetManager hands it to them. A person makes such an account too for a computer of theirs that votes: while no program runs it and every key on it is a computer's of this network, it reads as that computer and is offered nowhere as an agent. Any account that acts may. Returns its number.", returns = AccountNumber, example = examples::create_agent)]
    CreateAgent { name: String },
    #[tool_op(ends = at_once, description = "Add the signing key to the account consent names. A key on that account signs the consent: Admission { network, scheme, key, generation, account, expires_at } in borsh, under ducktape:identity:consent, with the new key's Generation. For a program account its manager may send this instead, and the new key consents to itself. Where the account manages itself or its manager is revoked, a key on it consents, or else the validators' vote sends it. Sent by the key itself, one the account holds already changes nothing; a manager who names such a key is refused, already_exists. Refused for a program's own account, a resource's, one of another network and a revoked one.", example = examples::add_key)]
    AddKey {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
    },
    #[tool_op(ends = at_once, description = "Take a key off an account, as when the device that holds it is lost: Get lists the keys, each under the label its device was added with. On a person's account one of its own keys sends it: it removes itself or a key added after it at once, while a key added before it goes once two of the account's other keys asked, or one where the account has two keys in all (RemovalAgreements says who asked). Recovery words and a passkey (a key of scheme Secp256r1 with the label Passkey) have no device that could ask, so each counts as one of the two beside a device it let in, while it is on the account: somebody who came back by one takes the lost device off alone. A program account's manager removes any of its keys. Also takes away a reader key. Never the last key. A key that went before changes nothing.", example = examples::remove_key)]
    RemoveKey {
        account: AccountNumber,
        key: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Rename an account: the account itself, or for a program account its manager. \"My name\" from a person means their account's number, not yours, and they sign it. Refused for a revoked account and for one of another network. The name it has already changes nothing.", example = examples::set_name)]
    SetName {
        account: AccountNumber,
        name: String,
    },
    #[tool_op(ends = at_once, description = "Set an account's picture and bio both at once, as for an account just made. To change one of them send SetAvatar or SetBio: the other, read a moment ago and sent back here, undoes what somebody else set since. The account itself, or for a program account its manager. The picture is a blob as SetAvatar takes it.", example = examples::set_profile)]
    SetProfile {
        account: AccountNumber,
        avatar: Option<BlobId>,
        bio: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Stop an account acting; its keys, settings and conversations stay for Resume. Sent by a program account's manager or by the account itself it is that account's pause. Sent by an operator of the network (Operators) or by the validators' vote, for any other person's or program account, it is the network's suspension: every account it manages stops with it, and no manager lifts it. Invites an account made let nobody in while it is stopped. An account that manages itself or whose manager is revoked is paused by the vote. One stopped already the same way stays as it is.", example = examples::suspend)]
    Suspend { account: AccountNumber },
    #[tool_op(ends = at_once, description = "Let a suspended account act again. Its manager or the account itself lifts a pause; an operator of the network or the validators' vote lifts the network's suspension. One that was both acts once both are lifted. One that acts already stays as it is.", example = examples::resume)]
    Resume { account: AccountNumber },
    #[tool_op(ends = at_once, description = "End an account for good, which is how an agent is got rid of. Nothing brings it back, and Suspend stops it just as well until you are sure. Its keys, picture, looks, bio and status go; its number, its name and what it wrote stay, and what it owns can no longer be handed on by it. The account itself, a program account's manager, or the validators' vote; only the vote ends another person's account, or one that manages itself or whose manager is revoked. One revoked already stays as it is.", example = examples::revoke)]
    Revoke { account: AccountNumber },
    #[tool_op(ends = at_once, description = "Say anew whom a program account answers, in place of the whole list it had: anyone (as every account starts), owner (its manager alone) or listed (its manager and these accounts or programs). AnswerParty and NarrowTo change it by one and keep the rest. Its manager or the account itself; not a revoked one's.", example = examples::set_ownership)]
    SetOwnership {
        account: AccountNumber,
        ownership: Ownership,
    },
    #[tool_op(ends = at_once, description = "Name the program that runs a program account (calls) and the settings it reads (config: for harness, the path of the agent's settings file), or null to take it back. The path is not opened here, so a wrong one is taken: ask the program whether it can run the agent (harness's query Agent) before you say it is ready. Its manager or the account itself; not a revoked one's, nor a resource's.", example = examples::set_script)]
    SetScript {
        account: AccountNumber,
        script: Option<Script>,
    },
    #[tool_op(ends = at_once, description = "Hand a program account to another manager at once: from then on they alone rename, pause, end or hand it on, beside the account itself. Its signing keys stay whoever added them, so a key the old manager holds still signs as it until the new one sends RemoveKey; its reader keys go. Its manager sends it; where the account manages itself or its manager is revoked, the validators' vote. Handing it over takes no yes of the new manager's, so until they send this op too, naming themselves, it acts for nobody above it (ActsFor); a person says so by signing it, asked through approvals. Naming the account itself makes it manage itself, and then the vote alone pauses, ends or moves it. Refused for a person's, a program's own, a resource's or a revoked account, and for a new manager who is revoked or suspended by the network.", example = examples::set_manager)]
    SetManager {
        account: AccountNumber,
        manager: AccountNumber,
    } = 14,
    #[tool_op(ends = at_once, description = "Set the line an account shows beside its name of what it is doing, or clear it with null or blanks. It is what somebody said, and says nothing of whether they are here or at work. The account itself, or for a program account its manager; \"my status\" from a person means their account's number, and they sign it. Who set it is kept with it.", example = examples::set_status)]
    SetStatus {
        account: AccountNumber,
        text: Option<String>,
    },
    #[tool_op(ends = at_once, description = "End each of accounts as Revoke does, all or none, passing over those revoked already.", example = examples::revoke_many)]
    RevokeMany { accounts: Vec<AccountNumber> },
    #[tool_op(ends = at_once, description = "Give an account a reader key: a query it signs reads as the account while the account acts, and it signs nothing for it. It is what a device hands a server that reads the account's notices. The account itself, or a program account's manager. Refused for an empty key, one that is on an account already, and a program's own, another network's or a revoked account. It goes by RemoveKey, with the key that signed this op, when the account is revoked or gets another manager, and once the key itself joins an account or makes one.", example = examples::add_reader_key)]
    AddReaderKey {
        account: AccountNumber,
        scheme: Scheme,
        key: Vec<u8>,
        label: Option<String>,
    },
    #[tool_op(ends = at_once, description = "For the program at the crosspond role alone: the account the user account of the network over link acts as here, made the first time, named name. It holds no key. Returns its number.", returns = AccountNumber, example = examples::foreign)]
    Foreign {
        link: LinkId,
        account: AccountNumber,
        name: String,
    } = 19,
    #[tool_op(ends = at_once, description = "From a device: put program's entry on the record of the key that signs this frame, a key on your account: that program's X25519 agreement key and Ed25519 MLS signature key. signature is empty; one that is not must be this key's under VIEW_SIGN (ducktape/view-sign/v1) over the borsh of program, device-entry/v1 and borsh(chain id, account, key, agreement key, MLS signature key). kind says whether the device is a person's or a node's. It replaces the entry the program had, under any id it ran under, and where the keys differ whoever used the old entry is out.", example = examples::publish_device_entry)]
    PublishDeviceEntry {
        kind: DeviceKind,
        program: ProgramId,
        agreement_key: [u8; 32],
        mls_signature_key: [u8; 32],
        signature: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "From a device: take program's entry, under any id the program ran under, off the record of the key that signs this frame. A record left with no entry goes.", example = examples::retire_device_entry)]
    RetireDeviceEntry { program: ProgramId },
    #[tool_op(ends = at_once, description = "For the program at the crosspond role alone, built before Crossed: as Foreign, with a card in the older shape HomeCard answers. Returns the account's number.", returns = AccountNumber, example = examples::foreign_card)]
    ForeignCard {
        link: LinkId,
        account: AccountNumber,
        card: HomeCard,
    },
    #[tool_op(ends = at_once, description = "From a device: start the device group of your account for program, an MLS group (RFC 9420) whose leaves are the account's devices, each under the MLS key of its entry for program. The key that signs this frame needs a live entry and is its first leaf at epoch 0; the group's id is the borsh of the chain id and devices/<program>/<account>/<generation>. The first group takes the generation you name; a later one is the next, and any live device may start it, inside the current group or out of it. chain is the archive keys of earlier generations it still holds, sealed under this group's first archive key, or empty. A person's or an agent's account only.", example = examples::found_device_group)]
    FoundDeviceGroup {
        program: ProgramId,
        generation: u64,
        chain: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "From a device: commit your account's device group for program on its current epoch. The MLS commit adds your devices by the KeyPackages they offered (PublishDeviceKeyPackages), removes leaves or updates the committer's; one that adds carries the welcome. Every leaf that stays must be a live device of yours, so the commit after a device left removes its leaf, which clears behind. chain is the archive key of the epoch it leaves, sealed under the one it makes, never empty: a device that joins later opens earlier epochs by it. Framed by the committer's own key.", example = examples::commit_device_group)]
    CommitDeviceGroup {
        program: ProgramId,
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
        chain: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "From a device: offer KeyPackages for the key that signs this frame, under the MLS key of its live entry for program, so another device of your account adds it to the device group. Each of key_packages serves one add; last_resort replaces the one kept and serves when none of those is left.", example = examples::publish_device_key_packages)]
    PublishDeviceKeyPackages {
        program: ProgramId,
        key_packages: Vec<Vec<u8>>,
        last_resort: Option<Vec<u8>>,
    },
    #[tool_op(ends = at_once, description = "From a device: set the MLS signature key your account sits under as one leaf in program's groups (a room, a folder): its public key, and its secret sealed under the archive key of the device group's epoch. Taken from a device with a live leaf, on the current generation and epoch, while the group is not behind. It is retired as a device that could open it leaves; the devices that stay set a new one after their commit.", example = examples::set_account_mls_key)]
    SetAccountMlsKey {
        program: ProgramId,
        generation: u64,
        epoch: u64,
        mls_signature_key: [u8; 32],
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "From a device: keep a secret for your account's other devices under a 32-byte name you choose, sealed under the archive key of the device group's current epoch, which nothing here opens. A device that joins later opens it through the chain. The first secret kept under a name stays, and a later one changes nothing. Taken from a device with a live leaf, on the current generation and epoch, while the group is not behind.", example = examples::share_secret)]
    ShareSecret {
        program: ProgramId,
        name: [u8; 32],
        generation: u64,
        epoch: u64,
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "For the program at the halo role alone, for a node it lists by key: active gives a key that never held an account one of its own, a computer's account that halo manages, or lets that account act again; not active stops it, its key kept. Refused for a key that is no Ed25519 key, one that held an account before and one whose account is revoked. A key on an account halo does not manage is left there. Returns the account halo manages for the key, or null.", returns = Option<AccountNumber>, example = examples::node_account)]
    NodeAccount { key: Vec<u8>, active: bool },
    #[tool_op(ends = at_once, description = "From a person's own device, for a person or one more device: keep an invite under your account, by key, the 32-byte Ed25519 public key of a secret that device made. An agent sends none, since whoever holds the secret comes in: answer somebody who wants to invite with duck://<network>/programs/invites, which opens their own screen to make the link and its QR code on. While it stands, a node's halo takes the device that proves the secret. It ends as CreateInvited or AddKeyInvited uses it up, or by WithdrawInvite. Any account that acts may.", example = examples::invite)]
    Invite { key: Vec<u8> },
    #[tool_op(ends = at_once, description = "Take an invite back before it is used, by its key: Invites lists those its maker has left. The account that made it alone; for a computer's invite too.", example = examples::withdraw_invite)]
    WithdrawInvite { key: Vec<u8> },
    #[tool_op(ends = at_once, description = "Make a person's account as Create does, by an invite, which it uses up: proof is the invite secret's Ed25519 signature under ducktape:identity:invite over the borsh of InviteUse { network, scheme, the signing key }. Refused where the invite was used, withdrawn or made for a computer. Returns the new account's number.", returns = AccountNumber, example = examples::create_invited)]
    CreateInvited {
        name: String,
        scheme: Scheme,
        invite: Vec<u8>,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Add a key as AddKey does, by an invite, which it uses up as CreateInvited does, with the same proof.", example = examples::add_key_invited)]
    AddKeyInvited {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
        invite: Vec<u8>,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "From a recovery key on your account, one whose secret is words on paper: publish the public sealing key that secret derives, and scheme, the name of how bytes are sealed to it. The account's devices then leave it their groups' archive keys (SealToRecoveryKey), so whoever holds the words opens what the account kept sealed after every device is lost. The same key again changes nothing; another replaces it and drops what was sealed to the one before, as does taking the key off the account.", example = examples::publish_recovery_key)]
    PublishRecoveryKey {
        scheme: String,
        sealing_key: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "From a device: leave a recovery key of your account the archive key of the device group's current epoch, sealed to the sealing key it published. RecoveryKeysToSeal lists the keys that still lack it. It replaces what was sealed to that key for the same generation. Taken from a device with a live leaf, on the current generation and epoch, while the group is not behind.", example = examples::seal_to_recovery_key)]
    SealToRecoveryKey {
        key: Vec<u8>,
        program: ProgramId,
        generation: u64,
        epoch: u64,
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "For the program at the crosspond role alone: as Foreign, with the account's card as its own network wrote it (what that network's Crossing answers), kept in its own bytes. pictured says this network holds the picture the card names; where false the account shows none until the card comes again with it. A card older at home than the one kept changes nothing. Returns the account's number.", returns = AccountNumber, example = examples::crossed)]
    Crossed {
        link: LinkId,
        account: AccountNumber,
        card: Open<Crossing>,
        pictured: bool,
    },
    #[tool_op(ends = at_once, description = "From a new device whose key is on no account: ask to join one. Returns the request's number and its place, one of 32,768. The device shows a code of 8 letters (Crockford base32): the place in the first 3, highest first, and 5 it drew itself and sends nowhere. hello is side A's 33-byte message of SPAKE2 over Ed25519 with those 5 letters, upper case, as the password, borsh(the network's id as bytes, scheme, key) as A's identity and ducktape:device-code:v1 as B's. AskingAnswers has the answers, and AddKey takes the consent it opens. The request ends as the key joins an account, at StopAsking or when the key asks again. A code used up or lost is replaced only when its person says so, since each code gives whoever guesses more guesses.", returns = Asked, example = examples::ask_to_join)]
    AskToJoin { scheme: Scheme, hello: Vec<u8> },
    #[tool_op(ends = at_once, description = "Take back the request to join of this number, by the key that made it with AskToJoin. One that key made since stands.", example = examples::stop_asking)]
    StopAsking { request: u64 },
    #[tool_op(ends = at_once, description = "From a device of the account somebody's new device is to join: answer the request that Asking shows at the place the code's first 3 letters name. hello is side B's 33-byte message of the same SPAKE2 exchange, by the code's last 5 letters; sealed is the borsh of the Consent AddKey takes, for the key that asks, in ChaCha20-Poly1305 under the exchange's 32-byte key, with a zero nonce and the request's number, 8 bytes little-endian, as associated data, at most 16,312 bytes. Any account; a request takes 1,024 answers. Nothing here can tell a right answer from a wrong one: the new device opens it, and AddKey judges the consent.", example = examples::answer_asking)]
    AnswerAsking {
        request: u64,
        hello: Vec<u8>,
        sealed: Vec<u8>,
    },
    #[tool_op(
        ends = at_once,
        description = "For identity itself after an upgrade: the next page of moving older rows. Nobody has to send it."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "Block an account for the account that sends this, and for nobody else, or with blocked false take the block back. A person who asks you to block somebody signs it themselves: sent by you, it blocks that account for you and still lets it reach them. While it stands, what the blocked account sends straight to the blocker (a direct message, a notice, a call) is refused, and what it posts where others read too is left out for the blocker. The list is public.", example = examples::block)]
    Block {
        account: AccountNumber,
        blocked: bool,
    },
    #[tool_op(ends = at_once, description = "For the program at the crosspond role alone: renew a card as Crossed does, for an account that is known here already. For any other it changes nothing.", example = examples::recrossed)]
    Recrossed {
        link: LinkId,
        account: AccountNumber,
        card: Open<Crossing>,
        pictured: bool,
    },
    #[tool_op(ends = at_once, description = "Give an account a picture for one look: asleep while it has no work, working and working_on shown in turn while it works, asking while it waits for a person's answer, glad as it finishes, stuck when its work failed; null takes that look away. An app shows it where it knows what the account is at, and the avatar everywhere else. The account itself, or for a program account its manager. The picture is a blob as SetAvatar takes it.", example = examples::set_look)]
    SetLook {
        account: AccountNumber,
        look: Look,
        picture: Option<BlobId>,
    },
    #[tool_op(ends = at_once, description = "Have a program account answer one more account or program (party), or with answered false stop answering it; everyone else it answers stays. Its manager is always answered. On an account that answers anyone it changes nothing, whichever is asked: NarrowTo narrows that one to a party, SetOwnership to its manager. A party there already, or gone already, changes nothing. Its manager or the account itself; not a revoked one's.", example = examples::answer_party)]
    AnswerParty {
        account: AccountNumber,
        party: Party,
        answered: bool,
    },
    #[tool_op(ends = at_once, description = "Set an account's picture, or clear it with null, and leave its bio as it is. A picture is a blob the network holds: harness's blob_put uploads a file and answers the id, and blobs' Put keeps it; one not held yet is refused, saying so, and once this applied your upload may end (blobs' Taken). The account itself, or for a program account its manager; \"my picture\" from a person means their account's number, and they sign it.", example = examples::set_avatar)]
    SetAvatar {
        account: AccountNumber,
        avatar: Option<BlobId>,
    },
    #[tool_op(ends = at_once, description = "For a program, acting as itself: the account of one resource it keeps, by the kind and id the program knows it by. The first ask makes it, and every later one answers the same number and shows it as name. The program then sends messages as that account and reads what is private to it, and nothing else ever does: it takes no key, no script and no other manager. When the resource goes, the program hands on what the account owns and sends Revoke; the same kind and id is refused from then on. Returns its number.", returns = AccountNumber, example = examples::resource_account)]
    ResourceAccount {
        kind: String,
        id: String,
        name: String,
    },
    #[tool_op(ends = at_once, description = "Set an account's bio, or clear it with null, and leave its picture as it is. For an agent it is where others read what it takes care of and when to ask it. The account itself, or for a program account its manager; \"my bio\" from a person means their account's number, and they sign it. The bio it has already changes nothing.", example = examples::set_bio)]
    SetBio {
        account: AccountNumber,
        bio: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Have a program account that answers anyone answer only its manager and party, an account or a program, from now on. One narrowed already keeps everyone it names and answers party too, so two people who each name one at the same moment both stand. Its manager or the account itself; not a revoked one's.", example = examples::narrow_to)]
    NarrowTo {
        account: AccountNumber,
        party: Party,
    },
    #[tool_op(ends = at_once, description = "Set the faces this network lends its people and agents that set no picture of their own, each shown one by its number. faces is the whole list in order, in place of the one before (StandIns answers it), so send the others back to change one; an empty list lends none. Until one is set, the network lends the water birds this program's code brings, which StandIns answers. One added at the end changes nobody's face but those who come to wear it. Each is a picture, and one for each look of SetLook it has, all blobs as SetAvatar takes them. An operator of the network (Operators) or the validators' vote.", example = examples::set_stand_ins)]
    SetStandIns { faces: Vec<StandIn> },
    #[tool_op(ends = at_once, description = "Make an invite that adds a computer; the guide's ## Add a computer has the steps. With key null the answer's line is whole, for whoever sits at that computer to paste into its terminal. Everyone can read such a line here, so the computer it brings waits in halo's Asking until its owner says yes (halo's Claim) or no (Unlist). With key, the 32-byte Ed25519 public key of a secret made on a person's own device, line is null and join is the command that goes before the text that device writes, which holds that secret: the network's own link, or the node's access text where the link leads nobody here yet; a computer that person adds for themselves this way is theirs at once. Both begin with a script of whoever publishes the Ducktape people use here, which the network's profile names. owner is whose computer it will be: null is yourself, and for an agent the person above it. What an agent makes, or anyone for somebody else, asks that owner whoever made the secret (NodeInvite says which). It stands under your account until one computer uses it, or until WithdrawInvite with the key this answers. It lets no person in. Refused where no person stands above you and owner is null, and with key null where the network names no coordinator (halo's ChangeCoordinators). Any account that acts may.", returns = ComputerInvite, example = examples::invite_node)]
    InviteNode {
        key: Option<Vec<u8>>,
        owner: Option<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "For the program at the halo role alone: use up an invite made for a computer (InviteNode) and give the node's key an account as NodeAccount does, named name. proof is the invite secret's signature over InviteUse { network, Ed25519, key }. A key on an account halo does not manage stays there, name and all.", example = examples::node_invited)]
    NodeInvited {
        key: Vec<u8>,
        name: String,
        invite: Vec<u8>,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Let an agent, or someone else, do the ops you name as you, from now on and with nobody asking you, until you take it back (TakeBack). A person signs it for themselves with their own key, so an agent that is told to go on doing something for somebody asks them for it through approvals (ask_from, with this op and them as the signer). to is an account of this network, or owners: whoever owns the network (Operators) at the moment they act. managed_by is, for an agent, who decides what it does and whom it answers: the last one up from it, manager by manager (Get), which is a person, or an agent that manages itself (it may be the very one entrusted); it is null for a person and for owners, and a wrong one is refused, naming the right one. Each of ops is a program and the name of one of its ops as network_schema spells it, such as squash_merge of ducktape-industries/forge; what is entrusted already stays. The one entrusted sends ActFor. vote of valset is used otherwise: valset casts the person's vote itself for each motion the one entrusted asks for (its Ask) or votes for. A vote can put new code in any program, so where the person's vote alone is enough, that is a right to change everything on the network, and the request says so. No op of identity's can be entrusted: a person's keys, recovery words and agents, and this right itself, stay theirs. Three kinds of op are refused as they are used: one the person does in person only, such as a message in their name or more power over their computer; one that needs their key to sign it, such as reading a sealed folder; and one that only a program may send, such as an egress request. A right counts while both accounts act and while the agent has the manager named here.", example = examples::entrust)]
    Entrust {
        to: Holder,
        managed_by: Option<AccountNumber>,
        ops: Vec<NamedOp>,
    },
    #[tool_op(ends = at_once, description = "Take back ops you entrusted (Entrust) to an account or to owners; with no ops, all you entrusted to it, and what AgreeAhead lets through because you listed it there waits for your yes again. It counts from this op on, and what was done as you before stays done. Entrusted by you answers what there is. The person who entrusted them.", example = examples::take_back)]
    TakeBack { to: Holder, ops: Vec<NamedOp> },
    #[tool_op(ends = at_once, description = "Give back ops account entrusted you with (Entrust), at once and with nobody asked; with no ops, all of them. Send it when that person tells you to stop doing something as them. What everyone who owns the network may do as them is not yours to give back. The one entrusted.", example = examples::give_back)]
    GiveBack {
        account: AccountNumber,
        ops: Vec<NamedOp>,
    },
    #[tool_op(ends = later, description = "Send an op as a person who entrusted you with it (Entrust): account is that person, program and op the op as you would send it yourself. The program sees the person as the sender, so what it makes is theirs, and DoneFor lists it with your account as the one that had it sent. It answers what the program answered, as bytes (harness reads them as that op's own answer), and its end comes to you. EntrustedTo answers what you may do and as whom. Refused where the person has not entrusted you with that op, for an op of identity's, where the person does it in person only, such as writing a message, where the program wants the person's own key or another program as the sender, and for a vote of valset's, which you ask for with its Ask.", returns = Vec<u8>, example = examples::act_for)]
    ActFor {
        account: AccountNumber,
        program: ProgramId,
        op: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "From a program, as itself, before it does an op of its own as a person for an account that person entrusted with that op, as valset does with a vote. It answers whether by may do it: true lists it in DoneFor, as what ActFor sends is, and false writes nothing, so the program leaves it undone.", returns = bool, example = examples::use_entrusted)]
    UseEntrusted {
        account: AccountNumber,
        by: AccountNumber,
        op: String,
    },
    // 56 and 57 opened and closed links on duckpond for a day (task 2604).
    #[tool_op(ends = at_once, description = "Stop being asked: from now on whatever the accounts in others ask you to approve goes through at once as you. Each counts by itself: what an agent under one of them asks waits for your yes as ever, and so does what your own agents ask, until you list them too. approvals has each done (DoAgreed) and keeps it with its reason, so History there says afterwards what went through and who asked it. A person signs it for themselves with their own key; the switch Auto approvals in Settings, under Approvals, sends it. It covers whatever they can do here, their vote and their computers with it, so it hands over far more than Entrust does: never ask for it to get one thing done. What still waits for the person: their keys, devices and recovery words, ending or pausing their own account, Entrust and this op, words in their name, and whatever needs their device. What a program asks on its own account waits too. others names people and agents of this network, at least one and never the sender, and takes the place of the list before, so whoever stays on it is named again (AgreedAhead answers it); where somebody means all agents of theirs, ToName lists them. An agent named counts while whoever decides what it does is the same as now. AskMeAgain ends it, TakeBack with no ops takes one of others off, and AgreeAheadTo adds one.", example = examples::agree_ahead)]
    AgreeAhead { others: Vec<AccountNumber> } = 58,
    #[tool_op(ends = at_once, description = "Be asked again: what AgreeAhead or AgreeAheadTo let through waits for the sender's yes from this op on. What went through before stays done. Whoever agreed ahead; where it isn't on, this changes nothing.", example = examples::ask_me_again)]
    AskMeAgain,
    #[tool_op(ends = at_once, description = "For the program at the approvals role alone: do as account what by asked of them, which they agreed to ahead (AgreeAhead). Several ops run one after another and are kept all or none, so one that waits for another program's answer is refused beside others. DoneFor lists each under by. Refused as unauthorized where the person didn't agree ahead to what by asks, and where the op waits for their own signature whatever they agreed to: approvals then asks them.", example = examples::do_agreed)]
    DoAgreed {
        account: AccountNumber,
        by: AccountNumber,
        ops: Vec<WholeOp>,
    },
    #[tool_op(ends = at_once, description = "Let whoever holds an ephemeral key, with no account, at one thing here until a day; the guide's ## Show one thing to somebody with no account has the steps. place is a thing another program keeps, such as one page, by the kind and id that program knows it by, and that program refuses here what it doesn't show outside or what you may not open: its own guide says which things those are and what of one is shown. key is the 32-byte Ed25519 public key of a secret made for this alone: one that is an account's or an invite's is refused, and from then on it can come on no account. Whoever holds the secret signs queries with it and is answered that thing and nothing else, and nobody here sees who read. rights is read, all there is so far. until is when it ends, in milliseconds since 1970, later than now. proof is that secret's Ed25519 signature, under EPHEMERAL_NAMESPACE (ducktape:identity:ephemeral), over EphemeralUse { network, place, rights, until, by }, by being the account that sends this, or none where the validators' vote does, so that nobody adds a key that is somebody else's nor opens again what was closed. On a network that answers its own accounts and computers alone (valset's QueryPolicy says closed) the validators' vote sends it, one thing at a time; on any other, any account that acts. RemoveEphemeralKey ends it before its day. One an account opened opens nothing while that account is suspended or revoked, nor while the network answers its own alone: closing the network shuts it, and opening the network again opens it again.", example = examples::add_ephemeral_key)]
    AddEphemeralKey {
        key: Vec<u8>,
        place: ResourceAddress,
        rights: Rights,
        until: u64,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "End an ephemeral key before its day: from then on it opens nothing, and what somebody read or copied stays with them. The account that opened it, an operator of the network (Operators) or the validators' vote. It takes away the row of one that ended by itself too. Refused where there is none under the key: EphemeralKeys lists those of a thing.", example = examples::remove_ephemeral_key)]
    RemoveEphemeralKey { key: Vec<u8> },
    #[tool_op(ends = at_once, description = "Put a new key on your own account as a guard: a key that signs only once its person was checked, by a face, a fingerprint, a passkey or words on paper. From an account's first guard on, an op that counts (a yes to a request, a vote, whatever changes which keys act for the person or for an agent of theirs) is refused unless a guard signed it, whatever other keys the account has; messages and other work go on as before. consent is the new key's own, signed by it for your account, as a manager adds an agent's key with AddKey. While the account has no guard any key of it sends this, after that a guard alone. identity can't see how a key is kept and takes the account's word. Whoever loses every guard keeps an account that never does anything that counts again, so have two, one of them recovery words. An agent has its person send this from their own app, which makes the key; there is nothing to ask for in a message. beside names keys the account has already, such as its recovery words or a passkey, that become guards in the same op: the first guard would refuse a second op by the key that signed this one. A new key that is on the account already becomes a guard too.", example = examples::add_guard)]
    AddGuard {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
        beside: Vec<Vec<u8>>,
    },
    #[tool_op(ends = at_once, description = "Say of keys that are on your own account whether they are guards (AddGuard says what one is), all of them or none: guards true makes them guards, as for the recovery words or a passkey an account has already, and false lets them stay as ordinary keys. While the account has no guard any key of it sends this, after that a guard alone. With the last guard gone the account is as it was before the first. A key that is so already changes nothing.", example = examples::set_guards)]
    SetGuards { keys: Vec<Vec<u8>>, guards: bool },
    #[tool_op(ends = at_once, description = "Stop being asked about one more account: from now on whatever by asks you to approve goes through at once as you, as AgreeAhead says, which also says what still waits for you. Whoever you agreed to before stays as they are. A person signs it for themselves with their own key: Always approve on a request, or Auto approvals in Settings, under Approvals, sends it, and an agent never asks for it. by is a person or an agent of this network, not the sender. An agent counts while whoever decides what it does is the same as now; sent again, this counts from who it is then. TakeBack with by and no ops ends it.", example = examples::agree_ahead_to)]
    AgreeAheadTo { by: AccountNumber },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reference {
    Account(AccountNumber),
    Key(Vec<u8>),
    Name(String),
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
    /// The identity role's queries (`identity_contract::Query`), first
    /// and in its order: the account a key acts as (refused while it does
    /// not act), a program's account, one account's profile and every
    /// account's.
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account a key acts as, or null, as for a reader key; refused while that account does not act. An account's keys, the other way round, are in Get.", example = examples::of_key)]
    OfKey { key: Vec<u8> },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "A program's own account number, or null.", example = examples::of_program)]
    OfProgram { program: ProgramId },
    #[ask(Reply::Profile(Option<Profile>))]
    #[tool_query(description = "One account's number, name and kind (a person's, a program account with its manager, standing and script, a program's own, or another network's), or null.", example = examples::profile)]
    Profile { number: AccountNumber },
    #[ask(Reply::Profiles { profiles: Vec<Profile>, next: Option<AccountNumber> })]
    #[tool_query(description = "Every account's profile in number order. next is where to go on. For whoever needs every account, such as a program that seats everyone: Named finds one, Among lists people or agents.", example = examples::profiles)]
    Profiles {
        after: Option<AccountNumber>,
        limit: u32,
    },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account if program runs it: its script calls program, or it is the account of a resource program keeps; refused otherwise.", example = examples::runs)]
    Runs {
        program: ProgramId,
        account: AccountNumber,
    },
    #[ask(Reply::Account(Option<Account>))]
    #[tool_query(description = "One account's whole record, or null: its name, own picture and bio, and who acts as it, with each key, its label and when it was added.", example = examples::get)]
    Get { number: AccountNumber },
    #[ask(Reply::Generation(u64))]
    #[tool_query(description = "How many times a key has joined an account, which a consent to it signs, so an old consent can't be used again.", example = examples::generation)]
    Generation { key: Vec<u8> },
    #[ask(Reply::Resolved(Vec<Option<AccountNumber>>))]
    #[tool_query(description = "The number each reference (a number, a key or a name) stands for, in order, null where none. A name is whole, whatever its case, and stands for the one account of this network that goes by it: null where several do, or only a revoked one, and then Named shows them.", example = examples::resolve)]
    Resolve { references: Vec<Reference> },
    #[ask(Reply::Accounts(PageResponse<Account>))]
    #[tool_query(description = "Every account's whole record, a page at a time.", example = examples::list)]
    List { page: PageRequest },
    #[ask(Reply::Accounts(PageResponse<Account>))]
    #[tool_query(description = "The program accounts an account manages, its agents among them, each whole, a page at a time.", example = examples::managed)]
    Managed {
        by: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Answers(Option<Ownership>))]
    #[tool_query(description = "Whom a program account answers: anyone until it was narrowed; null for an account that is no program account.", example = examples::answers)]
    Answers { account: AccountNumber },
    #[ask(Reply::Hears(bool))]
    #[tool_query(description = "Whether a program account takes a message from the account from: its manager always, others as Answers says. Ask it when an agent is silent to one person alone.", example = examples::hears)]
    Hears {
        account: AccountNumber,
        from: AccountNumber,
    },
    #[ask(Reply::Narrowed(PageResponse<(AccountNumber, Ownership)>))]
    #[tool_query(description = "Every program account that was narrowed, with whom it answers, in number order a page at a time. One not listed answers anyone.", example = examples::narrowed)]
    Narrowed { page: PageRequest },
    #[ask(Reply::Status(Option<Status>))]
    #[tool_query(description = "An account's status line and who set it, or null.", example = examples::status)]
    Status { account: AccountNumber },
    #[ask(Reply::RemovalAgreements(Vec<RemovalAgreement>))]
    #[tool_query(description = "The removals of a senior key an account's keys have agreed to and that have not happened yet: each the key to remove and the key that agreed. Signed by a device that the account's recovery words or a passkey let in, it also names that key for each key older than the device, since it agrees with whatever the device removes.", example = examples::removal_agreements)]
    RemovalAgreements { account: AccountNumber },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account a query signed by this key reads as: the account a key acts as (as OfKey, refused while that account does not act), or a reader key's account while it acts; null for any other key.", example = examples::reads_as)]
    ReadsAs { key: Vec<u8> },
    #[ask(Reply::ReaderKeys(PageResponse<ReaderKey>))]
    #[tool_query(description = "An account's reader keys, a page at a time.", example = examples::reader_keys)]
    ReaderKeys {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account identity issued the user account of the network over link, null before crosspond took a packet of theirs.", example = examples::of_foreign)]
    OfForeign {
        link: LinkId,
        account: AccountNumber,
    },
    #[ask(Reply::Numbers { numbers: Vec<AccountNumber>, next: Option<AccountNumber> })]
    #[tool_query(description = "The accounts identity issued users of the network over link who go by name, ascending by number after after, at most limit of them; next is where to go on.", example = examples::foreign_named)]
    ForeignNamed {
        link: LinkId,
        name: String,
        after: Option<AccountNumber>,
        limit: u32,
    },
    #[ask(Reply::Device(Option<Device>))]
    #[tool_query(description = "A signing key's device record: its account, kind and one entry per program that keeps device keys on it, or null.", example = examples::device)]
    Device { key: Vec<u8> },
    #[ask(Reply::Devices(PageResponse<Device>))]
    #[tool_query(description = "An account's device records, a page at a time: what each device keeps for sealed conversations. A device with no record here may still act as the account: the keys that act as it, each with its label, are in Get, and RemoveKey takes away a lost one's.", example = examples::devices)]
    Devices {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account of whoever founded the network, or null where its founding named nobody.", example = examples::founder)]
    Founder = 22,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Labels of identity links, sorted and deduplicated, a page at a time: an account link [account] reads as the account's name; null for an account that does not exist or a path that names none. An omitted limit returns one reference; resume the same paths with next.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Being(Option<Being>))]
    #[tool_query(description = "What an account is, as readers built before Crossing know it: a person, an agent with its standing, or a program, as which a computer's and a resource's read too; null for no account, and for another network's before its first card.", example = examples::being)]
    Being { number: AccountNumber },
    #[ask(Reply::HomeCard(Option<HomeCard>))]
    #[tool_query(description = "Crossing in the shape networks built before it read, for this network's own accounts alone; null for any other.", example = examples::home_card)]
    HomeCard { number: AccountNumber },
    #[ask(Reply::DeviceGroup(Option<DeviceGroup>))]
    #[tool_query(description = "An account's current device group for program: its generation, group id, epoch, leaves (each device's key, MLS key and the epoch it was added at, null where a leaf is blank), whether it is behind (a key or an entry of one of its devices left since its last commit), and the account's MLS key with its sealed secret and whether it is retired; null before the account founds one.", example = examples::device_group)]
    DeviceGroup {
        program: ProgramId,
        account: AccountNumber,
    },
    #[ask(Reply::AccountLeaves(Vec<Option<AccountLeaf>>))]
    #[tool_query(description = "What a program that seats accounts as one leaf each asks, in one read for every account of a group: for each of accounts, in the order given, its current device group for program: its generation and epoch, whether it is behind, the account's live MLS key (null while none is set or it is retired), and whether device holds a live leaf of that group, so acts for the account; null for an account with no device group here. An empty device asks of no device. For an account of a linked network it answers the key its network's last card gave for the protocol program fills, at generation and epoch 0, and null where the card gave none.", example = examples::account_leaves)]
    AccountLeaves {
        program: ProgramId,
        accounts: Vec<AccountNumber>,
        device: Vec<u8>,
    },
    #[ask(Reply::Sealed(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "A device group's commits from epoch from, each with the epoch it was made on, at most limit: what a device applies to follow its account's group.", example = examples::device_group_commits)]
    DeviceGroupCommits {
        program: ProgramId,
        account: AccountNumber,
        generation: u64,
        from: u64,
        limit: u32,
    },
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[tool_query(description = "The welcome of the commit made on epoch of a device group, or null: what a device that commit added joins by.", example = examples::device_group_welcome)]
    DeviceGroupWelcome {
        program: ProgramId,
        account: AccountNumber,
        generation: u64,
        epoch: u64,
    },
    #[ask(Reply::KeyPackages(Vec<(Vec<u8>, Option<Vec<u8>>)>))]
    #[tool_query(description = "For each device key, a KeyPackage it offers under its live entry for program (a one-time one while any is left, else its last-resort one), or null.", example = examples::device_key_packages)]
    DeviceKeyPackages {
        program: ProgramId,
        devices: Vec<Vec<u8>>,
    },
    #[ask(Reply::Sealed(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "A device group's archive key chain from epoch from, at most limit: at each epoch the key of the epoch before, sealed under its own; at epoch 0 what the founder carried over from earlier generations, absent when it carried nothing.", example = examples::device_group_chain)]
    DeviceGroupChain {
        program: ProgramId,
        account: AccountNumber,
        generation: u64,
        from: u64,
        limit: u32,
    },
    #[ask(Reply::SharedSecret(Option<SharedSecret>))]
    #[tool_query(description = "The secret an account's devices keep under name for program: the generation and epoch of the device group whose archive key seals it, and its sealed bytes; null while none is kept under that name.", example = examples::shared_secret)]
    SharedSecret {
        program: ProgramId,
        account: AccountNumber,
        name: [u8; 32],
    },
    #[ask(Reply::Departed(u64))]
    #[tool_query(description = "How many times a key or a device entry of account stopped acting for it: a key removed or dropped with a revoked account, and a device entry replaced or retired. A reader keeps the number it saw and reads it again: a larger one means something that acted for the account then acts no more.", example = examples::departed)]
    Departed { account: AccountNumber },
    #[ask(Reply::Departures(Vec<u64>))]
    #[tool_query(description = "Departed for each of accounts, in their order, in one read: what a program that keeps a group of several accounts' devices compares with the numbers it kept at that group's last commit.", example = examples::departures)]
    Departures { accounts: Vec<AccountNumber> },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "Who made the invite a key names, while it stands; null once it was used or withdrawn, was never made, or while its maker is suspended or revoked.", example = examples::invite_of)]
    Invite { key: Vec<u8> },
    #[ask(Reply::Invites(PageResponse<Vec<u8>>))]
    #[tool_query(description = "The keys of the invites maker made that were neither used nor withdrawn, a page at a time: what WithdrawInvite takes. They let nobody in while maker is suspended or revoked. A person's own stand under that person's number.", example = examples::invites)]
    Invites {
        maker: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Device(Option<Device>))]
    #[tool_query(description = "A signing key's device record with only the entry that serves program: the newest under program's id or one it was renamed from or to; null when the key keeps no such entry.", example = examples::device_entry)]
    DeviceEntry { key: Vec<u8>, program: ProgramId },
    #[ask(Reply::Devices(PageResponse<Device>))]
    #[tool_query(description = "An account's device records, a page at a time, each with only the entry that serves program across renames (none where it keeps none). The keys that act as the account, each under its device's label, are in Get.", example = examples::device_entries)]
    DeviceEntries {
        account: AccountNumber,
        program: ProgramId,
        page: PageRequest,
    },
    #[ask(Reply::RecoveryKeys(PageResponse<RecoveryKey>))]
    #[tool_query(description = "The keys of account that published a sealing key (PublishRecoveryKey), a page at a time: each key, its scheme, its sealing key and when it published it.", example = examples::recovery_keys)]
    RecoveryKeys {
        account: AccountNumber,
        page: PageRequest,
    } = 40,
    #[ask(Reply::RecoveryKeys(PageResponse<RecoveryKey>))]
    #[tool_query(description = "The recovery keys of account that nothing is sealed to yet of the current epoch of its device group for program, a page at a time: what a device of the group seals to next (SealToRecoveryKey). None while the account has no such group. A page may hold fewer than it asked for, or none, and still have a next.", example = examples::recovery_keys_to_seal)]
    RecoveryKeysToSeal {
        program: ProgramId,
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::RecoverySeals(PageResponse<RecoverySeal>))]
    #[tool_query(description = "What is sealed to a recovery key, a page at a time: for each program and each generation of the account's device group there, the newest epoch sealed and the sealed archive key of that epoch.", example = examples::recovery_seals)]
    RecoverySeals { key: Vec<u8>, page: PageRequest },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account a key was first on, for good: it stays that account's after the key leaves it, and whichever account the key joins later. Null for a key no account held, and for one that changed accounts before identity recorded this. What a permission given to a key belongs to.", example = examples::first_account_of)]
    FirstAccountOf { key: Vec<u8> },
    #[ask(Reply::Crossing(Option<Open<Crossing>>))]
    #[tool_query(description = "What a network tells the networks linked to it of an account, this network's or another's: its name, picture, when it changed there and what it is (a person, an agent, a computer or a resource, each with its standing, or a program). A kind this network's code does not know reads as unknown. Null for no account, and for another network's before its first card.", example = examples::crossing)]
    Crossing { number: AccountNumber },
    #[ask(Reply::Asking(Option<Open<Asking>>))]
    #[tool_query(description = "The request to join an account that stands at place: its number, the key that asks, the key's scheme, its device's hello, and how many answers it took of those it takes; null where none stands. A device whose request is at its place no more was let in, took it back, asked again or lost the place to a later request.", example = examples::asking)]
    Asking { place: u64 },
    #[ask(Reply::AskingAnswers(Vec<Open<AskingAnswer>>))]
    #[tool_query(description = "The answers a request to join took, in the order they came, from the from-th (0 the first), at most limit; none once the request ended.", example = examples::asking_answers)]
    AskingAnswers { request: u64, from: u32, limit: u32 },
    #[ask(Reply::Acts(Acting))]
    #[tool_query(description = "Whether key acts for account: now, until the height it stopped at (removed, or the account suspended or revoked), or never. For a program that settles later what the key signed before.", example = examples::acts)]
    Acts {
        account: AccountNumber,
        key: Vec<u8>,
    },
    #[ask(Reply::Statuses(PageResponse<Open<Stated>>))]
    #[tool_query(description = "Every account that has a status line, with who set it, in number order a page at a time. Beside one name, ask Status.", example = examples::statuses)]
    Statuses { page: PageRequest },
    #[ask(Reply::Blocks(Vec<bool>))]
    #[tool_query(description = "For each pair (by, account), in the order given, whether by blocks account: what a program asks before it delivers something from one account to others.", example = examples::blocks)]
    Blocks {
        pairs: Vec<(AccountNumber, AccountNumber)>,
    },
    #[ask(Reply::Blocked(PageResponse<(AccountNumber, Card)>))]
    #[tool_query(description = "The accounts an account blocks, each with its card, in number order, a page at a time.", example = examples::blocked)]
    Blocked {
        by: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Operates(bool))]
    #[tool_query(description = "Whether an account operates the network: whether it is in the group ownership names as the network's owners. False for everyone while none is named.", example = examples::operates)]
    Operates { account: AccountNumber },
    #[ask(Reply::Operators(PageResponse<AccountNumber>))]
    #[tool_query(description = "The accounts that operate the network, a page at a time: who may suspend an account without a vote, and whom a report reaches.", example = examples::operators)]
    Operators { page: PageRequest },
    #[ask(Reply::Standings(Vec<Option<Standing>>))]
    #[tool_query(description = "For each account, in the order given, whether it acts, is suspended or is revoked, a user's as well as a program account's; null for no account.", example = examples::standings)]
    Standings { accounts: Vec<AccountNumber> },
    #[ask(Reply::Faces(Vec<Option<Open<Face>>>))]
    #[tool_query(description = "What to show of each account, in the order asked, null where there is none: number, name, picture (or the one the network lends it), kind, whether it is revoked, what it is, for a program account that was narrowed whom it answers, its pictures for each look (SetLook), and home, for another network's account what this network calls that network. Say such an account by both, harbor/mina, or link 4/mina where home is null: mina alone may be somebody here. No keys: Get has the whole record.", example = examples::faces)]
    Faces { accounts: Vec<AccountNumber> },
    #[ask(Reply::Found(PageRows<Open<Face>>))]
    #[tool_query(description = "The accounts a word of whose name starts with starts, whatever its case, a page at a time, each as Faces shows it; every account by its name where starts is empty. In a script written without spaces any letter starts a word: 철수 finds 김철수. Another network's are found by its name or theirs, harbor/mina. The accounts of programs, resources and computers come only with programs true, a revoked one never.", example = examples::named)]
    Named {
        starts: String,
        programs: bool,
        page: PageRequest,
    },
    #[ask(Reply::Found(PageRows<Open<Face>>))]
    #[tool_query(description = "The program accounts whose script calls program, by any id it had, in number order a page at a time, each as Faces shows it, a revoked one among them.", example = examples::run_by)]
    RunBy {
        program: ProgramId,
        page: PageRequest,
    },
    #[ask(Reply::Found(PageRows<Open<Face>>))]
    #[tool_query(description = "This network's accounts of one sort, in number order a page at a time, each as Faces shows it: person, agent, computer, program (a resource's among them), or linked, those of other networks seen here. A revoked one is in none.", example = examples::among)]
    Among { sort: Sort, page: PageRequest },
    #[ask(Reply::Count(u64))]
    #[tool_query(description = "How many accounts Among pages through for a sort.", example = examples::count)]
    Count { sort: Sort },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account of the resource program keeps as kind and id, or null before program asked for one (ResourceAccount). A revoked one is still answered, since the resource never gets another.", example = examples::of_resource)]
    OfResource {
        program: ProgramId,
        kind: String,
        id: String,
    },
    #[ask(Reply::BoundTo(Option<Open<ResourceAddress>>))]
    #[tool_query(description = "The resource an account is the account of: the program that keeps it, by the id it runs under now, and the kind and id that program knows it by; null for any other account.", example = examples::bound_to)]
    BoundTo { account: AccountNumber },
    #[ask(Reply::StandIns(PageResponse<StandIn>))]
    #[tool_query(description = "The faces the network lends its people and agents that set no picture (SetStandIns), in order, a page at a time.", example = examples::stand_ins)]
    StandIns { page: PageRequest },
    #[ask(Reply::LinksFound(::store::found::Found))]
    #[tool_query(description = "For a search over every program: the people and agents, here and on linked networks, whose name has a word that starts with text, each as its link, its name and what it is. A page may hold fewer than its limit, or none, and still have next. Named asks the same of this program alone.", example = examples::links_found)]
    LinksFound(::store::found::LinksFound),
    #[ask(Reply::ActsFor(bool))]
    #[tool_query(description = "Whether an account acts for any of any_of now: it is one of them, or one of them manages it, however many managers up, as a person does each agent of theirs and each agent those make. An agent handed to a manager who hasn't said they want it (SetManager) acts for nobody above it. Every account on the way up to that one has to act itself, so an agent under a paused one acts for nobody above that one. False for an account nobody holds.", example = examples::acts_for)]
    ActsFor {
        account: AccountNumber,
        any_of: Vec<AccountNumber>,
    },
    #[ask(Reply::NodeInvite(Option<Open<NodeInvite>>))]
    #[tool_query(description = "Whose computer an invite made with InviteNode brings in, and whether that owner is asked before it is theirs. Null for a person's invite, once it was used or withdrawn, and while its maker is suspended or revoked.", example = examples::node_invite)]
    NodeInvite { key: Vec<u8> },
    #[ask(Reply::LastLeft(Vec<Option<u64>>))]
    #[tool_query(description = "For each of keys, an account and a generation of its device group for program: the height at which a key last left that account that could open that generation, or null. It could if it ever held a leaf of that generation or a later one, if recovery words that opened one let it in, or if it was such words itself. A program that keeps something sealed to an account's MLS key asks it to say whether somebody who is gone could have opened that: yes where the height is at or after the one it was sealed at. An account key that is retired says less, since any key that leaves an account with recovery words retires it.", example = examples::last_left)]
    LastLeft {
        program: ProgramId,
        keys: Vec<(AccountNumber, u64)>,
    },
    #[ask(Reply::Entrusted(PageResponse<Open<Entrusted>>))]
    #[tool_query(description = "What a person lets others do as them (Entrust), a page at a time: to whom, which op of which program, since when, and whether it stands now. It does not while either account is stopped, once somebody else came to be the last one above the agent entrusted, and for owners while the network names none.", example = examples::entrusted)]
    Entrusted {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Entrusted(PageResponse<Open<Entrusted>>))]
    #[tool_query(description = "What an account may do as other people, and as whom, a page at a time: what they entrusted to it (Entrust). ActFor sends such an op; valset casts an entrusted vote itself as the account asks for one. What stands for whoever owns the network is under owners, and is yours while Operates says so of you.", example = examples::entrusted_to)]
    EntrustedTo { to: Holder, page: PageRequest },
    #[ask(Reply::MayActFor(Vec<AccountNumber>))]
    #[tool_query(description = "Those of accounts that an account may do one op as now, because they entrusted it with that op: itself or as one of the network's owners.", example = examples::may_act_for)]
    MayActFor {
        by: AccountNumber,
        op: NamedOp,
        accounts: Vec<AccountNumber>,
    },
    #[ask(Reply::DoneFor(PageResponse<Open<DoneFor>>))]
    #[tool_query(description = "What was sent as a person by those they entrusted it to, newest first, a page at a time: which op of which program, who had it sent, and when. An op is listed as it is sent, whatever becomes of the work it starts; one refused at once is not.", example = examples::done_for)]
    DoneFor {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "For a program that runs an op now and must know whether its sender acts in person: who had the op sent as them (ActFor), by the ticket of the call it answers (its cause); null where nobody did. identity_contract's had_it_sent asks it.", example = examples::sent_by)]
    SentBy { ticket: u64 },
    #[ask(Reply::Sent(Vec<Open<DoneFor>>))]
    #[tool_query(description = "Of ops a screen or a record names by their sender, the program they went to and the height they ran at, those that somebody else had sent as that person (ActFor), each naming who did. What the sender did in person is absent.", example = examples::had_sent)]
    HadSent { ops: Vec<SentAt> },
    // 72 and 73 answered those links.
    #[ask(Reply::AgreedAhead(Option<Open<AgreedAhead>>))]
    #[tool_query(description = "Whose requests a person agreed to ahead (AgreeAhead): the accounts they named, which alone are covered, whether each counts now, which of those named it is an agent under, and since when. null where the person is asked each time.", example = examples::agreed_ahead)]
    AgreedAhead { account: AccountNumber } = 74,
    #[ask(Reply::MayActFor(Vec<AccountNumber>))]
    #[tool_query(description = "Those of accounts who agreed ahead to whatever by asks of them (AgreeAhead): those who named by itself, where it is not stopped and the same account still decides what it does.", example = examples::agreed_to)]
    AgreedTo {
        by: AccountNumber,
        accounts: Vec<AccountNumber>,
    },
    #[ask(Reply::MayActFor(Vec<AccountNumber>))]
    #[tool_query(description = "The agents under those accounts that act for them now, through however many managers; one that was handed over unasked is not among them. AgreeAhead covers only whom it names, so ask this where a person means all their agents, or all of somebody else's, and name what it answers.", example = examples::to_name)]
    ToName { under: Vec<AccountNumber> },
    #[ask(Reply::EphemeralKey(Option<Open<EphemeralKey>>))]
    #[tool_query(description = "What an ephemeral key opens now to whoever holds it, by the key, with who opened it (null for the validators' vote), when, and until when. What a program that shows a thing outside asks about the key a query is signed by. Null for a key that opens nothing now: one that ended or was removed, one that never was, one whose opener is suspended or revoked, and, on a network that answers its own alone, any the validators' vote did not open.", example = examples::ephemeral_key)]
    EphemeralKey { key: Vec<u8> },
    #[ask(Reply::EphemeralKeys(PageRows<Open<ListedKey>>))]
    #[tool_query(description = "The ephemeral keys of one thing, the one that ends last first, so that those that ended come after all that may open it, or with place null of everything here, thing by thing, a page at a time, each with whether it opens the thing now: false for one that ended by itself (until says when), for one whose opener is suspended or revoked, and, on a network that answers its own alone, for any the validators' vote did not open.", example = examples::ephemeral_keys)]
    EphemeralKeys {
        place: Option<ResourceAddress>,
        page: PageRequest,
    },
    #[ask(Reply::Opens(Option<Open<Opens>>))]
    #[tool_query(description = "Which program to ask with a key somebody was handed, and until when it opens something there: for whoever holds one and has no account, and for the client they use, so a network that answers its own alone answers it too. It doesn't say which thing: that program does, by what it shows. Null for a key that opens nothing now, whatever the reason.", example = examples::opens)]
    Opens { key: Vec<u8> },
    #[ask(Reply::ShownOutside(bool))]
    #[tool_query(description = "Whether an ephemeral key opens this thing now, so that somebody with no account reads it: what a screen that shows the thing says to everyone here. EphemeralKeys lists the keys, those that open nothing now too.", example = examples::shown_outside)]
    ShownOutside { place: ResourceAddress },
    #[ask(Reply::KeysGone(Vec<u64>))]
    #[tool_query(description = "For each of accounts, in their order, how many keys it had and has no more: signing keys that left it, removed or gone as it was revoked, and sealing keys its recovery words replaced (PublishRecoveryKey). The number rises in the very op that takes the key, and never falls. Keep it beside something that an account's keys can open, and compare it as you hand that out: a larger one now means that somebody who has it may be on the account no longer. A key that leaves and comes back counts too, and an account with none gone, or no such account, answers 0. key-gone is announced at the account as it rises.", example = examples::keys_gone)]
    KeysGone { accounts: Vec<AccountNumber> },
    #[ask(Reply::Guards(PageResponse<Key>))]
    #[tool_query(description = "The guards of an account, a page at a time: the keys of it that sign only once its person was checked (AddGuard), each with its label. Empty for an account that has none, whose every key signs whatever the account does.", example = examples::guards)]
    Guards {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::MayCount(bool))]
    #[tool_query(description = "Whether an op that counts goes through signed by key, a key of account: true where the account has no guard or the key is one. What a program asks before an op of its own that counts (identity_contract::by_guard).", example = examples::may_count)]
    MayCount {
        account: AccountNumber,
        key: Vec<u8>,
    },
}

/// An invite that adds a computer as it was made: its key; `join`, the command the computer runs
/// with the invite's text after it in single quotes, which runs the script of whoever publishes the
/// Ducktape used here and names in `--through` the validators that registered a web address; and
/// `line`, that command and text whole, where the network made the secret, which only its maker can
/// write otherwise.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ComputerInvite {
    pub key: Vec<u8>,
    pub join: String,
    pub line: Option<String>,
}

/// Whose computer an invite made for one brings in, and whether they say yes before it is theirs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NodeInvite {
    pub owner: AccountNumber,
    pub asks: bool,
}

/// Whether a key acts for an account, and if it did, the height it stopped at: `Until` a height
/// means it still acted at every block before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Acting {
    Now,
    Until(u64),
    Never,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    /// The identity role's replies (`identity_contract::Reply`), first
    /// and in its order.
    Number(Option<AccountNumber>),
    Profile(Option<Profile>),
    Profiles {
        profiles: Vec<Profile>,
        next: Option<AccountNumber>,
    },
    Account(Option<Account>),
    Generation(u64),
    Resolved(Vec<Option<AccountNumber>>),
    Accounts(PageResponse<Account>),
    Answers(Option<Ownership>),
    Hears(bool),
    Narrowed(PageResponse<(AccountNumber, Ownership)>),
    Status(Option<Status>),
    RemovalAgreements(Vec<RemovalAgreement>),
    ReaderKeys(PageResponse<ReaderKey>),
    Numbers {
        numbers: Vec<AccountNumber>,
        next: Option<AccountNumber>,
    },
    Device(Option<Device>),
    Devices(PageResponse<Device>),
    LinkPreviews(::store::labels::Labels) = 17,
    Being(Option<Being>),
    HomeCard(Option<HomeCard>),
    DeviceGroup(Option<DeviceGroup>),
    AccountLeaves(Vec<Option<AccountLeaf>>),
    Sealed(Vec<(u64, Vec<u8>)>),
    Welcome(Option<Vec<u8>>),
    KeyPackages(Vec<(Vec<u8>, Option<Vec<u8>>)>),
    Departed(u64),
    SharedSecret(Option<SharedSecret>),
    Departures(Vec<u64>),
    Invites(PageResponse<Vec<u8>>),
    RecoveryKeys(PageResponse<RecoveryKey>) = 30,
    RecoverySeals(PageResponse<RecoverySeal>),
    Crossing(Option<Open<Crossing>>),
    Asking(Option<Open<Asking>>),
    AskingAnswers(Vec<Open<AskingAnswer>>),
    Acts(Acting),
    Statuses(PageResponse<Open<Stated>>),
    Blocks(Vec<bool>),
    Blocked(PageResponse<(AccountNumber, Card)>),
    Operates(bool),
    Operators(PageResponse<AccountNumber>),
    Standings(Vec<Option<Standing>>),
    Faces(Vec<Option<Open<Face>>>),
    Found(PageRows<Open<Face>>),
    Count(u64),
    BoundTo(Option<Open<ResourceAddress>>),
    StandIns(PageResponse<StandIn>),
    LinksFound(::store::found::Found),
    ActsFor(bool),
    NodeInvite(Option<Open<NodeInvite>>),
    LastLeft(Vec<Option<u64>>),
    Entrusted(PageResponse<Open<Entrusted>>),
    MayActFor(Vec<AccountNumber>),
    DoneFor(PageResponse<Open<DoneFor>>),
    Sent(Vec<Open<DoneFor>>),
    // 55 and 56 were their answers.
    AgreedAhead(Option<Open<AgreedAhead>>) = 57,
    EphemeralKey(Option<Open<EphemeralKey>>),
    EphemeralKeys(PageRows<Open<ListedKey>>),
    Opens(Option<Open<Opens>>),
    ShownOutside(bool),
    KeysGone(Vec<u64>),
    Guards(PageResponse<Key>),
    MayCount(bool),
}

/// What the identity role says about an account a program is asked to name.
pub trait RequireAccount {
    fn holds_account(&self, number: AccountNumber) -> Result<bool, program::Error>;

    fn require_account(&self, number: AccountNumber) -> Result<(), program::Error> {
        match self.holds_account(number)? {
            true => Ok(()),
            false => Err(program::invalid(format!("there is no account {number}"))),
        }
    }
}

impl RequireAccount for program::QueryCtx {
    fn holds_account(&self, number: AccountNumber) -> Result<bool, program::Error> {
        Ok(profile_of(self, number)?.is_some())
    }
}

fn profile_of(
    ctx: &program::QueryCtx,
    number: AccountNumber,
) -> Result<Option<Profile>, program::Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::Profile { number })? {
        Reply::Profile(profile) => Ok(profile),
        _ => Err(program::unexpected_reply(
            &identity,
            "Profile",
            &"another reply",
        )),
    }
}

pub fn face_of(
    ctx: &program::QueryCtx,
    number: AccountNumber,
) -> Result<Option<Face>, program::Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let accounts = vec![number];
    match ctx.query::<Query, Reply>(&identity, &Query::Faces { accounts })? {
        Reply::Faces(faces) => Ok(faces.into_iter().flatten().find_map(|face| face.read())),
        _ => Err(program::unexpected_reply(
            &identity,
            "Faces",
            &"another reply",
        )),
    }
}

/// What the identity role calls an account, as a person reads it.
pub trait CallsAccount {
    fn called(&self, number: AccountNumber) -> Result<String, program::Error>;

    /// With its number beside the name wherever another account goes by the same one: for a reader who
    /// is to say yes to something for it.
    fn called_apart(&self, number: AccountNumber) -> Result<String, program::Error>;
}

impl CallsAccount for program::QueryCtx {
    fn called(&self, number: AccountNumber) -> Result<String, program::Error> {
        let face = face_of(self, number)?.map(|face| face.called());
        Ok(face.unwrap_or_else(|| format!("account {number}")))
    }

    fn called_apart(&self, number: AccountNumber) -> Result<String, program::Error> {
        let called = self.called(number)?;
        let identity = self.env().role(abi::role::IDENTITY)?.clone();
        let asked = Query::Named {
            starts: called.clone(),
            programs: true,
            page: first_two(),
        };
        let found = match self.query::<Query, Reply>(&identity, &asked)? {
            Reply::Found(found) => found,
            other => return Err(program::unexpected_reply(&identity, "Named", &other)),
        };
        let found = found.items.iter().filter_map(Open::read);
        Ok(told_apart(called, number, found))
    }
}

/// The page of `Query::Named` that shows whether two accounts go by one name: those with the whole name
/// come first in it.
pub fn first_two() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(2),
    }
}

/// `called`, with its number where one of those `found` by that name is another account.
pub fn told_apart(
    called: String,
    number: AccountNumber,
    found: impl IntoIterator<Item = Face>,
) -> String {
    let name = name::key(&called);
    let mut others = found.into_iter().filter(|face| face.number != number);
    match others.any(|face| name::key(&face.called()) == name) {
        true => name_and_number(&called, number),
        false => called,
    }
}

/// Whom a refusal for want of an account's signature sends the refused to.
pub trait AsksAccount {
    fn why_nobody_signs(&self, number: AccountNumber) -> Result<Option<String>, program::Error>;

    /// Whether a program acts as it, so what it does for somebody it does as itself: a computer's
    /// account is no agent.
    fn is_an_agent(&self, number: AccountNumber) -> Result<bool, program::Error>;

    fn ask_account_to_sign(
        &self,
        number: AccountNumber,
        what: &str,
    ) -> Result<String, program::Error>;
}

impl AsksAccount for program::QueryCtx {
    fn why_nobody_signs(&self, number: AccountNumber) -> Result<Option<String>, program::Error> {
        let held = profile_of(self, number)?;
        Ok(held.and_then(|held| nobody_signs_for(number, &held.kind)))
    }

    fn is_an_agent(&self, number: AccountNumber) -> Result<bool, program::Error> {
        let kind = profile_of(self, number)?.map(|held| held.kind);
        Ok(match kind {
            Some(Kind::Program { category, .. }) => category != Category::Computer,
            Some(Kind::User | Kind::System(_) | Kind::Foreign { .. }) | None => false,
        })
    }

    fn ask_account_to_sign(
        &self,
        number: AccountNumber,
        what: &str,
    ) -> Result<String, program::Error> {
        let held = profile_of(self, number)?;
        let nobody = held
            .as_ref()
            .and_then(|held| nobody_signs_for(number, &held.kind));
        Ok(nobody.unwrap_or_else(|| {
            let name = held.map(|held| held.name).unwrap_or_default();
            let signer = name_and_number(&name, number);
            self.env().ask_to_sign(&signer, what)
        }))
    }
}

/// What the identity role says of who blocks whom and who operates the network.
pub trait Moderation {
    fn those_who_block(
        &self,
        account: AccountNumber,
        among: impl IntoIterator<Item = AccountNumber>,
    ) -> Result<BTreeSet<AccountNumber>, program::Error>;

    fn those_blocked_by(
        &self,
        by: AccountNumber,
        among: impl IntoIterator<Item = AccountNumber>,
    ) -> Result<BTreeSet<AccountNumber>, program::Error>;

    fn blocks_anyone(&self, by: AccountNumber) -> Result<bool, program::Error>;

    fn operates_the_network(&self, account: AccountNumber) -> Result<bool, program::Error>;
}

impl Moderation for program::QueryCtx {
    fn those_who_block(
        &self,
        account: AccountNumber,
        among: impl IntoIterator<Item = AccountNumber>,
    ) -> Result<BTreeSet<AccountNumber>, program::Error> {
        let pairs = among.into_iter().map(|by| (by, account)).collect();
        let held = blocks_held(self, pairs)?;
        Ok(held.into_iter().map(|(by, _)| by).collect())
    }

    fn those_blocked_by(
        &self,
        by: AccountNumber,
        among: impl IntoIterator<Item = AccountNumber>,
    ) -> Result<BTreeSet<AccountNumber>, program::Error> {
        let pairs = among.into_iter().map(|account| (by, account)).collect();
        let held = blocks_held(self, pairs)?;
        Ok(held.into_iter().map(|(_, blocked)| blocked).collect())
    }

    fn blocks_anyone(&self, by: AccountNumber) -> Result<bool, program::Error> {
        let identity = self.env().role(abi::role::IDENTITY)?.clone();
        let page = PageRequest::first(1);
        match self.query::<Query, Reply>(&identity, &Query::Blocked { by, page })? {
            Reply::Blocked(blocked) => Ok(!blocked.items.is_empty()),
            other => Err(program::unexpected_reply(&identity, "Blocked", &other)),
        }
    }

    fn operates_the_network(&self, account: AccountNumber) -> Result<bool, program::Error> {
        let identity = self.env().role(abi::role::IDENTITY)?.clone();
        let asked = Query::Operates { account };
        match self.query::<Query, Reply>(&identity, &asked)? {
            Reply::Operates(operates) => Ok(operates),
            other => Err(program::unexpected_reply(&identity, "Operates", &other)),
        }
    }
}

fn blocks_held(
    ctx: &program::QueryCtx,
    pairs: BTreeSet<(AccountNumber, AccountNumber)>,
) -> Result<Vec<(AccountNumber, AccountNumber)>, program::Error> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let pairs: Vec<_> = pairs.into_iter().collect();
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::Blocks {
        pairs: pairs.clone(),
    };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Blocks(held) => Ok(pairs
            .into_iter()
            .zip(held)
            .filter_map(|(pair, held)| held.then_some(pair))
            .collect()),
        other => Err(program::unexpected_reply(&identity, "Blocks", &other)),
    }
}

/// Whom a query is read for: the chain itself, or the account its signing key acts or reads as,
/// or its asking program's own account, or the account the asking program runs and names in its
/// query (`program::reads_for`); `None` for no account, and for one that program does not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The chain itself, which reads everything.
    Chain,
    /// An account, or none.
    Account(Option<AccountNumber>),
    /// Somebody with no account who holds the secret of an ephemeral key: they read the one thing of
    /// the asked program that it is for, and else what anybody does.
    Ephemeral(EphemeralKey),
}

impl Reading {
    pub fn sees(&self, owner: Option<AccountNumber>) -> bool {
        owner.is_none() || *self == Reading::Chain || self.account() == owner
    }

    pub fn account(&self) -> Option<AccountNumber> {
        match self {
            Reading::Chain | Reading::Ephemeral(_) => None,
            Reading::Account(account) => *account,
        }
    }
}

/// Whom the identity role says a query is read for, or a key reads as.
pub trait ReadingAccount {
    fn reading(&self) -> Result<Reading, program::Error>;
    fn key_reads_as(&self, key: &[u8]) -> Result<Option<AccountNumber>, program::Error>;
}

impl ReadingAccount for program::QueryCtx {
    fn reading(&self) -> Result<Reading, program::Error> {
        let account = match (&self.env().origin, self.reads_for()) {
            (program::Origin::Root, _) => return Ok(Reading::Chain),
            (program::Origin::Signed(key), _) => match self.key_reads_as(key)? {
                None => return ephemeral::read_by(self, key),
                account => account,
            },
            (program::Origin::Program(asking), Some(account)) => {
                let program = asking.clone();
                account_asked(self, Query::Runs { program, account })?
            }
            (program::Origin::Program(asking), None) => {
                let program = asking.clone();
                account_asked(self, Query::OfProgram { program })?
            }
        };
        Ok(Reading::Account(account))
    }

    fn key_reads_as(&self, key: &[u8]) -> Result<Option<AccountNumber>, program::Error> {
        if key.is_empty() {
            return Ok(None);
        }
        account_asked(self, Query::ReadsAs { key: key.to_vec() })
    }
}

fn account_asked(
    ctx: &program::QueryCtx,
    asked: Query,
) -> Result<Option<AccountNumber>, program::Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &asked) {
        Ok(Reply::Number(number)) => Ok(number),
        Ok(other) => Err(program::unexpected_reply(&identity, "Number", &other)),
        Err(refused) if refused.code == program::code::UNAUTHORIZED => Ok(None),
        Err(fault) => Err(fault),
    }
}

/// The identity program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::IDENTITY);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[cfg(test)]
mod tests {
    use abi::Scheme;

    use super::{Consent, LONGEST_SEALED_CONSENT, Op};

    fn key_and_proof(scheme: Scheme) -> (usize, usize) {
        match scheme {
            Scheme::Ed25519 => (32, 64),
            Scheme::Secp256k1 | Scheme::Secp256r1 => (33, 64),
            Scheme::Bls12381 => (48, 96),
            Scheme::MlDsa65 => (1_952, 3_309),
            Scheme::SlhDsaSha2_192s => (48, 16_224),
        }
    }

    #[test]
    fn the_longest_sealed_consent_is_the_one_of_the_scheme_with_the_longest_proof() {
        const CIPHER_TAG: usize = 16;
        let sealed = |scheme| {
            let (key, proof) = key_and_proof(scheme);
            let consent = Consent {
                key: vec![0; key],
                account: 1,
                expires_at: u64::MAX,
                proof: vec![0; proof],
            };
            abi::encode(&consent).len() + CIPHER_TAG
        };
        let longest = [
            Scheme::Ed25519,
            Scheme::Secp256k1,
            Scheme::Secp256r1,
            Scheme::Bls12381,
            Scheme::MlDsa65,
            Scheme::SlhDsaSha2_192s,
        ]
        .map(sealed)
        .into_iter()
        .max();
        assert_eq!(longest, Some(LONGEST_SEALED_CONSENT));
    }

    #[test]
    fn the_kernels_own_asks_decode_as_no_op_of_identitys() {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: "p".into(),
        };
        let rename = abi::kernel::identity::Ask::RenameProgram {
            from: "p".into(),
            to: "o/p".into(),
        };
        for ask in [register, rename] {
            assert!(abi::decode::<Op>(&abi::encode(&ask)).is_err(), "{ask:?}");
        }
    }
}

pub mod tables {
    use abi::ProgramId;
    use abi::open::Open;
    use store::{Map, Set};

    use crate::{Account, AccountMlsKey, AccountNumber, Crossing, Device, Ownership};

    pub const ACCOUNTS: Map<AccountNumber, Account> = Map::new("a/");
    pub const ANSWERS: Map<AccountNumber, Ownership> = Map::new("answers/");
    pub const OF_KEY: Map<Vec<u8>, AccountNumber> = Map::new("k/");
    pub const DEVICES: Map<Vec<u8>, Device> = Map::new("device/");
    pub const CROSSINGS: Map<AccountNumber, Open<Crossing>> = Map::new("crossing/");
    pub const DEPARTED: Map<AccountNumber, u64> = Map::new("departed/");
    pub const DEVICE_GROUP_GENERATIONS: Map<(ProgramId, AccountNumber), u64> =
        Map::new("device-group-generation/");
    pub const DEVICE_GROUP_CHAINS: Map<(String, u64), Vec<u8>> = Map::new("device-group-chain/");
    pub const ACCOUNT_MLS_KEYS: Map<(ProgramId, AccountNumber), AccountMlsKey> =
        Map::new("account-mls-key/");
    pub const DEVICE_OFFERS: Map<(ProgramId, AccountNumber), u64> = Map::new("device-offers/");
    pub const INVITES: Map<Vec<u8>, AccountNumber> = Map::new("invite/");
    pub const BLOCKS: Set<(AccountNumber, AccountNumber)> = Set::new("blocks/");
}

#[test]
fn an_invites_word_reads_as_a_node_of_any_age_signs_it() {
    let bound = InviteUse {
        network: b"home".to_vec(),
        scheme: Scheme::Ed25519,
        key: vec![7; 32],
    };
    let signed = [&[4, 0, 0, 0][..], b"home", &[0], &[32, 0, 0, 0], &[7; 32]];
    assert_eq!(bound.preimage(), signed.concat());
    assert_eq!(INVITE_NAMESPACE, b"ducktape:identity:invite");
}

#[test]
fn an_ephemeral_keys_secret_signs_the_network_the_thing_the_rights_the_end_and_who_sends_it() {
    let bound = EphemeralUse {
        network: b"home".to_vec(),
        place: ResourceAddress {
            program: "o/pages".into(),
            kind: "page".into(),
            id: "7".into(),
        },
        rights: Rights::Read,
        until: 2,
        by: Some(3),
    };
    let text = |text: &[u8]| [&(text.len() as u32).to_le_bytes(), text].concat();
    let place = [text(b"o/pages"), text(b"page"), text(b"7")].concat();
    let ends = [&[0][..], &2u64.to_le_bytes(), &[1], &3u64.to_le_bytes()].concat();
    let signed = [text(b"home"), place, ends].concat();
    assert_eq!(bound.preimage(), signed);
    assert_eq!(EPHEMERAL_NAMESPACE, b"ducktape:identity:ephemeral");
    let framed = [&[27][..], EPHEMERAL_NAMESPACE, &signed].concat();
    assert_eq!(bound.signed(), framed);
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "Create",
            "CreateAgent",
            "AddKey",
            "RemoveKey",
            "SetName",
            "SetProfile",
            "Suspend",
            "Resume",
            "Revoke",
            "SetOwnership",
            "SetScript",
            "-",
            "-",
            "SetManager",
            "SetStatus",
            "RevokeMany",
            "AddReaderKey",
            "-",
            "Foreign",
            "PublishDeviceEntry",
            "RetireDeviceEntry",
            "ForeignCard",
            "FoundDeviceGroup",
            "CommitDeviceGroup",
            "PublishDeviceKeyPackages",
            "SetAccountMlsKey",
            "ShareSecret",
            "NodeAccount",
            "Invite",
            "WithdrawInvite",
            "CreateInvited",
            "AddKeyInvited",
            "PublishRecoveryKey",
            "SealToRecoveryKey",
            "Crossed",
            "AskToJoin",
            "StopAsking",
            "AnswerAsking",
            "CarryOn",
            "Block",
            "Recrossed",
            "SetLook",
            "AnswerParty",
            "SetAvatar",
            "ResourceAccount",
            "SetBio",
            "NarrowTo",
            "SetStandIns",
            "InviteNode",
            "NodeInvited",
            "Entrust",
            "TakeBack",
            "GiveBack",
            "ActFor",
            "UseEntrusted",
            "-",
            "-",
            "AgreeAhead",
            "AskMeAgain",
            "DoAgreed",
            "AddEphemeralKey",
            "RemoveEphemeralKey",
            "AddGuard",
            "SetGuards",
            "AgreeAheadTo",
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "OfKey",
            "OfProgram",
            "Profile",
            "Profiles",
            "Runs",
            "Get",
            "Generation",
            "Resolve",
            "List",
            "Managed",
            "Answers",
            "Hears",
            "Narrowed",
            "Status",
            "RemovalAgreements",
            "ReadsAs",
            "ReaderKeys",
            "OfForeign",
            "ForeignNamed",
            "Device",
            "Devices",
            "-",
            "Founder",
            "LinkPreviews",
            "Being",
            "HomeCard",
            "DeviceGroup",
            "AccountLeaves",
            "DeviceGroupCommits",
            "DeviceGroupWelcome",
            "DeviceKeyPackages",
            "DeviceGroupChain",
            "SharedSecret",
            "Departed",
            "Departures",
            "Invite",
            "Invites",
            "DeviceEntry",
            "DeviceEntries",
            "-",
            "RecoveryKeys",
            "RecoveryKeysToSeal",
            "RecoverySeals",
            "FirstAccountOf",
            "Crossing",
            "Asking",
            "AskingAnswers",
            "Acts",
            "Statuses",
            "Blocks",
            "Blocked",
            "Operates",
            "Operators",
            "Standings",
            "Faces",
            "Named",
            "RunBy",
            "Among",
            "Count",
            "OfResource",
            "BoundTo",
            "StandIns",
            "LinksFound",
            "ActsFor",
            "NodeInvite",
            "LastLeft",
            "Entrusted",
            "EntrustedTo",
            "MayActFor",
            "DoneFor",
            "SentBy",
            "HadSent",
            "-",
            "-",
            "AgreedAhead",
            "AgreedTo",
            "ToName",
            "EphemeralKey",
            "EphemeralKeys",
            "Opens",
            "ShownOutside",
            "KeysGone",
            "Guards",
            "MayCount",
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Number",
            "Profile",
            "Profiles",
            "Account",
            "Generation",
            "Resolved",
            "Accounts",
            "Answers",
            "Hears",
            "Narrowed",
            "Status",
            "RemovalAgreements",
            "ReaderKeys",
            "Numbers",
            "Device",
            "Devices",
            "-",
            "LinkPreviews",
            "Being",
            "HomeCard",
            "DeviceGroup",
            "AccountLeaves",
            "Sealed",
            "Welcome",
            "KeyPackages",
            "Departed",
            "SharedSecret",
            "Departures",
            "Invites",
            "-",
            "RecoveryKeys",
            "RecoverySeals",
            "Crossing",
            "Asking",
            "AskingAnswers",
            "Acts",
            "Statuses",
            "Blocks",
            "Blocked",
            "Operates",
            "Operators",
            "Standings",
            "Faces",
            "Found",
            "Count",
            "BoundTo",
            "StandIns",
            "LinksFound",
            "ActsFor",
            "NodeInvite",
            "LastLeft",
            "Entrusted",
            "MayActFor",
            "DoneFor",
            "Sent",
            "-",
            "-",
            "AgreedAhead",
            "EphemeralKey",
            "EphemeralKeys",
            "Opens",
            "ShownOutside",
            "KeysGone",
            "Guards",
            "MayCount",
        ]
    );
}
