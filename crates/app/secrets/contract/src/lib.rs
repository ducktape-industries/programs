//! The `secrets` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
#![allow(deprecated)]

mod examples;

pub use ::program::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/secrets";
/// The object kind a notice to an account that was let read a secret is of, and its reason.
pub const READER: &str = "reader";
pub const LET_IN: &str = "let in";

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
    "Where a person keeps an API key, a token or a password that they alone, and whom they let, can open. Reach for it when somebody wants to keep or share one, asks where one is, or has pasted one in a message. No agent ever sees a person's value: it finds what is there under that person's account (Refs), sends them this program's screen, duck://<network>/@ducktape-industries/secrets, to put a value in or to open it, and has them approve who else may (Offer, through approvals). Never ask for a value in a message, nor write one in an op or a command: everyone reads those. A password an agent makes for somebody is the agent's own secret, sealed as it is made and offered to them. No program is handed a value, and an agent that programs run can open none, so a job that needs a key runs on the computer that has it (workspace), or goes out through egress. The key or login of an AI provider that this network's agents run on is the model program's to keep. The guide has the steps: ## Keep a value for somebody, ## Let somebody else open it, ## Keep a value you made yourself, ## When a program or an agent needs the value."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Make a secret of the sender's: a name and what it is (label), with no value yet, which Store brings. Only its maker changes it or puts its value in, so a person makes their own. kind is value. access.read is null, or the id of an ownership policy whose people may ask for it, never an account: to let one person read it, leave it null and Offer them the secret. Nothing signs with a secret or injects one, so a Key kind and a sign or inject policy are refused. A blank name, or one you already hold, is refused.", example = crate::examples::create)]
    Create {
        name: String,
        kind: SecretKind,
        label: String,
        access: Access,
    } = 0,
    #[tool_op(ends = at_once, description = "Set which ownership policy, by its id, lets a team ask for one of your secrets (null: none), beside the accounts you offered it to: you approve each ask of theirs. It is never an account's number: Offer lets one person read it. An ask of an account that may no longer read it goes, answered or not. A sign or inject policy is refused, since nothing uses either. Writes nothing when it is unchanged.", example = crate::examples::set_access)]
    SetAccess { name: String, access: Access } = 1,
    #[tool_op(ends = at_once, description = "Rename the label people see for one of your secrets.", example = crate::examples::relabel)]
    Relabel { name: String, label: String } = 2,
    #[tool_op(ends = at_once, description = "Remove one of your secrets for good: who was let read it, its asks, and its value, which the vault deletes. The name is free again once the last of them is gone, some blocks later. What somebody opened before they still have, so change it where it is used.", example = crate::examples::remove)]
    Remove { name: String } = 3,
    #[tool_op(ends = at_once, description = "Let accounts read one of your secrets, beside whoever its read policy admits. Each is told once, finds it in Shared, and gets the value by an Ask from any device of theirs from then on, with no approval of yours, until you Withdraw. An ask of theirs that waited for you is admitted. You are passed over, since you read it anyway, and so is one let in already; a number no account has is refused.", example = crate::examples::offer)]
    Offer {
        name: String,
        accounts: Vec<AccountNumber>,
    } = 4,
    #[tool_op(ends = at_once, description = "Stop accounts you offered one of your secrets to from reading it, unless its read policy admits them. Every ask of theirs goes, one that waits and one that was answered, a page a block. A value they have seen stays seen: to end that, change it where it is used and Store the new one.", example = crate::examples::withdraw)]
    Withdraw {
        name: String,
        accounts: Vec<AccountNumber>,
    } = 5,
    #[tool_op(ends = later, description = "Put a value in one of your secrets, in place of the one it has. Everyone reads what an op carries, so the value is sealed first, on the computer it is on: node is the key the Vault query answers, and sealed what `ducktape seal ducktape-industries/secrets <node> <your account's number>/<name>` prints. The app's screen does both, and the guide's ## What is sealed has the bytes. Refused where another node keeps values by now: ask Vault again and seal it to that one. It ends as the vault holds the value, or cannot take it and why, which Value answers from then on; the value of before stands until then.", example = crate::examples::store)]
    Store {
        name: String,
        node: Vec<u8>,
        sealed: Vec<u8>,
    } = 7,
    #[tool_op(ends = at_once, description = "From a vault older than numbered values: HeldValues for a value without one.", example = crate::examples::held)]
    Held {
        secrets: Vec<SecretRef>,
        from: Option<Vec<u8>>,
    } = 8,
    #[tool_op(ends = at_once, description = "From a vault older than numbered values: LostValues for a value without one.", example = crate::examples::dropped)]
    Dropped { secrets: Vec<SecretRef> } = 9,
    #[tool_op(ends = later, description = "Ask for a secret's value on a person's device, which signs this with its own key: an account that only programs act for, as most agents are, cannot. to names the key the answer is sealed to (`ducktape wallet recipient` prints a wallet's, and `ducktape open` opens the answer), and why is deliver. An account the owner offered it to is answered at once. Any other ask, the owner's own too, waits for the owner, who approves or declines it on a card in approvals; where the vault holds no value yet, it waits for that first. Refused for a secret nobody made, for an account that may not read it, and where no program fills the approvals role. AsksOf with the signing key lists it with its id. It ends with the value sealed to the device, or with why none comes.", example = crate::examples::ask)]
    Ask {
        owner: AccountNumber,
        name: String,
        to: To,
        why: For,
    } = 10,
    #[tool_op(ends = at_once, description = "The secret's owner admits one ask that waits: the op their approvals choice sends, which settles that choice. One approved already stays as it is; one declined is refused, since its asker reads that it was, and so is one whose asker may no longer read the secret.", example = crate::examples::approve)]
    Approve { id: u64 } = 11,
    #[tool_op(ends = at_once, description = "The secret's owner declines one ask that waits, which settles its approvals choice: its asker then closes it. One declined already stays as it is; one approved is refused, so a late no from another device never undoes a yes. Close takes an approval back.", example = crate::examples::decline)]
    Decline { id: u64 } = 12,
    #[tool_op(ends = at_once, description = "From the node holding the value: it answers an admitted ask with the value sealed to the device.", example = crate::examples::answer)]
    Answer { id: u64, sealed: Vec<u8> } = 13,
    #[tool_op(ends = at_once, description = "Take an ask away: the key that asked closes its own once it took the answer or stopped asking, and the secret's owner closes any ask for it, such as one of a device that is gone. One closed already stays gone.", example = crate::examples::close)]
    Close { id: u64 } = 14,
    #[tool_op(ends = at_once, description = "Nobody has to send it: it opens the halo lane one vault hands its values to the next on, which secrets does by itself, unless halo lists it already. Any account, or a node an account claimed.", example = crate::examples::register)]
    Register = 15,
    #[tool_op(ends = at_once, description = "Nobody has to send it: secrets lets go by itself (Lost) of the values of a node that halo places no secrets slot on any more, and this does it for a page of the secrets HeldBy or Sealed lists for it. Refused while halo places one there. Any account, or a node an account claimed.", example = crate::examples::unplaced)]
    Unplaced {
        node: Vec<u8>,
        secrets: Vec<SecretRef>,
    } = 16,
    #[tool_op(ends = at_once, description = "From a node running a secrets slot: it holds these values, ones sealed to it by Store (from null), or ones handed over by the node that held them (from that node, taken by the vault's node). Each is settled by itself: a value replaced or removed meanwhile changes nothing and is listed for that node to delete.", example = crate::examples::held_values)]
    HeldValues {
        values: Vec<ValueRef>,
        from: Option<Vec<u8>>,
    } = 18,
    #[tool_op(ends = at_once, description = "From the node holding these values: they are gone from it; each secret then waits for its owner to put a value in again, and Value answers why until then. One it does not hold is passed over.", example = crate::examples::lost_values)]
    LostValues { values: Vec<ValueRef> } = 19,
    #[tool_op(ends = at_once, description = "From the node these values are sealed to: it cannot take them, with why, which Value then answers until the owner puts a value in again. One that no longer waits for it is passed over.", example = crate::examples::untaken_values)]
    UntakenValues { values: Vec<Untaken> } = 20,
    #[tool_op(ends = at_once, description = "From the node holding the value: it cannot answer an admitted ask, which ends as failed, with why.", example = crate::examples::unanswerable)]
    Unanswerable { id: u64, why: String } = 21,
    #[tool_op(ends = at_once, description = "From a node that Deleting listed these values for: they are gone from it. Once halo places no secrets slot there, any account may say so, or a node an account claimed.", example = crate::examples::deleted)]
    Deleted {
        node: Vec<u8>,
        values: Vec<ValueRef>,
    } = 22,
    #[tool_op(
        ends = at_once,
        description = "Nobody has to send it: the next page of what an upgrade began over older rows, which secrets books by itself. Any account, or a node an account claimed."
    )]
    CarryOn = 23,
    #[tool_op(ends = at_once, description = "Nobody has to send it: the next page of a secret's asks and readers follow what became of it, which secrets books by itself. Any account, or a node an account claimed.", example = crate::examples::follow)]
    Follow { owner: AccountNumber, name: String } = 24,
    #[tool_op(ends = at_once, description = "Nobody has to send it: halo has it sent the block after a node runs less of this program. Once halo places no secrets slot on the node, every value it held or was sealed is gone: each reads as untaken, with why, and its open asks wait for its owner to put it in again. A node with a slot, running or idle, changes nothing. Any account, or a node an account claimed.", example = crate::examples::node_lost)]
    Lost { node: Vec<u8>, limit: u64 } = 25,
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
    #[tool_query(description = "One secret by owner and name, never its value: its kind, label, access policies and creation time (ms); null for none.", example = crate::examples::secret)]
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
    #[tool_query(description = "A page of the accounts its owner let read one secret with Offer. Whoever its read policy admits reads it too and is not listed: Ref names that policy.", example = crate::examples::offered_to)]
    OfferedTo {
        owner: AccountNumber,
        name: String,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Vault(Option<Vec<u8>>))]
    #[tool_query(description = "The node key of the computer that keeps this network's values, which Store seals to; null while there is none, and then nothing can be stored. It stays the vault while it is off. Which slot in halo counts is in the guide's ## The vault.", example = crate::examples::vault)]
    Vault = 5,
    #[ask(Reply::Holder(Option<Vec<u8>>))]
    #[tool_query(description = "The node key of the computer that holds one secret's value; null when none does. Value says why.", example = crate::examples::holder)]
    Holder { owner: AccountNumber, name: String } = 6,
    #[ask(Reply::HeldBy(PageResponse<SecretRef>))]
    #[tool_query(description = "A page of the secrets one node holds the values of.", example = crate::examples::held_by)]
    HeldBy { node: Vec<u8>, page: PageRequest } = 7,
    #[ask(Reply::Stored(PageResponse<StoredRow>))]
    #[deprecated(note = "Sealed lists the values sealed to one node")]
    #[tool_query(description = "Refused: Sealed lists the values sealed to one node.")]
    Stored { node: Vec<u8>, page: PageRequest } = 8,
    #[ask(Reply::Ask(Option<AskRow>))]
    #[tool_query(description = "One ask by id, and how it stands; null for none, or once it was closed.", example = crate::examples::one_ask)]
    Ask { id: u64 } = 9,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[tool_query(description = "A page of the asks for an owner's secrets, by secret name, ended ones too: OpenAsks leaves those out.", example = crate::examples::asks)]
    Asks {
        owner: AccountNumber,
        page: PageRequest,
    } = 10,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[tool_query(description = "A page of the asks one key (a device) made.", example = crate::examples::asks_of)]
    AsksOf { key: Vec<u8>, page: PageRequest } = 11,
    #[ask(Reply::Unplaced(PageResponse<Vec<u8>>))]
    #[tool_query(description = "A page of the nodes that by the chain hold, await or must delete values but on which halo places no secrets slot any more: what Unplaced and Deleted are for.", example = crate::examples::unplaced_holders)]
    Unplaced { page: PageRequest } = 15,
    #[ask(Reply::Waiting(PageResponse<WaitingValue>))]
    #[deprecated(
        note = "a vault that asks this keeps the name in the seal as part of the value: Sealed lists what this did"
    )]
    #[tool_query(
        description = "Refused: Sealed lists the values sealed to one node, each with its number."
    )]
    Waiting { node: Vec<u8>, page: PageRequest } = 16,
    #[ask(Reply::Values(PageResponse<ValueRef>))]
    #[tool_query(description = "A page of the values one node holds, each with its number.", example = crate::examples::values)]
    Values { node: Vec<u8>, page: PageRequest } = 17,
    #[ask(Reply::Values(PageResponse<ValueRef>))]
    #[tool_query(description = "A page of the values one node must delete: replaced, removed or moved to another node.", example = crate::examples::deleting)]
    Deleting { node: Vec<u8>, page: PageRequest } = 18,
    #[ask(Reply::Value(ValueStanding))]
    #[tool_query(description = "Whether a secret has its value, which to ask before saying that it does: held is the node keeping it, waiting the node that has yet to take the one put in last, and untaken why the vault does not have that one. All three are null for a secret no value was ever put in.", example = crate::examples::value)]
    Value { owner: AccountNumber, name: String } = 19,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[tool_query(description = "A page of the asks for an owner's secrets that are not ended: waiting for the value or the owner, or admitted and not answered yet. By secret name.", example = crate::examples::open_asks)]
    OpenAsks {
        owner: AccountNumber,
        page: PageRequest,
    } = 20,
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (an account that was let read a secret: whose and which, and the secret it opens, never its value); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    } = 21,
    #[ask(Reply::Shared(PageRows<RefRow>))]
    #[tool_query(description = "A page of the secrets other accounts let one account read with Offer, each with its owner, its label and its policies. One it may read by a policy alone is not listed.", example = crate::examples::shared)]
    Shared {
        account: AccountNumber,
        page: PageRequest,
    } = 22,
    #[ask(Reply::MayRead(bool))]
    #[tool_query(description = "Whether an account may read a secret as things stand: its owner, an account its owner let read it, or one its read policy admits. False for a secret that is not there.", example = crate::examples::may_read)]
    MayRead {
        owner: AccountNumber,
        name: String,
        account: AccountNumber,
    } = 23,
    #[ask(Reply::Waiting(PageResponse<WaitingValue>))]
    #[tool_query(description = "A page of the values sealed to one node, as Store describes it, that it has not taken yet, each with its number.", example = crate::examples::sealed)]
    Sealed { node: Vec<u8>, page: PageRequest } = 24,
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
    Words(Option<Box<notifications_contract::Words>>) = 18,
    Shared(PageRows<RefRow>) = 19,
    MayRead(bool) = 20,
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
            "Lost"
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
            "Sealed"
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
            "MayRead"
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

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
