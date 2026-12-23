//! The `profile` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;

pub use ::program::{AccountNumber, BlobId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use ownership_contract::GroupId;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/profile";

/// What an entry holds: a text, or a blob the profile holds with its media type.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Value {
    /// A text, such as the network's introduction.
    Text(String),
    /// A blob the network holds and its media type, such as `image/png`.
    Blob { id: BlobId, media: String },
}

/// The kind of value a name takes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Kind {
    /// A text.
    Text,
    /// A blob whose media type starts with `media`.
    Blob { media: String },
}

impl Kind {
    pub fn admits(&self, value: &Value) -> bool {
        match (self, value) {
            (Kind::Text, Value::Text(_)) => true,
            (Kind::Blob { media: wanted }, Value::Blob { media, .. }) => {
                media.starts_with(wanted.as_str())
            }
            (Kind::Text, Value::Blob { .. }) | (Kind::Blob { .. }, Value::Text(_)) => false,
        }
    }
}

/// One entry: its value, the account that set it and the block it was set in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Entry {
    pub value: Value,
    pub set_by: AccountNumber,
    pub height: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "How the network presents itself to any app, its logo and bio; read or change them here. A network's own profile: named entries (logo, an image blob; bio, a text) that every ducktape network answers the same way, so any app reads any network's logo. The members of the network's owners group write it; anyone reads it. Its shapes only ever grow: a new kind of information is a new name, never a new shape."
)]
pub enum Op {
    #[tool_op(description = "Refused: the group that owns the network is ownership's one fact (its NameOwners, the validators' vote), and the profile asks it.", example = crate::examples::set_owners)]
    SetOwners { group: GroupId },
    #[tool_op(description = "Set one entry: a name the profile takes (kinds lists them) and a value of its kind. A blob value names a blob the network holds, which the profile then holds on that entry's line, letting go of the one it replaces. A member of the owners group alone; a name the profile does not take, a value of another kind and a blob the network does not hold are refused.", example = crate::examples::set)]
    Set { name: String, value: Value },
    #[tool_op(description = "Clear one entry, letting go of its blob. A member of the owners group alone; a name the profile does not take is refused, and an entry with no value writes nothing.", example = crate::examples::clear)]
    Clear { name: String },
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
    #[ask(Reply::Entries(Vec<(String, Option<Entry>)>))]
    #[tool_query(description = "The entries asked, in the order asked: null for a name with no value, and for a name this network's profile does not take.", example = crate::examples::entries)]
    Entries { names: Vec<String> },
    #[ask(Reply::Names(PageResponse<String>))]
    #[tool_query(description = "A page of the names that hold a value, in name order.", example = crate::examples::names)]
    Names { page: PageRequest },
    #[ask(Reply::Owners(Option<GroupId>))]
    #[tool_query(description = "The ownership group whose members write the profile: the network's owners (ownership's Owners); null while ownership names none.", example = crate::examples::owners)]
    Owners,
    #[ask(Reply::Kinds(Vec<(String, Kind)>))]
    #[tool_query(description = "Every name this network's profile takes and the kind of value each takes, in the order they were added.", example = crate::examples::kinds)]
    Kinds,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Entries(Vec<(String, Option<Entry>)>),
    Names(PageResponse<String>),
    Owners(Option<GroupId>),
    Kinds(Vec<(String, Kind)>),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(describe::variants::<Op>(), ["SetOwners", "Set", "Clear"]);
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        ["Entries", "Names", "Owners", "Kinds"]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        ["Entries", "Names", "Owners", "Kinds"]
    );
}

#[test]
fn value_and_kind_never_gain_a_variant() {
    assert_eq!(describe::variants::<Value>(), ["Text", "Blob"]);
    assert_eq!(describe::variants::<Kind>(), ["Text", "Blob"]);
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some("profile");
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
