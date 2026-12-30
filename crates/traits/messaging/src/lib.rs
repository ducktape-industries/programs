//! The `messaging` trait: what whoever keeps a network's conversations does for the other programs.
//! It takes posts at an address and answers what stands there and whom it reaches; how it stores,
//! seals, searches or counts them is its own. It asks each resource's program who reads and writes
//! there (`resource`), and announces each post at its own path (`heard`).
mod called;
pub mod citations;
pub mod foreign;
mod heard;
pub mod link;
pub mod message;
pub mod reasons;
pub mod text;

pub use abi::{AccountNumber, BlobId, FOREIGN};
pub use called::{
    author_name, first_line, linked_message_label, message_label, message_preview, named_author,
    naming_mentions, notice_of, said_by, with_names,
};
pub use crosspond_trait::this_chain;
pub use heard::{
    ACCESS_KIND, AccessChanged, CLEARED_KIND, Hears, MESSAGE, POSTED_KIND, Posted, Which,
};
pub use message::{
    Attachment, Block, Citation, CitationSource, EveryBlock, ListMarker, Mark, Notice, RoomMention,
    Span, Status, bare_links, duck_links, every_block, list_depths, list_item, mentioned,
    parse_message, room_mentions, typed_text,
};
use resource_trait::What;
pub use resource_trait::{Address, Label, Part, Resource};
pub use store::{PageRequest, PageResponse, PageRows};
pub use text::{notice_beside, notice_text, plain_text, text_without_its_code};

use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::Principal;
use program::within::{ask, call, call_as, filled_by, wait, wait_as, wanted_of};
use program::{
    Ctx, Error, ExecCtx, MessageId, ProgramId, QueryCtx, code, invalid, unexpected_reply,
};

program::within!("messaging");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// What a post says. A notice is a line of status told only to those it concerns, with `text`
/// under it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Said {
    Blocks(Vec<Block>) = 0,
    Notice {
        notice: Notice,
        text: Option<String>,
        /// Who acted, where a program tells of it: they take part in what is said under the notice.
        by: Option<AccountNumber>,
    } = 1,
}

impl Said {
    /// What a person would type.
    pub fn typed(text: &str) -> Said {
        Said::Blocks(parse_message(text))
    }
}

/// A post is its sender's own unless `author` names another, which only the program of the
/// resource it stands at may do, for whoever acted there. Words of that person's it posts only from
/// an op they sent in person (`identity_contract::in_person`), for readers take them for theirs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Post {
    pub at: Address,
    pub message_id: String,
    pub said: Said,
    pub author: Option<Principal>,
}

/// What a resource's program tells of the resource.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum News {
    /// What the program answers of who reads and writes there changed.
    Access = 0,
    /// The account takes part there from now on.
    Joined(AccountNumber) = 1,
    Left(AccountNumber) = 2,
}

