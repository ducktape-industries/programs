//! The `secrets` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
#![allow(deprecated)]

mod examples;
mod guards;

pub use ::program::{AccountNumber, BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use guards::counts;
pub use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/secrets";
/// The object kind a notice to an account that was let read a secret is of, and its reason.
pub const READER: &str = "reader";
pub const LET_IN: &str = "let in";
/// The object kind a notice to an owner that a value should be changed is of, and its reasons, the
/// more pressing after the less.
pub const VALUE: &str = "value";
pub const IN_VAULT: &str = "in a vault";
pub const WAS_IN_VAULT: &str = "was in a vault";
pub const KEY_LEFT: &str = "a key left";
/// The object kind a notice to an owner that a reader waits for a copy is of, and its reason.
pub const COPY: &str = "copy";
pub const WAITS: &str = "waits";
/// The blob kind of a sealed copy.
pub const COPY_KIND: &str = "secret-copy";
/// How many bytes an X-Wing public key has.
pub const SEALING_KEY: usize = 1216;
/// What an account's MLS key signs `key_statement` under.
pub const KEY_NAMESPACE: &[u8] = b"ducktape/secrets-key/v1";

/// The words an account's MLS key signs to say which key its copies are sealed to: borsh of the
/// network, the name the account's device group is kept under (`KeptAs`), the account and the key.
pub fn key_statement(
    network: &[u8],
    kept_as: &str,
    account: AccountNumber,
    public: &[u8],
) -> Vec<u8> {
    ::program::abi::encode(&(network, kept_as, account, public))
}

/// A signing key's algorithm, as the vault's transit engine makes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Algorithm {
    /// Ed25519.
    Ed25519,
    /// ECDSA over NIST P-256.
    EcdsaP256,
    /// RSA with a 2048-bit modulus.
    Rsa2048,
    /// RSA with a 4096-bit modulus.
    Rsa4096,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum SecretKind {
    /// A value: a password, a token, a file.
    Value,
    Key(Algorithm),
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Access {
    pub read: Option<u64>,
    pub sign: Option<u64>,
    pub inject: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SecretRow {
    pub kind: SecretKind,
    pub label: String,
    pub access: Access,
    pub created: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RefRow {
    pub owner: AccountNumber,
    pub name: String,
    pub secret: SecretRow,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SecretRef {
    pub owner: AccountNumber,
    pub name: String,
}

/// What an account's copies are sealed to: an X-Wing key that each device of the account makes from
/// the account's MLS key, which signed it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealingKey {
    pub account_key: [u8; 32],
    pub public: Vec<u8>,
    pub signature: Vec<u8>,
}

/// A value sealed to one of its readers, put on the network as a blob of kind `COPY_KIND`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedCopy {
    pub reader: AccountNumber,
    /// The reader's MLS key whose sealing key it was sealed to.
    pub account_key: [u8; 32],
    pub blob: BlobId,
}

/// A value sealed to one of its readers, as a vault's node carries it in the op.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MovedCopy {
    pub reader: AccountNumber,
    pub account_key: [u8; 32],
    pub sealed: Vec<u8>,
}

/// The copy one reader has of a secret's value.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptCopy {
    pub value: u64,
    pub account_key: [u8; 32],
    pub blob: BlobId,
    pub len: u64,
}

/// A copy that an account's devices can seal and nobody has: of which secret and value, for whom.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwedCopy {
    pub owner: AccountNumber,
    pub name: String,
    pub value: u64,
    pub reader: AccountNumber,
}

/// A secret's value as things stand: its number, and when it was put, unless a vault had it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CurrentValue {
    pub number: u64,
    /// When it was put (ms); null for one put into a vault, by an earlier version.
    pub put: Option<u64>,
    /// A vault kept it readable on a computer, so whoever controlled that one may have it.
    pub was_in_vault: bool,
}

/// How one account stands to a secret's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum CopyState {
    /// Its devices open the copy it has.
    Opens = 0,
    /// Its copy is sealed under a key that a device which left could have: a device of its own
    /// opens that one and seals it a new one.
    UnderEarlierKey = 1,
    /// It keeps no sealing key yet: its first device to read or put a secret sets one.
    NoKey = 2,
    /// It keeps a sealing key and has no copy: a device of the owner's seals it one.
    NoCopy = 3,
    /// It was taken off, and had a copy of this value.
    TakenOff = 4,
    /// The secret has no value.
    NoValue = 5,
}

