//! Each change's own room: opened as forge tells the change opened, its notices posted there, its
//! people seated, named after the change and archived once the change ends.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{AccountNumber, Error, ExecCtx, MessageId, Outcome, Principal, QueryCtx};
use ::program::{Reply as Wanted, unexpected_reply};
use chat::{Op as Chat, PostPolicy};
use conversations::Notice;
use conversations::message::Status;
use forge::{Change, ReviewDraft, Side, Verdict, Watched};

use crate::state::{ARCHIVING, CHANGE_OF_ROOM, OWN_ROOMS, next_notice};

enum Event {
    Opened,
    Closed,
    Merged,
    Reviewed {
        id: u64,
        verdict: Verdict,
        text: Option<String>,
    },
    ArchiveRefused(String),
    NewHead {
        head: String,
    },
    Requested {
        reviewers: Vec<Principal>,
    },
    Left {
        reason: String,
    },
}

impl Event {
    fn word(&self) -> String {
        match self {
            Event::Opened => "opened".into(),
            Event::Closed => "closed".into(),
            Event::Merged => "merged".into(),
            Event::Reviewed { id, .. } => format!("review {id}"),
            Event::ArchiveRefused(_) => "archive refused".into(),
            Event::NewHead { .. } => "head".into(),
            Event::Requested { .. } => "requested".into(),
            Event::Left { .. } => "left the merge line".into(),
        }
    }

    fn text(&self) -> Option<String> {
        match self {
            Event::Reviewed { text, .. } => text.clone(),
            Event::Opened
            | Event::Closed
            | Event::Merged
            | Event::ArchiveRefused(_)
            | Event::NewHead { .. }
            | Event::Left { .. }
            | Event::Requested { .. } => None,
        }
    }

    fn status(&self) -> Status {
        match self {
            Event::Opened => Status::Running,
            Event::Merged => Status::Passed,
            Event::Closed => Status::Note,
            Event::Reviewed { verdict, .. } => match verdict {
                Verdict::Approve => Status::Passed,
                Verdict::RequestChanges => Status::Failed,
                Verdict::Comment => Status::Note,
            },
            Event::ArchiveRefused(_) | Event::Left { .. } => Status::Failed,
            Event::NewHead { .. } | Event::Requested { .. } => Status::Running,
        }
    }

    fn detail(&self, change: &Change) -> String {
        match self {
            Event::Opened if change.reviewers.is_empty() => "opened".into(),
            Event::Opened => "opened, review requested".into(),
            Event::Closed => "closed".into(),
            Event::Merged => format!("merged into {}", crate::rules::branch(&change.into)),
            Event::Reviewed { id, verdict, .. } => {
                let said = match verdict {
                    Verdict::Approve => "approved",
                    Verdict::RequestChanges => "changes requested",
                    Verdict::Comment => "commented",
                };
                format!("review {id}: {said}")
            }
            Event::ArchiveRefused(why) => format!("archive refused: {why}"),
            Event::NewHead { head } => format!("new head {head}"),
            Event::Requested { .. } => "review requested".into(),
            Event::Left { reason } => format!(
                "left the merge line into {}: {reason}",
                crate::rules::branch(&change.into)
            ),
        }
    }

    fn concerns(
        &self,
        ctx: &QueryCtx,
        repo: &str,
        change: &Change,
    ) -> Result<Vec<Principal>, Error> {
        Ok(match self {
            Event::Opened if change.reviewers.is_empty() => vec![repo_owner(ctx, repo)?],
            Event::Opened => change.reviewers.clone(),
            Event::Closed | Event::Merged | Event::Reviewed { .. } => {
                std::iter::once(&change.author)
                    .chain(&change.reviewers)
                    .cloned()
                    .collect()
            }
            Event::ArchiveRefused(_) => change
                .closed_by
                .iter()
                .chain(&change.merged_by)
                .cloned()
                .collect(),
            Event::NewHead { .. } => change.reviewers.clone(),
            Event::Left { .. } => vec![change.author.clone()],
            Event::Requested { reviewers } => reviewers.clone(),
        })
    }
}

pub(crate) fn watched(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    match event {
        Watched::Opened { repo, n, by, .. } => opened(ctx, repo, *n, by),
        Watched::Edited { repo, n, asked, by } => edited(ctx, repo, *n, asked, by.as_ref()),
        Watched::Reviewed {
            repo,
            n,
            id,
            verdict,
            by,
        } => reviewed(ctx, repo, *n, *id, *verdict, by),
        Watched::Closed { repo, n, by } => ended(ctx, repo, *n, Event::Closed, by),
        Watched::Merged { repo, n, by, .. } => ended(ctx, repo, *n, Event::Merged, by),
        Watched::Head { repo, n, head, by } => {
            let event = Event::NewHead { head: head.clone() };
            let change = crate::rules::change(ctx, repo, *n)?;
            post_if_it_concerns_anyone(ctx, repo, &change, event, by.as_ref())
        }
        Watched::Left {
            repo, n, reason, ..
        } => {
            let change = crate::rules::change(ctx, repo, *n)?;
            let event = Event::Left {
                reason: reason.clone(),
            };
            post(ctx, repo, &change, event, None)
        }
        Watched::Moved { .. }
        | Watched::Dispatched { .. }
        | Watched::Status { .. }
        | Watched::Staged { .. } => Ok(()),
    }
}

