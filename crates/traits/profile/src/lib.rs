//! The `profile` trait: how a network presents itself: its logo and its other entries, the logo of each
//! network linked with it, and the words its screens say.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_trait::LinkId;
pub use profile_protocol::Blob as Picture;
pub use program::BlobId;
use program::within::Nothing;
use program::{Error, ExecCtx, QueryCtx};
use store::{PageRequest, PageRows};

program::within!("profile");

mod publisher;
pub use publisher::{PUBLISHER, Publisher, UNLESS_NAMED, is_a_publishers_site, publisher};

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// The entry that holds the network's picture, as a blob.
pub const LOGO: &str = "logo";

/// The entry that holds the link of the conversation problems with this network are reported in.
pub const REPORTS: &str = "reports";

/// The entry that names the web page which opens this network's links for whoever has no account here:
/// all of a link stands after that address and a `#`.
pub const LINKS: &str = "links";

/// What an entry holds: a text, or a blob the profile holds with its media type.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Value {
    /// A text, such as the network's introduction.
    Text(String),
    /// A blob the network holds and its media type, such as `image/png`.
    Blob { id: BlobId, media: String },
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

/// Whom a screen speaks to, and whose sentences it says.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Screen {
    /// The languages its reader reads, the most wanted first.
    pub languages: Vec<String>,
    /// Those the screen brings itself beside English.
    pub own: Vec<String>,
    /// The crates whose sentences it says, its own first.
    pub of: Vec<String>,
}

/// What an asker keeps of an earlier answer: its language, and the revision it has each crate's lines at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Has {
    pub language: String,
    pub worded: Vec<(String, u64)>,
}

/// The language a screen speaks and a page of the lines this network says there, crate by crate.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Said {
    pub spoken: Spoken,
    pub lines: PageRows<Wording>,
}

/// Nothing is done by this trait: a profile is written on the screen of the program that keeps it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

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
    /// The logo to draw of the network over each link asked, in that order, whose bytes are held here.
    #[ask(Reply::LinkedLogos(Vec<Option<Picture>>))]
    LinkedLogos { links: Vec<LinkId> } = 1,
    /// The language a screen speaks to its reader, the first of theirs that it brings or this network has
    /// lines in for its own crate, else English, and the lines in it for the crates whose sentences it says.
    /// A crate the asker has as it stands is left out of the lines.
    #[ask(Reply::Said(crate::Said))]
    Said {
        screen: Screen,
        has: Option<Has>,
        page: PageRequest,
    } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Entries(Vec<Option<Value>>) = 0,
    LinkedLogos(Vec<Option<Picture>>) = 1,
    Said(crate::Said) = 2,
}

pub trait Profile {
    fn entries(ctx: &QueryCtx, names: Vec<String>) -> Result<Vec<Option<Value>>, Error>;

    fn linked_logos(ctx: &QueryCtx, links: Vec<LinkId>) -> Result<Vec<Option<Picture>>, Error>;

    fn said(
        ctx: &QueryCtx,
        screen: Screen,
        has: Option<Has>,
        page: PageRequest,
    ) -> Result<Said, Error>;
}

pub fn take<P: Profile>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<P: Profile>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Entries { names } => P::entries(ctx, names).map(Reply::Entries),
        Query::LinkedLogos { links } => P::linked_logos(ctx, links).map(Reply::LinkedLogos),
        Query::Said { screen, has, page } => P::said(ctx, screen, has, page).map(Reply::Said),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
