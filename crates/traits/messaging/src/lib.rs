//! The `messaging` trait: what whoever keeps a network's conversations does for the other programs.
//! It takes posts at an address and answers what stands there and whom it reaches; how it stores,
//! seals, searches or counts them is its own. It asks each resource's program who reads and writes
//! there (`resource`), tells it each write there where it wants to be told (`written`), and announces
//! each post at its own path (`heard`).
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
pub use resource_trait::{Address, Label, Level, Part, Resource};
pub use store::{PageRequest, PageResponse, PageRows};
pub use text::{notice_beside, notice_text, plain_text, text_without_its_code};

use std::collections::BTreeMap;

use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::Principal;
use program::within::{ask, call, call_as, filled_by, filler, wait, wait_as, wanted_of};
use program::{
    Ctx, Error, ExecCtx, MessageId, ProgramId, QueryCtx, code, invalid, unexpected_reply,
};
use serde::{Deserialize, Serialize};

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
/// an op they sent in person (`identity_role::in_person`), for readers take them for theirs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Post {
    pub at: Address,
    pub message_id: String,
    pub said: Said,
    pub author: Option<Principal>,
}

/// What somebody did in a conversation that goes on elsewhere too, as another network or a service
/// says it. Messages go by their ids, since whoever brings one knows no other name for it here.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Brought {
    /// `thread` is the message it answers.
    Post {
        thread: Option<String>,
        message_id: String,
        said: Said,
    } = 0,
    /// Refused where the message is not its author's.
    Edit {
        message_id: String,
        blocks: Vec<Block>,
    } = 1,
    /// Refused where the message is not its author's.
    Delete { message_id: String } = 2,
    React {
        message_id: String,
        emoji: String,
        on: bool,
    } = 3,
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
    /// From the resource's program alone, which vouches for `author`: whoever it was may do here what
    /// this network lets that account do.
    Bring {
        resource: Resource,
        author: Principal,
        brought: Brought,
    } = 5,
    /// How much these accounts hear of what is said at a resource from now on: the sender's own choice,
    /// or its choice for those it manages.
    Hear {
        accounts: Vec<AccountNumber>,
        resource: Resource,
        level: Level,
    } = 6,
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
    /// With `around`, the messages of the place on both sides of a seq, oldest first. `reader` is as at
    /// `Message`, and the resource's own program names any, for it says who reads there.
    #[ask(Reply::Messages(PageResponse<crate::Message>))]
    Messages {
        at: Address,
        around: Option<u64>,
        reader: Option<AccountNumber>,
        page: PageRequest,
    } = 1,
    #[ask(Reply::Hearers(Vec<(AccountNumber, Hears)>))]
    Hearers { resource: Resource, which: Which } = 2,
    /// How conversations stand. A place named by a thread of it is refused, since an answer for all of
    /// the place would read as the thread's.
    #[ask(Reply::Heads(PageResponse<Open<Head>>))]
    Heads { of: Places, page: PageRequest } = 3,
    /// Everyone who spoke at a place or in a thread, each once, with the first message of theirs there.
    /// At a place its threads count, the author of a notice is one, and a deleted message counts for
    /// nobody. In a thread a reply counts though it was deleted since, and a notice is no reply.
    #[ask(Reply::Speakers(PageRows<Open<Speaker>>))]
    Speakers { at: Address, page: PageRequest } = 4,
    /// The messages that hold every word of `text`, newest first, or those so tagged where it is one
    /// `#tag` alone. A page may hold none and still have next.
    #[ask(Reply::Found(PageResponse<crate::Message>))]
    Find {
        text: String,
        within: Within,
        page: PageRequest,
    } = 5,
    /// The file a message attaches, by the path and the snapshot it names, for as long as the message
    /// stands: its program has let go of that snapshot long before.
    #[ask(Reply::Attached(Option<BlobId>))]
    Attached { path: String, snapshot: [u8; 32] } = 6,
    /// What people say at a place, in short, for whoever shows that they do beside the thing itself: how
    /// many messages, counted up to `count`, the last `writers` who wrote one of these, and what the newest
    /// begins with. A reply in a thread, a notice and a deleted message are none of them. Somebody the
    /// asker blocks is neither a writer nor quoted. A place named by a thread of it is refused.
    #[ask(Reply::Gist(Open<crate::Gist>))]
    Gist {
        at: Address,
        count: u64,
        writers: u64,
    } = 7,
}