pub(crate) fn room(ctx: &QueryCtx, repo: &str, n: u64) -> Result<String, Error> {
    Ok(match OWN_ROOMS.get(ctx, &(repo.to_owned(), n))? {
        Some(room) => room,
        None => chat::namespace::id(forge::PROGRAM, &format!("{repo}:{n}")),
    })
}

pub(crate) fn change_of_room(ctx: &QueryCtx, room: &str) -> Result<Option<(String, u64)>, Error> {
    if let Some(change) = CHANGE_OF_ROOM.get(ctx, &room.to_owned())? {
        return Ok(Some(change));
    }
    Ok(opened_by_forge(room).map(|(repo, n)| (repo.to_owned(), n)))
}

fn opened_by_forge(room: &str) -> Option<(&str, u64)> {
    let (program, name) = room.split_once(':')?;
    if program != ::program::slug(forge::PROGRAM) {
        return None;
    }
    let (repo, n) = name.rsplit_once(':')?;
    let digits = n.bytes().all(|byte| byte.is_ascii_digit());
    let named = !repo.is_empty() && digits;
    if !named {
        return None;
    }
    Some((repo, n.parse().ok()?))
}

fn opened(ctx: &ExecCtx, repo: &str, n: u64, by: &Principal) -> Result<(), Error> {
    let change = crate::rules::change(ctx, repo, n)?;
    let room = chat::namespace::id(&ctx.env().program, &format!("{repo}:{n}"));
    OWN_ROOMS.put(ctx, &(repo.to_owned(), n), &room);
    CHANGE_OF_ROOM.put(ctx, &room, &(repo.to_owned(), n));
    let create = Chat::CreateChannelWithMeta {
        channel_id: room.clone(),
        name: room_name(repo, &change),
        post_policy: PostPolicy::Open,
        meta: BTreeMap::from([(chat::LISTED.to_owned(), chat::INVOLVED.to_owned())]),
    };
    ctx.emit(chat::PROGRAM, &create, Wanted::None);
    let taking_part = std::iter::once(change.author.clone()).chain(change.reviewers.clone());
    for account in accounts(taking_part) {
        ctx.emit(chat::PROGRAM, &seat_op(&room, account), Wanted::None);
    }
    post(ctx, repo, &change, Event::Opened, Some(by))
}

fn edited(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    asked: &[Principal],
    by: Option<&Principal>,
) -> Result<(), Error> {
    let change = crate::rules::change(ctx, repo, n)?;
    seat(ctx, &room(ctx, repo, n)?, asked.iter().cloned())?;
    let event = Event::Requested {
        reviewers: asked.to_vec(),
    };
    post_if_it_concerns_anyone(ctx, repo, &change, event, by)
}

fn reviewed(
    ctx: &ExecCtx,
    repo: &str,
    n: u64,
    id: u64,
    verdict: Verdict,
    by: &Principal,
) -> Result<(), Error> {
    let change = crate::rules::change(ctx, repo, n)?;
    let text = review_text(&review_draft(ctx, repo, n, id)?);
    let event = Event::Reviewed { id, verdict, text };
    post(ctx, repo, &change, event, Some(by))?;
    seat(ctx, &room(ctx, repo, n)?, [by.clone()])
}

fn ended(ctx: &ExecCtx, repo: &str, n: u64, event: Event, by: &Principal) -> Result<(), Error> {
    let change = crate::rules::change(ctx, repo, n)?;
    post(ctx, repo, &change, event, Some(by))?;
    let archive = Chat::SetChannelArchived {
        channel_id: room(ctx, repo, n)?,
        archived: true,
    };
    let id = ctx.emit(chat::PROGRAM, &archive, Wanted::Wanted);
    ARCHIVING.put(ctx, &id.seq, &(repo.to_owned(), n));
    Ok(())
}

fn post_if_it_concerns_anyone(
    ctx: &ExecCtx,
    repo: &str,
    change: &Change,
    event: Event,
    actor: Option<&Principal>,
) -> Result<(), Error> {
    let told = told(event.concerns(ctx, repo, change)?, actor);
    if told.is_empty() {
        return Ok(());
    }
    post(ctx, repo, change, event, actor)
}

