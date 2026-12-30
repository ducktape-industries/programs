//! A change's conversation, at kind `change` and id `<repo>:<n>`: what forge
//! answers about it (anyone reads and posts, its title, who answers there) and what each event says
//! there. Beside it, what a commit and a review are called, of which nobody talks at their own.
use crate::CHANGE_KIND;
use crate::reads::commit_held;
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
pub(crate) use forge_contract::{NOTICE, change_conversation, change_id, change_named};
use std::collections::BTreeSet;

use forge_trait::{COMMIT_KIND, REVIEW_KIND};
use identity_role::RequireAccount as _;
use messaging_trait::{Address, Label, News, Notice, Post, Resource, Said, Status, mentioned};
use resource_trait::before::Linked;
use resource_trait::{Access, Described, Part, To, What};

use crate::state::{
    AUTHORSHIP, CHANGES, CUSTODY, NOTICES, REVIEWS, SETTINGS_CUSTODY, load_change, load_repo,
    load_review, next,
};
use crate::{Change, ChangeState, Named, ReviewDraft, Right, Side, Verdict, Watched};

const REPOSITORY: &str = "repository";

pub(crate) fn link(tail: &[String]) -> Option<Linked> {
    let (repo, n, seq) = match Named::read(tail)? {
        (repo, Named::Change { n }) => (repo, n, None),
        (repo, Named::Message { n, seq }) => (repo, n, Some(seq)),
        _ => return None,
    };
    Some(Linked {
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

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    Ok(held(ctx, kind, id)?.map(|_| Access::OPEN))
}

/// A reviewer answers what it was asked to review; what a person says there to nobody by name is not
/// its to answer.
pub(crate) fn admits(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    to: To,
    mut who: Vec<Principal>,
) -> Result<Vec<Principal>, Error> {
    let Some((_, change)) = held(ctx, kind, id)? else {
        return Ok(Vec::new());
    };
    if to == To::Answer {
        who.retain(|one| !change.reviewers.contains(one));
    }
    Ok(who)
}

/// A repository or a change by the key of a row of its own that has an owner, as `forge.settings` and
/// `forge.review` rows do, each opened at what it belongs to.
fn owned(ctx: &QueryCtx, key: &[u8]) -> Option<Described> {
    let program = &ctx.env().program;
    let repo = (CUSTODY.key_of(key)).or_else(|_| SETTINGS_CUSTODY.key_of(key));
    if let Ok(repo) = repo {
        let path = crate::repo_segments(&repo).into_iter().map(str::to_owned);
        return Some(Described {
            at: Address::of(Resource::new(program, REPOSITORY, &repo)),
            seq: None,
            label: Some(Label {
                path: path.collect(),
                title: repo,
            }),
        });
    }
    let (repo, change, review) = match REVIEWS.key_of(key) {
        Ok((repo, change, review)) => (repo, change, format!(", review {review}")),
        Err(_) => {
            let (repo, change) = AUTHORSHIP.key_of(key).ok()?;
            (repo, change, String::new())
        }
    };
    Some(Described {
        at: Address::of(change_conversation(program, &repo, change)),
        seq: None,
        label: Some(Label {
            title: format!("{repo} #{change}{review}"),
            path: crate::change_path(&repo, change),
        }),
    })
}

/// The first line of what somebody wrote, a heading's marks left out.
fn first_line(words: &str) -> Option<String> {
    let mut lines = words
        .lines()
        .map(|line| line.trim_start_matches('#').trim());
    let line = lines.find(|line| !line.is_empty())?;
    Some(crate::reads::one_line(line))
}

/// A commit by the first line of its message.
fn committed(ctx: &QueryCtx, id: &str) -> Result<Option<Described>, Error> {
    let Some((repo, oid)) = id.rsplit_once(':') else {
        return Ok(None);
    };
    let Some(commit) = commit_held(ctx, repo, oid)? else {
        return Ok(None);
    };
    let message = String::from_utf8_lossy(&commit.message);
    Ok(Some(Described {
        at: Address::of(Resource::new(&ctx.env().program, COMMIT_KIND, id)),
        seq: None,
        label: first_line(&message).map(|title| Label {
            title,
            path: crate::commit_path(repo, oid),
        }),
    }))
}

/// A review by the first line of its words, talked about where its change is.
fn reviewed(ctx: &QueryCtx, change: &str, review: &str) -> Result<Option<Described>, Error> {
    let named = change_named(CHANGE_KIND, change).zip(review.parse::<u64>().ok());
    let Some(((repo, n), review)) = named else {
        return Ok(None);
    };
    let Some(review) = REVIEWS.get(ctx, &(repo.clone(), n, review))? else {
        return Ok(None);
    };
    Ok(Some(Described {
        at: Address::of(change_conversation(&ctx.env().program, &repo, n)),
        seq: None,
        label: first_line(&review.draft.body).map(|title| Label {
            title,
            path: crate::change_path(&repo, n),
        }),
    }))
}

pub(crate) fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
    let (kind, id, seq) = match what {
        What::Item { key } => return Ok(owned(ctx, &key)),
        What::Object { kind, id, part } => match (kind.as_str(), part.as_slice()) {
            (COMMIT_KIND, []) => return committed(ctx, &id),
            (CHANGE_KIND, [Part { kind, id: review }]) if kind == REVIEW_KIND => {
                return reviewed(ctx, &id, review);
            }
            (_, []) => (kind, id, None),
            _ => return Ok(None),
        },
        What::Link { tail } => match link(&tail) {
            Some(linked) => (linked.kind, linked.id, linked.seq),
            None => return Ok(None),
        },
    };
    let label = label(ctx, &kind, &id)?;
    let program = &ctx.env().program;
    Ok(label.map(|label| Described {
        at: Address::of(Resource::new(program, &kind, &id)),
        seq,
        label: Some(label),
    }))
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
    let owners = ownership_role::accounts_of(ctx, &owner)?;
    Ok(owners.into_iter().map(Principal::Account).collect())
}

fn named_in(ctx: &QueryCtx, said: &str) -> Result<Vec<Principal>, Error> {
    let blocks = messaging_trait::parse_message(said);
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
            take_part(ctx, repo, *n, taking_part);
            post(ctx, repo, &change, Event::Opened, Some(by))
        }
        Watched::Edited { repo, n, asked, by } => {
            take_part(ctx, repo, *n, asked);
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
            take_part(ctx, repo, *n, [by]);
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

fn take_part<'a>(ctx: &ExecCtx, repo: &str, n: u64, who: impl IntoIterator<Item = &'a Principal>) {
    let accounts: BTreeSet<AccountNumber> = who
        .into_iter()
        .filter_map(|principal| principal.account())
        .collect();
    for account in accounts {
        let conversation = change_conversation(&ctx.env().program, repo, n);
        messaging_trait::try_changed(ctx, conversation, News::Joined(account));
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
    let line = Post {
        at: Address::of(change_conversation(&program, repo, change.n)),
        message_id: next_notice(ctx)?,
        said: Said::Notice {
            notice,
            text: tagging_who_moves_next(&event, change, actor),
            by: actor.and_then(Principal::account),
        },
        author: None,
    };
    messaging_trait::try_post(ctx, line);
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
    Ok(messaging_trait::message_id(&ctx.env().program, &name))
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
