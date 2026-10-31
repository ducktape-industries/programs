//! The `secrets` program: the refs of secrets kept in the vault and who may read, sign with or
//! inject each, as ownership policy ids. No value ever lands here; the vault gateway reads these
//! rows to judge each request (README.md).
mod examples;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use ::program::AccountNumber;
pub use program::Secrets;
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::state::{OFFERS_OF_SECRET, OFFERS_TO_ACCOUNT, SECRETS};

pub const PROGRAM: &str = "ducktape-industries/secrets";

pub fn row_key(owner: AccountNumber, name: &str) -> Vec<u8> {
    SECRETS.key(&(owner, name.to_owned()))
}

pub fn touches_account(account: AccountNumber, keys: &[Vec<u8>]) -> bool {
    let owned = SECRETS.key(&account);
    let offered = OFFERS_TO_ACCOUNT.key(&account);
    keys.iter()
        .any(|key| key.starts_with(&owned) || key.starts_with(&offered))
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

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "The refs of secrets kept in the network's vault (secret/<owner>/<name>) and who may read, sign with or inject each, as ownership policy ids. Values never come here: the vault gateway reads these rows to judge each request. Every op acts on a secret of the sender's own."
)]
pub enum Op {
    #[tool_op(description = "Make a secret of yours: a Value, or a Key of an algorithm that only signs. Access names the ownership policy each of read, sign and inject follows (null: you alone). Its row is claimed as yours (kind secrets.secret), and who may write its value in the vault is that row's own ownership policy. A blank name, or one you already hold, is refused.", example = crate::examples::create)]
    Create {
        name: String,
        kind: SecretKind,
        label: String,
        access: Access,
    },
    #[tool_op(description = "Set which ownership policy each of read, sign and inject follows for one of your secrets (null: you alone). Writes nothing when it is unchanged.", example = crate::examples::set_access)]
    SetAccess { name: String, access: Access },
    #[tool_op(description = "Rename the label people see for one of your secrets.", example = crate::examples::relabel)]
    Relabel { name: String, label: String },
    #[tool_op(description = "Drop one of your secrets' ref and every offer of it. The gateway then destroys its value in the vault when you ask it.", example = crate::examples::remove)]
    Remove { name: String },
    #[tool_op(description = "Tell accounts that one of your secrets is shared with them, so it lists in their Offered. It grants nothing: access is the policies alone.", example = crate::examples::offer)]
    Offer {
        name: String,
        accounts: Vec<AccountNumber>,
    },
    #[tool_op(description = "Take back offers of one of your secrets from accounts.", example = crate::examples::withdraw)]
    Withdraw {
        name: String,
        accounts: Vec<AccountNumber>,
    },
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
pub enum Query {
    #[ask(Reply::Ref(Option<SecretRow>))]
    #[reads(SECRETS)]
    #[tool_query(description = "One secret's ref by owner and name: its kind, label, access policies and creation time (ms); null for none.", example = crate::examples::secret)]
    Ref { owner: AccountNumber, name: String },
    #[ask(Reply::Refs(PageResponse<RefRow>))]
    #[reads(SECRETS)]
    #[tool_query(description = "A page of an owner's secrets, by name.", example = crate::examples::refs)]
    Refs {
        owner: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Offered(PageResponse<SecretRef>))]
    #[reads(OFFERS_TO_ACCOUNT)]
    #[tool_query(description = "A page of the secrets offered to an account, by owner and name.", example = crate::examples::offered)]
    Offered {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::OfferedTo(PageResponse<AccountNumber>))]
    #[reads(OFFERS_OF_SECRET)]
    #[tool_query(description = "A page of the accounts one secret was offered to.", example = crate::examples::offered_to)]
    OfferedTo {
        owner: AccountNumber,
        name: String,
        page: PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Ref(Option<SecretRow>),
    Refs(PageResponse<RefRow>),
    Offered(PageResponse<SecretRef>),
    OfferedTo(PageResponse<AccountNumber>),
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
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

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
            "Withdraw"
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        ["Ref", "Refs", "Offered", "OfferedTo"]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        ["Ref", "Refs", "Offered", "OfferedTo"]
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