/// One account that a secret's value was sealed to, or is to be.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ReaderStanding {
    pub account: AccountNumber,
    pub state: CopyState,
    /// A key that could open a copy of this value has left the account since it was sealed.
    pub key_left: bool,
}

/// How a secret's value stands. The value is worth replacing by a new one if a vault had it, or if
/// any reader was taken off or has `key_left`, on whichever page of readers they come.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Standing {
    pub value: Option<CurrentValue>,
    /// The node on which a vault still keeps a value of this secret as a plain file.
    pub plain_on: Option<Vec<u8>>,
    pub owner: ReaderStanding,
    pub readers: PageResponse<ReaderStanding>,
}

/// A value sealed to the vault's node, waiting for the vault to take it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stored {
    pub node: Vec<u8>,
    pub sealed: Vec<u8>,
}

/// What a value is bound to in what `Store` seals (abi's `Bound`), so the vault keeps it for no
/// other secret.
pub fn bound_to(owner: AccountNumber, name: &str) -> String {
    format!("{owner}/{name}")
}

/// One value waiting for a vault node, with its secret.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct StoredRow {
    pub owner: AccountNumber,
    pub name: String,
    pub sealed: Vec<u8>,
}

/// One value of a secret: each `Store` gives the value it brings the next number.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ValueRef {
    pub owner: AccountNumber,
    pub name: String,
    pub value: u64,
}

/// One value sealed to a node that it has not taken yet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WaitingValue {
    pub owner: AccountNumber,
    pub name: String,
    pub value: u64,
    pub sealed: Vec<u8>,
}

/// A value the node it was sealed to could not take, and why.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Untaken {
    pub value: ValueRef,
    pub why: String,
}

/// A value's number and the node it is on or sealed to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NodeValue {
    pub node: Vec<u8>,
    pub value: u64,
}

/// Where a secret's value stands: held, waiting for its node, or neither: `untaken` then says why
/// the vault has not the one put in last, and is null where none was ever put in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ValueStanding {
    pub held: Option<NodeValue>,
    pub waiting: Option<NodeValue>,
    pub untaken: Option<String>,
}

/// Whose key an ask's answer is sealed to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum To {
    /// A person's device, by the X25519 key it opens the answer with.
    Device { recipient: [u8; 32] } = 1,
}

/// What an ask is for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum For {
    /// The value itself, to the asking device.
    Deliver = 1,
}

/// Where an ask stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum AskState {
    /// Admitted, by its owner's approval or by their pick of its account: the vault seals the value.
    Admitted,
    /// Waiting for the secret's owner to approve or decline.
    WaitingOwner,
    /// Waiting for the owner to put the value in.
    WaitingValue,
    /// A delivery's value, sealed to the device.
    Answered { sealed: Vec<u8> },
    /// The owner declined it: its asker stops asking and closes it.
    Declined,
    /// The node holding the value could not answer it: its asker reads why and closes it.
    Failed { why: String },
}

/// The key secrets asks approvals an ask's choice under.
pub fn choice_key(ask: u64) -> String {
    ask.to_string()
}

