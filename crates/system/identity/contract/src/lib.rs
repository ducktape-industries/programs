//! The identity program's interface: what an account is and how others read it, the ops the kernel
//! and crosspond send it and the queries it answers.
pub mod examples;
pub use abi::{AccountNumber, FOREIGN};

pub use abi::carrier::crosspond::LinkId;
pub use program::{Ownership, Party};
pub use store::{PageRequest, PageResponse};

use abi::ProgramId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{BlobId, Scheme};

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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Script {
    pub calls: ProgramId,
    pub config: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Category {
    Agent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    Active,
    Suspended,
    Revoked,
}

/// What an account is to the people who see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Being {
    /// A person holding their own keys.
    Person,
    /// An agent, a program account, with its standing.
    Agent { standing: Standing },
    /// A program's own account.
    Program,
}

/// The card a network gives other networks for one of its own accounts: what crosses a link.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HomeCard {
    pub name: String,
    pub avatar: Option<BlobId>,
    pub updated_at: u64,
    pub being: Being,
}

/// What a foreign account's network last said of it beside its name and picture: what it is, and
/// when its card changed there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Home {
    pub being: Being,
    pub updated_at: u64,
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

/// What a key signs to consent to a key joining an account ([`Admission`]).
pub const CONSENT_NAMESPACE: &[u8] = b"ducktape:identity:consent";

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

/// A key's recorded agreement to remove a senior key of its account.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RemovalAgreement {
    pub removed: Vec<u8>,
    pub agreeing: Vec<u8>,
}

