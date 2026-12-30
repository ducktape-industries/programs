//! The `profile` trait: how a network presents itself: its logo and its other entries, the logo of each
//! network linked with it, and the words its screens say.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_trait::LinkId;
pub use ownership_contract::GroupId;
pub use profile_protocol::Blob as Picture;
pub use program::BlobId;
use program::{Error, ExecCtx, QueryCtx};
use store::{PageRequest, PageRows};

program::within!("profile");

mod publisher;
pub use publisher::{PUBLISHER, Publisher, UNLESS_NAMED, is_a_publishers_site, publisher};

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// The entry that names the web page which opens this network's links for whoever has no account here:
/// all of a link stands after that address and a `#`.
pub const LINKS: &str = "links";

/// The most bytes a logo holds, set here or told by a linked network, whose picture each network
/// keeps for every one that links with it.
pub const LARGEST_LOGO: u64 = 1024 * 1024;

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

/// The network's own line for one sentence: the crate whose pack has it, its name there, the English
/// it was put for and what is said in its place. The English is part of what it is put for, so a
/// line goes no further than the sentence it translates.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wording {
    pub of: String,
    pub name: String,
    pub english: String,
    pub line: String,
}

/// What a language does to a number, as Unicode's CLDR writes it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Numbers {
    /// Each plural form but `other` with its condition: `one: i = 1 and v = 0; few: ..`.
    pub plurals: String,
    /// The sign between groups of digits.
    pub between: String,
    /// The digit nothing is written with, which the other nine follow.
    pub zero: String,
    /// How many digits stand in the last group, 0 where none are grouped, and in each before it.
    pub last: u8,
    pub others: u8,
    /// The fewest digits that stand before the first sign.
    pub least: u8,
}

/// The language a reader is spoken to in, and what this network says in it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spoken {
    pub language: String,
    /// Null for a language nobody wrote rules for, in which a network says nothing.
    pub numbers: Option<Numbers>,
    /// Each asked crate the network has lines for in it, with the revision they were last changed at.
    pub worded: Vec<(String, u64)>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Sets one entry, in place of what stood there: a name and a kind of value the profile takes
    /// ([`Query::Kinds`]).
    Set { name: String, value: Value } = 0,
    /// Takes one entry away. One with no value changes nothing.
    Clear { name: String } = 1,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What stands under each name asked, in that order: none for one with no value.
    #[ask(Reply::Entries(Vec<Option<Value>>))]
    Entries { names: Vec<String> } = 0,
    /// Every name the profile takes, and the kind of value it takes there.
    #[ask(Reply::Kinds(Vec<(String, Kind)>))]
    Kinds = 1,
    /// The group whose members write the profile: none while the network names no owners.
    #[ask(Reply::Owners(Option<GroupId>))]
    Owners = 2,
    /// The logo to draw of the network over each link asked, in that order, whose bytes are held here.
    #[ask(Reply::LinkedLogos(Vec<Option<Picture>>))]
    LinkedLogos { links: Vec<LinkId> } = 3,
    /// The language a screen speaks to its reader: the first of `languages` that the screen brings
    /// (`own`) or this network has lines in for the first of the crates in `of`, else English.
    #[ask(Reply::Spoken(crate::Spoken))]
    Spoken {
        languages: Vec<String>,
        own: Vec<String>,
        of: Vec<String>,
    } = 4,
    /// The network's own lines for one crate's sentences in one language.
    #[ask(Reply::Said(PageRows<Wording>))]
    Said {
        language: String,
        of: String,
        page: PageRequest,
    } = 5,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Entries(Vec<Option<Value>>) = 0,
    Kinds(Vec<(String, Kind)>) = 1,
    Owners(Option<GroupId>) = 2,
    LinkedLogos(Vec<Option<Picture>>) = 3,
    Spoken(crate::Spoken) = 4,
    Said(PageRows<Wording>) = 5,
}

pub trait Profile {
    fn set(ctx: &ExecCtx, name: String, value: Value) -> Result<(), Error>;

    fn clear(ctx: &ExecCtx, name: String) -> Result<(), Error>;

    fn entries(ctx: &QueryCtx, names: Vec<String>) -> Result<Vec<Option<Value>>, Error>;

    fn kinds(ctx: &QueryCtx) -> Result<Vec<(String, Kind)>, Error>;

    fn owners(ctx: &QueryCtx) -> Result<Option<GroupId>, Error>;

    fn linked_logos(ctx: &QueryCtx, links: Vec<LinkId>) -> Result<Vec<Option<Picture>>, Error>;

    fn spoken(
        ctx: &QueryCtx,
        languages: Vec<String>,
        own: Vec<String>,
        of: Vec<String>,
    ) -> Result<Spoken, Error>;

    fn said(
        ctx: &QueryCtx,
        language: String,
        of: String,
        page: PageRequest,
    ) -> Result<PageRows<Wording>, Error>;
}

pub fn take<P: Profile>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Set { name, value } => P::set(ctx, name, value),
        Op::Clear { name } => P::clear(ctx, name),
    }
}

pub fn answer<P: Profile>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Entries { names } => P::entries(ctx, names).map(Reply::Entries),
        Query::Kinds => P::kinds(ctx).map(Reply::Kinds),
        Query::Owners => P::owners(ctx).map(Reply::Owners),
        Query::LinkedLogos { links } => P::linked_logos(ctx, links).map(Reply::LinkedLogos),
        Query::Spoken { languages, own, of } => {
            P::spoken(ctx, languages, own, of).map(Reply::Spoken)
        }
        Query::Said { language, of, page } => P::said(ctx, language, of, page).map(Reply::Said),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
