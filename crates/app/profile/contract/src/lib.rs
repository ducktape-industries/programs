//! The `profile` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;

pub use ::program::{AccountNumber, BlobId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use crosspond_trait::{Carried, Delivery, LinkId};
pub use ownership_contract::GroupId;
pub use profile_protocol::Blob as Picture;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/profile";

/// The item whose policy in ownership says who puts the network's words (`Say`).
pub const SAY_KEY: &str = "say";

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

/// One sentence a running screen says, and what this network says in its place in the language asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sentence {
    pub of: String,
    pub name: String,
    pub english: String,
    pub line: Option<String>,
    pub brought: bool,
    pub closed: bool,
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
    "How this network presents itself: its logo, its bio, where problems with it are reported, which web page opens its links for people with no account, and the words its screens say. Reach for it when somebody wants another logo or a line about the network, wants a sentence of a screen worded another way or the screens in a language they lack, or has a fault to report: Entries with reports answers the conversation to post in, and where it is null that is the open room called qa. A person's or an agent's own name, picture and bio are identity's; what a network is called was fixed as it was founded. The owners of the network write all of it, and let others in on the words alone. A logo set here reaches the linked networks by itself."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Set one entry: logo, a picture as {blob: {id, media}}; bio, a text; reports, the duck:// link of a conversation, as a text; or links, the https:// address of the web page that opens this network's links for people with no account, as a text. Kinds lists what this network takes. It replaces what stood there; Clear takes an entry away, never Set with an empty value. A logo is an image of at most 1 MiB that the network holds already, by its sha256 id: harness's blob_put uploads a file and blobs' Put keeps it. Each linked network keeps a copy. One of the network's owners alone (Owners says which group they are). Refused for a name the profile does not take, a value of another kind, a links that is no https:// address or holds a # or a ?, a sha1 id, a larger picture and one the network does not hold yet.", example = crate::examples::set)]
    Set { name: String, value: Value } = 1,
    #[tool_op(ends = at_once, description = "Take one entry away: the logo gives way to what each app draws for a network without one, reports go to the room called qa again, and without links nobody here makes a link for people with no account. One of the network's owners alone. A name the profile does not take is refused; an entry with no value changes nothing.", example = crate::examples::clear)]
    Clear { name: String },
    #[tool_op(ends = at_once, description = "Try again at once what did not go through with the linked networks: tell each that lacks it the logo shown here, and ask again for a picture that did not come. Nobody has to send it, since logos are exchanged as a link opens and as either changes. Any account may. Works a page of links after after and books the next page itself. Returns the page's links whose other end has not confirmed them yet, over which nothing goes.", returns = Vec<LinkId>, example = crate::examples::exchange)]
    Exchange { after: Option<LinkId> },
    #[tool_op(ends = at_once, description = "For crosspond alone: what the network over link answered to this one's logo at revision.", example = crate::examples::answered)]
    Answered {
        link: LinkId,
        revision: u64,
        delivery: Delivery,
    },
    #[tool_op(ends = at_once, description = "For crosspond alone: how fetching the picture of the logo the network over link told at revision ended.", example = crate::examples::carried)]
    Carried {
        link: LinkId,
        revision: u64,
        carried: Carried,
    },
    #[tool_op(ends = at_once, description = "For crosspond alone: exchange logos with the network over link, whose other end is known from now on, or with every linked network for null.", example = crate::examples::linked)]
    Linked { link: Option<LinkId> },
    #[tool_op(ends = at_once, description = "Word what this network's screens say, in one language: other words than they bring, or a language they lack. Everybody here reads the lines from then on, with no build and no update of the app; no other network does. Sentences lists what a screen says with the lines that stand, and the guide's ## Put the screens in another language is the way to a whole one. A line names the crate that has the sentence (of), the sentence's name there and its english, exactly as the running code has them, and line, the words instead: {name} for a value, {n, plural, one {# room} other {# rooms}} for a count, {name, particle, 이/가} for the particle a Korean word takes. An empty line gives the screen its own words back. language is a tag as Unicode writes it: ja, pt-BR, zh-Hant. All lines are kept or none: one that does not read, takes a value the English does not give or leaves one out is refused, each named. One for a sentence no screen has is kept and shows nowhere. A line stands for its English, so once a screen's English changes it is said no more until it is put for the new one. One of the network's owners sends the first; whoever they then let in on this program's item say (ownership's AmendItem) may too.", example = crate::examples::say)]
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
    #[tool_query(description = "The entries asked by name, in the order asked: null for a name with no value, and for one this network does not take.", example = crate::examples::entries)]
    Entries { names: Vec<String> },
    #[ask(Reply::Names(PageResponse<String>))]
    #[tool_query(description = "A page of the names that hold a value, in name order.", example = crate::examples::names)]
    Names { page: PageRequest },
    #[ask(Reply::Owners(Option<GroupId>))]
    #[tool_query(description = "The ownership group whose members write the profile, the network's owners; null while ownership names none, and then nobody writes it until the validators' vote names one (ownership's NameOwners).", example = crate::examples::owners)]
    Owners,
    #[ask(Reply::Kinds(Vec<(String, Kind)>))]
    #[tool_query(description = "Every name this network's profile takes and the kind of value each takes.", example = crate::examples::kinds)]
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
    #[tool_query(description = "Every language this network has lines of its own in, whichever screen they are for, each with its line there for the sentence name of the crate of, null where it has none. With the sentence a screen says its own language by, it is the list a reader chooses a language from.", example = crate::examples::languages)]
    Languages { of: String, name: String },
    #[ask(Reply::Sentences(PageResponse<Sentence>))]
    #[tool_query(description = "What the screen of a running program says, sentence by sentence, each with this network's line for it in one language: where to find a sentence to word another way, and the list to go through to put a screen in a language it lacks. of and name say whose it is and english how it reads, all three as Say takes them. line is what the network says in its place, null where nobody put one; then the screen says its own words, in that language where brought is true and in English where it is false. closed is true for one no network may word, because somebody signs, votes or gives away by it: a line for it would show nowhere. Asked of one crate with of, such as chat-view, the screen's own, or chat-view/manifest, its name and menu; of every crate the screen is drawn with where of is null, by crate and then name. What the app says itself, its menus and Settings, is no program's and isn't here (guide: ## Word a screen another way). Refused for a program that doesn't run here, one with no screen, a crate its screen isn't drawn with, naming those it is, and a language written another way than Unicode does.", example = crate::examples::sentences)]
    Sentences {
        program: String,
        of: Option<String>,
        language: String,
        page: PageRequest,
    },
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
    Sentences(PageResponse<Sentence>),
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
            "Languages",
            "Sentences"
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
            "Languages",
            "Sentences"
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
