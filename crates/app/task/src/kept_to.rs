//! What whoever does a task is asked to keep to, which the `resource` trait answers of each task: the
//! words for every task, task's own until the network's owners write others, and the place the task was
//! opened in, whose own rules hold at it too. What only one task asks stands in its brief.
use ::program::{Error, ExecCtx, QueryCtx, unauthorized};
use ownership_role::{asked_of_a_member, network_owners, operates};
use resource_trait::Resource;

use crate::state::{NAMES, OPENED_IN, RULES};
use crate::{Rules, TaskId};

const OF_EVERY_TASK: &str = "When a task becomes yours and nothing you wrote stands in its conversation yet, read its brief and then, before you begin, write there how you understood it and what you do first: one or two sentences in your own words, in the language of whoever asked for it, tagging nobody. Then begin, without waiting for an answer. Whoever opens the task sees by it that you are on it, and can say at once what you read wrong. When something stops you, say that there as well.";

const BRIEF_FIRST: &str =
    "Where the task's brief differs from any rules you are told for it, the brief wins.";

pub(crate) fn asked(ctx: &QueryCtx) -> Result<String, Error> {
    let words = rules(ctx)?.text;
    Ok(format!("{words}\n\n{BRIEF_FIRST}").trim().to_owned())
}

pub(crate) fn rules(ctx: &QueryCtx) -> Result<Rules, Error> {
    let written = RULES.get(ctx)?;
    Ok(Rules {
        own: written.is_none(),
        text: written.unwrap_or_else(|| OF_EVERY_TASK.to_owned()),
    })
}

pub(crate) fn set_rules(ctx: &ExecCtx, written: Option<&str>, over: &str) -> Result<(), Error> {
    by_the_vote_or_an_owner(ctx)?;
    let stands = rules(ctx)?.text;
    let written = written.unwrap_or(OF_EVERY_TASK);
    let text = both_edits::both(over.trim(), &stands, written.trim());
    if text == stands {
        return Ok(());
    }
    match text == OF_EVERY_TASK {
        true => RULES.remove(ctx),
        false => RULES.put(ctx, &text),
    }
    Ok(())
}

fn by_the_vote_or_an_owner(ctx: &ExecCtx) -> Result<(), Error> {
    if ctx.env().authority().is_ok() {
        return Ok(());
    }
    let Some(group) = network_owners(ctx)? else {
        return Err(unauthorized(
            "what every task asks of whoever does it is written by a member of the network's owners group or the validators' vote, and this network has no owners group yet: ownership's NameOwners names it",
        ));
    };
    match operates(ctx, ctx.sender_account()?)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "what every task asks of whoever does it is written by a member of the network's owners, group {group}, or the validators' vote. What only one task asks goes in its brief, which any account writes. {}",
            asked_of_a_member(ctx, group, "this op")?
        ))),
    }
}

pub(crate) fn place_of(
    ctx: &QueryCtx,
    under: &str,
    named: Option<&Resource>,
) -> Result<Option<Resource>, Error> {
    let task = match named {
        Some(place) if !ctx.same_program(&place.program, &ctx.env().program)? => {
            let program = NAMES.stored(ctx, &place.program)?;
            return Ok(Some(Resource {
                program,
                ..place.clone()
            }));
        }
        Some(place) if place.kind == crate::TASK => place.id.parse().ok(),
        Some(_) => None,
        None => {
            let Ok(link) = ducklink::Link::parse(under) else {
                return Ok(None);
            };
            if !ctx.same_program(&link.program, &ctx.env().program)? {
                return Ok(None);
            }
            crate::discussed::link(&link.tail).and_then(|named| named.id.parse().ok())
        }
    };
    let Some(task) = task else { return Ok(None) };
    match crate::kept::readers(ctx, task)? {
        Some(_) => Ok(None),
        None => OPENED_IN.get(ctx, &task),
    }
}

pub(crate) fn opened(ctx: &ExecCtx, task: TaskId, place: Option<Resource>) {
    if let Some(place) = place {
        OPENED_IN.put(ctx, &task, &place);
    }
}

pub(crate) fn keeps_to(ctx: &QueryCtx, task: TaskId) -> Result<Vec<Resource>, Error> {
    if !crate::kept::tells_its_readers(ctx, task)? {
        return Ok(Vec::new());
    }
    let Some(place) = OPENED_IN.get(ctx, &task)? else {
        return Ok(Vec::new());
    };
    let program = NAMES.now(ctx, &place.program)?;
    Ok(vec![Resource { program, ..place }])
}