fn post(
    ctx: &ExecCtx,
    repo: &str,
    change: &Change,
    event: Event,
    actor: Option<&Principal>,
) -> Result<(), Error> {
    let room = room(ctx, repo, change.n)?;
    let notice = Notice {
        kind: crate::NOTICE.into(),
        group: format!("{} {repo} {}", event.word(), change.n),
        subject: format!("{repo} #{}: {}", change.n, change.title),
        link: crate::notice_link(repo, change.n),
        status: event.status(),
        detail: event.detail(change),
        concerns: told(event.concerns(ctx, repo, change)?, actor),
    };
    let by = actor.filter(|actor| matches!(actor, Principal::Account(_)));
    let line = conversations::Op::Notify {
        at: conversations::Address::of(chat::room(&room)),
        message_id: next_notice(ctx)?,
        notice,
        by: by.cloned(),
        text: event.text(),
    };
    let renames_its_room = !matches!(event, Event::Opened | Event::ArchiveRefused(_));
    if renames_its_room {
        named(ctx, &room, repo, change)?;
    }
    ctx.emit(conversations::PROGRAM, &line, Wanted::Wanted);
    Ok(())
}

fn named(ctx: &ExecCtx, room: &str, repo: &str, change: &Change) -> Result<(), Error> {
    let name = room_name(repo, change);
    let query = chat::Query::Channel {
        channel_id: room.to_owned(),
    };
    let held = match ctx.query::<chat::Query, chat::Reply>(chat::PROGRAM, &query)? {
        chat::Reply::Channel(info) => info.map(|info| info.channel.name),
        other => return Err(unexpected_reply(chat::PROGRAM, "Channel", &other)),
    };
    if held.is_some_and(|held| held != name) {
        let rename = Chat::RenameChannel {
            channel_id: room.to_owned(),
            name,
        };
        ctx.emit(chat::PROGRAM, &rename, Wanted::Wanted);
    }
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some((repo, n)) = ARCHIVING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    ARCHIVING.remove(ctx, &id.seq);
    if let Outcome::Rejected(refusal) = outcome {
        let why = format!("{}: {}", refusal.code, refusal.message);
        let change = crate::rules::change(ctx, &repo, n)?;
        post(ctx, &repo, &change, Event::ArchiveRefused(why), None)?;
    }
    Ok(())
}

fn seat(ctx: &ExecCtx, room: &str, who: impl IntoIterator<Item = Principal>) -> Result<(), Error> {
    for account in accounts(who) {
        if seated(ctx, room, account)? {
            continue;
        }
        ctx.emit(chat::PROGRAM, &seat_op(room, account), Wanted::Wanted);
    }
    Ok(())
}

fn seated(ctx: &QueryCtx, room: &str, account: AccountNumber) -> Result<bool, Error> {
    let query = chat::Query::Seated {
        principal: Principal::Account(account),
        channel_ids: vec![room.to_owned()],
    };
    match ctx.query::<chat::Query, chat::Reply>(chat::PROGRAM, &query)? {
        chat::Reply::Seated(ids) => Ok(!ids.is_empty()),
        other => Err(unexpected_reply(chat::PROGRAM, "Seated", &other)),
    }
}

fn seat_op(room: &str, account: AccountNumber) -> Chat {
    Chat::SetMembership {
        channel_id: room.to_owned(),
        principal: Principal::Account(account),
        member: true,
    }
}

fn accounts(who: impl IntoIterator<Item = Principal>) -> BTreeSet<AccountNumber> {
    who.into_iter()
        .filter_map(|principal| principal.account())
        .collect()
}

fn told(who: Vec<Principal>, actor: Option<&Principal>) -> Vec<AccountNumber> {
    let acted = actor.and_then(Principal::account);
    let told: BTreeSet<AccountNumber> = who
        .iter()
        .filter_map(Principal::account)
        .filter(|number| Some(*number) != acted)
        .collect();
    told.into_iter().collect()
}

fn room_name(repo: &str, change: &Change) -> String {
    format!("pr/{repo}#{} {}", change.n, change.title)
}

fn repo_owner(ctx: &QueryCtx, repo: &str) -> Result<Principal, Error> {
    let query = forge::Query::Repo {
        repo: repo.to_owned(),
    };
    match ctx.query::<forge::Query, forge::Reply>(forge::PROGRAM, &query)? {
        forge::Reply::Repo { repo, .. } => Ok(repo.repo.owner),
        other => Err(unexpected_reply(forge::PROGRAM, "Repo", &other)),
    }
}

fn review_draft(ctx: &QueryCtx, repo: &str, n: u64, id: u64) -> Result<ReviewDraft, Error> {
    let query = forge::Query::Review {
        repo: repo.to_owned(),
        n,
        id,
    };
    match ctx.query::<forge::Query, forge::Reply>(forge::PROGRAM, &query)? {
        forge::Reply::Review { review, .. } => Ok(review.draft),
        other => Err(unexpected_reply(forge::PROGRAM, "Review", &other)),
    }
}

fn review_text(draft: &ReviewDraft) -> Option<String> {
    let body = draft.body.trim();
    let said = (!body.is_empty()).then(|| body.to_owned());
    let comments = draft.comments.iter().map(|comment| {
        let side = match comment.side {
            Side::New => "",
            Side::Old => " (old)",
        };
        let path = String::from_utf8_lossy(&comment.path);
        format!("`{path}:{}`{side}\n{}", comment.line, comment.body.trim())
    });
    let parts: Vec<String> = said.into_iter().chain(comments).collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}
