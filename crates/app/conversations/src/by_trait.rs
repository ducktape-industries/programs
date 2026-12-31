//! What the other programs of the network ask conversations by a trait: `messaging`, each act of it
//! run as the op of this program's own that does the same and what stands read as it answers it;
//! `sealed-posts`, what a person says to an agent encrypted;
//! `sealed-answers`, for whichever runs the agent of an encrypted conversation; `resource`, of its
//! messages; `notifier`, the words of the notices it reports; and `ahead`, which ops are its author's own
//! words. And what it says to a resource's program of a write there (`written`).
use ::program::implements::Called;
use ::program::{
    AccountNumber, Error, ExecCtx, Need, Principal, Program, QueryCtx, invalid, not_found,
    unexpected_reply,
};
use abi::open::Open;
use ahead_trait::Ahead;
use messaging_trait::{
    Brought, Gist, Head, Hears, Level, Message, Messaging, News, Place, Places, Post, ReadTo, Said,
    Speaker, Which, Within,
};
use notifier_trait::{Change, Drawn};
use resource_trait::{Described, Label, Resources, What};
use sealed_answers_trait::{AgentWords, AnswerSealed, SealedAnswers};
use written_trait::Did;

use crate::agent_words::Pair;
use crate::names::Names;
use crate::reader::Reader;
use crate::state::{CLIENTS, EMOJIS, MESSAGE_IDS, seq_key};
use crate::{
    Address, BlobId, Carried, Conversations, EncryptedWords, MsgRow, Notices, Op, PageRequest,
    PageResponse, PageRows, PartHead, Query, ReadPosition, Reply, Resource, Writer, Writing,
    Written,
};

const EMOJI: &str = "emoji";

fn own(post: Post) -> Op {
    let Post {
        at,
        message_id,
        said,
        ..
    } = post;
    match said {
        Said::Blocks(blocks) => Op::Post {
            at,
            message_id,
            blocks,
            in_timeline: false,
        },
        Said::Notice { notice, text, by } => Op::Notify {
            at,
            message_id,
            notice,
            by: by.map(Principal::Account),
            text,
        },
    }
}

/// The post that says, by the trait `messaging`, what an op of this program's own says: none for one that
/// says nothing, or whose words its readers alone open.
pub(crate) fn post_of(op: Op) -> Option<Post> {
    let (at, message_id, said) = match op {
        Op::Post {
            at,
            message_id,
            blocks,
            ..
        } => (at, message_id, Said::Blocks(blocks)),
        Op::PostText {
            at,
            message_id,
            text,
        } => (at, message_id, Said::typed(&text)),
        Op::Notify {
            at,
            message_id,
            notice,
            by,
            text,
        } => {
            let by = by.and_then(|by| by.account());
            (at, message_id, Said::Notice { notice, text, by })
        }
        _ => return None,
    };
    Some(Post {
        at,
        message_id,
        said,
        author: None,
    })
}

fn sealed_post(
    at: Resource,
    message_id: String,
    words: String,
    files: Vec<sealed_posts_trait::PostedFile>,
) -> Op {
    Op::PostSealed {
        at: Address::of(at),
        message_id,
        words,
        files,
        in_timeline: false,
    }
}

pub(crate) fn posted_sealed(op: &[u8]) -> Option<Op> {
    use sealed_posts_trait::Op as Asked;
    let Asked::Post {
        at,
        message_id,
        words,
        files,
    } = Called::opened::<Asked, Asked>(op)?;
    Some(sealed_post(at, message_id, words, files))
}

impl sealed_posts_trait::SealedPosts for Conversations {
    fn post(
        ctx: &ExecCtx,
        at: Resource,
        message_id: String,
        words: String,
        files: Vec<sealed_posts_trait::PostedFile>,
    ) -> Result<(), Error> {
        Conversations::execute(ctx, sealed_post(at, message_id, words, files))
    }
}

impl Ahead for Conversations {
    fn in_person(_: AccountNumber, op: &Op) -> bool {
        crate::in_person::writes_words(op)
    }
}

