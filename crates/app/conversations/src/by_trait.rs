//! What the other programs of the network ask conversations by a trait: `messaging`, each act of it
//! run as the op of this program's own that does the same and what stands read as it answers it;
//! `resource`, of its messages; `notifier`, the words of the notices it reports; and `ahead`, which ops
//! are its author's own words.
use ::program::implements::Called;
use ::program::{
    AccountNumber, Error, ExecCtx, Need, Principal, Program, QueryCtx, invalid, not_found,
    unexpected_reply,
};
use ahead_trait::Ahead;
use messaging_trait::{
    Head, Hears, Message, Messaging, News, Place, Places, Post, ReadTo, Reported, Said, Sealed,
    Speaker, Which,
};
use notifier_trait::{Change, Drawn};
use resource_trait::{Described, Resources, What};

use crate::names::Names;
use crate::reader::Reader;
use crate::state::{CLIENTS, MESSAGE_IDS, seq_key};
use crate::{
    Address, BlobId, Carried, Conversations, MsgRow, Op, PageRequest, PageResponse, PageRows,
    PartHead, Query, ReadPosition, Reply, Resource, Writer,
};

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

impl Ahead for Conversations {
    fn in_person(_: AccountNumber, op: &Op) -> bool {
        crate::in_person::writes_words(op)
    }
}

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use messaging_trait::Op as Asked;
    let op = match Called::opened::<Asked, Asked>(op)? {
        Asked::Post(post) => own(post),
        Asked::Listen {
            resource,
            listening,
        } => Op::Listen {
            resource,
            listening,
        },
        Asked::Report {
            resource,
            seq,
            note,
        } => Op::Report {
            resource,
            seq,
            note,
        },
        asked => return Some(describe::of(&asked)),
    };
    Some(crate::describe(&op))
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
    let write = match said {
        Said::Blocks(blocks) => Carried::Post {
            thread,
            message_id,
            blocks,
        },
        Said::Notice { notice, text, .. } => Carried::Notify {
            thread,
            message_id,
            notice,
            text,
        },
    };
    Ok(Op::Relay {
        resource: at.resource,
        author,
        write,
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
        sealed: crate::sealed::is_sealed(ctx, resource_key),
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

fn read(ctx: &QueryCtx, reader: Option<AccountNumber>, query: Query) -> Result<Reply, Error> {
    let reader = as_reader(ctx, reader)?;
    let mut query = query;
    crate::names::query_in(ctx, &mut query)?;
    crate::program::answer(ctx, &reader, query)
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
    reader: Option<AccountNumber>,
    at: Address,
    root: u64,
    page: &PageRequest,
) -> Result<Reply, Error> {
    let reader = as_reader(ctx, reader)?;
    let root_key = kept_at(ctx, &reader, at)?;
    crate::queries::replies_between(ctx, &reader, root_key, root, (0, None), page)
}

fn spoke(writers: impl Into<PageRows<Writer>>) -> PageRows<Speaker> {
    let PageRows { items, next } = writers.into();
    PageRows {
        items: (items.into_iter())
            .map(|Writer { who, first }| Speaker { who, first })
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

    fn report(
        ctx: &ExecCtx,
        resource: Resource,
        seq: Option<u64>,
        note: Option<String>,
    ) -> Result<(), Error> {
        let report = Op::Report {
            resource,
            seq,
            note,
        };
        Conversations::execute(ctx, report)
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
        let answered = match (around, at.thread()) {
            (Some(seq), _) => {
                let around = Query::MessagesAroundAt {
                    at,
                    seq,
                    viewer,
                    page,
                };
                read(ctx, reader, around)?
            }
            (None, Some(root)) => replies(ctx, reader, at, root, &page)?,
            (None, None) => read(ctx, reader, Query::Roots { at, viewer, page })?,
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

    fn posted_in(ctx: &QueryCtx, message_ids: Vec<String>) -> Result<Vec<Option<u64>>, Error> {
        let block_of = |message_id| match read(ctx, None, Query::MessageById { message_id })? {
            Reply::Message(row) => Ok(row.map(|row| row.height)),
            other => Err(unasked("MessageById", &other)),
        };
        message_ids.into_iter().map(block_of).collect()
    }

    fn heads(ctx: &QueryCtx, of: Places, page: PageRequest) -> Result<PageResponse<Head>, Error> {
        match of {
            Places::These(places) => {
                let scope = PageRequest::scope_of(&places);
                let asked = page.listing(ctx, scope)?.slice(&places)?;
                let heads = asked.try_map(|at| head(ctx, at))?;
                Ok(PageResponse {
                    height: heads.height,
                    items: heads.items.into_iter().flatten().collect(),
                    next: heads.next,
                })
            }
            Places::PartsOf(resource) => {
                let parts = Query::Parts {
                    resource: resource.clone(),
                    page,
                };
                match read(ctx, None, parts)? {
                    Reply::Parts(parts) => Ok(parts.map(|part| of_part(resource.clone(), part))),
                    other => Err(unasked("Parts", &other)),
                }
            }
        }
    }

    fn unread(ctx: &QueryCtx, places: Vec<(Address, ReadTo)>) -> Result<Vec<bool>, Error> {
        let position = |ReadTo {
                            since,
                            timeline,
                            threads,
                        }| ReadPosition {
            since,
            timeline,
            threads,
        };
        let places = (places.into_iter())
            .map(|(at, read)| (at, position(read)))
            .collect();
        match read(ctx, None, Query::Unread { places })? {
            Reply::Unread(unread) => Ok(unread),
            other => Err(unasked("Unread", &other)),
        }
    }

    fn heard(
        ctx: &QueryCtx,
        account: AccountNumber,
        page: PageRequest,
    ) -> Result<PageResponse<Resource>, Error> {
        match read(ctx, None, Query::Following { account, page })? {
            Reply::Following(heard) => heard.try_map(|mut resource| {
                Names::current(ctx).resource(&mut resource)?;
                Ok(resource)
            }),
            other => Err(unasked("Following", &other)),
        }
    }

    fn find(
        ctx: &QueryCtx,
        text: String,
        (program, kind): (String, String),
        page: PageRequest,
    ) -> Result<PageResponse<Message>, Error> {
        let among = Query::TextSearchAmong {
            text,
            program,
            kind,
            page,
        };
        match read(ctx, None, among)? {
            Reply::TextHits(found) => found.try_map(|row| {
                let place = place(ctx, None, &seq_key(&row.root_key))?;
                message(ctx, row, place)
            }),
            other => Err(unasked("TextSearchAmong", &other)),
        }
    }

    fn attached(ctx: &QueryCtx, path: String, snapshot: [u8; 32]) -> Result<Option<BlobId>, Error> {
        match read(ctx, None, Query::Attached { path, snapshot })? {
            Reply::Attached(file) => Ok(file),
            other => Err(unasked("Attached", &other)),
        }
    }

    fn speakers(
        ctx: &QueryCtx,
        at: Address,
        page: PageRequest,
    ) -> Result<PageRows<Speaker>, Error> {
        match read(ctx, None, Query::Writers { at, page })? {
            Reply::Writers(writers) => Ok(spoke(writers)),
            other => Err(unasked("Writers", &other)),
        }
    }

    fn begun(
        ctx: &QueryCtx,
        at: Address,
        before: Option<u64>,
        limit: u64,
    ) -> Result<Vec<u64>, Error> {
        let started = Query::Started {
            at,
            after: 0,
            before,
            limit,
        };
        match read(ctx, None, started)? {
            Reply::Started(begun) => Ok(begun),
            other => Err(unasked("Started", &other)),
        }
    }

    fn reported(ctx: &QueryCtx) -> Result<Reported, Error> {
        match read(ctx, None, Query::NewReports)? {
            Reply::NewReports(waiting) => Ok(Reported {
                waiting,
                path: vec![crate::link::REPORTS.to_owned()],
            }),
            other => Err(unasked("NewReports", &other)),
        }
    }

    fn told_above(ctx: &QueryCtx, at: Address, seq: u64) -> Result<Option<u64>, Error> {
        let around = Self::messages(ctx, at, Some(seq), None, PageRequest::first(1))?;
        let said = around.items.into_iter().find(|said| said.seq == seq);
        let Some(said) = said else { return Ok(None) };
        let mut above = said.at.threaded(None);
        if above.anchor.pop().is_none() {
            return Ok(None);
        }
        let told_as = crate::parent::activity_id(ctx.env().program.as_str(), &said.message_id);
        let told = Self::message(ctx, told_as, None)?;
        let is_there = |told: &Message| (told.at == above) & !told.deleted;
        Ok(told.filter(is_there).map(|told| told.seq))
    }

    fn sealed(
        ctx: &QueryCtx,
        resource: Resource,
        seq: Option<u64>,
    ) -> Result<Option<Sealed>, Error> {
        let of = Query::Group {
            resource: resource.clone(),
        };
        let group = match read(ctx, None, of)? {
            Reply::Group(Some(group)) => group,
            Reply::Group(None) => return Ok(None),
            other => return Err(unasked("Group", &other)),
        };
        let mut keys: Vec<_> = (group.leaves.into_iter().flatten())
            .map(|leaf| (leaf.account, leaf.mls_signature_key.to_vec()))
            .collect();
        keys.sort();
        let Some(seq) = seq else {
            let message = None;
            return Ok(Some(Sealed { keys, message }));
        };
        let posted = Query::MlsSealed {
            resource,
            after: seq.saturating_sub(1),
            limit: 1,
        };
        let posted = match read(ctx, None, posted)? {
            Reply::MlsSealed(posted) => posted,
            other => return Err(unasked("MlsSealed", &other)),
        };
        let message = (posted.into_iter()).find(|row| row.seq == seq);
        let message = message.map(|row| row.message);
        Ok(Some(Sealed { keys, message }))
    }

    fn repliers(
        ctx: &QueryCtx,
        (at, root): (Address, u64),
        page: PageRequest,
    ) -> Result<PageRows<Speaker>, Error> {
        let root_key = kept_at(ctx, &Reader::of(ctx), at)?;
        crate::repliers::page(ctx, &root_key, root, &page).map(spoke)
    }
}

fn unasked(asked: &str, reply: &Reply) -> Error {
    unexpected_reply(crate::PROGRAM, asked, reply)
}

fn of_part(resource: Resource, part: PartHead) -> Head {
    Head {
        at: Address::at(resource, part.anchor),
        newest: part.head,
        shown: Some(part.count),
    }
}

fn head(ctx: &QueryCtx, at: Address) -> Result<Option<Head>, Error> {
    if at.anchor.is_empty() {
        let resources = vec![at.resource.clone()];
        return match read(ctx, None, Query::Newest { resources })? {
            Reply::Newest(newest) => Ok((newest.into_iter().next()).map(|(_, newest, _)| Head {
                at,
                newest,
                shown: None,
            })),
            other => Err(unasked("Newest", &other)),
        };
    }
    let part = Query::PartHeads {
        resource: at.resource.clone(),
        parts: vec![at.anchor],
        page: PageRequest::first(1),
    };
    match read(ctx, None, part)? {
        Reply::Parts(parts) => {
            let part = parts.items.into_iter().next();
            Ok(part.map(|part| of_part(at.resource, part)))
        }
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
        }
    }
}
