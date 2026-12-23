//! What forge tells the notifications role: the accounts a change still asks to review it, one
//! object for each change, reported whenever they differ from what the role holds for it, by each
//! event that touches the change and by a walk over every open change (`TellReviews`); and the
//! words each is read in.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx, Reply};
use identity_contract::CallsAccount as _;
use notifications_contract::{
    Actor, Change as Told, Noted, Object, Reason, Report, Source, Strength, Words, WordsAsk,
    for_the_seat,
};
use store::PageRequest;

use crate::state::{CHANGES, load_change};
use crate::{CHANGE_KIND, Change, ChangeState, Op, REVIEW, Watched};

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
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let change = load_change(ctx, repo, n)?;
    tell(ctx, &seat, repo, &change, made_by(ctx, by))
}

pub(crate) fn tell_reviews(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let limit = crate::collect::bounded(ctx, limit)?;
    let next = tell_reviews_page(ctx, after, Some(limit))?;
    if let Some(after) = next.clone() {
        let again = Op::TellReviews {
            after: Some(after),
            limit,
        };
        scheduler_contract::again_next_block(ctx, &again)?;
    }
    Ok(next)
}

pub(crate) fn tell_reviews_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: Option<u64>,
) -> Result<Option<Vec<u8>>, Error> {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(None);
    };
    let page = PageRequest { after, limit };
    let listed = CHANGES.range(ctx, &page)?;
    for ((repo, _), change) in &listed.items {
        let asking = change.state == ChangeState::Open && !change.reviewers.is_empty();
        if asking {
            let actor = Actor::Program(ctx.env().program.clone());
            tell(ctx, &seat, repo, change, actor)?;
        }
    }
    Ok(listed.next)
}

fn tell(
    ctx: &ExecCtx,
    seat: &ProgramId,
    repo: &str,
    change: &Change,
    actor: Actor,
) -> Result<(), Error> {
    let asked = still_asked(ctx, repo, change)?;
    let Ok(object) = Object::new(CHANGE_KIND, format!("{repo}:{}", change.n)) else {
        return Ok(());
    };
    let source = Source {
        program: ctx.env().program.clone(),
        object: object.clone(),
    };
    let answer = ctx.query(seat, &notifications_contract::Query::Relations { source });
    let Ok(notifications_contract::Reply::Relations(held)) = answer else {
        return Ok(());
    };
    let review = Reason::Defined(REVIEW.into());
    let holds: BTreeSet<AccountNumber> = (held.iter())
        .flat_map(|held| held.relations.iter())
        .filter(|relation| relation.reason == review)
        .map(|relation| relation.recipient)
        .collect();
    if holds.iter().eq(asked.iter()) {
        return Ok(());
    }
    let strength = Some(Strength::of_act_by(&actor, true));
    let relations = (asked.iter())
        .map(|&recipient| Noted {
            recipient,
            reason: review.clone(),
            detail: Vec::new(),
            strength,
        })
        .collect();
    let report = Report {
        object,
        revision: held.map_or(0, |held| held.revision) + 1,
        actor,
        relations,
        transfers: Vec::new(),
    };
    let ask = WordsAsk::of(
        |change| crate::Query::Words { change },
        &crate::Reply::Words(None),
    )?;
    let op = notifications_contract::Op::ReportWorded { report, ask };
    ctx.emit(seat, &op, Reply::Wanted);
    Ok(())
}

fn asks_for_your_review(author: &str) -> String {
    format!("{author} asks for your review")
}

pub(crate) fn words(ctx: &QueryCtx, told: &Told) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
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