fn choice(accounts: Vec<AccountNumber>, resource: Resource, level: Level) -> Op {
    let notices = match level {
        Level::All => None,
        Level::Mentions => Some(Notices::Mentions),
        Level::Off => Some(Notices::Off),
    };
    Op::ChooseForMany {
        accounts,
        resource,
        listening: notices.is_none(),
        notices,
    }
}

/// The op of this program's own that does what somebody asks by a trait, where one reads the same with no
/// row at hand.
fn the_same(asked: &messaging_trait::Op) -> Option<Op> {
    use messaging_trait::Op as Asked;
    match asked.clone() {
        Asked::Post(post) => Some(own(post)),
        Asked::Listen {
            resource,
            listening,
        } => Some(Op::Listen {
            resource,
            listening,
        }),
        Asked::Hear {
            accounts,
            resource,
            level,
        } => Some(choice(accounts, resource, level)),
        _ => None,
    }
}

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    if let Some(own) = posted_sealed(op) {
        return Some(crate::describe(&own));
    }
    let asked = Called::opened::<messaging_trait::Op, messaging_trait::Op>(op)?;
    Some(match the_same(&asked) {
        Some(op) => crate::describe(&op),
        None => describe::of(&asked),
    })
}

/// The op of this program's own that does what somebody asks by the trait `messaging`: none for a
/// message that stands nowhere, or for what only a program tells it.
pub(crate) fn own_of(ctx: &QueryCtx, asked: messaging_trait::Op) -> Option<Op> {
    match asked {
        messaging_trait::Op::Delete { message_id } => deletion(ctx, &message_id).ok(),
        asked => the_same(&asked),
    }
}

impl notifier_trait::Notifier for Conversations {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        crate::worded::drawn(ctx, change)
    }
}

fn standing(ctx: &QueryCtx, message_id: &str) -> Result<(String, u64), Error> {
    MESSAGE_IDS
        .get(ctx, &message_id.to_owned())?
        .ok_or_else(|| not_found(format!("no message is named {message_id}")))
}

fn deletion(ctx: &QueryCtx, message_id: &str) -> Result<Op, Error> {
    let (root_key, seq) = standing(ctx, message_id)?;
    let resource = Resource::of_key(&root_key)
        .ok_or_else(|| not_found(format!("{root_key} names no resource")))?;
    Ok(Op::Delete { resource, seq })
}

pub(crate) fn needs(ctx: &QueryCtx, called: &Called) -> Result<Vec<Need>, Error> {
    if called.of != messaging_trait::NAME {
        return Ok(Vec::new());
    }
    match ::program::within::read::<messaging_trait::Op, _>(called)? {
        messaging_trait::Op::Delete { message_id } => {
            crate::gate::needs(ctx, &deletion(ctx, &message_id)?)
        }
        _ => Ok(Vec::new()),
    }
}

fn as_its_author(ctx: &ExecCtx, post: Post, author: Principal) -> Result<Op, Error> {
    let Post {
        at,
        message_id,
        said,
        ..
    } = post;
    if !at.timeline().is_empty() {
        return Err(invalid(
            "a program posts for someone at its resource itself, not at a part of it",
        ));
    }
    let mut stored = at.clone();
    Names::stored(ctx).address(&mut stored)?;
    let thread = match at.thread() {
        Some(root) => {
            Some(crate::state::message(ctx, &seq_key(&stored.root_key()), root)?.message_id)
        }
        None => None,
    };
    let post = Brought::Post {
        thread,
        message_id,
        said,
    };
    Ok(Op::Relay {
        resource: at.resource,
        author,
        write: carried(post),
    })
}

fn carried(brought: Brought) -> Carried {
    match brought {
        Brought::Post {
            thread,
            message_id,
            said: Said::Blocks(blocks),
        } => Carried::Post {
            thread,
            message_id,
            blocks,
        },
        Brought::Post {
            thread,
            message_id,
            said: Said::Notice { notice, text, .. },
        } => Carried::Notify {
            thread,
            message_id,
            notice,
            text,
        },
        Brought::Edit { message_id, blocks } => Carried::Edit {
            message_id,
            blocks,
            base_rev: None,
        },
        Brought::Delete { message_id } => Carried::Delete { message_id },
        Brought::React {
            message_id,
            emoji,
            on,
        } => Carried::React {
            message_id,
            emoji,
            on,
        },
    }
}

