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
pub mod text;

pub use abi::{AccountNumber, FOREIGN};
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
pub use store::{PageRequest, PageResponse};
pub use text::{notice_beside, notice_text, plain_text, text_without_its_code};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::Principal;
use program::within::{ask, call, call_as, filled_by, wait, wait_as, wanted_of};
use program::{Ctx, Error, ExecCtx, MessageId, ProgramId, QueryCtx, code, unexpected_reply};

program::within!("messaging");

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
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Post(Post) = 0,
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
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// `reader` is whom the asking program reads for, where the network lets it.
    Message {
        message_id: String,
        reader: Option<AccountNumber>,
    } = 0,
    /// What stands at an address, newest first: a place's own messages, or a thread's replies.
    /// With `around`, the messages of the place on both sides of a seq, oldest first.
    Messages {
        at: Address,
        around: Option<u64>,
        reader: Option<AccountNumber>,
        page: PageRequest,
    } = 1,
    Hearers {
        resource: Resource,
        which: Which,
    } = 2,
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
}

/// What a program does to keep a network's conversations.
pub trait Messaging {
    fn post(ctx: &ExecCtx, post: Post) -> Result<(), Error>;
    fn delete(ctx: &ExecCtx, message_id: String) -> Result<(), Error>;
    fn changed(ctx: &ExecCtx, resource: Resource, news: News) -> Result<(), Error>;
    fn keeps_links(ctx: &ExecCtx, keeps: bool) -> Result<(), Error>;
    fn listen(ctx: &ExecCtx, resource: Resource, listening: bool) -> Result<(), Error>;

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
    }
}

pub fn answer<M: Messaging>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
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
