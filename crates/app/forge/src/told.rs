//! What forge tells the notifications role: the accounts a change still asks to review it, one
//! object for each change, said again by each
//! event that touches the change and by a walk over every open change as new code lands; and the
//! words each is read in.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
use identity_contract::CallsAccount as _;
use notifications_trait::{Noted, Report, Strength};
use notifier_trait::{Actor, Change as Told, Object, Reason, Words};
use store::PageRequest;

use crate::state::{CHANGES, load_change};
use crate::{CHANGE_KIND, Change, ChangeState, REVIEW, Watched};

fn still_asked(ctx: &QueryCtx, repo: &str, change: &Change) -> Result<Vec<AccountNumber>, Error> {
    let mut accounts = BTreeSet::new();
    for reviewer in &change.reviewers {
        let Some(account) = reviewer.account() else {
            continue;
        };
        if crate::change_queries::asks_review(ctx, repo, change, reviewer)? {
            accounts.insert(account);
        }
    }
    Ok(accounts.into_iter().collect())
}

fn made_by(ctx: &ExecCtx, by: Option<&Principal>) -> Actor {
    match by {
        Some(Principal::Account(account)) => Actor::Account(*account),
        Some(Principal::Root) => Actor::System,
        None => Actor::Program(ctx.env().program.clone()),
    }
}

pub(crate) fn heard(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    let (repo, n, by) = match event {
        Watched::Opened { repo, n, by, .. }
        | Watched::Closed { repo, n, by }
        | Watched::Merged { repo, n, by, .. }
        | Watched::Reviewed { repo, n, by, .. } => (repo, *n, Some(by)),
        Watched::Edited { repo, n, by, .. } | Watched::Head { repo, n, by, .. } => {
            (repo, *n, by.as_ref())
        }
        Watched::Moved { .. }
        | Watched::Dispatched { .. }
        | Watched::Status { .. }
        | Watched::Staged { .. }
        | Watched::Left { .. } => return Ok(()),
    };
    let change = load_change(ctx, repo, n)?;
    tell(ctx, repo, &change, made_by(ctx, by))
}

pub(crate) fn tell_reviews_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: Option<u64>,
) -> Result<Option<Vec<u8>>, Error> {
    if notifications_trait::seated(ctx).is_none() {
        return Ok(None);
    }
    let page = PageRequest { after, limit };
    let listed = CHANGES.range(ctx, &page)?;
    for ((repo, _), change) in &listed.items {
        let asking = change.state == ChangeState::Open && !change.reviewers.is_empty();
        if asking {
            let actor = Actor::Program(ctx.env().program.clone());
            tell(ctx, repo, change, actor)?;
        }
    }
    Ok(listed.next)
}

fn tell(ctx: &ExecCtx, repo: &str, change: &Change, actor: Actor) -> Result<(), Error> {
    let asked = still_asked(ctx, repo, change)?;
    let Ok(object) = Object::new(CHANGE_KIND, format!("{repo}:{}", change.n)) else {
        return Ok(());
    };
    let strength = Some(Strength::of_act_by(&actor, true));
    let relations = (asked.iter())
        .map(|&recipient| Noted {
            recipient,
            reason: Reason::Defined(REVIEW.into()),
            detail: Vec::new(),
            strength,
        })
        .collect();
    let report = Report {
        object,
        actor,
        relations,
    };
    notifications_trait::try_report(ctx, vec![report]);
    Ok(())
}

fn asks_for_your_review(author: &str) -> String {
    format!("{author} asks for your review")
}

pub(crate) fn words(ctx: &QueryCtx, told: &Told) -> Result<Option<Words>, Error> {
    let object = &told.source.object;
    let review = told.reason == Reason::Defined(REVIEW.into());
    let named = crate::conversation::change_named(object.kind(), object.id());
    let Some((repo, n)) = named.filter(|_| review) else {
        return Ok(None);
    };
    let Some(change) = CHANGES.get(ctx, &(repo.clone(), n))? else {
        return Ok(None);
    };
    let subject = crate::conversation::subject(&repo, &change);
    let author = match change.author.account() {
        Some(account) => ctx.called(account)?,
        None => ctx.env().program.clone(),
    };
    let path = crate::change_path(&repo, n);
    let title = asks_for_your_review(&author);
    Ok(Some(Words {
        waits: true,
        ..Words::of(&ctx.env().program, &path, subject.clone(), title, subject)
    }))
}
