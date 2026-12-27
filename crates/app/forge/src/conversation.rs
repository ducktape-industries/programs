//! A change's conversation in conversations, at kind `change` and id `<repo>:<n>`: what forge
//! answers about it (anyone reads and posts, its title) and the notice and follows each event leaves.
use crate::CHANGE_KIND;
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx, Reply as Wanted};
pub(crate) use forge_contract::{NOTICE, change_conversation, change_id, change_named};
use std::collections::BTreeSet;

use borsh::BorshSerialize;
use conversations_contract::attributed::mentioned;
use conversations_contract::message::Status;
use conversations_contract::{
    Access, Address, Hooks, Label, Notice, Posting, Readers, Resource, Tags,
};

use crate::state::{CHANGES, NOTICES, load_change, load_repo, load_review, next};
use identity_contract::RequireAccount as _;

use crate::{Change, ChangeState, ReviewDraft, Right, Side, Verdict};

use crate::{Query, Reply, Watched};

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

pub(crate) fn hooks() -> Hooks {
    let (kind, id) = (String::new(), String::new());
    let discussable = Query::Discussable {
        kind: kind.clone(),
        id: id.clone(),
    };
    Hooks {
        discussable: tags(&discussable, &Reply::Discussable(None)),
        may_post: None,
        told: None,
        link: Some(tags(&Query::Link { tail: vec![] }, &Reply::Link(None))),
        hand: None,
        label: Some(tags(&Query::Label { kind, id }, &Reply::Label(None))),
    }
}

pub(crate) fn discuss(ctx: &ExecCtx) {
    let register = conversations_contract::Op::Register { hooks: hooks() };
    ctx.emit(conversations_contract::PROGRAM, &register, Wanted::Wanted);
}

pub(crate) fn link(tail: &[String]) -> Option<conversations_contract::Linked> {
    let (repo, n, seq) = match crate::change_link(tail) {
        Some((repo, n)) => (repo, n, None),
        None => crate::change_message_link(tail).map(|(repo, n, seq)| (repo, n, Some(seq)))?,
    };
    Some(conversations_contract::Linked {
        kind: CHANGE_KIND.to_owned(),
        id: change_id(&repo, n),
        seq,
    })
}

fn held(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<(String, Change)>, Error> {
    let Some((repo, n)) = change_named(kind, id) else {
        return Ok(None);
    };
    let change = CHANGES.get(ctx, &(repo.clone(), n))?;
    Ok(change.map(|change| (repo, change)))
}

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let access = held(ctx, kind, id)?.map(|_| Access {
        readers: Readers::Anyone,
        group: None,
        posting: Posting::Anyone,
        hears_posts: false,
        moving: false,
    });
    Ok(access)
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let label = held(ctx, kind, id)?.map(|(repo, change)| Label {
        title: subject(&repo, &change),
        path: crate::change_path(&repo, change.n),
    });
    Ok(label)
}

pub(crate) fn conversation(ctx: &QueryCtx, repo: &str, n: u64) -> Result<Option<Resource>, Error> {
    let held = CHANGES.get(ctx, &(repo.to_owned(), n))?.is_some();
    Ok(held.then(|| change_conversation(&ctx.env().program, repo, n)))
}

