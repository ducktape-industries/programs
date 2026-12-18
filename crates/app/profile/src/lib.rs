//! The `profile` program: a network's own profile, named entries each a text or a blob it holds,
//! written by the owners group the validators' vote names. Every ducktape network answers it the
//! same way, and its shapes only ever grow (README.md).
mod examples;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use ::program::{AccountNumber, BlobId};
pub use ownership_contract::GroupId;
pub use program::Profile;
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/profile";
pub const ROLE: &str = "profile";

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

pub fn kinds() -> [(&'static str, Kind); 2] {
    [
        (
            "logo",
            Kind::Blob {
                media: "image/".to_owned(),
            },
        ),
        ("bio", Kind::Text),
    ]
}

pub fn kind_of(name: &str) -> Option<Kind> {
    kinds()
        .into_iter()
        .find(|(taken, _)| *taken == name)
        .map(|(_, kind)| kind)
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "How the network presents itself to any app, its logo and bio; read or change them here. A network's own profile: named entries (logo, an image blob; bio, a text) that every ducktape network answers the same way, so any app reads any network's logo. The members of the owners group the validators' vote names write it; anyone reads it. Its shapes only ever grow: a new kind of information is a new name, never a new shape."
)]
pub enum Op {
    #[tool_op(description = "Name the ownership group whose members write the profile. The validators' vote alone; a group ownership does not hold is refused.", example = crate::examples::set_owners)]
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
#[ask(Profile)]
pub enum Query {
    #[ask(Reply::Entries(Vec<(String, Option<Entry>)>))]
    #[reads(state::ENTRIES)]
    #[tool_query(description = "The entries asked, in the order asked: null for a name with no value, and for a name this network's profile does not take.", example = crate::examples::entries)]
    Entries { names: Vec<String> },
    #[ask(Reply::Names(PageResponse<String>))]
    #[reads(state::ENTRIES)]
    #[tool_query(description = "A page of the names that hold a value, in name order.", example = crate::examples::names)]
    Names { page: PageRequest },
    #[ask(Reply::Owners(Option<GroupId>))]
    #[reads(state::OWNERS)]
    #[tool_query(description = "The ownership group whose members write the profile; null until the validators' vote names one.", example = crate::examples::owners)]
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

pub fn describe(op: &Op) -> describe::Description {
    use describe::field;
    let (title, fields) = match op {
        Op::SetOwners { group } => (
            "Name the profile's owners group".to_owned(),
            vec![field("group", describe::Value::count(*group))],
        ),
        Op::Set { name, value } => (
            format!("Set the network's {name}"),
            vec![field("value", shown(value))],
        ),
        Op::Clear { name } => (format!("Clear the network's {name}"), vec![]),
    };
    describe::Description { title, fields }
}

fn shown(value: &Value) -> describe::Value {
    match value {
        Value::Text(text) => describe::Value::text(text.clone()),
        Value::Blob { media, .. } => describe::Value::text(media.clone()),
    }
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

#[test]
fn names_are_only_added_never_renamed_retyped_or_removed() {
    assert_eq!(
        kinds(),
        [
            (
                "logo",
                Kind::Blob {
                    media: "image/".to_owned()
                }
            ),
            ("bio", Kind::Text),
        ]
    );
}
