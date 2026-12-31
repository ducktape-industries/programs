//! The identity program's interface: what the identity role is asked (`identity_role`), at the role's tags,
//! and beside it what its own screen, crosspond and older callers send and read.
mod entrusted;
pub mod examples;
mod guards;
mod invites;
mod older;
mod removal;

use abi::ProgramId;
pub use abi::kernel::identity::{Founder, Founding, Genesis};
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use entrusted::{AgreedAhead, AgreedWith, Entrusted, Holder};
pub use guards::counts;
#[cfg(not(target_arch = "wasm32"))]
pub use identity_role::mock;
pub use identity_role::{
    ASKING_PLACES, Account, AccountNumber, Acted, Admission, Answering, Asked, Asker, Asking,
    AskingAnswer, AsksAccount, CONSENT_NAMESPACE, CallsAccount, Card, Category, Change, Computer,
    ComputerInvite, Consent, Control, Crossing, Doing, DoneFor, EPHEMERAL_NAMESPACE, EphemeralKey,
    EphemeralUse, FOREIGN, Ground, HANDED_OVER_KIND, HELLO_BYTES, HandedOver, INVITE_NAMESPACE,
    InviteUse, KEY_CAME_KIND, KEY_GONE_KIND, Key, KeyCame, KeyGone, Kind, Known, KnownPage,
    LONGEST_SEALED_CONSENT, Leave, Life, LinkId, ListedKey, Look, Moderation, NamedOp, Nature,
    NodeInvite, Opening, Opens, Ownership, PASSKEY_LABEL, PageRequest, PageRows, Party, Profile,
    RECOVERY_KEY_LABEL, Ran, Reading, ReadingAccount, ReadsFor, RecoveryKey, Reference, Refusal,
    RequireAccount, ResourceAddress, Rights, RoleKey, Script, SentAt, Shown, Sort, Standing,
    StandingMoved, Status, USER_CREATED_KIND, UserCreated, Which, WholeOp, account_of, agreed_to,
    asker, by_itself, entrusted_by, ephemeral_proven, had_it_sent, in_person, in_person_or_agreed,
    invite_proven, is_a_passkey, known, name, name_and_number, nobody_signs_for, under, unguarded,
};
pub use invites::{LONGEST_INVITE_MINUTES, UnusedInvite};
pub use older::{Acting, RemovalAgreement};
use program::{BlobId, Scheme};
pub use removal::{Removal, agreements_needed_to_remove_a_senior_key, removal};
pub use store::PageResponse;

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