/// One ask: whose secret, sealed to whom, for what, asked by which key and account, and its state.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskRow {
    pub owner: AccountNumber,
    pub name: String,
    pub to: To,
    pub why: For,
    pub key: Vec<u8>,
    pub by: Option<AccountNumber>,
    pub state: AskState,
    pub at: u64,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskEntry {
    pub id: u64,
    pub ask: AskRow,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Where a person keeps an API key, a token or a password that only their own devices, and those of whom they let, can open: no computer of the network can, whoever runs it. Reach for it when somebody wants to keep or share one, asks where one is, or has pasted one in a message. No agent ever sees a person's value: it finds what is there under that person's account (Refs), sends them this program's screen, duck://<network>/@ducktape-industries/secrets, to put a value in or to open it, and has them approve who else may (Offer, through approvals). Never ask for a value in a message, nor write one in an op or a command: everyone reads those. A password an agent makes for somebody is the agent's own secret, sealed as it is made and offered to them. No program is handed a value. An agent that was let open one can hand it to a command without seeing it, on the computer that keeps the agent's signing key; for one that only programs act for, the job runs on the computer that has the key (workspace), or goes out through egress. The key or login of an AI provider that this network's agents run on is the model program's to keep. The guide has the steps: ## Keep a value for somebody, ## Let somebody else open it, ## Keep a value you made yourself, ## When a program or an agent needs the value."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Make a secret of the sender's: a name and what it is (label), with no value yet, which Put brings. Only its maker changes it or puts its value in, so a person makes their own. kind is value, and access is null throughout: Offer says who else reads it, so a policy is refused, and so is a Key kind. A blank name, or one you already hold, is refused.", example = crate::examples::create)]
    Create {
        name: String,
        kind: SecretKind,
        label: String,
        access: Access,
    } = 0,
    #[deprecated(note = "no policy lets anyone read a secret: Offer it to each account")]
    #[tool_op(ends = at_once, description = "Clear the policies that an older version of this program kept with one of your secrets: access is null throughout. Any policy is refused, since a value is sealed to each account that reads it and a policy names none: Offer the secret to those you mean.")]
    SetAccess { name: String, access: Access } = 1,
    #[tool_op(ends = at_once, description = "Rename the label people see for one of your secrets.", example = crate::examples::relabel)]
    Relabel { name: String, label: String } = 2,
    #[tool_op(ends = at_once, description = "Remove one of your secrets for good: who was let read it, and every copy of its value. The name is free again once the last of them is gone, some blocks later. What somebody opened before they still have, so end it at the service it belongs to.", example = crate::examples::remove)]
    Remove { name: String } = 3,
    #[tool_op(ends = at_once, description = "Let accounts read one of your secrets, from now on and with no further yes of yours, until you Withdraw. Each is told once and finds it in Shared. A device of yours then seals each a copy of the value: at once where the Secrets screen or `ducktape-sealed secret share` sent this, and after this op alone the next time Secrets is open on one. An account that keeps no key yet (Keys answers null) gets it once it opened Secrets, and you are told as it does. You are passed over, since you read it anyway, and so is one let in already; a number no account has is refused.", example = crate::examples::offer)]
    Offer {
        name: String,
        accounts: Vec<AccountNumber>,
    } = 4,
    #[tool_op(ends = at_once, description = "Stop accounts you offered one of your secrets to from reading it: their copies go from the network at once. A value they have seen stays seen, and Standing names them as taken_off for as long as that value stands: get a new one from the service it belongs to and put it.", example = crate::examples::withdraw)]
    Withdraw {
        name: String,
        accounts: Vec<AccountNumber>,
    } = 5,
    #[deprecated(
        note = "a value is sealed to its readers and to no computer: Put brings it, as `ducktape-sealed secret put` and the Secrets screen do"
    )]
    #[tool_op(ends = at_once, description = "Refused: no computer keeps values any more. Put brings a value sealed to those who read it, which the Secrets screen and `ducktape-sealed secret put` send.")]
    Store {
        name: String,
        node: Vec<u8>,
        sealed: Vec<u8>,
    } = 7,
    #[deprecated(note = "no node holds values any more: Moved takes them out of a vault")]
    #[tool_op(ends = at_once, description = "Refused: no computer takes values any more.")]
    Held {
        secrets: Vec<SecretRef>,
        from: Option<Vec<u8>>,
    } = 8,
    #[deprecated(note = "LostValues says which value a vault lost")]
    #[tool_op(ends = at_once, description = "Refused: LostValues says which value a computer lost.")]
    Dropped { secrets: Vec<SecretRef> } = 9,
    #[deprecated(
        note = "nobody asks for a value: whoever may read it has a copy of their own, which `ducktape-sealed secret get` and the Secrets screen open"
    )]
    #[tool_op(ends = at_once, description = "Refused: whoever may read a secret has a copy of its value, which Copy names and their own device opens. The Secrets screen and `ducktape-sealed secret get` do.")]
    Ask {
        owner: AccountNumber,
        name: String,
        to: To,
        why: For,
    } = 10,
    #[deprecated(note = "asks have ended: Offer lets an account read a secret")]
    #[tool_op(ends = at_once, description = "Refused: nobody asks for a value any more. Offer lets an account read a secret.")]
    Approve { id: u64 } = 11,
    #[deprecated(note = "asks have ended, so nothing waits to be declined")]
    #[tool_op(ends = at_once, description = "Refused: nobody asks for a value any more, so nothing waits to be declined.")]
    Decline { id: u64 } = 12,
    #[deprecated(note = "asks have ended, so no node answers one")]
    #[tool_op(ends = at_once, description = "Refused: nobody asks for a value any more.")]
    Answer { id: u64, sealed: Vec<u8> } = 13,
    #[deprecated(note = "asks have ended, and every one was taken away")]
    #[tool_op(ends = at_once, description = "Refused: nobody asks for a value any more, and every ask was taken away.")]
    Close { id: u64 } = 14,
    #[deprecated(note = "vaults hand each other nothing any more, so they need no lane")]
    #[tool_op(ends = at_once, description = "Refused: no computer hands values to another any more.")]
    Register = 15,
    #[deprecated(note = "secrets lets go of what a node held by itself, as halo tells it (Lost)")]
    #[tool_op(ends = at_once, description = "Refused: secrets lets go by itself (Lost) of what a computer held.")]
    Unplaced {
        node: Vec<u8>,
        secrets: Vec<SecretRef>,
    } = 16,
    #[deprecated(note = "no node takes values any more: Moved takes them out of a vault")]
    #[tool_op(ends = at_once, description = "Refused: no computer takes values any more. Moved takes them out of one.")]
    HeldValues {
        values: Vec<ValueRef>,
        from: Option<Vec<u8>>,
    } = 18,
    #[tool_op(ends = at_once, description = "From a node that an older version of this program had keep these values, or take them: it cannot read them. Standing then answers no value until the owner puts one in. One it does not hold is passed over.", example = crate::examples::lost_values)]
    LostValues { values: Vec<ValueRef> } = 19,
    #[deprecated(note = "LostValues says which value a vault cannot read")]
    #[tool_op(ends = at_once, description = "Refused: LostValues says which value a computer cannot read.")]
    UntakenValues { values: Vec<Untaken> } = 20,
    #[deprecated(note = "asks have ended, so no node answers one")]
    #[tool_op(ends = at_once, description = "Refused: nobody asks for a value any more.")]
    Unanswerable { id: u64, why: String } = 21,
    #[tool_op(ends = at_once, description = "From a node that Deleting listed these values for: they are gone from it. Once it has nothing left to move or delete, secrets gives up its slot there. Once halo places no secrets slot there, any account may say so, or a node an account claimed.", example = crate::examples::deleted)]
    Deleted {
        node: Vec<u8>,
        values: Vec<ValueRef>,
    } = 22,
    #[tool_op(
        ends = at_once,
        description = "Nobody has to send it: the next page of what an upgrade began, which secrets books by itself. It writes nothing once all is done. Any account, or a node an account claimed."
    )]
    CarryOn = 23,
    #[tool_op(ends = at_once, description = "Nobody has to send it: the next page of a secret's copies and readers follow what became of it, a newer value or its removal, which secrets books by itself. Any account, or a node an account claimed.", example = crate::examples::follow)]
    Follow { owner: AccountNumber, name: String } = 24,
    #[tool_op(ends = at_once, description = "Nobody has to send it: halo has it sent the block after a node runs less of this program. Once halo places no secrets slot on the node, every value that an older version kept there is gone, and Standing answers no value for each until its owner puts one in. A node with a slot, running or idle, changes nothing. Any account, or a node an account claimed.", example = crate::examples::node_lost)]
    Lost { node: Vec<u8>, limit: u64 } = 25,
    #[tool_op(ends = at_once, description = "From a device: say which key the copies of your account are sealed to. The Secrets screen and `ducktape-sealed secret` do it by themselves. account_key is the MLS key of the account's device group for this program (identity's DeviceGroup, under the name KeptAs answers), and refused unless it is the live one. public is the X-Wing key that every device of the account makes from its private half, and signature is account_key's, over what the guide's ## The bytes gives. Whoever seals to you checks it too. Unchanged, it writes nothing. Before you send it, share account_key's private half with the account's devices by identity's ShareSecret, under the SHA-256 of the key: a device that starts the group anew sets another key, and by that name the copies under this one still open. The maker of each secret that you may read and have no copy of is told that you can be sealed one.", example = crate::examples::set_key)]
    SetKey {
        account_key: [u8; 32],
        public: Vec<u8>,
        signature: Vec<u8>,
    } = 26,
    #[tool_op(ends = at_once, description = "Put a value in one of your secrets, in place of the one it has. Everyone reads what an op carries, so the value is sealed first, on the device it is on, once for each reader: the Secrets screen and `ducktape-sealed secret put` do it whole, and the guide's ## A client of your own has the steps. copies names each as a blob of kind `secret-copy`, your own among them, since every later copy is sealed from it: refused without, unless you are an agent with no signing key, which opens none. over is the number of the value it takes the place of, as Standing answers it, or null where there is none: refused if another device of yours put one meanwhile. Refused too for a reader who may not read the secret, for one named twice, and for a key that is not the reader's live one, as Keys answers it. From then on the copies of the value before are answered to nobody. A reader left out gets one by Hand, and Owed lists them. End your own hold on the blobs in the same act (blobs' Taken), or their bytes stay for good.", example = crate::examples::put)]
    Put {
        name: String,
        over: Option<u64>,
        copies: Vec<SealedCopy>,
    } = 27,
    #[tool_op(ends = at_once, description = "Bring copies of the value a secret has now, for readers with none under their live key: its owner for any reader, a reader for itself. value is the number of the value that the copies hold, refused once a newer one was put. One that is there already is passed over. The rest is as Put says, and Owed lists what is left to bring.", example = crate::examples::hand)]
    Hand {
        owner: AccountNumber,
        name: String,
        value: u64,
        copies: Vec<SealedCopy>,
    } = 28,
    #[tool_op(ends = at_once, description = "From a node on which an older version of this program kept the value, or was to take it: the value sealed to readers who keep a key and have no copy, its bytes in the op. Each opens it from then on. Once its owner is among them, or, where the owner is an agent with no signing key, once each reader who can keep a key has one, Deleting lists the file for the node to delete. One that a newer value took the place of is passed over.", example = crate::examples::moved)]
    Moved {
        owner: AccountNumber,
        name: String,
        value: u64,
        copies: Vec<MovedCopy>,
    } = 29,
    #[tool_op(
        ends = at_once,
        description = "From the subscriptions role alone: an activity it hands on. One of identity's that says a key left an account has the makers of what that account reads told, and any other changes nothing."
    )]
    Announced(subscriber_trait::Announcement) = 30,
    #[tool_op(ends = at_once, description = "Nobody has to send it: the makers of the secrets that one account reads are told how it stands to them, that it waits for a copy, or that a key which could open its copy left it. secrets books it by itself, a page at a time, and after is where the page before ended. Nobody is told the same twice. Any account, or a node an account claimed.", example = crate::examples::tell_owners)]
    TellOwners {
        account: AccountNumber,
        after: Option<Vec<u8>>,
    } = 31,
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
    #[ask(Reply::Ref(Option<SecretRow>))]
    #[tool_query(description = "One secret by owner and name, never its value: its kind, label and creation time (ms); null for none. A policy in access is one that an older version kept, and lets nobody read.", example = crate::examples::secret)]
    Ref { owner: AccountNumber, name: String } = 0,
    #[ask(Reply::Refs(PageResponse<RefRow>))]
    #[tool_query(description = "A page of the secrets an account made, by name: a person's stand under that person's account, not under their agent's.", example = crate::examples::refs)]
    Refs {
        owner: AccountNumber,
        page: PageRequest,
    } = 1,
    #[ask(Reply::Offered(PageResponse<SecretRef>))]
    #[tool_query(description = "A page of the secrets offered to an account, by owner and name.", example = crate::examples::offered)]
    Offered {
        account: AccountNumber,
        page: PageRequest,
    } = 2,
    #[ask(Reply::OfferedTo(PageResponse<AccountNumber>))]
    #[tool_query(description = "A page of the accounts that its owner let read one secret. Standing answers them with how each stands to the value.", example = crate::examples::offered_to)]
    OfferedTo {
        owner: AccountNumber,
        name: String,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Vault(Option<Vec<u8>>))]
    #[deprecated(note = "no node keeps values: Keys answers what a value is sealed to")]
    #[tool_query(
        description = "Refused: no computer keeps values any more. Keys answers what a value is sealed to."
    )]
    Vault = 5,
    #[ask(Reply::Holder(Option<Vec<u8>>))]
    #[deprecated(note = "no node keeps values: Standing says how a secret's value stands")]
    #[tool_query(
        description = "Refused: no computer keeps values any more. Standing says how a secret's value stands."
    )]
    Holder { owner: AccountNumber, name: String } = 6,
    #[ask(Reply::HeldBy(PageResponse<SecretRef>))]
    #[deprecated(note = "Values lists what a vault still keeps on one node")]
    #[tool_query(
        description = "Refused: Values lists what one node still keeps from an older version."
    )]
    HeldBy { node: Vec<u8>, page: PageRequest } = 7,
    #[ask(Reply::Stored(PageResponse<StoredRow>))]
    #[deprecated(note = "Sealed lists the values sealed to one node")]
    #[tool_query(
        description = "Refused: Sealed lists the values sealed to one node by an older version."
    )]
    Stored { node: Vec<u8>, page: PageRequest } = 8,
    #[ask(Reply::Ask(Option<AskRow>))]
    #[deprecated(note = "asks have ended: Copy answers the copy a reader has")]
    #[tool_query(
        description = "Refused: nobody asks for a value any more. Copy answers the copy a reader has."
    )]
    Ask { id: u64 } = 9,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[deprecated(note = "asks have ended: Standing says how each reader stands")]
    #[tool_query(
        description = "Refused: nobody asks for a value any more. Standing says how each reader stands."
    )]
    Asks {
        owner: AccountNumber,
        page: PageRequest,
    } = 10,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[deprecated(note = "asks have ended: Copy answers the copy a reader has")]
    #[tool_query(
        description = "Refused: nobody asks for a value any more. Copy answers the copy a reader has."
    )]
    AsksOf { key: Vec<u8>, page: PageRequest } = 11,
    #[ask(Reply::Unplaced(PageResponse<Vec<u8>>))]
    #[deprecated(note = "secrets lets go of what a node held by itself, so none is left to list")]
    #[tool_query(description = "Refused: secrets lets go by itself of what a node held.")]
    Unplaced { page: PageRequest } = 15,
    #[ask(Reply::Waiting(PageResponse<WaitingValue>))]
    #[deprecated(
        note = "a vault that asks this keeps the name in the seal as part of the value: Sealed lists what this did"
    )]
    #[tool_query(
        description = "Refused: Sealed lists the values sealed to one node by an older version."
    )]
    Waiting { node: Vec<u8>, page: PageRequest } = 16,
    #[ask(Reply::Values(PageResponse<ValueRef>))]
    #[tool_query(description = "A page of the values that one node still keeps from an older version of this program, each with its number.", example = crate::examples::values)]
    Values { node: Vec<u8>, page: PageRequest } = 17,
    #[ask(Reply::Values(PageResponse<ValueRef>))]
    #[tool_query(description = "A page of the values whose files one node must delete: moved to their readers, replaced or removed.", example = crate::examples::deleting)]
    Deleting { node: Vec<u8>, page: PageRequest } = 18,
    #[ask(Reply::Value(ValueStanding))]
    #[deprecated(note = "Standing says how a secret's value stands, which no node holds")]
    #[tool_query(description = "Refused: Standing says how a secret's value stands.")]
    Value { owner: AccountNumber, name: String } = 19,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[deprecated(note = "asks have ended: Standing says how each reader stands")]
    #[tool_query(
        description = "Refused: nobody asks for a value any more. Standing says how each reader stands."
    )]
    OpenAsks {
        owner: AccountNumber,
        page: PageRequest,
    } = 20,
    #[ask(Reply::Words(Option<Box<notifier_trait::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (an account that was let read a secret, an owner whose value should be changed or whose reader waits for a copy: whose and which secret, never its value); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    } = 21,
    #[ask(Reply::Shared(PageRows<RefRow>))]
    #[tool_query(description = "A page of the secrets other accounts let one account read with Offer, each with its owner and its label.", example = crate::examples::shared)]
    Shared {
        account: AccountNumber,
        page: PageRequest,
    } = 22,
    #[ask(Reply::MayRead(bool))]
    #[tool_query(description = "Whether an account may read a secret as things stand: its owner, or an account its owner let read it. False for a secret that is not there. Standing says whether it can open the value yet.", example = crate::examples::may_read)]
    MayRead {
        owner: AccountNumber,
        name: String,
        account: AccountNumber,
    } = 23,
    #[ask(Reply::Waiting(PageResponse<WaitingValue>))]
    #[tool_query(description = "A page of the values sealed to one node by an older version of this program that it had not taken, each with its number.", example = crate::examples::sealed)]
    Sealed { node: Vec<u8>, page: PageRequest } = 24,
    #[ask(Reply::Keys(Vec<Option<SealingKey>>))]
    #[tool_query(description = "What a value is sealed to for each of accounts, in the order given: its sealing key, the MLS key of the account it goes with, and that key's signature, which whoever seals checks (the guide's ## The bytes). Null for an account that keeps none, or whose key has not been set again since a device left the account.", example = crate::examples::keys)]
    Keys { accounts: Vec<AccountNumber> } = 25,
    #[ask(Reply::Copy(Option<KeptCopy>))]
    #[tool_query(description = "The copy that one reader has of a secret's value: the number of the value, the blob, which any node serves by its digest, its length, and the MLS key of the reader's account it opens under, which may be an earlier one. Null where it has none; Standing says why. Only the reader's own devices open it.", example = crate::examples::copy)]
    Copy {
        owner: AccountNumber,
        name: String,
        reader: AccountNumber,
    } = 26,
    #[ask(Reply::Standing(Option<Standing>))]
    #[tool_query(description = "Whether a secret has its value and who can open it, which to ask before saying that it is kept: value is null while none was put in, owner and readers say how each account stands to it, those taken off since it was put after the rest, and plain_on is a node that still keeps a file of it from an older version. It says too whether the value should be replaced by a new one, which the guide's ## When a value should be changed explains. Each page speaks for the readers on it alone. Null for a secret that is not there.", example = crate::examples::standing)]
    Standing {
        owner: AccountNumber,
        name: String,
        page: PageRequest,
    } = 27,
    #[ask(Reply::Owed(PageResponse<OwedCopy>))]
    #[tool_query(description = "A page of the copies that an account's devices should seal now, and send with Hand: its own of any secret it reads, where the one it has is under an earlier key of the account, and those of readers of its own secrets who keep a key and have none under it. A page may hold none and still have next.", example = crate::examples::owed)]
    Owed {
        account: AccountNumber,
        page: PageRequest,
    } = 28,
    #[ask(Reply::KeptAs(ProgramId))]
    #[tool_query(
        description = "The name that identity keeps each account's device group for this program under, and that each copy is bound to. It stays when the program is renamed."
    )]
    KeptAs = 29,
    #[ask(Reply::OwedAt(Option<u64>))]
    #[tool_query(description = "The height at which an account's devices last came to owe a reader of its secrets a copy: one was let in or came to keep a key, or a value was put. Null where that never was. A client that has paid all that Owed answers reads Owed again once this moves, and once its own account's key does.", example = crate::examples::owed_at)]
    OwedAt { account: AccountNumber } = 30,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Ref(Option<SecretRow>) = 0,
    Refs(PageResponse<RefRow>) = 1,
    Offered(PageResponse<SecretRef>) = 2,
    OfferedTo(PageResponse<AccountNumber>) = 3,
    Vault(Option<Vec<u8>>) = 5,
    Holder(Option<Vec<u8>>) = 6,
    HeldBy(PageResponse<SecretRef>) = 7,
    Stored(PageResponse<StoredRow>) = 8,
    Ask(Option<AskRow>) = 9,
    Asks(PageResponse<AskEntry>) = 10,
    Unplaced(PageResponse<Vec<u8>>) = 14,
    Waiting(PageResponse<WaitingValue>) = 15,
    Values(PageResponse<ValueRef>) = 16,
    Value(ValueStanding) = 17,
    Words(Option<Box<notifier_trait::Words>>) = 18,
    Shared(PageRows<RefRow>) = 19,
    MayRead(bool) = 20,
    Keys(Vec<Option<SealingKey>>) = 21,
    Copy(Option<KeptCopy>) = 22,
    Standing(Option<Standing>) = 23,
    Owed(PageResponse<OwedCopy>) = 24,
    KeptAs(ProgramId) = 25,
    OwedAt(Option<u64>) = 26,
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Create",
            "SetAccess",
            "Relabel",
            "Remove",
            "Offer",
            "Withdraw",
            "-",
            "Store",
            "Held",
            "Dropped",
            "Ask",
            "Approve",
            "Decline",
            "Answer",
            "Close",
            "Register",
            "Unplaced",
            "-",
            "HeldValues",
            "LostValues",
            "UntakenValues",
            "Unanswerable",
            "Deleted",
            "CarryOn",
            "Follow",
            "Lost",
            "SetKey",
            "Put",
            "Hand",
            "Moved",
            "Announced",
            "TellOwners"
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Ref",
            "Refs",
            "Offered",
            "OfferedTo",
            "-",
            "Vault",
            "Holder",
            "HeldBy",
            "Stored",
            "Ask",
            "Asks",
            "AsksOf",
            "-",
            "-",
            "-",
            "Unplaced",
            "Waiting",
            "Values",
            "Deleting",
            "Value",
            "OpenAsks",
            "Words",
            "Shared",
            "MayRead",
            "Sealed",
            "Keys",
            "Copy",
            "Standing",
            "Owed",
            "KeptAs",
            "OwedAt"
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Ref",
            "Refs",
            "Offered",
            "OfferedTo",
            "-",
            "Vault",
            "Holder",
            "HeldBy",
            "Stored",
            "Ask",
            "Asks",
            "-",
            "-",
            "-",
            "Unplaced",
            "Waiting",
            "Values",
            "Value",
            "Words",
            "Shared",
            "MayRead",
            "Keys",
            "Copy",
            "Standing",
            "Owed",
            "KeptAs",
            "OwedAt"
        ]
    );
}

