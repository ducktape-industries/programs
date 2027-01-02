//! Every account pages tells through the notifications role: those a block's or a version note's
//! marks mention, and the agent a page is given to, to put into a language.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx};
use notifications_trait::{Relation, Report, Strength};
use notifier_trait::{Actor, Object, Reason};

use crate::{BlockId, Marked, PageId, Style};

pub(crate) const VERSION: &str = "version";
pub(crate) const BLOCK: &str = "block";

pub(crate) fn account_of(id: &str) -> Option<AccountNumber> {
    id.strip_prefix("<@")?.strip_suffix('>')?.parse().ok()
}

pub(crate) fn mentioned(marks: &[Marked]) -> BTreeSet<AccountNumber> {
    marks
        .iter()
        .filter_map(|marked| match &marked.style {
            Style::Mention(id) => account_of(id),
            _ => None,
        })
        .collect()
}

pub fn mentioned_in_order(marks: &[Marked]) -> Vec<AccountNumber> {
    let mut by_start: Vec<&Marked> = marks.iter().collect();
    by_start.sort_by_key(|marked| marked.start);
    let mut order = Vec::new();
    for marked in by_start {
        let Style::Mention(id) = &marked.style else {
            continue;
        };
        let Some(account) = account_of(id) else {
            continue;
        };
        if !order.contains(&account) {
            order.push(account);
        }
    }
    order
}

fn mentions(recipients: impl IntoIterator<Item = AccountNumber>) -> Vec<Relation> {
    recipients
        .into_iter()
        .map(|recipient| Relation {
            recipient,
            reason: Reason::Mention,
            detail: Vec::new(),
        })
        .collect()
}

fn attribute(
    ctx: &ExecCtx,
    sender: AccountNumber,
    object: Object,
    relations: Vec<Relation>,
    made: Strength,
) {
    let told = relations.into_iter();
    let report = Report {
        object,
        actor: Actor::Account(sender),
        relations: told.map(|related| related.noted(Some(made))).collect(),
    };
    notifications_trait::report(ctx, vec![report]);
}

pub(crate) fn tell_given(
    ctx: &ExecCtx,
    by: AccountNumber,
    (kind, id): (&str, String),
    agent: Option<AccountNumber>,
) -> Result<(), Error> {
    let relations = agent.map(|recipient| Relation {
        recipient,
        reason: Reason::Assignment,
        detail: Vec::new(),
    });
    let relations = relations.into_iter().collect();
    attribute(ctx, by, Object::new(kind, id)?, relations, Strength::Quiet);
    Ok(())
}

pub(crate) fn tell_mentioned(
    ctx: &ExecCtx,
    sender: AccountNumber,
    kind: &str,
    id: String,
    marks: &[Marked],
) -> Result<(), Error> {
    let recipients: Vec<AccountNumber> = mentioned(marks)
        .into_iter()
        .filter(|account| *account != sender)
        .collect();
    if recipients.is_empty() {
        return Ok(());
    }
    let object = Object::new(kind, id)?;
    attribute(ctx, sender, object, mentions(recipients), Strength::Alert);
    Ok(())
}

pub(crate) fn tell_block_mentions(
    ctx: &ExecCtx,
    sender: AccountNumber,
    (page, block): (PageId, BlockId),
    before: &BTreeSet<AccountNumber>,
    after: &BTreeSet<AccountNumber>,
) -> Result<(), Error> {
    let relations: BTreeSet<AccountNumber> = after
        .iter()
        .copied()
        .filter(|account| (*account != sender) | before.contains(account))
        .collect();
    if relations == *before {
        return Ok(());
    }
    let object = Object::new(BLOCK, format!("{page}.{block}"))?;
    attribute(ctx, sender, object, mentions(relations), Strength::Alert);
    Ok(())
}