/// A key that reads as its account and signs nothing: identity refuses every frame it signs.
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Removed {
    pub seq: u64,
    pub key: Vec<u8>,
    pub account: AccountNumber,
    pub program: Option<ProgramId>,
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
    /// A user: their own keys, which they add and remove; none once the validators' vote revoked it.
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

    /// What this account is; none for another network's, which its card says (`Query::Being`).
    pub fn being(&self) -> Option<Being> {
        match &self.control {
            Control::User { .. } => Some(Being::Person),
            Control::Program {
                category: Category::Agent,
                life,
                ..
            } => Some(Being::Agent {
                standing: life.standing(),
            }),
            Control::System { .. } => Some(Being::Program),
            Control::Foreign { .. } => None,
        }
    }

    /// The card other networks get for this account; none for another network's.
    pub fn home_card(&self) -> Option<HomeCard> {
        let being = self.being()?;
        Some(HomeCard {
            name: self.card.name.clone(),
            avatar: self.card.avatar,
            updated_at: self.card.updated_at,
            being,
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
}

/// A key's consent to a new key joining an account: `proof` is `key`'s
/// signature over the [`Admission`].
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Consent {
    pub key: Vec<u8>,
    pub account: AccountNumber,
    pub expires_at: u64,
    pub proof: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Admission {
    pub network: Vec<u8>,
    pub scheme: Scheme,
    pub key: Vec<u8>,
    pub generation: u64,
    pub account: AccountNumber,
    pub expires_at: u64,
}

impl Admission {
    pub fn preimage(&self) -> Vec<u8> {
        abi::encode(self)
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Accounts and who acts as each: users and the keys they hold, program accounts (agents) with their manager, keys and script, and each program's own system account."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// A user's account, holding the signing key.
    #[tool_op(description = "Create a user's account for the signing key, which must hold no account yet; it becomes the account's first key. Returns the new account's number.", returns = AccountNumber, example = examples::create)]
    Create { name: String, scheme: Scheme } = 1,
    #[tool_op(description = "Create a program account of the Agent category that you manage, with no key and no script yet. Any account that acts may. Returns its number.", returns = AccountNumber, example = examples::create_agent)]
    CreateAgent { name: String },
    #[tool_op(description = "Add the signing key to consent.account: a key already on it signs the consent (Admission under ducktape:identity:consent). Or a program account's manager signs and the new key consents to itself. Never a system account's or a revoked one's. For an account that manages itself, a key already on it consents as for any account; otherwise only the validators' vote, as its manager.", example = examples::add_key)]
    AddKey {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
    },
    #[tool_op(description = "Remove a key: an account's own key removes itself or a junior one. A junior key asking to remove a senior key records its agreement; the senior key goes once two of the account's other keys have agreed, or one where the account holds only two keys (RemovalAgreements reads what is recorded). Never the last key. A program account's manager removes any of its keys.", example = examples::remove_key)]
    RemoveKey {
        account: AccountNumber,
        key: Vec<u8>,
    },
    #[tool_op(description = "Rename an account: a user or a system account itself, a program account's manager or the account itself; not a revoked account.", example = examples::set_name)]
    SetName {
        account: AccountNumber,
        name: String,
    },
    #[tool_op(description = "Set an account's avatar (a blob) and bio. Whoever may rename it.", example = examples::set_profile)]
    SetProfile {
        account: AccountNumber,
        avatar: Option<BlobId>,
        bio: Option<String>,
    },
    /// A program account stops acting; its keys stay for `Resume`. Its
    /// manager's.
    #[tool_op(description = "Stop a program account acting; its keys stay for Resume. Its manager or the account itself. For an account that manages itself, only the validators' vote.", example = examples::suspend)]
    Suspend { account: AccountNumber },
    #[tool_op(description = "Let a suspended program account act again. Its manager or the account itself. For an account that manages itself, only the validators' vote.", example = examples::resume)]
    Resume { account: AccountNumber },
    /// A program account stops for good: its keys are dropped. Its
    /// manager's.
    #[tool_op(description = "Stop an account for good: its keys are dropped, its number, card and history stay. A program account's manager or the account itself, and the validators' vote for any user or program account; only the vote revokes a user's account or one that manages itself.", example = examples::revoke)]
    Revoke { account: AccountNumber },
    #[tool_op(description = "Set whom a program account answers: Anyone (the default), Owner (its manager only) or Listed (its manager and these accounts or programs). Its manager or the account itself, not once revoked.", example = examples::set_ownership)]
    SetOwnership {
        account: AccountNumber,
        ownership: Ownership,
    },
    #[tool_op(description = "Name the program that runs a program account's actions (calls) and the config it reads (harness: the agent's config file in files), or null to take it back. Its manager or the account itself, not once revoked.", example = examples::set_script)]
    SetScript {
        account: AccountNumber,
        script: Option<Script>,
    },
    #[tool_op(description = "Rewrite the program ids identity stores by the programs role's Renames at height: each script that calls a renamed program, and each renamed program an account answers, over the accounts first..=last (null: from the first, or to the last). Anyone: it reads the renames from the programs role, never from its sender, so running it again changes nothing.", example = examples::migrate)]
    Migrate {
        height: u64,
        first: Option<AccountNumber>,
        last: Option<AccountNumber>,
    } = 13,
    #[tool_op(description = "Move a program account to a new manager at once, and, while a program fills the access role, clear the list on its key there. Its manager sends it; for an account that manages itself, only the validators' vote. Naming the account itself makes it manage itself: it then runs its own name, profile, script and whom it answers, and only the validators' vote suspends, resumes, revokes or moves it, or adds a key to it that no key of its own consents to. Not a user's, a system account's or a revoked one's, and never to a revoked account.", example = examples::set_manager)]
    SetManager {
        account: AccountNumber,
        manager: AccountNumber,
    },
    #[tool_op(description = "Set or clear an account's custom status, under the same authority as profile editing. The execution actor is recorded as its setter. Blank or null clears it.", example = examples::set_status)]
    SetStatus {
        account: AccountNumber,
        text: Option<String>,
    },
    #[tool_op(description = "Revoke each of accounts as Revoke does, all or none: one validators' vote revokes a whole list.", example = examples::revoke_many)]
    RevokeMany { accounts: Vec<AccountNumber> },
    #[tool_op(description = "Add a reader key to an account: a query it signs reads as the account, and every frame it signs is refused. What a device hands a server that reads the account's notices for it. The account itself, or a program account's manager; never a system account's or a revoked one's, nor an empty key or one that already belongs to an account. It keeps the key that signed this op (added_by) and goes when that key leaves its account. RemoveKey takes it away, and revoking the account drops it.", example = examples::add_reader_key)]
    AddReaderKey {
        account: AccountNumber,
        scheme: Scheme,
        key: Vec<u8>,
        label: Option<String>,
    },
    #[tool_op(description = "Index the accounts kept before identity indexed which programs each names (the program its script calls, the programs it answers), limit of them after the last this walk reached. Returns whether the walk is done: until it is, a program's rename holds. Anyone; running it again after the end changes nothing.", returns = bool, example = examples::index)]
    Index { limit: u64 },
    #[tool_op(description = "The program bound to the crosspond role alone: the account the user account of the network over link acts as here, issued from FOREIGN up the first time and its name kept as the packet names it. It holds no key and only crosspond runs it. Returns its number.", returns = AccountNumber, example = examples::foreign)]
    Foreign {
        link: LinkId,
        account: AccountNumber,
        name: String,
    },
    #[tool_op(description = "Put one program's entry on the device record of the key that signs this frame, a key your account holds: that program's X25519 agreement key and Ed25519 MLS signature key, signed by this key under VIEW_SIGN (ducktape/view-sign/v1) over device_entry_statement (borsh of program, device-entry/v1 and borsh(chain id, account, key, agreement key, MLS signature key)), as that program's view signs with key.sign. kind says whether the device is a person's or a node's. An entry the program already had is replaced, and the one replaced goes into the removal log.", example = examples::publish_device_entry)]
    PublishDeviceEntry {
        kind: DeviceKind,
        program: ProgramId,
        agreement_key: [u8; 32],
        mls_signature_key: [u8; 32],
        signature: Vec<u8>,
    },
    #[tool_op(description = "Take one program's entry off the device record of the key that signs this frame, into the removal log; a record left with no entry goes. The key's own.", example = examples::retire_device_entry)]
    RetireDeviceEntry { program: ProgramId },
    #[tool_op(description = "The program bound to the crosspond role, acting as itself, alone: the account the account of the network over link acts as here, issued as Foreign issues it, with the card that network's packet carries: its name, its picture, when it changed there and what it is (a person, an agent with its standing, or a program's own account). A card older at home than the one kept changes nothing. Its picture must be readable on this network, and identity holds it on the account's own line; a card naming a picture this network can't read is refused. The copy's own updated_at stays the time it changed here. It holds no key and only crosspond runs it. Returns its number.", returns = AccountNumber, example = examples::foreign_card)]
    ForeignCard {
        link: LinkId,
        account: AccountNumber,
        card: HomeCard,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reference {
    Account(AccountNumber),
    Key(Vec<u8>),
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
pub enum Query {
    /// The identity role's queries (`identity_contract::Query`), first
    /// and in its order: the account a key acts as (refused while it does
    /// not act), a program's account, one account's profile and every
    /// account's.
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account a key acts as, or null; refused while that account does not act, and for a reader key, which signs nothing.", example = examples::of_key)]
    OfKey { key: Vec<u8> },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "A program's own account number, or null.", example = examples::of_program)]
    OfProgram { program: ProgramId },
    #[ask(Reply::Profile(Option<Profile>))]
    #[reads(tables::ACCOUNTS)]
    #[tool_query(description = "One account's number, name and kind (user, program account with its manager and standing, or system), or null.", example = examples::profile)]
    Profile { number: AccountNumber },
    #[ask(Reply::Profiles { profiles: Vec<Profile>, next: Option<AccountNumber> })]
    #[tool_query(description = "Every account's profile in number order, after a number, at most limit of them; next is where to go on.", example = examples::profiles)]
    Profiles {
        after: Option<AccountNumber>,
        limit: u32,
    },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account if program runs it (its script calls program), else null.", example = examples::runs)]
    Runs {
        program: ProgramId,
        account: AccountNumber,
    },
    #[ask(Reply::Account(Option<Account>))]
    #[reads(tables::ACCOUNTS)]
    #[tool_query(description = "One account's whole record: its card and who acts as it, keys included, or null.", example = examples::get)]
    Get { number: AccountNumber },
    #[ask(Reply::Generation(u64))]
    #[tool_query(description = "A key's generation: what a consent to it signs, so an old consent can't be replayed.", example = examples::generation)]
    Generation { key: Vec<u8> },
    #[ask(Reply::Resolved(Vec<Option<AccountNumber>>))]
    #[tool_query(description = "The account each reference (a number or a key) names, in order, null where none.", example = examples::resolve)]
    Resolve { references: Vec<Reference> },
    #[ask(Reply::Accounts(PageResponse<Account>))]
    #[reads(tables::ACCOUNTS)]
    #[tool_query(description = "Every account's whole record, a page at a time.", example = examples::list)]
    List { page: PageRequest },
    #[ask(Reply::Accounts(PageResponse<Account>))]
    #[tool_query(description = "The program accounts an account manages, a page at a time.", example = examples::managed)]
    Managed {
        by: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Answers(Option<Ownership>))]
    #[reads(tables::ACCOUNTS, tables::ANSWERS)]
    #[tool_query(description = "Whom a program account answers: Anyone until it or its manager narrows it with SetOwnership; null for an account that is no program account.", example = examples::answers)]
    Answers { account: AccountNumber },
    #[ask(Reply::Hears(bool))]
    #[tool_query(description = "Whether a program account takes a message from account from: its manager always, anyone else as Answers says, and a program's own account as that program too. The one rule every runtime that delivers to an agent asks.", example = examples::hears)]
    Hears {
        account: AccountNumber,
        from: AccountNumber,
    },
    #[ask(Reply::Narrowed(PageResponse<(AccountNumber, Ownership)>))]
    #[reads(tables::ANSWERS)]
    #[tool_query(description = "Every program account that narrowed whom it answers, with what Answers says for it, in number order a page at a time; an account not listed answers Anyone.", example = examples::narrowed)]
    Narrowed { page: PageRequest },
    #[ask(Reply::Status(Option<Status>))]
    #[tool_query(description = "An account's custom status and who set it, or null when unset. Anyone may read it.", example = examples::status)]
    Status { account: AccountNumber },
    #[ask(Reply::RemovalAgreements(Vec<RemovalAgreement>))]
    #[tool_query(description = "The removals of a senior key an account's keys have agreed to and that have not happened yet: each the key to remove and the key that agreed.", example = examples::removal_agreements)]
    RemovalAgreements { account: AccountNumber },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account a query signed by this key reads as: the account a key acts as (as OfKey), or a reader key's account; null for neither, refused while that account does not act.", example = examples::reads_as)]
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
    #[tool_query(description = "An account's device records, a page at a time.", example = examples::devices)]
    Devices {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Removals { removed: Vec<Removed>, head: u64 })]
    #[tool_query(description = "The removal log, numbered from 1: each device record that went with its key (program null) or one program's entry that was replaced or retired, after after, at most limit of them; head is the newest number, 0 before any.", example = examples::removals)]
    Removals { after: u64, limit: u32 },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account of whoever founded the network, the one its founding named by key, or null for a network whose founding named none.", example = examples::founder)]
    Founder,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Labels of identity links, sorted and deduplicated, a page at a time: an account link [account] reads as the account's name; null for an account that does not exist or a path that names none. An omitted limit returns one reference; resume the same paths with next.", example = examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Being(Option<Being>))]
    #[reads(tables::ACCOUNTS, tables::HOMES)]
    #[tool_query(description = "What an account is: a person, an agent with its standing, or a program's own account; for an account of a linked network, what its network's last card said, null before one came; null for no account.", example = examples::being)]
    Being { number: AccountNumber },
    #[ask(Reply::HomeCard(Option<HomeCard>))]
    #[reads(tables::ACCOUNTS)]
    #[tool_query(description = "The card this network gives linked networks for one of its own accounts: its name, picture, when it changed and what it is; null for no account and for another network's.", example = examples::home_card)]
    HomeCard { number: AccountNumber },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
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
    Removals {
        removed: Vec<Removed>,
        head: u64,
    },
    LinkPreviews(::store::labels::Labels),
    Being(Option<Being>),
    HomeCard(Option<HomeCard>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Genesis {
    pub founder: Founding,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Founding {
    #[default]
    Nobody,
    Key(Founder),
    Named {
        founder: Founder,
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Founder {
    pub scheme: Scheme,
    pub key: Vec<u8>,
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
        let asked = Query::Profile { number };
        let identity = self.env().role(abi::role::IDENTITY)?.clone();
        let Reply::Profile(profile) = self.query::<Query, Reply>(&identity, &asked)? else {
            return Err(program::unexpected_reply(
                &identity,
                "Profile",
                &"another reply",
            ));
        };
        Ok(profile.is_some())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub mod mock;

/// The identity program as its callers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Query = Query;
    type Reply = Reply;
}

#[cfg(test)]
mod tests {
    use super::Op;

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
    use store::Map;

    use crate::{Account, AccountNumber, Home, Ownership};

    pub const ACCOUNTS: Map<AccountNumber, Account> = Map::new("a/");
    pub const ANSWERS: Map<AccountNumber, Ownership> = Map::new("answers/");
    pub const HOMES: Map<AccountNumber, Home> = Map::new("home/");
}

pub mod written {
    use std::collections::BTreeSet;

    use crate::AccountNumber;
    use crate::tables::{ACCOUNTS, ANSWERS};

    pub fn accounts<'a>(keys: impl IntoIterator<Item = &'a Vec<u8>>) -> BTreeSet<AccountNumber> {
        keys.into_iter()
            .filter_map(|key| ACCOUNTS.key_of(key).ok())
            .collect()
    }

    pub fn answers<'a>(keys: impl IntoIterator<Item = &'a Vec<u8>>) -> BTreeSet<AccountNumber> {
        keys.into_iter()
            .filter_map(|key| ANSWERS.key_of(key).ok())
            .collect()
    }
}