/// A write as the program of the resource it stands at is told it.
pub(crate) fn written(resource: Resource, written: Written) -> Option<written_trait::Written> {
    let did = match written.writing.read()? {
        Writing::Posted {
            thread,
            blocks,
            notice,
            mentions,
        } => Did::Posted {
            thread,
            blocks,
            notice,
            mentions,
        },
        Writing::Edited { blocks, .. } => Did::Edited { blocks },
        Writing::Deleted => Did::Deleted,
        Writing::Reacted { emoji, on } => Did::Reacted { emoji, on },
    };
    Some(written_trait::Written {
        resource,
        seq: written.seq,
        message_id: written.message_id,
        author: written.author,
        did: did.into(),
    })
}

fn place(
    ctx: &QueryCtx,
    reader: Option<AccountNumber>,
    resource_key: &str,
) -> Result<Option<Place>, Error> {
    let resource = Resource::of_key(resource_key);
    if let Some(resource) = &resource
        && ctx.sent_by_program(&resource.program)?
    {
        return Ok(None);
    }
    let reader = as_reader(ctx, reader)?;
    let label = match resource {
        Some(mut resource) => {
            Names::current(ctx).resource(&mut resource)?;
            let label = crate::opened::label(ctx, &resource)?;
            crate::opened::shown(ctx, &reader, &resource, label)?
        }
        None => None,
    };
    let access = crate::opened::told(ctx, resource_key)?;
    Ok(Some(Place {
        label,
        threads: crate::discussion::uses_threads(ctx, resource_key)?,
        closed: access.is_some_and(|access| access.posting == crate::Posting::Closed),
        sealed: crate::sealed::keeps_words_sealed(ctx, resource_key),
    }))
}

fn message(ctx: &QueryCtx, row: MsgRow, place: Option<Place>) -> Result<Message, Error> {
    let client = CLIENTS.get(ctx, &(seq_key(&row.root_key), row.seq))?;
    let mut at = Address::of_root_key(&row.root_key)
        .ok_or_else(|| not_found(format!("{} names no place", row.root_key)))?;
    if let Some(thread) = row.thread {
        let under = Address::in_thread(at.resource.clone(), Some(thread));
        at.anchor.extend(under.anchor);
    }
    Names::current(ctx).address(&mut at)?;
    Ok(Message {
        message_id: row.message_id,
        at,
        seq: row.seq,
        author: row.author,
        time: row.time,
        blocks: row.blocks,
        deleted: row.deleted,
        edited: row.edited,
        replies: row.reply_count,
        client,
        place,
    })
}

fn as_reader(ctx: &QueryCtx, reader: Option<AccountNumber>) -> Result<Reader, Error> {
    match reader {
        Some(account) => Reader::naming(ctx, Principal::Account(account)),
        None => Ok(Reader::of(ctx)),
    }
}

fn as_reader_at(
    ctx: &QueryCtx,
    reader: Option<AccountNumber>,
    resource: &Resource,
) -> Result<Reader, Error> {
    match reader {
        Some(account) if ctx.sent_by_program(&resource.program)? => {
            Reader::told(ctx, Principal::Account(account))
        }
        _ => as_reader(ctx, reader),
    }
}

fn read(ctx: &QueryCtx, reader: Option<AccountNumber>, query: Query) -> Result<Reply, Error> {
    read_as(ctx, &as_reader(ctx, reader)?, query)
}

fn read_as(ctx: &QueryCtx, reader: &Reader, mut query: Query) -> Result<Reply, Error> {
    crate::names::query_in(ctx, &mut query)?;
    crate::program::answer(ctx, reader, query)
}

/// Where the messages at an address are kept, for whoever may read them.
fn kept_at(ctx: &QueryCtx, reader: &Reader, mut at: Address) -> Result<String, Error> {
    at.check()?;
    Names::stored(ctx).address(&mut at)?;
    let root_key = at.root_key();
    reader.room(ctx, &root_key)?;
    Ok(root_key)
}

