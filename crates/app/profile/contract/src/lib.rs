//! The `profile` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;

pub use ::program::{AccountNumber, BlobId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_contract::{Carried, Delivery, LinkId};
pub use ownership_contract::GroupId;
pub use profile_protocol::Blob as Picture;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/profile";

/// The item whose policy in ownership says who puts the network's words (`Say`).
pub const SAY_KEY: &str = "say";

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

/// One entry: its value, the account that set it and the block it was set in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Entry {
    pub value: Value,
    pub set_by: AccountNumber,
    pub height: u64,
}

/// Another network's logo as its own profile told it: the revision it counts it by, the picture it
/// shows, none for none, where the bytes of that picture stand, and the picture this network holds
/// to draw, which stays the one before until the newer one's bytes are here.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LinkedLogo {
    pub revision: u64,
    pub told: Option<Picture>,
    pub bytes: Bytes,
    pub shown: Option<Picture>,
}

/// Where the bytes of the picture a linked network told stand.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Bytes {
    /// Held here, or none to hold.
    Here,
    /// Asked of the other network.
    Asked,
    /// They did not come; they are asked for again as the other network tells its logo again, or by
    /// the next Exchange.
    Failed { why: String },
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

/// A crate the network has lines for in a language, and the revision they were last changed at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Worded {
    pub of: String,
    pub language: String,
    pub revision: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "How the network presents itself to any app: its logo, its bio, and what it words its own way in its screens; read or change them here. A person's or an agent's own name, picture and bio are identity's. A network's own profile: named entries (logo, an image blob; bio, a text; reports, the duck:// link of the conversation of this network where a problem with it or with an app is reported, by whoever has one: post there, and in the one open room called qa while it has no value) that every ducktape network answers the same way, so any app reads any network's logo. It also tells the networks linked to this one its logo and keeps theirs (LinkedLogos). A program brings the languages it speaks in its own code, to every network that runs it. Say is for this network alone: a sentence of its screens worded its own way, or a language its programs do not bring. The members of the network's owners group write the entries, and the lines with whom they let in; anyone reads both. Its shapes only ever grow: a new kind of information is a new name, never a new shape."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Set one entry: a name the profile takes (kinds lists them) and a value of its kind. To take one away send Clear, never Set with an empty value. A blob value names a blob the network holds, which the profile then holds on that entry's line, letting go of the one it replaces; its id is a sha256 one, the only kind a linked network can ask for, and it holds at most LARGEST_LOGO (1 MiB) bytes, since each linked network keeps a copy. A member of the owners group alone; a name the profile does not take, a value of another kind, a blob by a sha1 id, one of more bytes and one the network does not hold are refused. Of two that set it the later stands; one that names the value it holds writes nothing.", example = crate::examples::set)]
    Set { name: String, value: Value } = 1,
    #[tool_op(ends = at_once, description = "Clear one entry, letting go of its blob. A member of the owners group alone; a name the profile does not take is refused, and an entry with no value writes nothing.", example = crate::examples::clear)]
    Clear { name: String },
    #[tool_op(ends = at_once, description = "Exchange with every linked network again: tells each that lacks it the logo shown here, whose answer brings the logo shown there, and asks again for a picture that did not come. Nobody has to send it: the logos are exchanged as a link's other end is known, as this program comes to fill crosspond/profile at either end (Linked) and as either logo changes. Any account may, to try again at once what did not go through. A network that has the logo already is told nothing. Works a page of links after after, booking the next page itself. A network where no program fills the role refuses what it is told, and is exchanged with once one does. Returns the page's links whose other end has not confirmed them yet, over which nothing is sent: send it again once crosspond Link names their peer.", returns = Vec<LinkId>, example = crate::examples::exchange)]
    Exchange { after: Option<LinkId> },
    #[tool_op(ends = at_once, description = "What the network over link answered to this one's logo at revision: its own logo, or why it took none. Only crosspond sends it, once the packet's ack lands or the packet can no longer be delivered.", example = crate::examples::answered)]
    Answered {
        link: LinkId,
        revision: u64,
        delivery: Delivery,
    },
    #[tool_op(ends = at_once, description = "How fetching the picture of the logo the network over link told at revision ended. Only crosspond sends it, once the request ends.", example = crate::examples::carried)]
    Carried {
        link: LinkId,
        revision: u64,
        carried: Carried,
    },
    #[tool_op(ends = at_once, description = "Exchange logos with the network over link, whose other end is known from now on, or with every linked network for null, as this program comes to take crosspond/profile from every link. Only crosspond sends it, by what this program's code says of the role (its EveryLink).", example = crate::examples::linked)]
    Linked { link: Option<LinkId> },
    #[tool_op(ends = at_once, description = "Word what this network's screens say its own way, in one language: other words than the screens bring, English too, or a language they do not bring. The lines are said on this network alone. A language for everyone who runs a program goes into that program's own pack, a file beside its English, and comes with its code, so do not put it here. Every screen here says the lines from then on, with no new code and no update of the app. A line names the crate that has the sentence (of), the sentence's name there and the English it translates, as the running code has them: programs Carried answers the section ducktape.words of a running view, a line of JSON a crate, with its sentences in English by name and, under closed, those no network may word, whose own words are said whatever is put (what a person signs, votes for or gives away). The app's own, its menus and Settings, are in /app/sentences.json of a node that serves the web app. A line is ICU MessageFormat: {name} for a value, {n, plural, one {# room} other {# rooms}} for a count, whose forms are the language's own, and {name, particle, 이/가} for the particle a Korean word takes. One that does not read, takes a value the English does not give, or leaves out one the English shows is refused with every other of the op, each named. An empty line takes the network's own away, and the screen says its own again. A line stays with the English it was put for, so once a screen's English changes the line is said no more and waits to be put for the new one; both may stand, for a network runs older and newer code at once. Put a crate whole where the language is new: a reader is spoken to in it as soon as the screen's own crate has one line, and what has none is said in English. language is a tag as Unicode writes it, like ja, pt-BR or zh-Hant. A member of the owners group sends the first; from then on whom the owners let in may too, by the policy ownership has for this program's item say: AmendItem with key say adds them.", example = crate::examples::say)]
    Say {
        language: String,
        lines: Vec<Wording>,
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
    #[ask(Reply::LinkedLogos(Vec<(LinkId, Option<LinkedLogo>)>))]
    #[tool_query(description = "The logo of the network over each link asked, in the order asked, as that network's own profile told it: shown is the picture held here to draw. Null for a link whose other end has told none.", example = crate::examples::linked_logos)]
    LinkedLogos { links: Vec<LinkId> },
    #[ask(Reply::Spoken(Spoken))]
    #[tool_query(description = "The language a screen speaks to its reader, and which of its crates this network has lines for in it, each with the revision they were last changed at; Said reads the lines. languages are the reader's, the most wanted first; own are those the screen brings itself beside English; of are the crates whose sentences it says, its own first. It speaks the first language of the reader's that it brings or its own crate has lines for here, and English where there is none.", example = crate::examples::spoken)]
    Spoken {
        languages: Vec<String>,
        own: Vec<String>,
        of: Vec<String>,
    },
    #[ask(Reply::Said(PageResponse<Wording>))]
    #[tool_query(description = "A page of the network's own lines for one crate's sentences in one language, by the sentence's name and then the English it was put for.", example = crate::examples::said)]
    Said {
        language: String,
        of: String,
        page: PageRequest,
    },
    #[ask(Reply::Worded(PageResponse<Worded>))]
    #[tool_query(description = "A page of the crates this network has lines for, each in every language it has them in, by crate and then language.", example = crate::examples::worded)]
    Worded { page: PageRequest },
    #[ask(Reply::Languages(Vec<(String, Option<String>)>))]
    #[tool_query(description = "The languages this network has lines in for the sentences of one crate, such as a screen's own, each with its line there for the sentence name, null where it has none. With the sentence a screen says its own language by, it is the list a reader chooses a language from.", example = crate::examples::languages)]
    Languages { of: String, name: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Entries(Vec<(String, Option<Entry>)>),
    Names(PageResponse<String>),
    Owners(Option<GroupId>),
    Kinds(Vec<(String, Kind)>),
    LinkedLogos(Vec<(LinkId, Option<LinkedLogo>)>),
    Spoken(Spoken),
    Said(PageResponse<Wording>),
    Worded(PageResponse<Worded>),
    Languages(Vec<(String, Option<String>)>),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-", "Set", "Clear", "Exchange", "Answered", "Carried", "Linked", "Say"
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Entries",
            "Names",
            "Owners",
            "Kinds",
            "LinkedLogos",
            "Spoken",
            "Said",
            "Worded",
            "Languages"
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Entries",
            "Names",
            "Owners",
            "Kinds",
            "LinkedLogos",
            "Spoken",
            "Said",
            "Worded",
            "Languages"
        ]
    );
}

#[test]
fn value_and_kind_never_gain_a_variant() {
    assert_eq!(describe::variants::<Value>(), ["Text", "Blob"]);
    assert_eq!(describe::variants::<Kind>(), ["Text", "Blob"]);
}

#[test]
fn bytes_variants_only_append() {
    assert_eq!(describe::variants::<Bytes>(), ["Here", "Asked", "Failed"]);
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
