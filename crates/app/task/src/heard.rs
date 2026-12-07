//! What task hears: forge's change events and every post conversations tells, each written as a
//! step to the open tasks linking what it is about. The program a link names says which resource it
//! names, once, as the link is kept or its task reopens; only an open task's links are kept.
use ::program::unexpected_reply;
use ::program::{Error, ExecCtx, Principal, QueryCtx, code, unauthorized};
use conversations::Posted;
use forge::{CheckState, Verdict, Watched};

use crate::discussed::{TASK, cover};
use crate::rules::step;
use crate::state::{CHANGES_LINKED, HEARD, LINKS, PLACES_LINKED, TASKS, THREADS_LINKED};
use crate::{AccountNumber, Happened, Op, PageRequest, Stamp, TaskId, What};

enum Named {
    Change {
        repo: String,
        n: u64,
    },
    Place {
        resource: conversations::Resource,
    },
    Thread {
        resource: conversations::Resource,
        seq: u64,
    },
}

fn named(ctx: &QueryCtx, address: &str) -> Result<Option<Named>, Error> {
    let Ok(link) = ducklink::Link::parse(address) else {
        return Ok(None);
    };
    if link.program != forge::PROGRAM {
        return placed(ctx, address);
    }
    let here = conversations::this_chain(ctx);
    if here.as_ref() != Some(&link.chain) {
        return Ok(None);
    }
    let change = forge::change_link(&link.tail);
    Ok(change.map(|(repo, n)| Named::Change { repo, n }))
}

fn placed(ctx: &QueryCtx, address: &str) -> Result<Option<Named>, Error> {
    let program = conversations::PROGRAM;
    let asked = conversations::Query::Linked {
        link: address.to_owned(),
    };
    let named = match ctx.query::<_, conversations::Reply>(program, &asked)? {
        conversations::Reply::Linked(named) => named,
        other => return Err(unexpected_reply(program, "Linked", &other)),
    };
    Ok(named.map(|(resource, seq)| match seq {
        Some(seq) => Named::Thread { resource, seq },
        None => Named::Place { resource },
    }))
}

