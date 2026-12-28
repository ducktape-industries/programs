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
    "Where a person keeps a credential, an API key, a token or a password, and has it delivered to a device of theirs or of someone they let read it. Use it to store one, say who may read it, find one somebody shared with you (it is here, never in a chat) and ask for one on a device. An AI provider's key or login that this network's agents run on is not here: the model program keeps those, and its Status finds one by its name. It holds the refs of secrets (secret/<owner>/<name>), who may read each, where each value is held, and the asks a person's device makes for one, which one judge rules. A secret is its maker's, so the person whose it is makes it, puts the value in and gets it back, on a computer of theirs: a value is sealed before it leaves the one it is on, and opened on the one that asked. The app does that on this program's screen, duck://<network>/@ducktape-industries/secrets, and the ducktape command does it without the app, as the guide's `## Keep a value and get it back` shows step by step. Its maker signs an Offer that names who else may read one, and a Withdraw that takes them off again; whoever was offered it is told, finds it in Shared and opens it on a computer of theirs whenever they like: the offer is the maker's whole consent, and nobody is asked again. Taking an account off ends what it may ask for from then on, and nothing calls back a value it has seen. A read policy lets a whole ownership group ask, which needs no picking, and the maker then approves each ask. An agent finds a person's secrets under that person's account (Refs with them as the owner), never under its own, sends the maker to that screen or that guide to put the value in, asks them through approvals to sign the rest, and never asks for the value. A secret an agent makes is the agent's own: it seals only a value it made itself, piped into `ducktape seal` from what made it and never written in a command, which everyone reads, and Offers it to the person it is for. No value comes here in the clear: the vault, this program's halo code, keeps the values and answers each admitted delivery sealed to the device that asked. No program is handed a value, and nothing signs with one. An owner's ops act on a secret of the sender's own; the vault's and an asking key's are signed by that key."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Make a secret of yours, a Value. Access names by its id an ownership policy that lets more than you read it (null: none), never an account: to let one person read it, leave it null and Offer them the secret. Nothing signs with a secret or injects one, so a Key kind and a sign or inject policy are refused. Its row is claimed as yours (kind secrets.secret), and who may write its value in the vault is that row's own ownership policy. A blank name, or one you already hold, is refused.", example = crate::examples::create)]
    Create {
        name: String,
        kind: SecretKind,
        label: String,
        access: Access,
    } = 0,
    #[tool_op(ends = at_once, description = "Set which ownership policy, by its id, lets others read one of your secrets beside the accounts you offered it to (null: none). It is never an account's number: Offer lets one person read it. An ask of an account that may no longer read it goes, answered or not. A sign or inject policy is refused, since nothing uses either. Writes nothing when it is unchanged.", example = crate::examples::set_access)]
    SetAccess { name: String, access: Access } = 1,
    #[tool_op(ends = at_once, description = "Rename the label people see for one of your secrets.", example = crate::examples::relabel)]
    Relabel { name: String, label: String } = 2,
    #[tool_op(ends = at_once, description = "Drop one of your secrets: its ref, who was let read it, its asks and the vault's hold of it. The vault then deletes the value it keeps. Its asks and readers go a page a block, and until the last is gone no secret of yours takes the name again.", example = crate::examples::remove)]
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
    #[tool_op(ends = later, description = "Leave one of your secrets' value, sealed to the vault's node key (the node Vault answers), for the vault to take. Whoever has the value seals it on their own computer, since everyone reads what an op carries: `ducktape seal ducktape-industries/secrets <node> <your account's number>/<name>` prints sealed, and so does the app's screen. It is an age file to that key, of borsh (this program's id, bytes), whose bytes are borsh (`<your account's number>/<name>`, the value), and the vault takes none sealed for another secret. The value takes the next number, and Value says whether the vault holds it, has yet to take it or could not take it. The sealed value stays on chain only until then. It ends as the vault says it holds the value, or cannot take it and why.", example = crate::examples::store)]
    Store {
        name: String,
        node: Vec<u8>,
        sealed: Vec<u8>,
    } = 7,
    #[tool_op(ends = at_once, description = "HeldValues for values stored before values had numbers: a numbered value stays as it is.", example = crate::examples::held)]
    Held {
        secrets: Vec<SecretRef>,
        from: Option<Vec<u8>>,
    } = 8,
    #[tool_op(ends = at_once, description = "LostValues for values stored before values had numbers: a numbered value stays as it is.", example = crate::examples::dropped)]
    Dropped { secrets: Vec<SecretRef> } = 9,
    #[tool_op(ends = later, description = "Ask for a secret's value, signed by a person's device as its own account: to names the X25519 key the answer is sealed to (`ducktape wallet recipient` prints a wallet's, and `ducktape open` opens the answer), and why is deliver. The judge refuses it with why (a secret its owner has not made, an account that may not read it, a network whose approvals role no program fills), admits it at once for an account the owner offered the secret to, or sets it waiting: for the value where the vault holds none, else for the owner, whom approvals asks to approve or decline it as a choice. AsksOf with the signing key lists it with its id, and it ends with the value sealed to the device, or with why none comes.", example = crate::examples::ask)]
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
    #[tool_op(ends = at_once, description = "The node holding the value answers an admitted delivery with the value sealed to the device. Signed by that node alone.", example = crate::examples::answer)]
    Answer { id: u64, sealed: Vec<u8> } = 13,
    #[tool_op(ends = at_once, description = "Take an ask away: the key that asked closes its own once it took the answer or stopped asking, and the secret's owner closes any ask for it, such as one of a device that is gone. One closed already stays gone.", example = crate::examples::close)]
    Close { id: u64 } = 14,
    #[tool_op(ends = at_once, description = "Open the halo lane one vault hands its values to the next on (`<secrets>/vault`), unless halo lists it already. Any account, or a node an account claimed. secrets opens it as a network founds or adds it and as its code changes, and a node that places secrets sends this as it loads where halo lists no such lane.", example = crate::examples::register)]
    Register = 15,
    #[tool_op(ends = at_once, description = "The values a node held are gone once halo places no secrets slot on it. secrets lets go of them itself as halo tells it (Lost), so nobody has to send this; any account, or a node an account claimed, may send a page of the secrets HeldBy or Sealed lists for it. Each one it still holds is no longer held, so every open ask of it waits for its owner to put it in again; that one, and one sealed to it, read as untaken. Refused while halo places a secrets slot on the node.", example = crate::examples::unplaced)]
    Unplaced {
        node: Vec<u8>,
        secrets: Vec<SecretRef>,
    } = 16,
    #[tool_op(ends = at_once, description = "A node running a secrets slot says it holds these values: ones sealed to it by Store (from null), or ones handed over by the node that held them (from that node, taken by the vault's node). Each is settled by itself: a value replaced or removed meanwhile changes nothing and is listed for that node to delete.", example = crate::examples::held_values)]
    HeldValues {
        values: Vec<ValueRef>,
        from: Option<Vec<u8>>,
    } = 18,
    #[tool_op(ends = at_once, description = "The node holding these values says they are gone from it; each secret then waits for its owner to put a value in again, and Value answers why until then. One it does not hold is passed over.", example = crate::examples::lost_values)]
    LostValues { values: Vec<ValueRef> } = 19,
    #[tool_op(ends = at_once, description = "The node these values are sealed to says it cannot take them, with why, which Value then answers until the owner puts a value in again. One that no longer waits for it is passed over.", example = crate::examples::untaken_values)]
    UntakenValues { values: Vec<Untaken> } = 20,
    #[tool_op(ends = at_once, description = "The node holding the value cannot answer an admitted ask: it ends as failed, with why. Signed by that node alone.", example = crate::examples::unanswerable)]
    Unanswerable { id: u64, why: String } = 21,
    #[tool_op(ends = at_once, description = "These values are gone from a node that Deleting listed them for. Signed by that node while halo places a secrets slot on it, by any account, or a node an account claimed, once halo does not.", example = crate::examples::deleted)]
    Deleted {
        node: Vec<u8>,
        values: Vec<ValueRef>,
    } = 22,
    #[tool_op(
        ends = at_once,
        description = "The next page of what secrets' rows from earlier builds need. An upgrade starts it and secrets books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account, or a node an account claimed."
    )]
    CarryOn = 23,
    #[tool_op(ends = at_once, description = "The next page of a secret's asks and readers follow what became of it: its value was held again or lost, who may read it changed, or it was removed. secrets books each page itself, so nobody has to send it; it changes nothing once all have followed. Any account, or a node an account claimed.", example = crate::examples::follow)]
    Follow { owner: AccountNumber, name: String } = 24,
    #[tool_op(ends = at_once, description = "halo has the scheduler send this the block after a node runs less of this program. Once halo places no secrets slot on the node, taken away or gone with its computer, every value it held or was sealed one of is gone: each reads as untaken, with why, and every open ask of it waits for its owner to put it in again; what the node was still to delete is let go of too. secrets books each next page itself, so nobody has to send it. A node with a slot, running or idle, changes nothing. Any account, or a node an account claimed, may send it: it reads halo for all of it. limit is halo's page.", example = crate::examples::node_lost)]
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
    #[tool_query(description = "One secret's ref by owner and name: its kind, label, access policies and creation time (ms); null for none.", example = crate::examples::secret)]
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
    #[tool_query(description = "The vault: the node key of the secrets slot with the highest slot id in halo among those whose terms take everyone's calls, where values are stored; null when there is none. It stays the vault while its node is off or cannot run it. A slot its node's owner placed takes the owner's calls alone, so it is no vault until the validators' vote or secrets' placers open it.", example = crate::examples::vault)]
    Vault = 5,
    #[ask(Reply::Holder(Option<Vec<u8>>))]
    #[tool_query(description = "The node key of the vault slot that holds one secret's value; null when none does, or halo places no secrets slot on its node any more.", example = crate::examples::holder)]
    Holder { owner: AccountNumber, name: String } = 6,
    #[ask(Reply::HeldBy(PageResponse<SecretRef>))]
    #[tool_query(description = "A page of the secrets one node holds the values of.", example = crate::examples::held_by)]
    HeldBy { node: Vec<u8>, page: PageRequest } = 7,
    #[ask(Reply::Stored(PageResponse<StoredRow>))]
    #[deprecated(note = "Sealed lists the values sealed to one node")]
    #[tool_query(
        description = "Refused, as Waiting is: Sealed lists the values sealed to one node."
    )]
    Stored { node: Vec<u8>, page: PageRequest } = 8,
    #[ask(Reply::Ask(Option<AskRow>))]
    #[tool_query(description = "One ask by id; null for none.", example = crate::examples::one_ask)]
    Ask { id: u64 } = 9,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[tool_query(description = "A page of the asks for an owner's secrets, by secret name: what the owner's popups show.", example = crate::examples::asks)]
    Asks {
        owner: AccountNumber,
        page: PageRequest,
    } = 10,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[tool_query(description = "A page of the asks one key (a device) made.", example = crate::examples::asks_of)]
    AsksOf { key: Vec<u8>, page: PageRequest } = 11,
    #[ask(Reply::Unplaced(PageResponse<Vec<u8>>))]
    #[tool_query(description = "A page of the nodes that by the chain hold, await or must delete values but on which halo places no secrets slot any more: whose values Unplaced and Deleted end.", example = crate::examples::unplaced_holders)]
    Unplaced { page: PageRequest } = 15,
    #[ask(Reply::Waiting(PageResponse<WaitingValue>))]
    #[deprecated(
        note = "a vault that asks this keeps the name in the seal as part of the value: Sealed lists what this did"
    )]
    #[tool_query(
        description = "Refused: a value is sealed with the name of its secret now, and a vault that asks this would keep that name as part of the value. Sealed lists what this did."
    )]
    Waiting { node: Vec<u8>, page: PageRequest } = 16,
    #[ask(Reply::Values(PageResponse<ValueRef>))]
    #[tool_query(description = "A page of the values one node holds, each with its number.", example = crate::examples::values)]
    Values { node: Vec<u8>, page: PageRequest } = 17,
    #[ask(Reply::Values(PageResponse<ValueRef>))]
    #[tool_query(description = "A page of the values one node must delete: replaced, removed or moved to another node.", example = crate::examples::deleting)]
    Deleting { node: Vec<u8>, page: PageRequest } = 18,
    #[ask(Reply::Value(ValueStanding))]
    #[tool_query(description = "Where one secret's value stands: the node holding it, the node that has yet to take the one put in last, or in untaken why the vault does not have that one: it could not be taken, or was lost. All three are null for a secret no value was ever put in.", example = crate::examples::value)]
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