#[allow(clippy::large_enum_variant)]
#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Post(crate::Post) = 0,
    /// By its author, or the program of the resource it stands at.
    Delete {
        message_id: String,
    } = 1,
    /// From the resource's program alone, in the act that made it so: a resource kept to some
    /// readers is theirs from its first moment.
    Changed {
        resource: Resource,
        news: News,
    } = 2,
    /// From a program: whether it keeps links to messages, which it then answers as
    /// `resource`'s links wherever a conversation is read.
    KeepsLinks {
        keeps: bool,
    } = 3,
    /// The sending account hears every post at the resource's top level, or its mentions alone.
    Listen {
        resource: Resource,
        listening: bool,
    } = 4,
    /// The sending account tells whoever runs the network of a resource, or of what was said at `seq`
    /// there.
    Report {
        resource: Resource,
        seq: Option<u64>,
        note: Option<String>,
    } = 5,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// `reader` is whom the asking program reads for, where the network lets it.
    #[ask(Reply::Message(Option<crate::Message>))]
    Message {
        message_id: String,
        reader: Option<AccountNumber>,
    } = 0,
    /// What stands at an address, newest first: a place's own messages, or a thread's replies.
    /// With `around`, the messages of the place on both sides of a seq, oldest first.
    #[ask(Reply::Messages(PageResponse<crate::Message>))]
    Messages {
        at: Address,
        around: Option<u64>,
        reader: Option<AccountNumber>,
        page: PageRequest,
    } = 1,
    #[ask(Reply::Hearers(Vec<(AccountNumber, Hears)>))]
    Hearers { resource: Resource, which: Which } = 2,
    /// The block each message was posted in; none for one nobody posted, or not the asker's to read.
    #[ask(Reply::PostedIn(Vec<Option<u64>>))]
    PostedIn { message_ids: Vec<String> } = 3,
    /// Where something was said, and the newest there: of the places named, or of each part of a
    /// resource. A place nobody spoke at is left out, and one named by a thread of it is refused.
    #[ask(Reply::Heads(PageResponse<Head>))]
    Heads { of: Places, page: PageRequest } = 4,
    /// Whether each place holds something the asker has not read, by where it read the place to: what
    /// somebody else said there that the asker hears. A place named by a thread of it is refused.
    #[ask(Reply::Unread(Vec<bool>))]
    Unread { read: Vec<(Address, ReadTo)> } = 5,
    /// The resources whose conversations an account hears.
    #[ask(Reply::Heard(PageResponse<Resource>))]
    Heard {
        account: AccountNumber,
        page: PageRequest,
    } = 6,
    /// The messages that hold every word of `text`, newest first, in the conversations of one kind of a
    /// program's resources. A page may hold none and still have next.
    #[ask(Reply::Found(PageResponse<crate::Message>))]
    Find {
        text: String,
        program: String,
        kind: String,
        page: PageRequest,
    } = 7,
    /// The file a message attaches, by the path and the snapshot it names, for as long as the message
    /// stands.
    #[ask(Reply::Attached(Option<BlobId>))]
    Attached { path: String, snapshot: [u8; 32] } = 8,
    /// Everyone who spoke at a place, its threads counted, each once, with the first message of theirs
    /// that stands there. The author of a notice a program tells there is one. Refused for a thread,
    /// which `Repliers` reads.
    #[ask(Reply::Speakers(PageRows<Speaker>))]
    Speakers { at: Address, page: PageRequest } = 9,
    /// The posts somebody began at a place, newest first, from `before` down where that is given: no
    /// reply, no notice of a program's and none that was deleted. Refused for a thread.
    #[ask(Reply::Begun(Vec<u64>))]
    Begun {
        at: Address,
        before: Option<u64>,
        limit: u64,
    } = 10,
    /// What was reported and nobody settled yet, for an account that runs the network.
    #[ask(Reply::Reported(crate::Reported))]
    Reported = 11,
    /// The message by which the conversation one part above tells of one said at `at`; none where it tells
    /// of none.
    #[ask(Reply::ToldAbove(Option<u64>))]
    ToldAbove { at: Address, seq: u64 } = 12,
    /// What the network holds of a conversation only who is in it can read, and of the message `seq` of
    /// it; none for one it can read itself.
    #[ask(Reply::Sealed(Option<crate::Sealed>))]
    Sealed {
        resource: Resource,
        seq: Option<u64>,
    } = 13,
    /// Everyone who replied in the thread `at` names, each once, with the first reply of theirs, one
    /// deleted since counted. A notice a program tells there is no reply. Refused for a whole place.
    #[ask(Reply::Repliers(PageRows<Speaker>))]
    Repliers { at: Address, page: PageRequest } = 14,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Places {
    These(Vec<Address>) = 0,
    PartsOf(Resource) = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Head {
    pub at: Address,
    /// The newest message there, its threads counted.
    pub newest: u64,
    /// How many messages its own timeline shows; none for a whole resource, which nobody counts.
    pub shown: Option<u64>,
}

/// Somebody who spoke, and their first message where that was asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Speaker {
    pub who: Principal,
    pub first: u64,
}

/// An encrypted conversation as the network holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed {
    /// The public keys of who is in it now, by account: one who joined since could not open an earlier
    /// message, and one who left could.
    pub keys: Vec<(AccountNumber, Vec<u8>)>,
    /// The bytes of the message asked for, where it is there.
    pub message: Option<Vec<u8>>,
}

/// How many reports wait, and the path of the screen that has them, under the program that answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Reported {
    pub waiting: u64,
    pub path: Vec<String>,
}

/// How far an account has read a place: everything up to `since`, its own timeline up to `timeline`,
/// and each thread it opened up to the seq beside its root.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ReadTo {
    pub since: u64,
    pub timeline: u64,
    pub threads: BTreeMap<u64, u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Message {
    pub message_id: String,
    /// Its thread's address where it is a reply, else its place's.
    pub at: Address,
    pub seq: u64,
    pub author: Principal,
    pub time: u64,
    pub blocks: Vec<Block>,
    pub deleted: bool,
    pub edited: bool,
    /// How many replies its thread holds.
    pub replies: u64,
    /// The client it was posted from, where it named one.
    pub client: Option<String>,
    /// None for the resource's own program, which has all of it itself: it may be answering a query
    /// as it asks what was said there, and nobody asks one that is.
    pub place: Option<Place>,
}