/// Which conversations are searched, of those the asker may read.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Within {
    Everywhere = 0,
    /// Those of one kind of a program's resources.
    Kind {
        program: String,
        kind: String,
    } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Places {
    /// Each answered in its turn, though nobody spoke there.
    These(Vec<Address>) = 0,
    /// The parts of a resource where something was said.
    PartsOf(Resource) = 1,
    /// The resources whose conversations an account hears, by `at` alone: whoever keeps the question
    /// standing hears of a place that comes or goes, and of no message.
    HeardBy(AccountNumber) = 2,
    /// Of these, those that hold what somebody else said there, that the asker hears and has not read, by
    /// `at` alone as `HeardBy`. A page may hold none and still have next.
    Unread(Vec<(Address, ReadTo)>) = 3,
    /// Of these, those where somebody spoke, by the newest message and when it was said alone: for a
    /// list in the order of its last words.
    Spoken(Vec<Resource>) = 4,
}

impl Places {
    pub fn one(at: Address) -> Places {
        Places::These(vec![at])
    }
}

/// How a conversation stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Head {
    pub at: Address,
    /// The newest message there, its threads counted; none where nobody spoke.
    pub newest: Option<u64>,
    /// When that one was said; none for a part of a resource, of which nobody asks it.
    pub said_at: Option<u64>,
    /// How many messages its own timeline shows; none for a whole resource, which nobody counts.
    pub shown: Option<u64>,
    /// Whether it takes only what its readers alone can read, before anything is said there too: a post
    /// in the clear is refused. None where `at` alone is told. The resource's own program, which says
    /// where that is so from the start, is told whether its readers made it so.
    pub sealed: Option<bool>,
}

impl Head {
    /// Told by where it is alone.
    pub fn at(at: Address) -> Head {
        Head {
            at,
            newest: None,
            said_at: None,
            shown: None,
            sealed: None,
        }
    }
}

/// Somebody who spoke, and their first message.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Speaker {
    pub who: Principal,
    pub first: u64,
}

/// What is said at a place, in short: its messages up to as many as were asked for, and who wrote last.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Gist {
    pub count: u64,
    pub writers: Vec<Principal>,
    pub newest: Option<FirstLine>,
}

/// A message by the line it begins with, each account it mentions by its name.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FirstLine {
    pub seq: u64,
    pub author: Principal,
    pub words: String,
}

/// How far an account has read a place: everything up to `since`, its own timeline up to `timeline`,
/// and each thread it opened up to the seq beside its root.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
pub struct ReadTo {
    pub since: u64,
    pub timeline: u64,
    pub threads: BTreeMap<u64, u64>,
}

impl ReadTo {
    pub fn at(since: u64) -> ReadTo {
        ReadTo {
            since,
            timeline: since,
            threads: BTreeMap::new(),
        }
    }

    /// How far a thread was read, or with none the place's own timeline.
    pub fn cursor(&self, thread: Option<u64>) -> u64 {
        let read = match thread {
            None => self.timeline,
            Some(root) => self.threads.get(&root).copied().unwrap_or_default(),
        };
        read.max(self.since)
    }

    /// Counts what either of two devices read as read.
    pub fn join(&mut self, other: &ReadTo) {
        self.since = self.since.max(other.since);
        self.timeline = self.timeline.max(other.timeline).max(self.since);
        for (root, cursor) in &other.threads {
            let held = self.threads.entry(*root).or_insert(*cursor);
            *held = (*held).max(*cursor);
        }
        let since = self.since;
        self.threads.retain(|_, cursor| *cursor > since);
    }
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
    Heads(PageResponse<Open<Head>>) = 3,
    Speakers(PageRows<Open<Speaker>>) = 4,
    Found(PageResponse<Message>) = 5,
    Attached(Option<BlobId>) = 6,
    Gist(Open<Gist>) = 7,
}

/// What a program does to keep a network's conversations.
pub trait Messaging {
    fn post(ctx: &ExecCtx, post: Post) -> Result<(), Error>;
    fn delete(ctx: &ExecCtx, message_id: String) -> Result<(), Error>;
    fn changed(ctx: &ExecCtx, resource: Resource, news: News) -> Result<(), Error>;
    fn keeps_links(ctx: &ExecCtx, keeps: bool) -> Result<(), Error>;
    fn listen(ctx: &ExecCtx, resource: Resource, listening: bool) -> Result<(), Error>;

    fn bring(
        ctx: &ExecCtx,
        resource: Resource,
        author: Principal,
        brought: Brought,
    ) -> Result<(), Error>;