#[test]
fn kind_and_algorithm_variants_only_append() {
    assert_eq!(describe::variants::<SecretKind>(), ["Value", "Key"]);
    assert_eq!(
        describe::variants::<Algorithm>(),
        ["Ed25519", "EcdsaP256", "Rsa2048", "Rsa4096"]
    );
}

#[test]
fn the_inject_paths_tags_stay_retired() {
    assert!(Op::try_from_slice(&[6]).is_err(), "SetInject");
    assert!(Query::try_from_slice(&[4]).is_err(), "Inject");
    assert!(Query::try_from_slice(&[12]).is_err(), "Judge");
    assert!(Reply::try_from_slice(&[4]).is_err(), "Inject");
    assert!(Reply::try_from_slice(&[11]).is_err(), "Judge");
    assert!(To::try_from_slice(&[0]).is_err(), "Node");
    assert!(For::try_from_slice(&[0]).is_err(), "Inject");
    assert_eq!(abi::encode(&For::Deliver), [1]);
    assert_eq!(abi::encode(&To::Device { recipient: [0; 32] })[0], 1);
}

#[test]
fn an_accounts_key_signs_the_same_words_for_good() {
    let words = key_statement(b"net", "secrets", 2, &[9; 3]);
    let borsh = [
        &[3, 0, 0, 0][..],
        b"net",
        &[7, 0, 0, 0],
        b"secrets",
        &2u64.to_le_bytes(),
        &[3, 0, 0, 0, 9, 9, 9],
    ];
    assert_eq!(words, borsh.concat());
    assert_eq!(KEY_NAMESPACE, b"ducktape/secrets-key/v1");
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