/// How the conversation a message stands in goes now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Place {
    /// What a person reads for the resource, as the message's reader is shown it.
    pub label: Option<Label>,
    /// Whether a message there takes replies in a thread of its own.
    pub threads: bool,
    /// Nobody posts there any more.
    pub closed: bool,
    /// Its readers alone read what they say there: a message's blocks tell others only that.
    pub sealed: bool,
}

impl Message {
    /// Nothing said yet, by `author` and nowhere: a view's test says the rest of it.
    pub fn by(author: Principal) -> Message {
        Message {
            message_id: String::new(),
            at: Address::of(Resource::new("", "", "")),
            seq: 0,
            author,
            time: 0,
            blocks: Vec::new(),
            deleted: false,
            edited: false,
            replies: 0,
            client: None,
            place: None,
        }
    }

    pub fn takes_threads(&self) -> bool {
        self.place.as_ref().is_none_or(|place| place.threads)
    }

    pub fn thread(&self) -> Option<u64> {
        self.at.thread()
    }

    pub fn root_key(&self) -> String {
        self.at.root_key()
    }

    pub fn notice(&self) -> Option<&Notice> {
        notice_of(&self.blocks)
    }
}

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Message(Option<Message>) = 0,
    Messages(PageResponse<Message>) = 1,
    Hearers(Vec<(AccountNumber, Hears)>) = 2,
    PostedIn(Vec<Option<u64>>) = 3,
    Heads(PageResponse<Head>) = 4,
    Unread(Vec<bool>) = 5,
    Heard(PageResponse<Resource>) = 6,
    Found(PageResponse<Message>) = 7,
    Attached(Option<BlobId>) = 8,
    Speakers(PageRows<Speaker>) = 9,
    Begun(Vec<u64>) = 10,
    Reported(crate::Reported) = 11,
    ToldAbove(Option<u64>) = 12,
    Sealed(Option<crate::Sealed>) = 13,
    Repliers(PageRows<Speaker>) = 14,
}

/// What a program does to keep a network's conversations.
pub trait Messaging {
    fn post(ctx: &ExecCtx, post: Post) -> Result<(), Error>;
    fn delete(ctx: &ExecCtx, message_id: String) -> Result<(), Error>;
    fn changed(ctx: &ExecCtx, resource: Resource, news: News) -> Result<(), Error>;
    fn keeps_links(ctx: &ExecCtx, keeps: bool) -> Result<(), Error>;
    fn listen(ctx: &ExecCtx, resource: Resource, listening: bool) -> Result<(), Error>;
    fn report(
        ctx: &ExecCtx,
        resource: Resource,
        seq: Option<u64>,
        note: Option<String>,
    ) -> Result<(), Error>;

    fn message(
        ctx: &QueryCtx,
        message_id: String,
        reader: Option<AccountNumber>,
    ) -> Result<Option<Message>, Error>;

    fn messages(
        ctx: &QueryCtx,
        at: Address,
        around: Option<u64>,
        reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageResponse<Message>, Error>;

    fn hearers(
        ctx: &QueryCtx,
        resource: Resource,
        which: Which,
    ) -> Result<Vec<(AccountNumber, Hears)>, Error>;

    fn posted_in(ctx: &QueryCtx, message_ids: Vec<String>) -> Result<Vec<Option<u64>>, Error>;

    fn heads(ctx: &QueryCtx, of: Places, page: PageRequest) -> Result<PageResponse<Head>, Error>;

    fn unread(ctx: &QueryCtx, read: Vec<(Address, ReadTo)>) -> Result<Vec<bool>, Error>;

    fn heard(
        ctx: &QueryCtx,
        account: AccountNumber,
        page: PageRequest,
    ) -> Result<PageResponse<Resource>, Error>;

    fn find(
        ctx: &QueryCtx,
        text: String,
        within: (String, String),
        page: PageRequest,
    ) -> Result<PageResponse<Message>, Error>;

    fn attached(ctx: &QueryCtx, path: String, snapshot: [u8; 32]) -> Result<Option<BlobId>, Error>;

    fn speakers(ctx: &QueryCtx, at: Address, page: PageRequest)
    -> Result<PageRows<Speaker>, Error>;

    fn begun(
        ctx: &QueryCtx,
        at: Address,
        before: Option<u64>,
        limit: u64,
    ) -> Result<Vec<u64>, Error>;

    fn reported(ctx: &QueryCtx) -> Result<Reported, Error>;

    fn told_above(ctx: &QueryCtx, at: Address, seq: u64) -> Result<Option<u64>, Error>;

    fn sealed(
        ctx: &QueryCtx,
        resource: Resource,
        seq: Option<u64>,
    ) -> Result<Option<Sealed>, Error>;

    fn repliers(
        ctx: &QueryCtx,
        thread: (Address, u64),
        page: PageRequest,
    ) -> Result<PageRows<Speaker>, Error>;
}

pub fn take<M: Messaging>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Post(post) => M::post(ctx, post),
        Op::Delete { message_id } => M::delete(ctx, message_id),
        Op::Changed { resource, news } => M::changed(ctx, resource, news),
        Op::KeepsLinks { keeps } => M::keeps_links(ctx, keeps),
        Op::Listen {
            resource,
            listening,
        } => M::listen(ctx, resource, listening),
        Op::Report {
            resource,
            seq,
            note,
        } => M::report(ctx, resource, seq, note),
    }
}