enum Event {
    Opened,
    Closed,
    Merged,
    Reviewed {
        id: u64,
        verdict: Verdict,
        text: Option<String>,
    },
    NewHead {
        head: String,
    },
    Requested {
        reviewers: Vec<Principal>,
    },
    Left {
        into: Vec<u8>,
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
            Event::NewHead { .. } => "head".into(),
            Event::Requested { .. } => "requested".into(),
            Event::Left { .. } => "left".into(),
        }
    }

    fn text(&self) -> Option<String> {
        match self {
            Event::Reviewed { text, .. } => text.clone(),
            Event::Opened
            | Event::Closed
            | Event::Merged
            | Event::NewHead { .. }
            | Event::Requested { .. }
            | Event::Left { .. } => None,
        }
    }

    fn status(&self) -> Status {
        match self {
            Event::Opened | Event::NewHead { .. } | Event::Requested { .. } => Status::Running,
            Event::Merged => Status::Passed,
            Event::Closed | Event::Left { .. } => Status::Note,
            Event::Reviewed { verdict, .. } => match verdict {
                Verdict::Approve => Status::Passed,
                Verdict::RequestChanges => Status::Failed,
                Verdict::Comment => Status::Note,
            },
        }
    }

    fn detail(&self, change: &Change) -> String {
        match self {
            Event::Opened if asks_someone_else(change) => "opened, review requested".into(),
            Event::Opened => "opened".into(),
            Event::Closed => "closed".into(),
            Event::Merged => format!("merged into {}", branch(&change.into)),
            Event::Reviewed { id, verdict, .. } => {
                let said = match verdict {
                    Verdict::Approve => "approved",
                    Verdict::RequestChanges => "changes requested",
                    Verdict::Comment => "commented",
                };
                format!("review {id}: {said}")
            }
            Event::NewHead { head } => format!("new head {head}"),
            Event::Requested { .. } => "review requested".into(),
            Event::Left { into, reason } => format!(
                "left its merge line into {} without landing: {reason}",
                branch(into)
            ),
        }
    }

    fn said<'a>(&'a self, change: &'a Change) -> Option<&'a str> {
        match self {
            Event::Opened => Some(&change.body),
            Event::Reviewed { text, .. } => text.as_deref(),
            Event::Closed
            | Event::Merged
            | Event::NewHead { .. }
            | Event::Requested { .. }
            | Event::Left { .. } => None,
        }
    }

    fn passes_to(&self, change: &Change) -> Vec<Principal> {
        match self {
            Event::Opened => change.reviewers.clone(),
            Event::Requested { reviewers } => reviewers.clone(),
            Event::Reviewed {
                verdict: Verdict::Approve | Verdict::RequestChanges,
                ..
            } => vec![change.author.clone()],
            Event::Reviewed { .. }
            | Event::Closed
            | Event::Merged
            | Event::NewHead { .. }
            | Event::Left { .. } => Vec::new(),
        }
    }

    fn concerns(
        &self,
        ctx: &QueryCtx,
        repo: &str,
        change: &Change,
    ) -> Result<Vec<Principal>, Error> {
        let mut concerns = match self {
            Event::Opened if asks_someone_else(change) => change.reviewers.clone(),
            Event::Opened => owners_left_to_land_it(ctx, repo, change)?,
            Event::Closed | Event::Merged | Event::Reviewed { .. } | Event::Left { .. } => {
                std::iter::once(&change.author)
                    .chain(&change.reviewers)
                    .cloned()
                    .collect()
            }
            Event::NewHead { .. } => change.reviewers.clone(),
            Event::Requested { reviewers } => reviewers.clone(),
        };
        if let Some(said) = self.said(change) {
            concerns.extend(named_in(ctx, said)?);
        }
        Ok(concerns)
    }
}

fn asks_someone_else(change: &Change) -> bool {
    (change.reviewers.iter()).any(|asked| *asked != change.author)
}

fn owners_left_to_land_it(
    ctx: &QueryCtx,
    repo: &str,
    change: &Change,
) -> Result<Vec<Principal>, Error> {
    let its_author_may = match change.author.account() {
        Some(author) => crate::admits::admits(ctx, repo, author, Right::Push)?,
        None => false,
    };
    if its_author_may {
        return Ok(Vec::new());
    }
    let owner = crate::listing::owner_now(ctx, repo, &load_repo(ctx, repo)?)?;
    let owners = ownership_contract::accounts_of(ctx, &owner)?;
    Ok(owners.into_iter().map(Principal::Account).collect())
}

fn named_in(ctx: &QueryCtx, said: &str) -> Result<Vec<Principal>, Error> {
    let blocks = conversations_contract::parse_message(said);
    let named: BTreeSet<AccountNumber> = mentioned(&blocks).collect();
    let mut held = Vec::new();
    for number in named {
        if ctx.holds_account(number)? {
            held.push(Principal::Account(number));
        }
    }
    Ok(held)
}