fn replies(
    ctx: &QueryCtx,
    reader: &Reader,
    at: Address,
    root: u64,
    page: &PageRequest,
) -> Result<Reply, Error> {
    let root_key = kept_at(ctx, reader, at)?;
    crate::queries::replies_between(ctx, reader, root_key, root, (0, None), page)
}

fn spoke(writers: impl Into<PageRows<Writer>>) -> PageRows<Open<Speaker>> {
    let PageRows { items, next } = writers.into();
    PageRows {
        items: (items.into_iter())
            .map(|Writer { who, first }| Speaker { who, first }.into())
            .collect(),
        next,
    }
}

impl Messaging for Conversations {
    fn post(ctx: &ExecCtx, post: Post) -> Result<(), Error> {
        if let Some(author) = post.author.clone() {
            return Conversations::execute(ctx, as_its_author(ctx, post, author)?);
        }
        Conversations::execute(ctx, own(post))
    }

    fn delete(ctx: &ExecCtx, message_id: String) -> Result<(), Error> {
        Conversations::execute(ctx, deletion(ctx, &message_id)?)
    }

    fn changed(ctx: &ExecCtx, mut resource: Resource, news: News) -> Result<(), Error> {
        let (account, following) = match news {
            News::Access => {
                Names::stored(ctx).resource(&mut resource)?;
                crate::opened::from_its_program(ctx, &resource)?;
                return crate::opened::access_told(ctx, resource);
            }
            News::Joined(account) => (account, true),
            News::Left(account) => (account, false),
        };
        crate::opened::from_its_program(ctx, &resource)?;
        Conversations::execute(
            ctx,
            Op::Follow {
                resource,
                account,
                following,
            },
        )
    }

    fn keeps_links(ctx: &ExecCtx, keeps: bool) -> Result<(), Error> {
        crate::linking::keeps(ctx, keeps)
    }

    fn listen(ctx: &ExecCtx, resource: Resource, listening: bool) -> Result<(), Error> {
        Conversations::execute(
            ctx,
            Op::Listen {
                resource,
                listening,
            },
        )
    }

    fn bring(
        ctx: &ExecCtx,
        resource: Resource,
        author: Principal,
        brought: Brought,
    ) -> Result<(), Error> {
        let write = carried(brought);
        let relay = Op::Relay {
            resource,
            author,
            write,
        };
        Conversations::execute(ctx, relay)
    }

    fn hear(
        ctx: &ExecCtx,
        accounts: Vec<AccountNumber>,
        resource: Resource,
        level: Level,
    ) -> Result<(), Error> {
        Conversations::execute(ctx, choice(accounts, resource, level))
    }

    fn message(
        ctx: &QueryCtx,
        message_id: String,
        reader: Option<AccountNumber>,
    ) -> Result<Option<Message>, Error> {
        match read(ctx, reader, Query::MessageById { message_id })? {
            Reply::Message(None) => Ok(None),
            Reply::Message(Some(row)) => {
                let place = place(ctx, reader, &seq_key(&row.root_key))?;
                message(ctx, row, place).map(Some)
            }
            other => Err(unexpected_reply(crate::PROGRAM, "MessageById", &other)),
        }
    }

