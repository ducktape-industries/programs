//! The `secrets` program: the refs of secrets, the policies each names, where each value is held,
//! and the asks a person's device makes for one, which one judge rules. No value lands here in
//! the clear; the vault, this program's halo code, keeps them (README.md).
mod asks;
mod chosen;
mod examples;
pub mod lane;
mod noticed;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod vault;
#[cfg(test)]
mod vault_tests;

pub use ::program::AccountNumber;
pub use program::Secrets;
pub use store::{PageRequest, PageResponse};

use ::program::{Error, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::state::{
    ASK_KEY, ASKS, ASKS_OF_SECRET, HELD, HELD_BY, HOLDERS, OFFERS_OF_SECRET, OFFERS_TO_ACCOUNT,
    SECRETS, STORED, STORED_FOR,
};

pub const PROGRAM: &str = "ducktape-industries/secrets";

pub fn row_key(owner: AccountNumber, name: &str) -> Vec<u8> {
    SECRETS.key(&(owner, name.to_owned()))
}

pub fn secret_path(owner: AccountNumber, name: &str) -> Option<String> {
    ducklink::path(PROGRAM, &["secret", &owner.to_string(), name])
}

pub fn secret_of(path: &str) -> Option<(AccountNumber, String)> {
    let ours = ducklink::path(PROGRAM, &[])?;
    let rest = path.strip_prefix(&ours)?.strip_prefix('/')?;
    let tail = ducklink::tail(rest).ok()?;
    let [kind, owner, name] = tail.as_slice() else {
        return None;
    };
    let owner = ducklink::number(owner).filter(|_| kind == "secret")?;
    Some((owner, name.clone()))
}

pub fn asks_of(key: &[u8]) -> Vec<u8> {
    ASKS.key(&key.to_vec())
}

pub fn ask_written(raw: &[u8]) -> Option<(Vec<u8>, u64)> {
    ASKS.owns(raw).then(|| ASKS.key_of(raw).ok()).flatten()
}

pub fn asks_all() -> Vec<u8> {
    ASKS.prefix().as_bytes().to_vec()
}

pub fn stored_for_of(node: &[u8]) -> Vec<u8> {
    STORED_FOR.key(&node.to_vec())
}

pub fn held_by_of(node: &[u8]) -> Vec<u8> {
    HELD_BY.key(&node.to_vec())
}

pub fn held_written(raw: &[u8]) -> Option<(AccountNumber, String)> {
    (HELD_BY.owns(raw).then(|| HELD_BY.key_of(raw).ok()))
        .flatten()
        .map(|(_, owner, name)| (owner, name))
}

pub fn placed_ask(ctx: &QueryCtx, key: &[u8], id: u64) -> Result<Option<AskRow>, Error> {
    ASKS.row_of(ctx, PROGRAM, &(key.to_vec(), id))
}

pub fn touches_account(account: AccountNumber, keys: &[Vec<u8>]) -> bool {
    let owned = SECRETS.key(&account);
    let offered = OFFERS_TO_ACCOUNT.key(&account);
    let asked = ASKS_OF_SECRET.key(&account);
    keys.iter().any(|key| {
        [&owned, &offered, &asked]
            .iter()
            .any(|prefix| key.starts_with(prefix))
    })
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

/// What a secret holds: a value read back whole, or a key that only signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum SecretKind {
    /// A value: a password, a token, a file.
    Value,
    /// A private key that never leaves the vault.
    Key(Algorithm),
}

/// The ownership policy each permission follows; none means the owner alone.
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

/// One value waiting for a vault node, with its secret.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct StoredRow {
    pub owner: AccountNumber,
    pub name: String,
    pub sealed: Vec<u8>,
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
    /// Admitted: the asker takes the value.
    Admitted,
    /// Waiting for the secret's owner to approve or decline.
    WaitingOwner,
    /// Waiting for the owner to put the value in.
    WaitingValue,
    /// A delivery's value, sealed to the device.
    Answered { sealed: Vec<u8> },
    /// The owner declined it: its asker stops asking and closes it.
    Declined,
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
    "Where credentials live so they can be used without anyone seeing them: API keys, tokens, signing keys. Use it to store one, say who may read, sign or inject with it, and have it delivered to a person's device. The refs of secrets (secret/<owner>/<name>), the ownership policy ids each names for read, sign and inject, where each value is held, and the asks a person's device makes for one, which one judge rules. No value comes here in the clear: the vault, this program's halo code, keeps the values and answers each approved delivery sealed to the device that asked. An owner's ops act on a secret of the sender's own; the vault's and an asking key's are signed by that key."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "Make a secret of yours: a Value, or a Key of an algorithm that only signs. Access names the ownership policy each of read, sign and inject follows (null: you alone); only read is judged today, since no op signs with a key or injects a value. Its row is claimed as yours (kind secrets.secret), and who may write its value in the vault is that row's own ownership policy. A blank name, or one you already hold, is refused.", example = crate::examples::create)]
    Create {
        name: String,
        kind: SecretKind,
        label: String,
        access: Access,
    } = 0,
    #[tool_op(description = "Set which ownership policy each of read, sign and inject follows for one of your secrets (null: you alone). Writes nothing when it is unchanged.", example = crate::examples::set_access)]
    SetAccess { name: String, access: Access } = 1,
    #[tool_op(description = "Rename the label people see for one of your secrets.", example = crate::examples::relabel)]
    Relabel { name: String, label: String } = 2,
    #[tool_op(description = "Drop one of your secrets: its ref, every offer of it, its asks and the vault's hold of it. The vault then deletes the value it keeps.", example = crate::examples::remove)]
    Remove { name: String } = 3,
    #[tool_op(description = "Tell accounts that one of your secrets is shared with them, so it lists in their Offered. It grants nothing: access is the policies alone.", example = crate::examples::offer)]
    Offer {
        name: String,
        accounts: Vec<AccountNumber>,
    } = 4,
    #[tool_op(description = "Take back offers of one of your secrets from accounts.", example = crate::examples::withdraw)]
    Withdraw {
        name: String,
        accounts: Vec<AccountNumber>,
    } = 5,
    #[tool_op(description = "Leave one of your secrets' value, sealed to the vault's node key (the node Vault answers), for the vault to take. The sealed value stays on chain only until the vault says Held.", example = crate::examples::store)]
    Store {
        name: String,
        node: Vec<u8>,
        sealed: Vec<u8>,
    } = 7,
    #[tool_op(description = "The vault's node says it holds these secrets' values: ones sealed to it by Store (from null), or ones handed over from the node that held them (from that node). Signed by the vault's node alone.", example = crate::examples::held)]
    Held {
        secrets: Vec<SecretRef>,
        from: Option<Vec<u8>>,
    } = 8,
    #[tool_op(description = "The node holding these secrets says their values are gone from it; each then waits for its owner to put it in again. Signed by that node alone.", example = crate::examples::dropped)]
    Dropped { secrets: Vec<SecretRef> } = 9,
    #[tool_op(description = "Ask for a secret's value, signed by a person's device as its own account: to names the X25519 key the answer is sealed to, and why is deliver. The judge refuses it with why (a secret its owner has not made, an account the read policy does not admit, a network whose approvals role no program fills), or sets it waiting for the value or for the owner, whom approvals asks to approve or decline it as a choice.", example = crate::examples::ask)]
    Ask {
        owner: AccountNumber,
        name: String,
        to: To,
        why: For,
    } = 10,
    #[tool_op(description = "The secret's owner admits one ask, once: the op their approvals choice sends, which settles that choice.", example = crate::examples::approve)]
    Approve { id: u64 } = 11,
    #[tool_op(description = "The secret's owner declines one ask, in any state: its asker then closes it. Declining a waiting ask settles its approvals choice.", example = crate::examples::decline)]
    Decline { id: u64 } = 12,
    #[tool_op(description = "The node holding the value answers an admitted delivery with the value sealed to the device. Signed by that node alone.", example = crate::examples::answer)]
    Answer { id: u64, sealed: Vec<u8> } = 13,
    #[tool_op(description = "The key that asked closes its ask: it took the answer, or stopped asking.", example = crate::examples::close)]
    Close { id: u64 } = 14,
    #[tool_op(description = "Register secrets' label hook with conversations, so an ask waiting for its owner reaches them as a notice that opens it. Anyone.", example = crate::examples::register)]
    Register = 15,
    #[tool_op(description = "The values a node held are gone once halo places no secrets slot on it: anyone sends a page of the secrets HeldBy lists for it, and each one it still holds is no longer held, so every open ask of it waits for its owner to put it in again. Refused while halo places a secrets slot on the node.", example = crate::examples::unplaced)]
    Unplaced {
        node: Vec<u8>,
        secrets: Vec<SecretRef>,
    } = 16,
    #[tool_op(description = "Ask the owner of each ask that waited before secrets asked choices, through approvals, and withdraw the notice it kept: a walk over every ask in number order, page.limit asks a call. An ask of a secret its owner never made is dropped. Answers the cursor to pass as page.after for the next call, null once every ask is walked. Anyone: an ask already asked is passed over, so walking again changes nothing.", returns = Option<Vec<u8>>, example = crate::examples::index_choices)]
    IndexChoices { page: PageRequest } = 17,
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
#[ask(Secrets)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Ref(Option<SecretRow>))]
    #[reads(SECRETS)]
    #[tool_query(description = "One secret's ref by owner and name: its kind, label, access policies and creation time (ms); null for none.", example = crate::examples::secret)]
    Ref { owner: AccountNumber, name: String } = 0,
    #[ask(Reply::Refs(PageResponse<RefRow>))]
    #[reads(SECRETS)]
    #[tool_query(description = "A page of an owner's secrets, by name.", example = crate::examples::refs)]
    Refs {
        owner: AccountNumber,
        page: PageRequest,
    } = 1,
    #[ask(Reply::Offered(PageResponse<SecretRef>))]
    #[reads(OFFERS_TO_ACCOUNT)]
    #[tool_query(description = "A page of the secrets offered to an account, by owner and name.", example = crate::examples::offered)]
    Offered {
        account: AccountNumber,
        page: PageRequest,
    } = 2,
    #[ask(Reply::OfferedTo(PageResponse<AccountNumber>))]
    #[reads(OFFERS_OF_SECRET)]
    #[tool_query(description = "A page of the accounts one secret was offered to.", example = crate::examples::offered_to)]
    OfferedTo {
        owner: AccountNumber,
        name: String,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Vault(Option<Vec<u8>>))]
    #[tool_query(description = "The vault: the node key of the secrets slot with the highest slot id in halo, where values are stored; null when no node runs one.", example = crate::examples::vault)]
    Vault = 5,
    #[ask(Reply::Holder(Option<Vec<u8>>))]
    #[reads(HELD)]
    #[tool_query(description = "The node key of the vault slot that holds one secret's value; null when none does, or its node runs no secrets slot any more.", example = crate::examples::holder)]
    Holder { owner: AccountNumber, name: String } = 6,
    #[ask(Reply::HeldBy(PageResponse<SecretRef>))]
    #[reads(HELD_BY)]
    #[tool_query(description = "A page of the secrets one node holds the values of.", example = crate::examples::held_by)]
    HeldBy { node: Vec<u8>, page: PageRequest } = 7,
    #[ask(Reply::Stored(PageResponse<StoredRow>))]
    #[reads(STORED_FOR, STORED)]
    #[tool_query(description = "A page of the values sealed to one node that it has not taken yet.", example = crate::examples::stored)]
    Stored { node: Vec<u8>, page: PageRequest } = 8,
    #[ask(Reply::Ask(Option<AskRow>))]
    #[reads(ASK_KEY, ASKS)]
    #[tool_query(description = "One ask by id; null for none.", example = crate::examples::one_ask)]
    Ask { id: u64 } = 9,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[reads(ASKS_OF_SECRET, ASKS)]
    #[tool_query(description = "A page of the asks for an owner's secrets, by secret name: what the owner's popups show.", example = crate::examples::asks)]
    Asks {
        owner: AccountNumber,
        page: PageRequest,
    } = 10,
    #[ask(Reply::Asks(PageResponse<AskEntry>))]
    #[reads(ASKS)]
    #[tool_query(description = "A page of the asks one key (a device) made.", example = crate::examples::asks_of)]
    AsksOf { key: Vec<u8>, page: PageRequest } = 11,
    #[ask(Reply::Discussable(Option<()>))]
    #[tool_query(description = "For conversations' discussable hook: an ask has no conversation, so this is always null, which reads as conversations' Option<Access> null.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String } = 13,
    #[ask(Reply::Label(Option<conversations::Label>))]
    #[reads(ASK_KEY, ASKS)]
    #[tool_query(description = "For conversations: an ask's title (who asks for which secret) and its link path, [ask, id]; null for none.", example = crate::examples::label)]
    Label { kind: String, id: String } = 14,
    #[ask(Reply::Unplaced(PageResponse<Vec<u8>>))]
    #[reads(HOLDERS)]
    #[tool_query(description = "A page of the nodes that hold values by the chain but on which halo places no secrets slot any more: whose values Unplaced ends.", example = crate::examples::unplaced_holders)]
    Unplaced { page: PageRequest } = 15,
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
    Discussable(Option<()>) = 12,
    Label(Option<conversations::Label>) = 13,
    Unplaced(PageResponse<Vec<u8>>) = 14,
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Create { name, label, .. } => (
            format!("Make secret {name}"),
            vec![field("label", Value::text(label.clone()))],
        ),
        Op::SetAccess { name, .. } => (format!("Set who may use secret {name}"), Vec::new()),
        Op::Relabel { name, label } => (
            format!("Relabel secret {name}"),
            vec![field("label", Value::text(label.clone()))],
        ),
        Op::Remove { name } => (format!("Remove secret {name}"), Vec::new()),
        Op::Offer { name, accounts } => (
            format!("Offer secret {name}"),
            vec![field("accounts", Value::count(accounts.len() as u64))],
        ),
        Op::Withdraw { name, accounts } => (
            format!("Withdraw offers of secret {name}"),
            vec![field("accounts", Value::count(accounts.len() as u64))],
        ),
        Op::Store { name, .. } => (
            format!("Put the value of secret {name} in the vault"),
            Vec::new(),
        ),
        Op::Held { secrets, .. } => (
            "Hold secrets' values".to_owned(),
            vec![field("secrets", Value::count(secrets.len() as u64))],
        ),
        Op::Dropped { secrets } => (
            "Lost secrets' values".to_owned(),
            vec![field("secrets", Value::count(secrets.len() as u64))],
        ),
        Op::Ask { owner, name, .. } => (format!("Ask for secret {owner}/{name}"), Vec::new()),
        Op::Approve { id } => (format!("Approve ask {id}"), Vec::new()),
        Op::Decline { id } => (format!("Decline ask {id}"), Vec::new()),
        Op::Answer { id, .. } => (format!("Answer ask {id}"), Vec::new()),
        Op::Close { id } => (format!("Close ask {id}"), Vec::new()),
        Op::Register => ("Register secrets' notices".to_owned(), Vec::new()),
        Op::Unplaced { secrets, .. } => (
            "Lose the values of an unplaced node".to_owned(),
            vec![field("secrets", Value::count(secrets.len() as u64))],
        ),
        Op::IndexChoices { .. } => (
            "Ask the owners of asks that waited before choices".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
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
            "IndexChoices"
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
            "Discussable",
            "Label",
            "Unplaced"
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
            "Discussable",
            "Label",
            "Unplaced"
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
    assert_eq!(abi::encode(&Op::Register), [15]);
}