pub(crate) fn tell(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    match event {
        Watched::Opened { repo, n, by, .. } => {
            let change = load_change(ctx, repo, *n)?;
            let taking_part = std::iter::once(&change.author).chain(&change.reviewers);
            follow(ctx, repo, *n, taking_part);
            post(ctx, repo, &change, Event::Opened, Some(by))
        }
        Watched::Edited { repo, n, asked, by } => {
            follow(ctx, repo, *n, asked);
            let change = load_change(ctx, repo, *n)?;
            let event = Event::Requested {
                reviewers: asked.clone(),
            };
            post_if_it_concerns_anyone(ctx, repo, &change, event, by.as_ref())
        }
        Watched::Reviewed {
            repo,
            n,
            id,
            verdict,
            by,
        } => {
            let change = load_change(ctx, repo, *n)?;
            let text = review_text(&load_review(ctx, repo, *n, *id)?.draft);
            follow(ctx, repo, *n, [by]);
            let event = Event::Reviewed {
                id: *id,
                verdict: *verdict,
                text,
            };
            post(ctx, repo, &change, event, Some(by))
        }
        Watched::Closed { repo, n, by } => {
            let change = load_change(ctx, repo, *n)?;
            post(ctx, repo, &change, Event::Closed, Some(by))
        }
        Watched::Merged { repo, n, by, .. } => {
            let change = load_change(ctx, repo, *n)?;
            post(ctx, repo, &change, Event::Merged, Some(by))
        }
        Watched::Head { repo, n, head, by } => {
            let change = load_change(ctx, repo, *n)?;
            let event = Event::NewHead { head: head.clone() };
            post_if_it_concerns_anyone(ctx, repo, &change, event, by.as_ref())
        }
        Watched::Moved { .. }
        | Watched::Dispatched { .. }
        | Watched::Status { .. }
        | Watched::Staged { .. } => Ok(()),
        Watched::Left {
            repo,
            n,
            into,
            reason,
        } => {
            let change = load_change(ctx, repo, *n)?;
            let still_open = change.state == ChangeState::Open;
            if !still_open {
                return Ok(());
            }
            let event = Event::Left {
                into: into.clone(),
                reason: reason.clone(),
            };
            post(ctx, repo, &change, event, None)
        }
    }
}

fn follow<'a>(ctx: &ExecCtx, repo: &str, n: u64, who: impl IntoIterator<Item = &'a Principal>) {
    let accounts: BTreeSet<AccountNumber> = who
        .into_iter()
        .filter_map(|principal| principal.account())
        .collect();
    for account in accounts {
        let follow = conversations_contract::Op::Follow {
            resource: change_conversation(&ctx.env().program, repo, n),
            account,
            following: true,
        };
        ctx.emit(conversations_contract::PROGRAM, &follow, Wanted::Wanted);
    }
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
    let program = ctx.env().program.clone();
    let notice = Notice {
        kind: NOTICE.into(),
        group: format!("{} {repo} {}", event.word(), change.n),
        subject: subject(repo, change),
        link: ducklink::path(&program, &[repo, CHANGE_KIND, &change.n.to_string()]),
        status: event.status(),
        detail: event.detail(change),
        concerns: told(event.concerns(ctx, repo, change)?, actor),
    };
    let by = actor.filter(|actor| matches!(actor, Principal::Account(_)));
    let line = conversations_contract::Op::Notify {
        at: Address::of(change_conversation(&program, repo, change.n)),
        message_id: next_notice(ctx)?,
        notice,
        by: by.cloned(),
        text: tagging_who_moves_next(&event, change, actor),
    };
    ctx.emit(conversations_contract::PROGRAM, &line, Wanted::Wanted);
    Ok(())
}

fn tagging_who_moves_next(
    event: &Event,
    change: &Change,
    actor: Option<&Principal>,
) -> Option<String> {
    let acted = actor.and_then(Principal::account);
    let mut moving_next: Vec<AccountNumber> = Vec::new();
    for account in event
        .passes_to(change)
        .iter()
        .filter_map(Principal::account)
    {
        let not_yet_tagged = !moving_next.contains(&account);
        let did_not_act = Some(account) != acted;
        let tags_it = not_yet_tagged && did_not_act;
        if tags_it {
            moving_next.push(account);
        }
    }
    let tags: Vec<String> = moving_next
        .iter()
        .map(|account| format!("<@{account}>"))
        .collect();
    let tagged = (!tags.is_empty()).then(|| tags.join(" "));
    let said: Vec<String> = tagged.into_iter().chain(event.text()).collect();
    (!said.is_empty()).then(|| said.join("\n"))
}

fn next_notice(ctx: &ExecCtx) -> Result<String, Error> {
    let posted = next(NOTICES.get(ctx)?.unwrap_or(0))?;
    NOTICES.put(ctx, &posted);
    let name = format!("notice-{posted}");
    Ok(conversations_contract::namespace::id(
        &ctx.env().program,
        &name,
    ))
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

pub(crate) fn subject(repo: &str, change: &Change) -> String {
    format!("{repo} #{}: {}", change.n, change.title)
}

fn branch(reference: &[u8]) -> String {
    let name = String::from_utf8_lossy(reference);
    name.strip_prefix("refs/heads/").unwrap_or(&name).to_owned()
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