    fn messages(
        ctx: &QueryCtx,
        at: Address,
        around: Option<u64>,
        reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageResponse<Message>, Error> {
        let viewer = Vec::new();
        let asking = as_reader_at(ctx, reader, &at.resource)?;
        let answered = match (around, at.thread()) {
            (Some(seq), _) => {
                let around = Query::MessagesAroundAt {
                    at,
                    seq,
                    viewer,
                    page,
                };
                read_as(ctx, &asking, around)?
            }
            (None, Some(root)) => replies(ctx, &asking, at, root, &page)?,
            (None, None) => read_as(ctx, &asking, Query::Roots { at, viewer, page })?,
        };
        let rows = match answered {
            Reply::Roots(rows) | Reply::Thread { replies: rows, .. } => rows,
            Reply::Messages(items) => PageResponse {
                height: ctx.env().height,
                items,
                next: None,
            },
            other => return Err(unexpected_reply(crate::PROGRAM, "Roots", &other)),
        };
        let Some(first) = rows.items.first() else {
            return Ok(PageResponse {
                height: rows.height,
                items: Vec::new(),
                next: rows.next,
            });
        };
        let place = place(ctx, reader, &seq_key(&first.root_key))?;
        rows.try_map(|row| message(ctx, row, place.clone()))
    }

    fn hearers(
        ctx: &QueryCtx,
        mut resource: Resource,
        which: Which,
    ) -> Result<Vec<(AccountNumber, Hears)>, Error> {
        resource.check()?;
        Names::stored(ctx).resource(&mut resource)?;
        let root_key = resource.key();
        let accounts = match which {
            Which::These(accounts) => accounts,
            Which::Listening => {
                let stated = crate::hearing::stated(ctx, &root_key)?;
                crate::hearing::listening(ctx, &root_key, u64::MAX, stated.as_ref())?
            }
            Which::Reached { message_id } => {
                let reached = crate::attributed::reached_accounts(ctx, &message_id)?;
                reached.into_iter().collect()
            }
        };
        crate::hearing::hears_each(ctx, &root_key, &accounts)
    }

    fn heads(
        ctx: &QueryCtx,
        of: Places,
        page: PageRequest,
    ) -> Result<PageResponse<Open<Head>>, Error> {
        match of {
            Places::These(places) => {
                let asked = page.listing(ctx, PageRequest::scope_of(&places))?;
                asked
                    .slice(&places)?
                    .try_map(|at| Ok(head(ctx, at)?.into()))
            }
            Places::PartsOf(resource) => {
                let sealed = Some(is_sealed(ctx, &resource)?);
                let parts = Query::Parts {
                    resource: resource.clone(),
                    page,
                };
                match read(ctx, None, parts)? {
                    Reply::Parts(parts) => Ok(parts.map(|part| {
                        Head {
                            at: Address::at(resource.clone(), part.anchor),
                            newest: Some(part.head),
                            said_at: None,
                            shown: Some(part.count),
                            sealed,
                        }
                        .into()
                    })),
                    other => Err(unasked("Parts", &other)),
                }
            }
            Places::HeardBy(account) => {
                match read(ctx, None, Query::Following { account, page })? {
                    Reply::Following(heard) => heard.try_map(|mut resource| {
                        Names::current(ctx).resource(&mut resource)?;
                        Ok(Head::at(Address::of(resource)).into())
                    }),
                    other => Err(unasked("Following", &other)),
                }
            }
            Places::Unread(places) => {
                let asked = page.listing(ctx, PageRequest::scope_of(&places))?;
                let asked = asked.slice(&places)?;
                let mut lit = unread(ctx, &asked.items)?.into_iter();
                Ok(asked.filter_map(|(at, _)| lit.next()?.then(|| Head::at(at).into())))
            }
            Places::Spoken(places) => {
                let asked = page.listing(ctx, PageRequest::scope_of(&places))?;
                let spoken = asked.slice(&places)?.try_map(|resource| {
                    let spoke = newest_of(ctx, &resource)?;
                    Ok(spoke.map(|(newest, said_at)| Head {
                        newest: Some(newest),
                        said_at: Some(said_at),
                        ..Head::at(Address::of(resource))
                    }))
                })?;
                Ok(spoken.filter_map(|head| head.map(Into::into)))
            }
        }
    }

    fn speakers(
        ctx: &QueryCtx,
        at: Address,
        page: PageRequest,
    ) -> Result<PageRows<Open<Speaker>>, Error> {
        if let Some(root) = at.thread() {
            let root_key = kept_at(ctx, &Reader::of(ctx), at)?;
            return crate::repliers::page(ctx, &root_key, root, &page).map(spoke);
        }
        match read(ctx, None, Query::Writers { at, page })? {
            Reply::Writers(writers) => Ok(spoke(writers)),
            other => Err(unasked("Writers", &other)),
        }
    }

    fn find(
        ctx: &QueryCtx,
        text: String,
        within: Within,
        page: PageRequest,
    ) -> Result<PageResponse<Message>, Error> {
        let within = match within {
            Within::Everywhere => crate::index::Within::Everywhere,
            Within::Kind { program, kind } => {
                let mut of_the_kind = Resource::new(&program, &kind, "");
                Names::stored(ctx).resource(&mut of_the_kind)?;
                crate::index::Within::Under(of_the_kind.key())
            }
        };
        let reader = Reader::of(ctx);
        let found = match tag_alone(&text) {
            Some(tag) => crate::queries::tagged(ctx, &reader, tag, within, &page)?,
            None => crate::queries::text_search(ctx, &reader, &text, within, &page)?,
        };
        found.try_map(|row| {
            let place = place(ctx, None, &seq_key(&row.root_key))?;
            message(ctx, row, place)
        })
    }

    fn attached(ctx: &QueryCtx, path: String, snapshot: [u8; 32]) -> Result<Option<BlobId>, Error> {
        match read(ctx, None, Query::Attached { path, snapshot })? {
            Reply::Attached(file) => Ok(file),
            other => Err(unasked("Attached", &other)),
        }
    }

    fn gist(ctx: &QueryCtx, at: Address, count: u64, writers: u64) -> Result<Gist, Error> {
        let reader = Reader::of(ctx);
        let root_key = kept_at(ctx, &reader, at)?;
        crate::gist::of(ctx, &reader, &root_key, (count, writers))
    }
}

/// What the agent of an encrypted conversation reads and says there, by whichever program runs it.
impl SealedAnswers for Conversations {
    fn answer_sealed(ctx: &ExecCtx, said: AnswerSealed) -> Result<(), Error> {
        let mut resource = said.resource.clone();
        resource.check()?;
        Names::stored(ctx).resource(&mut resource)?;
        crate::agent_words::answer(ctx, &ctx.sender()?, &resource.key(), said)
    }