    fn hear(
        ctx: &ExecCtx,
        accounts: Vec<AccountNumber>,
        resource: Resource,
        level: Level,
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

    fn heads(
        ctx: &QueryCtx,
        of: Places,
        page: PageRequest,
    ) -> Result<PageResponse<Open<Head>>, Error>;

    fn speakers(
        ctx: &QueryCtx,
        at: Address,
        page: PageRequest,
    ) -> Result<PageRows<Open<Speaker>>, Error>;

    fn find(
        ctx: &QueryCtx,
        text: String,
        within: Within,
        page: PageRequest,
    ) -> Result<PageResponse<Message>, Error>;

    fn attached(ctx: &QueryCtx, path: String, snapshot: [u8; 32]) -> Result<Option<BlobId>, Error>;
    fn gist(ctx: &QueryCtx, at: Address, count: u64, writers: u64) -> Result<Gist, Error>;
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
        Op::Bring {
            resource,
            author,
            brought,
        } => M::bring(ctx, resource, author, brought),
        Op::Hear {
            accounts,
            resource,
            level,
        } => M::hear(ctx, accounts, resource, level),
    }
}

fn names_no_thread(of: &Places) -> Result<(), Error> {
    let is_a_thread = |at: &Address| at.thread().is_some();
    let names_one = match of {
        Places::These(places) => places.iter().any(is_a_thread),
        Places::Unread(places) => places.iter().any(|(at, _)| is_a_thread(at)),
        Places::PartsOf(_) | Places::HeardBy(_) | Places::Spoken(_) => false,
    };
    match names_one {
        true => Err(invalid(
            "this reads a whole place, not a thread of it, which Messages and Speakers read",
        )),
        false => Ok(()),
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
        Query::Heads { of, page } => {
            names_no_thread(&of)?;
            Reply::Heads(M::heads(ctx, of, page)?)
        }
        Query::Speakers { at, page } => Reply::Speakers(M::speakers(ctx, at, page)?),
        Query::Find { text, within, page } => Reply::Found(M::find(ctx, text, within, page)?),
        Query::Attached { path, snapshot } => Reply::Attached(M::attached(ctx, path, snapshot)?),
        Query::Gist { at, count, writers } => {
            names_no_thread(&Places::one(at.clone()))?;
            Reply::Gist(M::gist(ctx, at, count, writers)?.into())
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

/// Posts as `account`, whom the calling program runs, in the caller's own frame: a refusal undoes all
/// the caller did and is what whoever sent the frame hears.
pub fn say_as(ctx: &ExecCtx, account: AccountNumber, post: Post) -> Result<(), Error> {
    call_as(ctx, account, &Op::Post(post)).map(drop)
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

/// Has what somebody did in the conversation as it goes on elsewhere stand here too; what is refused
/// undoes the caller's act.
pub fn bring(
    ctx: &ExecCtx,
    resource: Resource,
    author: Principal,
    brought: Brought,
) -> Result<MessageId, Error> {
    let op = Op::Bring {
        resource,
        author,
        brought,
    };
    call(ctx, &op)
}

/// The same, whose refusal comes to the caller's own `reply` and undoes nothing.
pub fn try_bring(
    ctx: &ExecCtx,
    resource: Resource,
    author: Principal,
    brought: Brought,
) -> Result<MessageId, Error> {
    let op = Op::Bring {
        resource,
        author,
        brought,
    };
    Ok(wanted_of(ctx, filler::<Op>(ctx)?, &op))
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

/// How the conversations of these resources stand, each in its turn.
pub fn heads(ctx: &QueryCtx, resources: Vec<Resource>) -> Result<Vec<Head>, Error> {
    let of = Places::These(resources.into_iter().map(Address::of).collect());
    let mut page = PageRequest::every();
    let mut stand = Vec::new();
    loop {
        let query = Query::Heads {
            of: of.clone(),
            page,
        };
        let heads = match ask::<Op>(ctx, &query)? {
            Reply::Heads(heads) => heads,
            other => return Err(unexpected_reply(NAME, "Heads", &other)),
        };
        stand.extend(heads.items.iter().filter_map(Open::read));
        match heads.next {
            Some(next) => page = PageRequest::resume(Some(next), u64::MAX),
            None => return Ok(stand),
        }
    }
}

/// The file a message attaches, while the message stands.
pub fn attached(ctx: &QueryCtx, path: String, snapshot: [u8; 32]) -> Result<Option<BlobId>, Error> {
    match ask::<Op>(ctx, &Query::Attached { path, snapshot })? {
        Reply::Attached(file) => Ok(file),
        other => Err(unexpected_reply(NAME, "Attached", &other)),
    }
}

/// The resources whose conversations an account hears.
pub fn heard_by(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: PageRequest,
) -> Result<PageResponse<Resource>, Error> {
    let of = Places::HeardBy(account);
    match ask::<Op>(ctx, &Query::Heads { of, page })? {
        Reply::Heads(heads) => Ok(PageResponse {
            height: heads.height,
            items: (heads.items.iter())
                .filter_map(|head| Some(head.read()?.at.resource))
                .collect(),
            next: heads.next,
        }),
        other => Err(unexpected_reply(NAME, "Heads", &other)),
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