fn source_head(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Option<String>, Error> {
    let asked = forge::Query::Change {
        repo: repo.to_owned(),
        n,
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    };
    match ctx.query::<_, forge::Reply>(forge::PROGRAM, &asked) {
        Ok(forge::Reply::Change { source_head, .. }) => Ok(source_head),
        Ok(other) => Err(unexpected_reply(forge::PROGRAM, "Change", &other)),
        Err(missing) if missing.code == code::NOT_FOUND => Ok(None),
        Err(failed) => Err(failed),
    }
}

pub(crate) fn hear_link(ctx: &ExecCtx, id: TaskId, address: &str) -> Result<(), Error> {
    let kept = address.to_owned();
    match named(ctx, address)? {
        Some(Named::Change { repo, n }) => CHANGES_LINKED.put(ctx, &(repo, n, id), &kept),
        Some(Named::Place { resource }) => {
            PLACES_LINKED.put(ctx, &(resource.key(), id), &kept);
            cover(ctx, id, &resource, None, true);
        }
        Some(Named::Thread { resource, seq }) => {
            THREADS_LINKED.put(ctx, &(resource.key(), seq, id), &kept);
            cover(ctx, id, &resource, Some(seq), true);
        }
        None => {}
    }
    Ok(())
}

pub(crate) fn unhear_link(ctx: &ExecCtx, id: TaskId, address: &str) -> Result<(), Error> {
    match named(ctx, address)? {
        Some(Named::Change { repo, n }) => CHANGES_LINKED.remove(ctx, &(repo, n, id)),
        Some(Named::Place { resource }) => {
            PLACES_LINKED.remove(ctx, &(resource.key(), id));
            cover(ctx, id, &resource, None, false);
        }
        Some(Named::Thread { resource, seq }) => {
            THREADS_LINKED.remove(ctx, &(resource.key(), seq, id));
            cover(ctx, id, &resource, Some(seq), false);
        }
        None => {}
    }
    Ok(())
}

pub(crate) fn hear_links(ctx: &ExecCtx, id: TaskId, hearing: bool) -> Result<(), Error> {
    for (_, address) in LINKS.scan(ctx, LINKS.prefix_of(&id))? {
        match hearing {
            true => hear_link(ctx, id, &address)?,
            false => unhear_link(ctx, id, &address)?,
        }
    }
    Ok(())
}

fn tag(op: &Op) -> Vec<u8> {
    vec![abi::encode(op)[0]]
}

pub(crate) fn subscribe(ctx: &ExecCtx) {
    let forged = Op::Forged(Watched::Closed {
        repo: String::new(),
        n: 0,
        by: Principal::Root,
    });
    let watch_forge = forge::Op::Watch {
        deliver: tag(&forged),
    };
    ctx.emit(forge::PROGRAM, &watch_forge, ::program::Reply::None);
    let posted = Op::Posted(Posted {
        resource: conversations::Resource::new("", "", ""),
        seq: 0,
        message_id: String::new(),
        author: Principal::Root,
        thread: None,
        mentions: Vec::new(),
        notice: false,
    });
    let watch_posts = conversations::Op::WatchPosts {
        deliver: tag(&posted),
    };
    ctx.emit(conversations::PROGRAM, &watch_posts, ::program::Reply::None);
}

fn account_of(ctx: &ExecCtx, by: Option<&Principal>) -> Result<AccountNumber, Error> {
    match by {
        Some(Principal::Account(account)) => Ok(*account),
        Some(Principal::Root) | None => ctx.sender_account(),
    }
}

fn stamped(ctx: &ExecCtx, by: Option<&Principal>) -> Result<Stamp, Error> {
    let env = ctx.env();
    Ok(Stamp {
        by: account_of(ctx, by)?,
        height: env.height,
        time: env.time,
    })
}

fn from(ctx: &ExecCtx, program: &str) -> Result<(), Error> {
    let sent_by_it = ctx.sent_by_program(program)?;
    if !sent_by_it {
        return Err(unauthorized(format!("only {program} tells task this")));
    }
    Ok(())
}

fn message_link(ctx: &QueryCtx, resource: &conversations::Resource, seq: u64) -> Option<String> {
    let chain = conversations::this_chain(ctx)?;
    let at = conversations::Address::of(resource.clone());
    let tail = conversations::link::path(&at, Some(seq));
    let link = ducklink::Link::new(chain, conversations::PROGRAM, tail).ok()?;
    Some(link.to_string())
}

struct Heard<'a> {
    happened: Happened,
    at: Stamp,
    told: &'a [AccountNumber],
    about: Option<String>,
}

fn happened_on(
    ctx: &ExecCtx,
    id: TaskId,
    link: Option<String>,
    heard: &Heard,
) -> Result<(), Error> {
    let Some(mut task) = TASKS.get(ctx, &id)? else {
        return Ok(());
    };
    let what = What::Happened {
        link,
        happened: heard.happened.clone(),
    };
    step(ctx, &mut task, heard.at, what.clone());
    TASKS.put(ctx, &task.id, &task);
    let about = heard.about.clone();
    crate::discussed::wake(ctx, &task, heard.at, heard.told, &what, about)
}

fn happened(ctx: &ExecCtx, linking: Vec<(TaskId, String)>, heard: &Heard) -> Result<(), Error> {
    for (id, address) in linking {
        happened_on(ctx, id, Some(address), heard)?;
    }
    Ok(())
}

fn on_change(ctx: &ExecCtx, repo: String, n: u64, what: Happened, at: Stamp) -> Result<(), Error> {
    let rows = CHANGES_LINKED.scan(ctx, CHANGES_LINKED.prefix_of(&(repo, n)))?;
    let linking = rows.into_iter().map(|((_, _, id), address)| (id, address));
    let heard = Heard {
        happened: what,
        at,
        told: &[],
        about: None,
    };
    happened(ctx, linking.collect(), &heard)
}

fn verdict_word(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Approve => "approve",
        Verdict::Comment => "comment",
        Verdict::RequestChanges => "request changes",
    }
}

fn checked_at_head(
    ctx: &ExecCtx,
    repo: &str,
    commit: &str,
) -> Result<Vec<(TaskId, String)>, Error> {
    let rows = CHANGES_LINKED.scan(ctx, CHANGES_LINKED.prefix_of(&repo.to_owned()))?;
    let mut asked: Option<(u64, bool)> = None;
    let mut linking = Vec::new();
    for ((_, n, id), address) in rows {
        let at_head = match asked {
            Some((asked_n, at_head)) if asked_n == n => at_head,
            _ => source_head(ctx, repo, n)?.as_deref() == Some(commit),
        };
        asked = Some((n, at_head));
        if at_head {
            linking.push((id, address));
        }
    }
    Ok(linking)
}