    fn agent_words(
        ctx: &QueryCtx,
        resource: Resource,
        (after, limit): (u64, u32),
        reader: Option<AccountNumber>,
    ) -> Result<Option<AgentWords>, Error> {
        let mut stored = resource.clone();
        Names::stored(ctx).resource(&mut stored)?;
        let asking = as_reader_at(ctx, reader, &resource)?;
        let asked = Query::EncryptedWords {
            resource,
            after,
            limit,
        };
        let said = match read_as(ctx, &asking, asked)? {
            Reply::EncryptedWords(said) => said.and_then(|said| said.read()),
            other => return Err(unasked("EncryptedWords", &other)),
        };
        let Some(EncryptedWords { since, said }) = said else {
            return Ok(None);
        };
        let pair = crate::agent_words::pair_at(ctx, &stored.key())?;
        Ok(pair.map(|Pair { person, agent }| AgentWords {
            person,
            agent,
            since,
            said,
        }))
    }
}

/// The tag a search names, where it is nothing else.
fn tag_alone(text: &str) -> Option<&str> {
    let tag = text.trim().strip_prefix('#')?;
    let is_one = !tag.is_empty() && !tag.contains(char::is_whitespace);
    is_one.then_some(tag)
}

fn unasked(asked: &str, reply: &Reply) -> Error {
    unexpected_reply(crate::PROGRAM, asked, reply)
}

/// Whether each place holds more for the asker than they have read of it.
fn unread(ctx: &QueryCtx, places: &[(Address, ReadTo)]) -> Result<Vec<bool>, Error> {
    let position = |read: &ReadTo| ReadPosition {
        since: read.since,
        timeline: read.timeline,
        threads: read.threads.clone(),
    };
    let places = (places.iter()).map(|(at, read)| (at.clone(), position(read)));
    let told = Query::Unread {
        places: places.collect(),
    };
    match read(ctx, None, told)? {
        Reply::Unread(lit) => Ok(lit),
        other => Err(unasked("Unread", &other)),
    }
}

/// Whether a place takes only what its readers seal. Its own program says itself where that is so
/// from the start, and may be answering a query as it asks: it is told whether they sealed it.
fn is_sealed(ctx: &QueryCtx, resource: &Resource) -> Result<bool, Error> {
    let mut kept = resource.clone();
    Names::stored(ctx).resource(&mut kept)?;
    match ctx.sent_by_program(&resource.program)? {
        true => Ok(crate::sealed::is_sealed(ctx, &kept.key())),
        false => crate::sealed::takes_sealed_alone(ctx, &kept.key()),
    }
}

fn head(ctx: &QueryCtx, at: Address) -> Result<Head, Error> {
    let sealed = Some(is_sealed(ctx, &at.resource)?);
    if at.anchor.is_empty() {
        let (newest, said_at) = newest_of(ctx, &at.resource)?.unzip();
        return Ok(Head {
            at,
            newest,
            said_at,
            shown: None,
            sealed,
        });
    }
    let part = part_of(ctx, &at)?;
    Ok(Head {
        at,
        newest: part.as_ref().map(|part| part.head),
        said_at: None,
        shown: Some(part.map_or(0, |part| part.count)),
        sealed,
    })
}

/// The newest message of a resource and when it was said.
fn newest_of(ctx: &QueryCtx, resource: &Resource) -> Result<Option<(u64, u64)>, Error> {
    resource.check()?;
    let mut kept = resource.clone();
    Names::stored(ctx).resource(&mut kept)?;
    let root_key = kept.key();
    let Some(newest) = crate::carried::head(ctx, &root_key)? else {
        return Ok(None);
    };
    let said = crate::state::stored(ctx, &(root_key, newest))?;
    Ok(Some((newest, said.map_or(0, |said| said.time))))
}

fn part_of(ctx: &QueryCtx, at: &Address) -> Result<Option<PartHead>, Error> {
    let part = Query::PartHeads {
        resource: at.resource.clone(),
        parts: vec![at.anchor.clone()],
        page: PageRequest::first(1),
    };
    match read(ctx, None, part)? {
        Reply::Parts(parts) => Ok(parts.items.into_iter().next()),
        other => Err(unasked("PartHeads", &other)),
    }
}

impl Resources for Conversations {
    fn access(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
    ) -> Result<Option<resource_trait::Access>, Error> {
        let env = ctx.env();
        let program = env.program.as_str();
        let label = crate::opened::label(ctx, &Resource::new(program, kind, id))?;
        let is_not_talked_about = resource_trait::Access {
            posting: crate::Posting::Closed,
            ..resource_trait::Access::OPEN
        };
        Ok(label.map(|_| is_not_talked_about))
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let env = ctx.env();
        let program = env.program.as_str();
        let reader = Reader::of(ctx);
        match what {
            What::Object { kind, id, .. } => {
                let resource = Resource::new(program, &kind, &id);
                let label = crate::opened::label(ctx, &resource)?;
                let label = crate::opened::shown(ctx, &reader, &resource, label)?;
                Ok(label.map(|label| Described {
                    at: Address::of(resource),
                    seq: None,
                    label: Some(label),
                }))
            }
            What::Link { tail } => {
                let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
                let named = crate::link::of(&tail).or_else(|| {
                    [crate::link::CHAT_AT, crate::link::CHAT_EMBEDDED]
                        .into_iter()
                        .find_map(|form| crate::link::of_chat(form, &tail))
                        .map(|(at, seq)| (at, Some(seq)))
                });
                let Some((mut at, seq)) = crate::opened::placed(ctx, named)? else {
                    return Ok(None);
                };
                Names::current(ctx).address(&mut at)?;
                Ok(Some(Described {
                    at,
                    seq,
                    label: None,
                }))
            }
            What::Item { key } => {
                if let Ok(name) = EMOJIS.key_of(&key) {
                    let title = format!(":{name}:");
                    return Ok(Some(Described {
                        at: Address::of(Resource::new(program, EMOJI, &name)),
                        seq: None,
                        label: Some(Label {
                            title,
                            path: Vec::new(),
                        }),
                    }));
                }
                let Ok(message_id) = MESSAGE_IDS.key_of(&key) else {
                    return Ok(None);
                };
                let said = <Self as Messaging>::message(ctx, message_id, None)?;
                Ok(said.map(|said| Described {
                    at: said.at,
                    seq: Some(said.seq),
                    label: None,
                }))
            }
        }
    }
}