/// A question of whole places is refused where one is named by a thread of it: an answer for all of the
/// place would read as the thread's.
fn names_no_thread(query: &Query) -> Result<(), Error> {
    let places: Vec<&Address> = match query {
        Query::Heads {
            of: Places::These(places),
            ..
        } => places.iter().collect(),
        Query::Unread { read } => read.iter().map(|(at, _)| at).collect(),
        Query::Speakers { at, .. } | Query::Begun { at, .. } => vec![at],
        _ => Vec::new(),
    };
    match places.iter().any(|at| at.thread().is_some()) {
        true => Err(invalid(
            "this reads a whole place, not a thread of it, which Messages and Repliers read",
        )),
        false => Ok(()),
    }
}

pub fn answer<M: Messaging>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    names_no_thread(&query)?;
    Ok(match query {
        Query::Message { message_id, reader } => {
            Reply::Message(M::message(ctx, message_id, reader)?)
        }
        Query::Messages {
            at,
            around,
            reader,
            page,
        } => Reply::Messages(M::messages(ctx, at, around, reader, page)?),
        Query::Hearers { resource, which } => Reply::Hearers(M::hearers(ctx, resource, which)?),
        Query::PostedIn { message_ids } => Reply::PostedIn(M::posted_in(ctx, message_ids)?),
        Query::Heads { of, page } => Reply::Heads(M::heads(ctx, of, page)?),
        Query::Unread { read } => Reply::Unread(M::unread(ctx, read)?),
        Query::Heard { account, page } => Reply::Heard(M::heard(ctx, account, page)?),
        Query::Find {
            text,
            program,
            kind,
            page,
        } => Reply::Found(M::find(ctx, text, (program, kind), page)?),
        Query::Attached { path, snapshot } => Reply::Attached(M::attached(ctx, path, snapshot)?),
        Query::Speakers { at, page } => Reply::Speakers(M::speakers(ctx, at, page)?),
        Query::Begun { at, before, limit } => Reply::Begun(M::begun(ctx, at, before, limit)?),
        Query::Reported => Reply::Reported(M::reported(ctx)?),
        Query::ToldAbove { at, seq } => Reply::ToldAbove(M::told_above(ctx, at, seq)?),
        Query::Sealed { resource, seq } => Reply::Sealed(M::sealed(ctx, resource, seq)?),
        Query::Repliers { at, page } => {
            let root = at
                .thread()
                .ok_or_else(|| invalid("Repliers reads a thread: name its first message in at"))?;
            Reply::Repliers(M::repliers(ctx, (at, root), page)?)
        }
    })
}

/// The program that keeps this network's conversations, if one does.
pub fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

/// Whether what runs was sent, or is asked, by whoever keeps the conversations.
pub fn asks(ctx: &QueryCtx) -> Result<bool, Error> {
    match seated(ctx) {
        Some(seat) => ctx.sent_by_program(&seat),
        None => Ok(false),
    }
}

/// Posts what the network can do without: where nobody keeps conversations there is nobody to
/// read it, and the caller's own act stands.
pub fn post(ctx: &ExecCtx, post: Post) {
    if seated(ctx).is_some() {
        let _ = call(ctx, &Op::Post(post));
    }
}

/// Posts as `account`, whom the calling program runs, and waits for what came of it.
pub async fn post_as(ctx: &Ctx, account: AccountNumber, post: Post) -> Result<(), Error> {
    wait_as(ctx, account, &Op::Post(post)).await.map(drop)
}

/// Posts and waits for what came of it, for a caller whose act stands though it is refused.
pub async fn posted(ctx: &Ctx, post: Post) -> Result<(), Error> {
    wait(ctx, &Op::Post(post)).await.map(drop)
}