pub(crate) fn forged(ctx: &ExecCtx, event: Watched) -> Result<(), Error> {
    from(ctx, forge::PROGRAM)?;
    match event {
        Watched::Opened {
            repo, n, head, by, ..
        } => {
            let at = stamped(ctx, Some(&by))?;
            on_change(ctx, repo, n, Happened::Opened { head }, at)
        }
        Watched::Head { repo, n, head, by } => {
            let at = stamped(ctx, by.as_ref())?;
            on_change(ctx, repo, n, Happened::Pushed { head }, at)
        }
        Watched::Reviewed {
            repo,
            n,
            verdict,
            by,
            ..
        } => {
            let verdict = verdict_word(&verdict).to_owned();
            let at = stamped(ctx, Some(&by))?;
            on_change(ctx, repo, n, Happened::Reviewed { verdict }, at)
        }
        Watched::Merged { repo, n, oid, by } => {
            let at = stamped(ctx, Some(&by))?;
            on_change(ctx, repo, n, Happened::Merged { commit: oid }, at)
        }
        Watched::Closed { repo, n, by } => {
            let at = stamped(ctx, Some(&by))?;
            on_change(ctx, repo, n, Happened::Closed, at)
        }
        Watched::Status {
            repo,
            commit,
            status,
        } => {
            if status.state == CheckState::Pending {
                return Ok(());
            }
            let linking = checked_at_head(ctx, &repo, &commit)?;
            let checked = Happened::Checked {
                commit,
                context: status.context,
                state: status.state.word().to_owned(),
            };
            let heard = Heard {
                happened: checked,
                at: stamped(ctx, Some(&status.reporter))?,
                told: &[],
                about: None,
            };
            happened(ctx, linking, &heard)
        }
        Watched::Moved { .. }
        | Watched::Dispatched { .. }
        | Watched::Edited { .. }
        | Watched::Staged { .. }
        | Watched::Left { .. } => Ok(()),
    }
}

pub(crate) fn posted(ctx: &ExecCtx, posted: Posted) -> Result<(), Error> {
    from(ctx, conversations::PROGRAM)?;
    let Posted {
        resource,
        seq,
        author,
        thread,
        mentions,
        notice,
        ..
    } = posted;
    if notice {
        return Ok(());
    }
    let heard = Heard {
        happened: Happened::Said { seq, thread },
        at: stamped(ctx, Some(&author))?,
        told: &mentions,
        about: message_link(ctx, &resource, seq),
    };
    let is_this_program = resource.program == ctx.env().program;
    let is_a_task_room = resource.kind == TASK;
    let own_room = is_this_program && is_a_task_room;
    if own_room {
        let Ok(id) = resource.id.parse::<TaskId>() else {
            return Ok(());
        };
        return happened_on(ctx, id, None, &heard);
    }
    let key = resource.key();
    let places = PLACES_LINKED.scan(ctx, PLACES_LINKED.prefix_of(&key))?;
    let mut linking: Vec<(TaskId, String)> = places
        .into_iter()
        .map(|((_, id), address)| (id, address))
        .collect();
    if let Some(first) = thread {
        let threads = THREADS_LINKED.scan(ctx, THREADS_LINKED.prefix_of(&(key, first)))?;
        linking.extend(
            threads
                .into_iter()
                .map(|((_, _, id), address)| (id, address)),
        );
    }
    happened(ctx, linking, &heard)
}

pub(crate) fn hear(ctx: &ExecCtx, limit: u32) -> Result<bool, Error> {
    let after = HEARD.get(ctx)?.flatten();
    if after.is_none() {
        crate::discussed::register_hearing(ctx);
        subscribe(ctx);
    }
    let page = PageRequest {
        after,
        limit: Some(u64::from(limit)),
    };
    let listed = LINKS.range(ctx, &page)?;
    for (id, address) in listed.items {
        let open = TASKS
            .get(ctx, &id)?
            .is_some_and(|task| !task.status.is_finished());
        if open {
            hear_link(ctx, id, &address)?;
        }
    }
    let ended = listed.next.is_none();
    HEARD.put(ctx, &listed.next);
    ctx.set_return_data(abi::encode(&ended));
    Ok(ended)
}
