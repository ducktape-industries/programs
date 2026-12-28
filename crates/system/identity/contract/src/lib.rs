//! The identity program's interface: what an account is and how others read it, the ops the kernel
//! and crosspond send it and the queries it answers.
mod acting;
pub mod examples;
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
pub use acting::{account_of, by_itself, name_and_number, nobody_signs_for};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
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

    /// Whether whoever looks for somebody by name may mean one of these.
    pub fn is_somebody(self) -> bool {
        match self {
            Sort::Person | Sort::Agent | Sort::Linked => true,
            Sort::Program | Sort::Computer => false,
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
    "Who is who on the network. Use it to look up an account by number or name, see whether it is a person or an agent and who manages it, create an agent's account (CreateAgent; it answers nobody until SetScript, and harness's guide has every step), choose whom you or an agent of yours answers and whom not (NarrowTo, AnswerParty), pause an agent (Suspend), get rid of one for good (Revoke) or hand it to someone else (SetManager), give an account its name, bio, status and picture (SetAvatar; SetLook for a second one shown only while it is asleep or at work), block someone (for the sender alone: a person signs their own), invite a person (they make the link themselves, in the app: a press on their own name, or on a phone the Settings tab, shows Invite someone… first), or add or remove a signing key. A program asks it for an account of a resource it keeps, to act as that resource and nothing else. Accounts and who acts as each: users and the keys they hold, program accounts (agents) with their manager, keys and script, the accounts of resources, each acted as by the program that keeps the resource, and each program's own system account."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// A user's account, holding the signing key.
    #[tool_op(ends = at_once, description = "Create a user's account for the signing key, which must hold no account yet; it becomes the account's first key. Refused on a network that answers its own accounts and computers alone (the validators role's QueryPolicy says Closed), where an account takes an invite: CreateInvited. Returns the new account's number.", returns = AccountNumber, example = examples::create)]
    Create { name: String, scheme: Scheme } = 1,
    #[tool_op(ends = at_once, description = "Create a program account of the Agent category that you manage, with no key and no script yet: it answers nobody until SetScript names the program that runs it and the settings file that program reads. One that no program runs and whose every key is a computer's of this network, as the validators role or the halo role lists it, is told as that computer (Computer) for as long as that is so, and is offered nowhere as an agent. The guide of the program that runs agents has every step, up to the check that it runs (harness: network_schema with guide). Any account that acts may. Returns its number.", returns = AccountNumber, example = examples::create_agent)]
    CreateAgent { name: String },
    #[tool_op(ends = at_once, description = "Add the signing key to consent.account: a key already on it signs the consent (Admission under ducktape:identity:consent). Or a program account's manager signs and the new key consents to itself. Never a system account's or a revoked one's. For an account that manages itself or whose manager is revoked, a key already on it consents as for any account; otherwise only the validators' vote, as its manager. A key that is on the account already and sends this again changes nothing.", example = examples::add_key)]
    AddKey {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
    },
    #[tool_op(ends = at_once, description = "Remove a key, as when the device that holds it is lost: Get lists the keys that act as an account, each under the label its device was added with. An account's own key removes itself or a junior one. A junior key asking to remove a senior key records its agreement; the senior key goes once two of the account's other keys have agreed, or one where the account holds only two keys (RemovalAgreements reads what is recorded). Never the last key. A program account's manager removes any of its keys. A key that was on the account and went before changes nothing.", example = examples::remove_key)]
    RemoveKey {
        account: AccountNumber,
        key: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Rename an account: a user or a system account itself, a program account's manager or the account itself; not a revoked account. account names whose name it is: a person who says \"my name\" means their own number, not yours, and signs it themselves (approvals AskFrom asks them). The name it has already changes nothing.", example = examples::set_name)]
    SetName {
        account: AccountNumber,
        name: String,
    },
    #[tool_op(ends = at_once, description = "Set an account's avatar (a blob) and bio, both at once, as an account just made does. To change one of them use SetAvatar or SetBio: the other, read a moment ago and sent back here, undoes what someone else set since. Whoever may rename it. identity holds the avatar while the account shows it, so whoever put it may end their own upload once this applies; an avatar no one holds is refused.", example = examples::set_profile)]
    SetProfile {
        account: AccountNumber,
        avatar: Option<BlobId>,
        bio: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Stop an account acting; its keys stay for Resume. From a program account's manager or the account itself it is that account's pause (for an account that manages itself or whose manager is revoked, the validators' vote pauses it). From an operator of the network (Operates) or the vote, for any other user or program account, it is the network's suspension: every account it manages stops with it, and no manager lifts it. One stopped already the same way stays as it is.", example = examples::suspend)]
    Suspend { account: AccountNumber },
    #[tool_op(ends = at_once, description = "Let a suspended account act again. A program account's manager or the account itself lifts its pause; an operator of the network or the validators' vote lifts the network's suspension. An account that was both paused and suspended acts once both are lifted. One that acts already stays as it is.", example = examples::resume)]
    Resume { account: AccountNumber },
    #[tool_op(ends = at_once, description = "Stop an account for good, which is how an agent is got rid of (Suspend only pauses one): its keys are dropped and its avatar, looks, bio and status cleared; its number, name and history stay. The account itself, a program account's manager, and the validators' vote for any user or program account; only the vote revokes another user's account, one that manages itself or one whose manager is revoked. One revoked already stays as it is.", example = examples::revoke)]
    Revoke { account: AccountNumber },
    #[tool_op(ends = at_once, description = "Set whom a program account answers: Anyone (the default), Owner (its manager only) or Listed (its manager and these accounts or programs). Its manager or the account itself, not once revoked.", example = examples::set_ownership)]
    SetOwnership {
        account: AccountNumber,
        ownership: Ownership,
    },
    #[tool_op(ends = at_once, description = "Name the program that runs a program account's actions (calls) and the config it reads (harness: the agent's config file in files), or null to take it back. Nothing here opens that file: ask the program whether it can run the agent (harness: its query Agent) before you say it is ready. Its manager or the account itself, not once revoked.", example = examples::set_script)]
    SetScript {
        account: AccountNumber,
        script: Option<Script>,
    },
    #[tool_op(ends = at_once, description = "Move a program account to a new manager at once, dropping every reader key it has (whoever reads as it for the new manager gets one of theirs), and, while a program fills the access role, clear the list on its key there. Its signing keys stay, whoever added them: a key the old manager holds still signs as the account until the new manager takes it off (RemoveKey). Its manager sends it; for an account that manages itself or whose manager is revoked, only the validators' vote. Naming the account itself makes it manage itself: it then runs its own name, profile, script and whom it answers, and only the validators' vote suspends, resumes, revokes or moves it, or adds a key to it that no key of its own consents to. Not a user's, a system account's or a revoked one's, and never to a revoked account or one the network suspended. Naming the manager it has already changes nothing.", example = examples::set_manager)]
    SetManager {
        account: AccountNumber,
        manager: AccountNumber,
    } = 14,
    #[tool_op(ends = at_once, description = "Set or clear an account's custom status, under the same authority as profile editing. account names whose status it is: a person who says \"my status\" means their own number, not yours, and signs it themselves (approvals AskFrom asks them). The execution actor is recorded as its setter. Blank or null clears it. The text that stands already changes nothing, its setter included.", example = examples::set_status)]
    SetStatus {
        account: AccountNumber,
        text: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Revoke each of accounts as Revoke does, all or none, passing over those revoked already: one validators' vote revokes a whole list.", example = examples::revoke_many)]
    RevokeMany { accounts: Vec<AccountNumber> },
    #[tool_op(ends = at_once, description = "Add a reader key to an account: a query it signs reads as the account while the account acts, and it signs nothing for it, so a frame it signs is one of a key on no account. What a device hands a server that reads the account's notices for it. The account itself, or a program account's manager; never a system account's or a revoked one's, nor an empty key or one that already belongs to an account. The key itself is not asked, so its own signature outranks this op: it stops being a reader key once it joins an account or gets one of its own (Create, AddKey, NodeAccount). It keeps the key that signed this op (added_by) and goes when that key leaves its account. RemoveKey takes it away, and revoking the account or moving it to a new manager (SetManager) drops it.", example = examples::add_reader_key)]
    AddReaderKey {
        account: AccountNumber,
        scheme: Scheme,
        key: Vec<u8>,
        label: Option<String>,
    },
    #[tool_op(ends = at_once, description = "The program bound to the crosspond role alone: the account the user account of the network over link acts as here, issued from FOREIGN up the first time and its name kept as the packet names it. It holds no key and only crosspond runs it. Returns its number.", returns = AccountNumber, example = examples::foreign)]
    Foreign {
        link: LinkId,
        account: AccountNumber,
        name: String,
    } = 19,
    #[tool_op(ends = at_once, description = "Put one program's entry on the device record of the key that signs this frame, a key your account holds: that program's X25519 agreement key and Ed25519 MLS signature key. An empty signature leaves the entry to the frame's own, by this same key; one that is not empty must be this key's under VIEW_SIGN (ducktape/view-sign/v1) over device_entry_statement (borsh of program, device-entry/v1 and borsh(chain id, account, key, agreement key, MLS signature key)), as an older view of that program signed it with key.sign. kind says whether the device is a person's or a node's. An entry the program already had, under this id or one the program was renamed from or to, is replaced: one with other keys raises Departed under its own id, and one with the same keys goes quietly.", example = examples::publish_device_entry)]
    PublishDeviceEntry {
        kind: DeviceKind,
        program: ProgramId,
        agreement_key: [u8; 32],
        mls_signature_key: [u8; 32],
        signature: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Take one program's entry, under any id the program had across renames, off the device record of the key that signs this frame, which raises Departed under that id; a record left with no entry goes. The key's own.", example = examples::retire_device_entry)]
    RetireDeviceEntry { program: ProgramId },
    #[tool_op(ends = at_once, description = "The program bound to the crosspond role, acting as itself, alone: the account the account of the network over link acts as here, issued as Foreign issues it, with the card that network's packet carries: its name, its picture, when it changed there and what it is (a person, an agent with its standing, or a program's own account). Crossed carries what an account is in a form that takes later kinds. A card older at home than the one kept changes nothing. Its picture must be readable on this network, and identity holds it on the account's own line; a card naming a picture this network can't read is refused. The copy's own updated_at stays the time it changed here. It holds no key and only crosspond runs it. Returns its number.", returns = AccountNumber, example = examples::foreign_card)]
    ForeignCard {
        link: LinkId,
        account: AccountNumber,
        card: HomeCard,
    },
    #[tool_op(ends = at_once, description = "Start the device group of your account for program: the MLS group (RFC 9420) whose leaves are your account's devices, each under the MLS key of its entry for program. The key that signs this frame, which holds a live entry for program, becomes its first leaf at epoch 0; the group's id is device_group_id (borsh of the chain id and devices/<program>/<account>/<generation>). The first group takes the generation you name, so a group kept elsewhere before goes on with its numbering; a later one is the next generation, which any live device of the account may start, in the current group or out of it, so none waits for another; it then adds the others with CommitDeviceGroup. chain is what the founder carries over, sealed under this group's first archive key: the archive keys of earlier generations it still holds, or empty. A person's account only.", example = examples::found_device_group)]
    FoundDeviceGroup {
        program: ProgramId,
        generation: u64,
        chain: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Commit your account's device group for program on its current epoch: an MLS commit that adds your devices by the KeyPackages they offered (PublishDeviceKeyPackages), removes leaves or updates the committer's, checked against each device's live entry; a commit that adds carries the welcome. Every leaf that stays must be a live device of yours, so the commit after a key or an entry left removes its leaf, which clears behind. chain is the archive key of the epoch it leaves sealed under the one it makes, never empty: a device that joins later opens earlier epochs by it. Framed by the committer's own key.", example = examples::commit_device_group)]
    CommitDeviceGroup {
        program: ProgramId,
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
        chain: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Offer KeyPackages for the key that signs this frame, under the MLS key of its live entry for program, so another device of your account adds it to the device group: one-time ones, each used by one add, and an optional last-resort one that replaces the one kept and is used only when no one-time one is left.", example = examples::publish_device_key_packages)]
    PublishDeviceKeyPackages {
        program: ProgramId,
        key_packages: Vec<Vec<u8>>,
        last_resort: Option<Vec<u8>>,
    },
    #[tool_op(ends = at_once, description = "Set the MLS signature key your account sits under as one leaf in program's groups (a room, a folder): its public key, and its secret sealed under the archive key of the device group's epoch, so every device of the group opens it. On the current generation and epoch, while the group is not behind, from a device that holds a live leaf. It replaces the key kept and is live until a key or an entry leaves of a device that held a leaf of the generation it was set at or a later one, which retires it in that same op; the devices that stay set a new one after their commit.", example = examples::set_account_mls_key)]
    SetAccountMlsKey {
        program: ProgramId,
        generation: u64,
        epoch: u64,
        mls_signature_key: [u8; 32],
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Keep a secret a device of your account's device group leaves for the account's other devices, under a 32-byte name the device chooses: bytes sealed under the archive key of the current group's current epoch, which identity never opens (a program's own secret that a device joining later cannot derive, such as what the account leaf's keys of one period come from). The first secret kept under a name stays, across generations; a later one under the same name changes nothing. From a device that holds a live leaf of the current group, naming its generation and current epoch, and only while the group is not behind, so no device it lost opens the secret; a device that joins later opens it through the chain.", example = examples::share_secret)]
    ShareSecret {
        program: ProgramId,
        name: [u8; 32],
        generation: u64,
        epoch: u64,
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "The program bound to the halo role, acting as itself, alone, for a node it lists by key. active gives an Ed25519 key that never held an account a program account halo manages (Computer, no script, named machine- and the key's first 8 hex digits, the key labelled halo node), and lets the account halo manages for the key act again; not active stops it acting, its key kept. active refuses, saying why, a key that is no Ed25519 key, a key that held an account before and one whose account is revoked. A key on an account halo does not manage changes nothing but what that account is told as (Computer, where only computers' keys act as it), and the same state twice changes nothing. Returns the account halo manages for the key, or null.", returns = Option<AccountNumber>, example = examples::node_account)]
    NodeAccount { key: Vec<u8>, active: bool },
    #[tool_op(ends = at_once, description = "Make an invite. The person who invites makes it, on their own device: in the app they press their own name, or on a phone the Settings tab, and choose Invite someone…, where Make invite makes a link and its QR code, which they send to whom they invite, and who opens it comes in. An agent tells them that and sends no op, since whoever holds the invite's secret can come in with it. key is the 32-byte Ed25519 public key of that secret, which the inviting device made and hands over with the node's access info. It stands under your account until CreateInvited or AddKeyInvited uses it up or you withdraw it; while it stands, a node's halo takes a device that proves that secret over the node's key and its own (node_seal::reach). Any account that acts may.", example = examples::invite)]
    Invite { key: Vec<u8> },
    #[tool_op(ends = at_once, description = "Withdraw an invite before it is used, by the key it stands under, which Invites lists for its maker. The account that made it alone.", example = examples::withdraw_invite)]
    WithdrawInvite { key: Vec<u8> },
    #[tool_op(ends = at_once, description = "Create as Create does, using up the invite key names in the same op: refused unless it stands and proof is the invite secret's Ed25519 signature, under INVITE_NAMESPACE, over InviteUse { network, scheme, the signing key }. Returns the new account's number.", returns = AccountNumber, example = examples::create_invited)]
    CreateInvited {
        name: String,
        scheme: Scheme,
        invite: Vec<u8>,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Add a key as AddKey does, using up the invite key names in the same op: refused unless it stands and proof is the invite secret's Ed25519 signature, under INVITE_NAMESPACE, over InviteUse { network, scheme, the signing key }.", example = examples::add_key_invited)]
    AddKeyInvited {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
        invite: Vec<u8>,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Say that the key that signs this frame, one your account holds, is a recovery key: the public sealing key its secret (words on paper) derives, and scheme, the name of how bytes are sealed to it. From then on each program's devices leave it the archive key of their device group (SealToRecoveryKey), so whoever holds the secret opens what the account kept sealed after every device is lost. The same key again changes nothing; another one replaces it, drops what was sealed to the one before and marks those device groups behind, so nothing sealed later opens with what the old one was left. It goes when the key leaves the account, with the same effect.", example = examples::publish_recovery_key)]
    PublishRecoveryKey {
        scheme: String,
        sealing_key: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Leave the archive key of the current epoch of your account's device group for program to a recovery key of the account that published a sealing key: bytes sealed to that sealing key, which identity never opens. It replaces what was sealed to that key of the same generation, since a later epoch's archive key opens the earlier ones by the chain. From a device that holds a live leaf of the current group, naming its generation and current epoch, and only while the group is not behind, so what a removed key knew is never sealed again.", example = examples::seal_to_recovery_key)]
    SealToRecoveryKey {
        key: Vec<u8>,
        program: ProgramId,
        generation: u64,
        epoch: u64,
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "The program bound to the crosspond role, acting as itself, alone: the account the account of the network over link acts as here, issued as Foreign issues it, with its card as that network's identity wrote it, kept in its own bytes: fields and kinds added after this network's identity was built stay in it. A card older at home than the one kept changes nothing. pictured says this network holds the picture the card names, which identity then holds on the account's own line; where it is false the account shows no picture until the card comes again with it. The copy's own updated_at stays the time it changed here. It holds no key and only crosspond runs it. Returns its number.", returns = AccountNumber, example = examples::crossed)]
    Crossed {
        link: LinkId,
        account: AccountNumber,
        card: Open<Crossing>,
        pictured: bool,
    },
    #[tool_op(ends = at_once, description = "Ask to join an account, signed by a key that holds none. Returns the request's number, which no other request ever has, and its place, one of 32,768, where a later request takes over once they went round. The device then shows a code of 8 letters (Crockford base32): the place in the first 3, highest first, and 5 it drew itself and sends nowhere. hello is side A's 33-byte message of SPAKE2 over Ed25519 with those 5 letters, upper case, as the password, borsh(the network's id as bytes, scheme, key) as A's identity and ducktape:device-code:v1 as B's. It hears answers with AskingAnswers, and joins with AddKey by the consent it opens. A device whose request took every answer, or lost its place, asks again only when its person says so: a code drawn unasked would give whoever guesses as many guesses again. The request ends when the key joins an account, at StopAsking or when the key asks again; nothing expires it.", returns = Asked, example = examples::ask_to_join)]
    AskToJoin { scheme: Scheme, hello: Vec<u8> },
    #[tool_op(ends = at_once, description = "Take back the request to join an account of this number, which the key signing this frame made with AskToJoin. One that key made since stands.", example = examples::stop_asking)]
    StopAsking { request: u64 },
    #[tool_op(ends = at_once, description = "Answer a request to join (AskToJoin), read with Asking at the place its code's first 3 letters name. hello is side B's 33-byte message of the same SPAKE2 exchange, by the code's last 5 letters, and sealed is borsh of the Consent that AddKey takes, for the key that asks, in ChaCha20-Poly1305 under the exchange's 32-byte key, with a zero nonce and the request's number, 8 bytes little-endian, as associated data. Only a device that shows that code opens it, and only for this request. Any account: identity reads none of it, and AddKey judges the consent. A request takes 1,024 answers, each kept beside the others, so guessing at a code opens one in 32,768; sealed takes at most 16,312 bytes, the longest a sealed Consent is (by an SLH-DSA-SHA2-192s key). They stay after the request ended, read by nobody, until a later request at its place writes over them.", example = examples::answer_asking)]
    AnswerAsking {
        request: u64,
        hello: Vec<u8>,
        sealed: Vec<u8>,
    },
    #[tool_op(
        ends = at_once,
        description = "The next page of what identity's rows from earlier builds need. An upgrade starts it and identity books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "Block an account for the account that sends this op and for no one else, or with blocked false take the block back. A person who asks you to block someone signs it themselves, asked as a request in approvals: sent by you, it blocks that account for you and still lets it reach them. While it stands, what the blocked account sends straight to the sender of this op is refused (a direct message, a notice, a call), and what it posts where others read too is left out of what the sender reads. The list is public, as everything on the chain is.", example = examples::block)]
    Block {
        account: AccountNumber,
        blocked: bool,
    },
    #[tool_op(ends = at_once, description = "The program bound to the crosspond role, acting as itself, alone: renew the card of the account the account of the network over link acts as here, by the rules of Crossed. It makes no account: for one never issued here it changes nothing, so a card that comes beside no message of the account's own shows only where that account is known already.", example = examples::recrossed)]
    Recrossed {
        link: LinkId,
        account: AccountNumber,
        card: Open<Crossing>,
        pictured: bool,
    },
    #[tool_op(ends = at_once, description = "Give an account a picture (a blob) of its own for one look: Asleep while it has no work, Working and WorkingOn shown in turn while it works, Asking while it waits for a person's answer, Glad as it finishes, Stuck when its work failed. Null takes the look away. Where an app knows what the account is at, its face is the picture of that look, or the avatar for a look it has none for; everywhere else its face stays the avatar. Whoever may rename it, one look an op. identity holds the picture while the account shows it, so whoever put it may end their own upload once this applies; one no one holds is refused.", example = examples::set_look)]
    SetLook {
        account: AccountNumber,
        look: Look,
        picture: Option<BlobId>,
    },
    #[tool_op(ends = at_once, description = "Have a program account answer one more account or program (party), or with answered false stop it answering that one. Everyone else it answers stays as they are now, so nothing you read earlier is sent back. A party that is there already, or gone already, changes nothing, and its manager is always answered. An account that answers Owner comes to answer party beside its manager. One that answers Anyone answers party already and goes on answering Anyone whichever is asked: NarrowTo narrows it to a party and SetOwnership to its manager. Its manager or the account itself, not once revoked.", example = examples::answer_party)]
    AnswerParty {
        account: AccountNumber,
        party: Party,
        answered: bool,
    },
    #[tool_op(ends = at_once, description = "Set an account's avatar (a blob, so its bytes are put on the network first: harness's blob_put takes them from a file), or clear it with null, and leave its bio as it is now. account names whose picture it is: a person who says \"my picture\" means their own number, not yours, and signs it themselves (approvals AskFrom asks them). A picture shown only while it is asleep, at work or in another state is SetLook's. Whoever may rename it; not a revoked account. identity holds the avatar while the account shows it, as for SetProfile, and an avatar no one holds is refused.", example = examples::set_avatar)]
    SetAvatar {
        account: AccountNumber,
        avatar: Option<BlobId>,
    },
    #[tool_op(ends = at_once, description = "A program, acting as itself, alone: the account of one resource it keeps, by the kind and id it knows the resource by. The program is the one that sends this, so none asks for another's. The first time identity gives the resource an account of its own, of the Resource category; from then on it answers the same one, and shows it by name. That program then sends messages as the account and reads what is private to it (Runs), and nothing else ever sends as it: it takes no signing key, no script and no other manager. When the resource goes, its program revokes the account (Revoke), after handing on what it owns; the resource then has no account again, so one made later under the same kind and id is refused. Returns its number.", returns = AccountNumber, example = examples::resource_account)]
    ResourceAccount {
        kind: String,
        id: String,
        name: String,
    },
    #[tool_op(ends = at_once, description = "Set an account's bio, or clear it with null, and leave its avatar as it is now. account names whose bio it is: a person who says \"my bio\" means their own number, not yours, and signs it themselves (approvals AskFrom asks them). Whoever may rename it; not a revoked account. The bio it has already changes nothing.", example = examples::set_bio)]
    SetBio {
        account: AccountNumber,
        bio: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Have a program account that answers Anyone answer its manager and this account or program (party) alone from now on. One narrowed already, by you or by someone at the same moment, keeps everyone it names and answers party too, so of two people who each name one neither is dropped. Its manager or the account itself, not once revoked.", example = examples::narrow_to)]
    NarrowTo {
        account: AccountNumber,
        party: Party,
    },
    #[tool_op(ends = at_once, description = "Set the faces the network lends its people and agents: one that set no picture of its own is shown with one of these everywhere, chosen by its number, until it sets one. faces is the whole list in order and takes the place of the one before (StandIns answers it), so send the others back as they are to change one; an empty list lends none, and each app then draws what it draws for an account with no picture. A face added at the end moves nobody but those who come to wear it. Each is a picture (a blob) and one for each look it has one of, as SetLook names them, shown where an app knows what the account is at. An operator of the network (Operators) or the validators' vote. identity holds the pictures while they are lent, so whoever put them may end their own uploads once this applies; one no one holds is refused.", example = examples::set_stand_ins)]
    SetStandIns { faces: Vec<StandIn> },
    #[tool_op(ends = at_once, description = "Make an invite that adds a computer, and with it the line somebody pastes on that computer. key null has the network make all of it: this op answers line, whole and ready to paste, which you give to whoever sits at the computer, and the coordinators' and the validators' keys in it are what lead the computer here. Everyone can read a line made so, so the computer it brings in asks: it stands in halo's Asking, by its key and under the name it calls itself, until its owner says yes (halo's Claim) or no (Unlist). Anyone can run the line first and call a computer what they like, so tell the owner to compare the key with the one their computer's own terminal shows, and to say yes to that one alone. A person who wants no question makes the secret themselves and gives key, the 32-byte Ed25519 public key of it: no one else can know that secret, so for a computer of their own the first one to prove it is theirs at once, and what the validators' vote starts by itself on each computer a line brings (halo's ForOwners) runs there for their agents, so they keep the line to themselves until it is pasted. That line is join of the answer whole, which also names each validator that registered a web address (valset's Membership) by its key and that address, so that a computer finds this network where no coordinator leads to it, then a space and in single quotes the access info a node answers at GET /v1/access with the secret put in it (node_seal::reach::Pass); the app's Nodes screen and ducktape invite-computer each make it so. owner says whose computer it will be: null is yourself for a person, and for an agent the person above it, who manages it or whoever does; an agent with no person above it names the owner. What an agent makes, and what anyone makes for somebody else, asks that owner whoever made the secret. NodeInvite answers which. The invite stands under your account, among Invites, until a computer uses it up or you withdraw it (WithdrawInvite, by the key this answers); while it stands, a node's halo takes a device that proves that secret over the node's key and its own. It lets no person in: CreateInvited and AddKeyInvited refuse it. Any account that acts may.", returns = ComputerInvite, example = examples::invite_node)]
    InviteNode {
        key: Option<Vec<u8>>,
        owner: Option<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "The program bound to the halo role, acting as itself, alone, for the node of key, which it lists by an invite: use up the invite and give key the account NodeAccount gives an active node, named name. Refused unless invite stands, was made for a computer (InviteNode) and proof is its secret's Ed25519 signature, under INVITE_NAMESPACE, over InviteUse { network, the Ed25519 scheme, key }; refused too where NodeAccount refuses key. A key on an account halo does not manage keeps it, name and all.", example = examples::node_invited)]
    NodeInvited {
        key: Vec<u8>,
        name: String,
        invite: Vec<u8>,
        proof: Vec<u8>,
    },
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
    #[tool_query(description = "The account a key acts as, or null, as for a reader key, which acts as no account; refused while that account does not act. The other way round, an account's keys, each under its label, are in Get.", example = examples::of_key)]
    OfKey { key: Vec<u8> },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "A program's own account number, or null.", example = examples::of_program)]
    OfProgram { program: ProgramId },
    #[ask(Reply::Profile(Option<Profile>))]
    #[tool_query(description = "One account's number, name and kind (user, program account with its manager and standing, or system), or null.", example = examples::profile)]
    Profile { number: AccountNumber },
    #[ask(Reply::Profiles { profiles: Vec<Profile>, next: Option<AccountNumber> })]
    #[tool_query(description = "Every account's profile in number order, after a number, at most limit of them; next is where to go on.", example = examples::profiles)]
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
    #[tool_query(description = "One account's whole record: its card and who acts as it, keys included, or null.", example = examples::get)]
    Get { number: AccountNumber },
    #[ask(Reply::Generation(u64))]
    #[tool_query(description = "A key's generation: what a consent to it signs, so an old consent can't be replayed.", example = examples::generation)]
    Generation { key: Vec<u8> },
    #[ask(Reply::Resolved(Vec<Option<AccountNumber>>))]
    #[tool_query(description = "The account each reference (a number, a key or a name) names, in order, null where none. A name is a whole one, whatever its case, and stands for the one account of this network that goes by it: null where several do, or only a revoked one.", example = examples::resolve)]
    Resolve { references: Vec<Reference> },
    #[ask(Reply::Accounts(PageResponse<Account>))]
    #[tool_query(description = "Every account's whole record, a page at a time.", example = examples::list)]
    List { page: PageRequest },
    #[ask(Reply::Accounts(PageResponse<Account>))]
    #[tool_query(description = "The program accounts an account manages, a page at a time.", example = examples::managed)]
    Managed {
        by: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Answers(Option<Ownership>))]
    #[tool_query(description = "Whom a program account answers: Anyone until it or its manager narrows it with SetOwnership (AnswerParty adds one party to those it names, or takes one away); null for an account that is no program account.", example = examples::answers)]
    Answers { account: AccountNumber },
    #[ask(Reply::Hears(bool))]
    #[tool_query(description = "Whether a program account takes a message from account from: its manager always, anyone else as Answers says, and a program's own account as that program too. The one rule every runtime that delivers to an agent asks.", example = examples::hears)]
    Hears {
        account: AccountNumber,
        from: AccountNumber,
    },
    #[ask(Reply::Narrowed(PageResponse<(AccountNumber, Ownership)>))]
    #[tool_query(description = "Every program account that narrowed whom it answers, with what Answers says for it, in number order a page at a time; an account not listed answers Anyone.", example = examples::narrowed)]
    Narrowed { page: PageRequest },
    #[ask(Reply::Status(Option<Status>))]
    #[tool_query(description = "An account's custom status and who set it, or null when unset. Anyone may read it.", example = examples::status)]
    Status { account: AccountNumber },
    #[ask(Reply::RemovalAgreements(Vec<RemovalAgreement>))]
    #[tool_query(description = "The removals of a senior key an account's keys have agreed to and that have not happened yet: each the key to remove and the key that agreed.", example = examples::removal_agreements)]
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
    #[tool_query(description = "The account of whoever founded the network, the one its founding named by key, or null for a network whose founding named none.", example = examples::founder)]
    Founder = 22,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Labels of identity links, sorted and deduplicated, a page at a time: an account link [account] reads as the account's name; null for an account that does not exist or a path that names none. An omitted limit returns one reference; resume the same paths with next.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Being(Option<Being>))]
    #[tool_query(description = "What an account is, in the three kinds it was first told in (Crossing tells a computer's account and a resource's apart, which read as a program's here): a person, an agent with its standing, or a program's own account; for an account of a linked network, what its network's last card said, null before one came; null for no account.", example = examples::being)]
    Being { number: AccountNumber },
    #[ask(Reply::HomeCard(Option<HomeCard>))]
    #[tool_query(description = "The card this network gives linked networks for one of its own accounts: its name, picture, when it changed and what it is; null for no account and for another network's.", example = examples::home_card)]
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
    #[tool_query(description = "The account that made the invite key names, while it stands; null once it is used or withdrawn, or if it was never made.", example = examples::invite_of)]
    Invite { key: Vec<u8> },
    #[ask(Reply::Invites(PageResponse<Vec<u8>>))]
    #[tool_query(description = "The keys of the invites an account made that still stand, a page at a time: what WithdrawInvite takes. maker is that account's number: a person's own invites are under that person's, never under yours.", example = examples::invites)]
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
    #[tool_query(description = "What a network tells linked networks of an account, whichever network it belongs to: its name, picture, when it changed there and what it is (a person, an agent, a computer or a resource with its standing, or a program's own account), kept as that network's identity wrote it, so a kind added later than this network's code is carried and read as unknown; null for no account and for another network's before its first card.", example = examples::crossing)]
    Crossing { number: AccountNumber },
    #[ask(Reply::Asking(Option<Open<Asking>>))]
    #[tool_query(description = "The request to join an account that stands at place: its number, the key that asks, the key's scheme, its device's hello, and how many answers it took of those it takes; null where none stands. A device whose request is at its place no more was let in, took it back, asked again or lost the place to a later request.", example = examples::asking)]
    Asking { place: u64 },
    #[ask(Reply::AskingAnswers(Vec<Open<AskingAnswer>>))]
    #[tool_query(description = "The answers a request to join took, in the order they came, from the from-th (0 the first), at most limit; none once the request ended.", example = examples::asking_answers)]
    AskingAnswers { request: u64, from: u32, limit: u32 },
    #[ask(Reply::Acts(Acting))]
    #[tool_query(description = "Whether key acts for account: Now, Until the height it stopped at (removed, or the account suspended or revoked), or Never. What a program asks that settles later what the key signed before.", example = examples::acts)]
    Acts {
        account: AccountNumber,
        key: Vec<u8>,
    },
    #[ask(Reply::Statuses(PageResponse<Open<Stated>>))]
    #[tool_query(description = "Every account that has a custom status, with the status Status answers for it, in number order a page at a time; an account not listed has none. What shows a status beside a name asks Status for that account.", example = examples::statuses)]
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
    #[tool_query(description = "Whether an account operates the network: a member of the group ownership names as the network's owners (NameOwners); nobody while it names none.", example = examples::operates)]
    Operates { account: AccountNumber },
    #[ask(Reply::Operators(PageResponse<AccountNumber>))]
    #[tool_query(description = "The accounts that operate the network, a page at a time: whom a report reaches.", example = examples::operators)]
    Operators { page: PageRequest },
    #[ask(Reply::Standings(Vec<Option<Standing>>))]
    #[tool_query(description = "For each account, in the order given, whether it acts, is suspended or is revoked, a user's as well as a program account's; null for no account.", example = examples::standings)]
    Standings { accounts: Vec<AccountNumber> },
    #[ask(Reply::Faces(Vec<Option<Open<Face>>>))]
    #[tool_query(description = "What a screen shows of each account asked for, in the order asked, null where there is none: its number, name, picture, kind, whether it is revoked, what it is (a person, an agent, a program's own account, as which a computer's and a resource's read too: kind tells them apart; a linked network's account as that network's last card says it), for a program account that narrowed it, whom it answers, the pictures it shows for what it is at, one for each look it was given (SetLook), and home, for a linked network's account what this network calls that network, as crosspond's Called says it, null where it says nothing. Such an account is called by its home and its name, harbor/mina, or link 4/mina where home is null: its name alone may be one that somebody here goes by. A person or an agent that set no picture is shown with the one the network lends it (StandIns). No keys: Get has the whole record, which says whether the picture is its own.", example = examples::faces)]
    Faces { accounts: Vec<AccountNumber> },
    #[ask(Reply::Found(PageRows<Open<Face>>))]
    #[tool_query(description = "The accounts whose name starts with starts, or has a word that does, whatever its case, by that word a page at a time, each as Faces shows it; every account by its name where starts is empty. In a script written without spaces a letter inside a word starts one too: 철수 finds 김철수. A linked network's accounts are among them, each called by its home and its name as Faces says them, harbor/mina, and found by either; the accounts of programs, their resources and computers only where programs is true, a revoked account never.", example = examples::named)]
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
    #[tool_query(description = "This network's people, its agents, its computers' accounts, or its programs' accounts and their resources', in number order a page at a time, each as Faces shows it. Neither a revoked account nor a linked network's user is among them.", example = examples::among)]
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
    #[tool_query(description = "The people and agents that text finds, this network's and those of the networks linked to it, for whoever looks for something without saying which program keeps it: each whose name has a word that starts so, or in a script written without spaces holds it, as its link, its name and whether it is a person or an agent. One of a linked network is called by its network and its own name, harbor/mina, is found by either, and says that it is on a linked network instead. The account of a program or a computer is not among them. A page may hold fewer than its limit, or none, and still have next.", example = examples::links_found)]
    LinksFound(::store::found::LinksFound),
    #[ask(Reply::ActsFor(bool))]
    #[tool_query(description = "Whether an account acts for any of any_of now: it is one of them, or one of them manages it, however many managers up, as a person does each agent of theirs and each agent those make. Each account from the one asked about up to that one has to act itself: an agent under one that is paused, suspended or revoked acts for nobody above that one, though its own ops may still go through. False for an account nobody holds.", example = examples::acts_for)]
    ActsFor {
        account: AccountNumber,
        any_of: Vec<AccountNumber>,
    },
    #[ask(Reply::NodeInvite(Option<Open<NodeInvite>>))]
    #[tool_query(description = "What the invite key names does while it stands, where it was made for a computer (InviteNode): owner, whose computer it brings in, and asks, whether that owner says yes before it is theirs. Null for an invite that lets a person in, and once it is used or withdrawn.", example = examples::node_invite)]
    NodeInvite { key: Vec<u8> },
}

/// What somebody pastes on a computer to add it, before the text that says to which network.
pub const JOIN: &str = "curl -fsSL https://ducktape.industries/join | sh -s --";

/// An invite that adds a computer as it was made: its key; `join`, the command the computer runs
/// with the invite's text after it in single quotes, `JOIN` and in `--through` the validators that
/// registered a web address; and `line`, that command and text whole, where the network made the
/// secret, which only its maker can write otherwise.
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
}

impl CallsAccount for program::QueryCtx {
    fn called(&self, number: AccountNumber) -> Result<String, program::Error> {
        let face = face_of(self, number)?.map(|face| face.called());
        Ok(face.unwrap_or_else(|| format!("account {number}")))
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The chain itself, which reads everything.
    Chain,
    /// An account, or none.
    Account(Option<AccountNumber>),
}

impl Reading {
    pub fn sees(self, owner: Option<AccountNumber>) -> bool {
        match (self, owner) {
            (_, None) | (Reading::Chain, _) => true,
            (Reading::Account(reader), Some(owner)) => reader == Some(owner),
        }
    }

    pub fn account(self) -> Option<AccountNumber> {
        match self {
            Reading::Chain => None,
            Reading::Account(account) => account,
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
            (program::Origin::Signed(key), _) => self.key_reads_as(key)?,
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
        ]
    );
}