impl HomeCard {
    pub fn of(card: &Crossing) -> Option<HomeCard> {
        let nature = card.nature.read()?;
        Some(HomeCard {
            name: card.name.clone(),
            avatar: card.avatar,
            updated_at: card.updated_at,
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

/// The name this program runs under.
pub const PROGRAM: &str = "identity";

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

/// A face the network lends an account that set no picture: one for everywhere, and one for each look
/// it has a picture of.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct StandIn {
    pub avatar: BlobId,
    pub looks: Vec<Shown>,
}

impl Face {
    /// What readers built before [`Known`] are told of an account.
    pub fn of(known: Known) -> Option<Face> {
        let narrowed = known.answers.clone();
        Some(Face {
            number: known.number,
            name: known.name.clone(),
            avatar: known.avatar,
            kind: known.kind()?,
            revoked: known.revoked(),
            being: known.nature().map(Into::into),
            answers: narrowed.filter(|answers| *answers != Ownership::Anyone),
            looks: Later(known.looks),
            home: Later(known.home),
        })
    }
}

impl From<Face> for Known {
    fn from(face: Face) -> Known {
        let profile = Profile {
            number: face.number,
            name: face.name,
            kind: face.kind,
        };
        Known {
            avatar: face.avatar,
            looks: face.looks.0,
            answers: face.answers,
            home: face.home.0,
            ..Known::from(profile)
        }
    }
}

/// An account that has a status, in a list of them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stated {
    pub account: AccountNumber,
    pub status: Status,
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

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Who is who here, and who acts as each account: people, agents, programs, computers. Reach for it to make somebody an agent, invite a person or add their computer, turn a name into an account's number, see who manages an agent, choose whom an agent answers, pause, hand on or end one, set a name, picture, bio or status, block somebody, take a lost device off an account, show one thing here, such as a page, to somebody with no account, or see to everything when somebody leaves. What is a person's own (their name, keys, blocks, invites) they sign themselves. What an agent is told, its model and why it is silent are harness's; who may change a thing, and teams, are ownership's; getting somebody's signature is approvals'; letting people in from outside, or anyone at all, is valset's guide, ## Opening the network to the public. Most uses begin with Find, which finds an account by its name. The guide goes step by step: ## Make an agent, ## Pause, hand on or end an agent, ## Invites, ## Show one thing to somebody with no account, ## Add a computer, ## When somebody leaves, ## When an op on an account is refused."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, returns = AccountNumber, role = identity_role::Op)]
    Create { name: String, scheme: Scheme } = 1,
    #[tool_op(ends = at_once, description = "MakeAgent with a name alone, as callers built before it send it.", returns = AccountNumber, example = examples::create_agent)]
    CreateAgent { name: String },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    AddKey {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
    },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    RemoveKey {
        account: AccountNumber,
        key: Vec<u8>,
    },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    SetName {
        account: AccountNumber,
        name: String,
    },
    #[tool_op(ends = at_once, description = "SetAccount with an avatar and a bio, as callers built before it send it. Null clears one.", example = examples::set_profile)]
    SetProfile {
        account: AccountNumber,
        avatar: Option<BlobId>,
        bio: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Pause with paused true, as callers built before it send it.", example = examples::suspend)]
    Suspend { account: AccountNumber },
    #[tool_op(ends = at_once, description = "Pause with paused false, as callers built before it send it.", example = examples::resume)]
    Resume { account: AccountNumber },
    #[tool_op(ends = at_once, description = "RevokeMany of one account, as callers built before it send it.", example = examples::revoke)]
    Revoke { account: AccountNumber },
    #[tool_op(ends = at_once, description = "SetAccount with answers whole, as callers built before it send it.", example = examples::set_ownership)]
    SetOwnership {
        account: AccountNumber,
        ownership: Ownership,
    },
    #[tool_op(ends = at_once, description = "SetAccount with a script, as callers built before it send it.", example = examples::set_script)]
    SetScript {
        account: AccountNumber,
        script: Option<Script>,
    },
    #[tool_op(ends = at_once, description = "Hand a program account to another manager at once: from then on they alone rename, pause, end or hand it on, beside the account itself. Its signing keys stay whoever added them, so a key the old manager holds still signs as it until the new one sends RemoveKey; its reader keys go. Its manager sends it; where the account manages itself or its manager is revoked, the validators' vote. Handing it over takes no yes of the new manager's, so until they send this op too, naming themselves, it acts for nobody above it (ActsAs); a person says so by signing it, asked through approvals. Naming the account itself makes it manage itself, and then the vote alone pauses, ends or moves it. Refused for a person's, a program's own, a resource's or a revoked account, and for a new manager who is revoked or suspended by the network.", example = examples::set_manager)]
    SetManager {
        account: AccountNumber,
        manager: AccountNumber,
    } = 14,
    #[tool_op(ends = at_once, description = "SetAccount with a status, as callers built before it send it.", example = examples::set_status)]
    SetStatus {
        account: AccountNumber,
        text: Option<String>,
    },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    RevokeMany { accounts: Vec<AccountNumber> },
    #[tool_op(ends = at_once, role = identity_role::Op)]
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
    #[tool_op(ends = at_once, description = "SetComputer with acts where active is true, else with stopped, as callers built before it send it.", returns = Option<AccountNumber>, example = examples::node_account)]
    NodeAccount { key: Vec<u8>, active: bool },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    Invite { key: Vec<u8> },
    #[tool_op(ends = at_once, description = "Take an invite back before it is used or runs out, by its key: UnusedInvites lists those its maker has left. The account that made it alone; for a computer's invite too.", example = examples::withdraw_invite)]
    WithdrawInvite { key: Vec<u8> },
    #[tool_op(ends = at_once, returns = AccountNumber, role = identity_role::Op)]
    CreateInvited {
        name: String,
        scheme: Scheme,
        invite: Vec<u8>,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    AddKeyInvited {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
        invite: Vec<u8>,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, role = identity_role::Op)]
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
    #[tool_op(ends = at_once, returns = AccountNumber, role = identity_role::Op)]
    Crossed {
        link: LinkId,
        account: AccountNumber,
        card: Open<Crossing>,
        pictured: bool,
    },
    #[tool_op(ends = at_once, returns = Asked, role = identity_role::Op)]
    AskToJoin { scheme: Scheme, hello: Vec<u8> },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    StopAsking { request: u64 },
    #[tool_op(ends = at_once, role = identity_role::Op)]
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
    #[tool_op(ends = at_once, role = identity_role::Op)]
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
    #[tool_op(ends = at_once, description = "SetAccount with a look, as callers built before it send it.", example = examples::set_look)]
    SetLook {
        account: AccountNumber,
        look: Look,
        picture: Option<BlobId>,
    },
    #[tool_op(ends = at_once, description = "SetAccount with answers one, as callers built before it send it.", example = examples::answer_party)]
    AnswerParty {
        account: AccountNumber,
        party: Party,
        answered: bool,
    },
    #[tool_op(ends = at_once, description = "SetAccount with an avatar, as callers built before it send it.", example = examples::set_avatar)]
    SetAvatar {
        account: AccountNumber,
        avatar: Option<BlobId>,
    },
    #[tool_op(ends = at_once, description = "For a program, acting as itself: the account of one resource it keeps, by the kind and id the program knows it by. The first ask makes it, and every later one answers the same number and shows it as name. The program then sends messages as that account and reads what is private to it, and nothing else ever does: it takes no key, no script and no other manager. When the resource goes, the program hands on what the account owns and sends RevokeMany; the same kind and id is refused from then on. Returns its number.", returns = AccountNumber, example = examples::resource_account)]
    ResourceAccount {
        kind: String,
        id: String,
        name: String,
    },
    #[tool_op(ends = at_once, description = "SetAccount with a bio, as callers built before it send it.", example = examples::set_bio)]
    SetBio {
        account: AccountNumber,
        bio: Option<String>,
    },
    #[tool_op(ends = at_once, description = "SetAccount with answers narrowed_to, as callers built before it send it.", example = examples::narrow_to)]
    NarrowTo {
        account: AccountNumber,
        party: Party,
    },
    #[tool_op(ends = at_once, description = "Set the faces this network lends its people and agents that set no picture of their own, each shown one by its number. faces is the whole list in order, in place of the one before (StandIns answers it), so send the others back to change one; an empty list lends none. Until one is set, the network lends the water birds this program's code brings, which StandIns answers. One added at the end changes nobody's face but those who come to wear it. Each is a picture, and one for each look of SetAccount it has, all blobs as SetAccount takes them. An operator of the network (Operators) or the validators' vote.", example = examples::set_stand_ins)]
    SetStandIns { faces: Vec<StandIn> },
    #[tool_op(ends = at_once, returns = ComputerInvite, role = identity_role::Op)]
    InviteNode {
        key: Option<Vec<u8>>,
        owner: Option<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "SetComputer with invited, as callers built before it send it.", example = examples::node_invited)]
    NodeInvited {
        key: Vec<u8>,
        name: String,
        invite: Vec<u8>,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Let an agent, or someone else, do the ops you name as you, from now on and with nobody asking you, until you take it back (TakeBack). A person signs it for themselves with their own key, so an agent that is told to go on doing something for somebody asks them for it through approvals (ask_from, with this op and them as the signer). to is an account of this network, or owners: whoever owns the network (Operators) at the moment they act. managed_by is, for an agent, who decides what it does and whom it answers: the last one up from it, manager by manager (Get), which is a person, or an agent that manages itself (it may be the very one entrusted); it is null for a person and for owners, and a wrong one is refused, naming the right one. Each of ops is a program and the name of one of its ops as network_schema spells it, such as squash_merge of ducktape-industries/forge; what is entrusted already stays. The one entrusted sends ActAs. vote of valset is used otherwise: valset casts the person's vote itself for each motion the one entrusted asks for (its Ask) or votes for. A vote can put new code in any program, so where the person's vote alone is enough, that is a right to change everything on the network, and the request says so. No op of identity's can be entrusted: a person's keys, recovery words and agents, and this right itself, stay theirs. Three kinds of op are refused as they are used: one the person does in person only, such as a message in their name or more power over their computer; one that needs their key to sign it, such as reading a sealed folder; and one that only a program may send, such as an egress request. A right counts while both accounts act and while the agent has the manager named here.", example = examples::entrust)]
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
    #[tool_op(ends = later, description = "ActAs with one op, as callers built before it send it. Returns what that op answered.", returns = Vec<u8>, example = examples::act_for)]
    ActFor {
        account: AccountNumber,
        program: ProgramId,
        op: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "ActAs with own, as callers built before it send it. It answers whether by may do it, and where not writes nothing.", returns = bool, example = examples::use_entrusted)]
    UseEntrusted {
        account: AccountNumber,
        by: AccountNumber,
        op: String,
    },
    // 56 and 57 opened and closed links on duckpond for a day (task 2604).
    #[tool_op(ends = at_once, description = "Stop being asked: from now on whatever the accounts in others ask you to approve goes through at once as you. Each counts by itself: what an agent under one of them asks waits for your yes as ever, and so does what your own agents ask, until you list them too. approvals has each done (ActAs) and keeps it with its reason, so History there says afterwards what went through and who asked it. A person signs it for themselves with their own key; the switch Auto approvals in Settings, under Approvals, sends it. It covers whatever they can do here, their vote and their computers with it, so it hands over far more than Entrust does: never ask for it to get one thing done. What still waits for the person: their keys, devices and recovery words, ending or pausing their own account, Entrust and this op, words in their name, what a program takes from them in person only, such as letting somebody read a computer's logs, and whatever needs their device. What a program asks on its own account waits too. others names people and agents of this network, at least one and never the sender, and takes the place of the list before, so whoever stays on it is named again (AgreedAhead answers it); where somebody means all agents of theirs, ToName lists them. An agent named counts while whoever decides what it does is the same as now. AskMeAgain ends it, TakeBack with no ops takes one of others off, and AgreeAheadTo adds one.", example = examples::agree_ahead)]
    AgreeAhead { others: Vec<AccountNumber> } = 58,
    #[tool_op(ends = at_once, description = "Be asked again: what AgreeAhead or AgreeAheadTo let through waits for the sender's yes from this op on. What went through before stays done. Whoever agreed ahead; where it isn't on, this changes nothing.", example = examples::ask_me_again)]
    AskMeAgain,
    #[tool_op(ends = later, description = "ActAs with by and ops, as callers built before it send it.", example = examples::do_agreed)]
    DoAgreed {
        account: AccountNumber,
        by: AccountNumber,
        ops: Vec<WholeOp>,
    },
    #[tool_op(ends = at_once, description = "SetEphemeralKey with opens, as callers built before it send it.", example = examples::add_ephemeral_key)]
    AddEphemeralKey {
        key: Vec<u8>,
        place: ResourceAddress,
        rights: Rights,
        until: u64,
        proof: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "SetEphemeralKey with opens null, as callers built before it send it.", example = examples::remove_ephemeral_key)]
    RemoveEphemeralKey { key: Vec<u8> },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    AddGuard {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
        beside: Vec<Vec<u8>>,
    },
    #[tool_op(ends = at_once, description = "Say of keys that are on your own account whether they are guards (AddGuard says what one is), all of them or none: guards true makes them guards, as for the recovery words or a passkey an account has already, and false lets them stay as ordinary keys. While the account has no guard any key of it sends this, after that a guard alone. With the last guard gone the account is as it was before the first. A key that is so already changes nothing.", example = examples::set_guards)]
    SetGuards { keys: Vec<Vec<u8>>, guards: bool },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    AgreeAheadTo { by: AccountNumber },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    SetAccount {
        account: AccountNumber,
        changes: Vec<Change>,
    },
    #[tool_op(ends = at_once, returns = AccountNumber, role = identity_role::Op)]
    MakeAgent {
        name: String,
        manager: Option<AccountNumber>,
        changes: Vec<Change>,
    },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    Pause {
        account: AccountNumber,
        paused: bool,
    },
    #[tool_op(ends = later, returns = Acted, role = identity_role::Op)]
    ActAs {
        account: AccountNumber,
        by: Option<AccountNumber>,
        what: Doing,
    },
    #[tool_op(ends = at_once, returns = Option<AccountNumber>, role = identity_role::Op)]
    SetComputer { key: Vec<u8>, to: Computer },
    #[tool_op(ends = at_once, role = identity_role::Op)]
    SetEphemeralKey {
        key: Vec<u8>,
        opens: Option<Opening>,
    },
    #[tool_op(ends = at_once, description = "Invite, for a time its maker chose: minutes, from 1 to 4320, which is the 3 days Invite gives, counted from the block this runs in. A person's own device sends it as it sends Invite: they choose on the Invites screen. Returns when the invite ends, in milliseconds since 1970.", returns = u64, example = examples::invite_for)]
    InviteFor { key: Vec<u8>, minutes: u32 },
    #[tool_op(ends = at_once, description = "Have one agent answer the people and agents of every linked network, or with null every agent again. Until it is said otherwise, whoever of another network writes to an agent here is answered by it, under all the rights that agent has, and nothing but its own judgement keeps it from being talked into using them. Name one that can do little: from then on it alone hears them, it answers in each room shared with a linked network (chat), and what they send to another agent isn't delivered, which they are told with its name. An agent narrowed to a list (SetAccount, answers) goes on answering whoever stands on that list, a guest too. An operator of the network (Operators) or the validators' vote.", example = examples::answer_guests_by)]
    AnswerGuestsBy { agent: Option<AccountNumber> },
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
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(role = identity_role::Query)]
    OfKey { key: Vec<u8> },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "A program's own account number, or null.", example = examples::of_program)]
    OfProgram { program: ProgramId },
    #[ask(Reply::Profile(Option<Profile>))]
    #[tool_query(role = identity_role::Query)]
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
    #[tool_query(role = identity_role::Query)]
    Get { number: AccountNumber },
    #[ask(Reply::Generation(u64))]
    #[tool_query(role = identity_role::Query)]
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
    #[tool_query(description = "Whether a program account takes a message from the account from, as callers built before Refuses ask it.", example = examples::hears)]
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
    #[tool_query(role = identity_role::Query)]
    ReadsAs { key: Vec<u8> },
    #[ask(Reply::ReaderKeys(PageResponse<ReaderKey>))]
    #[tool_query(description = "An account's reader keys, a page at a time.", example = examples::reader_keys)]
    ReaderKeys {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(role = identity_role::Query)]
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
    #[tool_query(role = identity_role::Query)]
    Invite { key: Vec<u8> },
    #[ask(Reply::Invites(PageResponse<Vec<u8>>))]
    #[tool_query(description = "UnusedInvites with the keys alone, as callers built before it ask it.", example = examples::invites)]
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
    #[tool_query(role = identity_role::Query)]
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
    #[tool_query(role = identity_role::Query)]
    Crossing { number: AccountNumber },
    #[ask(Reply::Asking(Option<Open<Asking>>))]
    #[tool_query(role = identity_role::Query)]
    Asking { place: u64 },
    #[ask(Reply::AskingAnswers(Vec<Open<AskingAnswer>>))]
    #[tool_query(role = identity_role::Query)]
    AskingAnswers { request: u64, from: u32, limit: u32 },
    #[ask(Reply::Acts(Acting))]
    #[tool_query(description = "Whether key acts for account now, the height it stopped at, or never, as callers built before ActsAs ask it.", example = examples::acts)]
    Acts {
        account: AccountNumber,
        key: Vec<u8>,
    },
    #[ask(Reply::Statuses(PageResponse<Open<Stated>>))]
    #[tool_query(description = "Every account that has a status line, with who set it, in number order a page at a time. Beside one name, ask Status.", example = examples::statuses)]
    Statuses { page: PageRequest },
    #[ask(Reply::Blocks(Vec<bool>))]
    #[tool_query(description = "Refuses with blocked, as callers built before it ask it.", example = examples::blocks)]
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
    #[tool_query(description = "What to show of each account, in the order asked, null where there is none: number, name, picture (or the one the network lends it), kind, whether it is revoked, what it is, for a program account that was narrowed whom it answers, its pictures for each look (SetAccount), and home, for another network's account what this network calls that network. Say such an account by both, harbor/mina, or link 4/mina where home is null: mina alone may be somebody here. No keys: Get has the whole record.", example = examples::faces)]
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
    #[tool_query(description = "Whether account acts for any of any_of now, as callers built before ActsAs ask it.", example = examples::acts_for)]
    ActsFor {
        account: AccountNumber,
        any_of: Vec<AccountNumber>,
    },
    #[ask(Reply::NodeInvite(Option<Open<NodeInvite>>))]
    #[tool_query(role = identity_role::Query)]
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
    #[tool_query(description = "What an account may do as other people, and as whom, a page at a time: what they entrusted to it (Entrust). ActAs sends such an op; valset casts an entrusted vote itself as the account asks for one. What stands for whoever owns the network is under owners, and is yours while Operates says so of you.", example = examples::entrusted_to)]
    EntrustedTo { to: Holder, page: PageRequest },
    #[ask(Reply::MayActFor(Vec<AccountNumber>))]
    #[tool_query(description = "ActsAs on entrusted, as callers built before it ask it.", example = examples::may_act_for)]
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
    #[tool_query(description = "DoneBy of the op that runs now, as callers built before it ask it: who had it sent, or null.", example = examples::sent_by)]
    SentBy { ticket: u64 },
    #[ask(Reply::Sent(Vec<Open<DoneFor>>))]
    #[tool_query(description = "DoneBy of ops of the past, as callers built before it ask it.", example = examples::had_sent)]
    HadSent { ops: Vec<SentAt> },
    // 72 and 73 answered those links.
    #[ask(Reply::AgreedAhead(Option<Open<AgreedAhead>>))]
    #[tool_query(description = "Whose requests a person agreed to ahead (AgreeAhead): the accounts they named, which alone are covered, whether each counts now, which of those named it is an agent under, and since when. null where the person is asked each time.", example = examples::agreed_ahead)]
    AgreedAhead { account: AccountNumber } = 74,
    #[ask(Reply::MayActFor(Vec<AccountNumber>))]
    #[tool_query(description = "ActsAs on agreed, as callers built before it ask it.", example = examples::agreed_to)]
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
    #[tool_query(role = identity_role::Query)]
    EphemeralKeys {
        place: Option<ResourceAddress>,
        page: PageRequest,
    },
    #[ask(Reply::Opens(Option<Open<Opens>>))]
    #[tool_query(role = identity_role::Query)]
    Opens { key: Vec<u8> },
    #[ask(Reply::ShownOutside(bool))]
    #[tool_query(description = "Whether an ephemeral key opens this thing now, so that somebody with no account reads it: what a screen that shows the thing says to everyone here. EphemeralKeys lists the keys, those that open nothing now too.", example = examples::shown_outside)]
    ShownOutside { place: ResourceAddress },
    #[ask(Reply::KeysGone(Vec<u64>))]
    #[tool_query(description = "For each of accounts, in their order, how many keys it had and has no more: signing keys that left it, removed or gone as it was revoked, and sealing keys its recovery words replaced (PublishRecoveryKey). The number rises in the very op that takes the key, and never falls. Keep it beside something that an account's keys can open, and compare it as you hand that out: a larger one now means that somebody who has it may be on the account no longer. A key that leaves and comes back counts too, and an account with none gone, or no such account, answers 0. key-gone is announced at the account as it rises.", example = examples::keys_gone)]
    KeysGone { accounts: Vec<AccountNumber> },
    #[ask(Reply::Guards(PageResponse<Key>))]
    #[tool_query(role = identity_role::Query)]
    Guards {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::MayCount(bool))]
    #[tool_query(description = "Whether an op that counts goes through signed by key, a key of account: true where the account has no guard or the key is one. The same is read off Guards.", example = examples::may_count)]
    MayCount {
        account: AccountNumber,
        key: Vec<u8>,
    },
    #[ask(Reply::Known(Vec<Option<Open<Known>>>))]
    #[tool_query(role = identity_role::Query)]
    Who { are: Vec<Reference> },
    #[ask(Reply::Listed(KnownPage))]
    #[tool_query(role = identity_role::Query)]
    Find { which: Which, page: PageRequest },
    #[ask(Reply::MayActFor(Vec<AccountNumber>))]
    #[tool_query(role = identity_role::Query)]
    ActsAs {
        among: Vec<AccountNumber>,
        on: Ground,
    },
    #[ask(Reply::ReadFor(Open<ReadsFor>))]
    #[tool_query(role = identity_role::Query)]
    ReadFor { asker: Asker },
    #[ask(Reply::Sent(Vec<Open<DoneFor>>))]
    #[tool_query(role = identity_role::Query)]
    DoneBy { ops: Vec<Ran> },
    #[ask(Reply::Refuses(Vec<bool>))]
    #[tool_query(role = identity_role::Query)]
    Refuses {
        pairs: Vec<(AccountNumber, AccountNumber)>,
        why: Refusal,
    },
    #[ask(Reply::UnusedInvites(PageRows<Open<UnusedInvite>>))]
    #[tool_query(description = "The invites maker made that somebody can still come in with, the one that ends last first, a page at a time: each one's key, which WithdrawInvite takes, and until when it works, in milliseconds since 1970. One that was used, withdrawn or ran out is not among them. They let nobody in while maker is suspended or revoked. A person's own stand under that person's number.", example = examples::unused_invites)]
    UnusedInvites {
        maker: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::UnusedInvite(Option<Open<UnusedInvite>>))]
    #[tool_query(description = "Whether anybody used an invite, by its key: until when it works, in milliseconds since 1970, for as long as nobody did, also once that time is past; null once it was used or withdrawn, and for one never made. Invite says whether it lets somebody in now.", example = examples::unused_invite)]
    UnusedInvite { key: Vec<u8> },
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(role = identity_role::Query)]
    GuestsAnsweredBy,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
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
    Known(Vec<Option<Open<Known>>>),
    Listed(KnownPage),
    ReadFor(Open<ReadsFor>),
    Refuses(Vec<bool>),
    UnusedInvites(PageRows<Open<UnusedInvite>>),
    UnusedInvite(Option<Open<UnusedInvite>>),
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
            "SetAccount",
            "MakeAgent",
            "Pause",
            "ActAs",
            "SetComputer",
            "SetEphemeralKey",
            "InviteFor",
            "AnswerGuestsBy",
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
            "Who",
            "Find",
            "ActsAs",
            "ReadFor",
            "DoneBy",
            "Refuses",
            "UnusedInvites",
            "UnusedInvite",
            "GuestsAnsweredBy",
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
            "Known",
            "Listed",
            "ReadFor",
            "Refuses",
            "UnusedInvites",
            "UnusedInvite",
        ]
    );
}
