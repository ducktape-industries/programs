//! What the other programs of the network ask conversations by a trait: `messaging`, each act of it
//! run as the op of this program's own that does the same and what stands read as it answers it;
//! `resource`, of its messages; and `notifier`, the words of the notices it reports.
use ::program::implements::Called;
use ::program::{
    AccountNumber, Error, ExecCtx, Need, Principal, Program, QueryCtx, invalid, not_found,
    unexpected_reply,
};
use messaging_trait::{Hears, Message, Messaging, News, Place, Post, Said, Which};
use notifier_trait::{Change, Drawn};
use resource_trait::{Described, Resources, What};

use crate::names::Names;
use crate::reader::Reader;
use crate::state::{CLIENTS, MESSAGE_IDS, seq_key};
use crate::{
    Address, Carried, Conversations, MsgRow, Op, PageRequest, PageResponse, Query, Reply, Resource,
};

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

fn replies(
    ctx: &QueryCtx,
    reader: Option<AccountNumber>,
    mut at: Address,
    root: u64,
    page: &PageRequest,
) -> Result<Reply, Error> {
    at.check()?;
    Names::stored(ctx).address(&mut at)?;
    let reader = as_reader(ctx, reader)?;
    let root_key = at.root_key();
    reader.room(ctx, &root_key)?;
    crate::queries::replies_between(ctx, &reader, root_key, root, (0, None), page)
}

impl Messaging for Conversations {
    fn post(ctx: &ExecCtx, post: Post) -> Result<(), Error> {
        if let Some(author) = post.author.clone() {
            return Conversations::execute(ctx, as_its_author(ctx, post, author)?);
        }
        let Post {
            at,
            message_id,
            said,
            ..
        } = post;
        let op = match said {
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
        };
        Conversations::execute(ctx, op)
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