/// Posts so that a refusal undoes nothing of the caller's act: it comes to the caller's own `reply`.
pub fn try_post(ctx: &ExecCtx, post: Post) {
    if let Some(seat) = seated(ctx) {
        let _ = wanted_of(ctx, seat, &Op::Post(post));
    }
}

pub fn delete(ctx: &ExecCtx, message_id: String) {
    if seated(ctx).is_some() {
        let _ = call(ctx, &Op::Delete { message_id });
    }
}

pub fn changed(ctx: &ExecCtx, resource: Resource, news: News) {
    if seated(ctx).is_some() {
        let _ = call(ctx, &Op::Changed { resource, news });
    }
}

/// Tells it so that a refusal undoes nothing of the caller's act.
pub fn try_changed(ctx: &ExecCtx, resource: Resource, news: News) {
    if let Some(seat) = seated(ctx) {
        let _ = wanted_of(ctx, seat, &Op::Changed { resource, news });
    }
}

pub fn keeps_links(ctx: &ExecCtx) {
    if seated(ctx).is_some() {
        let _ = call(ctx, &Op::KeepsLinks { keeps: true });
    }
}

pub fn listen_as(
    ctx: &ExecCtx,
    account: AccountNumber,
    resource: Resource,
    listening: bool,
) -> Result<MessageId, Error> {
    let op = Op::Listen {
        resource,
        listening,
    };
    call_as(ctx, account, &op)
}

pub fn message(
    ctx: &QueryCtx,
    message_id: String,
    reader: Option<AccountNumber>,
) -> Result<Option<Message>, Error> {
    match ask::<Op>(ctx, &Query::Message { message_id, reader })? {
        Reply::Message(message) => Ok(message),
        other => Err(unexpected_reply(NAME, "Message", &other)),
    }
}

pub fn messages(
    ctx: &QueryCtx,
    at: Address,
    around: Option<u64>,
    reader: Option<AccountNumber>,
    page: PageRequest,
) -> Result<PageResponse<Message>, Error> {
    let query = Query::Messages {
        at,
        around,
        reader,
        page,
    };
    match ask::<Op>(ctx, &query)? {
        Reply::Messages(messages) => Ok(messages),
        other => Err(unexpected_reply(NAME, "Messages", &other)),
    }
}

/// The message a resource's link names by its seq, wherever in the resource it stands; none where
/// the reader may not read there.
pub fn at(
    ctx: &QueryCtx,
    resource: Resource,
    seq: u64,
    reader: Option<AccountNumber>,
) -> Result<Option<Message>, Error> {
    let one = PageRequest::first(1);
    let found = match messages(ctx, Address::of(resource), Some(seq), reader, one) {
        Err(refused) if refused.code == code::UNAUTHORIZED => return Ok(None),
        found => found?,
    };
    Ok(found.items.into_iter().find(|message| message.seq == seq))
}

/// The conversation a link of this network names, with the seq of the message where it names one:
/// at the thread that message opens or is said in. None for a link that names nothing said at.
pub fn named(ctx: &QueryCtx, link: &str) -> Result<Option<(Address, Option<u64>)>, Error> {
    let Ok(link) = ducklink::Link::parse(link) else {
        return Ok(None);
    };
    if this_chain(ctx).as_ref() != Some(&link.chain) {
        return Ok(None);
    }
    let Some(seat) = seated(ctx) else {
        return Ok(None);
    };
    let of = |program: &ProgramId, tail: Vec<String>| {
        let described = resource_trait::describe(ctx, program, What::Link { tail })?;
        Ok::<_, Error>(described.flatten().map(|named| (named.at, named.seq)))
    };
    if ctx.same_program(&link.program, &seat)? {
        return of(&seat, link.tail);
    }
    match of(&link.program.as_str().into(), link.tail)? {
        Some((at, seq @ Some(_))) => of(&seat, link::path(&at, seq)),
        named => Ok(named),
    }
}

pub fn hearers(
    ctx: &QueryCtx,
    resource: Resource,
    which: Which,
) -> Result<Vec<(AccountNumber, Hears)>, Error> {
    match ask::<Op>(ctx, &Query::Hearers { resource, which })? {
        Reply::Hearers(hearers) => Ok(hearers),
        other => Err(unexpected_reply(NAME, "Hearers", &other)),
    }
}

/// How a program names a message it posts, so no two programs' names meet.
pub fn message_id(program: &str, name: &str) -> String {
    format!("{}:{name}", program::slug(program))
}

/// Whether `program` named the message so.
pub fn is_named_by(message_id: &str, program: &str) -> bool {
    let named_by = message_id.split_once(':').map(|(program, _)| program);
    named_by == Some(program::slug(program).as_str())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
