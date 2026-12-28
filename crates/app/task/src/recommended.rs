//! What is recommended answering to the questions tasks wait on: at most one answer beside each wait
//! that names whose answer it is, gone with that wait. One written over another than its writer read
//! is refused with the one that stands. The one asked gives it with one op, which posts it as theirs.
use ::program::{Error, ExecCtx, QueryCtx, invalid, stale, wrong_state};
use abi::open::Open;

use crate::heard::{hears_an_answer, is_its_own_talk};
use crate::rules::{address, stamp, stored};
use crate::state::RECOMMENDED;
use crate::waits::all;
use crate::{
    AnswerPart, PageRequest, PageResponse, Recommendation, Recommended, TaskId, Wait, WaitState,
};

fn worded(words: String, what: &str) -> Result<String, Error> {
    let words = words.trim().to_owned();
    match words.is_empty() {
        true => Err(invalid(format!("{what} is not blank"))),
        false => Ok(words),
    }
}

fn whole(recommended: Recommended) -> Result<Recommended, Error> {
    let mut parts: Vec<AnswerPart> = Vec::new();
    for part in recommended.parts {
        let name = worded(part.name, "a part of an answer")?;
        if parts.iter().any(|named| named.name == name) {
            return Err(invalid(format!(
                "two parts are named {name:?}: each is taken or left out by its name"
            )));
        }
        parts.push(AnswerPart { name, ..part });
    }
    Ok(Recommended {
        answer: worded(recommended.answer, "an answer")?,
        parts,
        ..recommended
    })
}

fn asks_someone(ctx: &QueryCtx, id: TaskId, link: &str) -> Result<(), Error> {
    let asks = |wait: &Wait| {
        let is_open = wait.state == WaitState::Waiting;
        is_open && wait.awaited.is_some() && wait.link == link
    };
    if !all(ctx, id)?.iter().any(asks) {
        return Err(wrong_state(format!(
            "task {id} waits at {link} for nobody's answer: Await it there first, with awaited the account you ask"
        )));
    }
    match hears_an_answer(ctx, id, link)? {
        true => Ok(()),
        false => Err(invalid(format!(
            "task {id} would not hear an answer posted at {link}: wait on the message that asks"
        ))),
    }
}

fn now_standing(link: &str, stands: Option<Recommendation>) -> String {
    let Some(Recommendation {
        recommended, at, ..
    }) = stands
    else {
        return format!("nothing is recommended answering at {link} now");
    };
    let parts: Vec<&str> = (recommended.parts.iter())
        .map(|part| part.name.as_str())
        .collect();
    let answer = &recommended.answer;
    format!(
        "account {} recommended {answer:?} at {link} at height {}, in the parts {parts:?}",
        at.by, at.height
    )
}

pub(crate) fn recommend(
    ctx: &ExecCtx,
    id: TaskId,
    to: String,
    recommended: Option<Recommended>,
    over: Option<Recommended>,
) -> Result<(), Error> {
    stored(ctx, id)?;
    let link = address(ctx, to)?;
    let recommended = recommended.map(whole).transpose()?;
    if recommended.is_some() {
        asks_someone(ctx, id, &link)?;
    }
    let key = (id, link.clone());
    let stands = RECOMMENDED.get(ctx, &key)?;
    let words = stands.as_ref().map(|stands| stands.recommended.clone());
    if words == recommended {
        return Ok(());
    }
    if words != over {
        return Err(stale(format!(
            "{}, which is not what you wrote over: put your change into that and send it with over as Recommendations answers it now",
            now_standing(&link, stands)
        )));
    }
    match recommended {
        Some(recommended) => {
            let at = stamp(ctx)?;
            let written = Recommendation {
                link,
                recommended,
                at,
            };
            RECOMMENDED.put(ctx, &key, &written);
        }
        None => RECOMMENDED.remove(ctx, &key),
    }
    Ok(())
}

fn standing(ctx: &QueryCtx, id: TaskId, link: &str) -> Result<Option<Recommendation>, Error> {
    RECOMMENDED.get(ctx, &(id, link.to_owned()))
}

/// What is recommended answering at `link`, where task itself can post the answer: in this task's own conversation.
pub(crate) fn answerable_here(
    ctx: &QueryCtx,
    id: TaskId,
    link: &str,
) -> Result<Option<Recommended>, Error> {
    let stands = standing(ctx, id, link)?;
    match is_its_own_talk(ctx, id, link)? {
        true => Ok(stands.map(|stands| stands.recommended)),
        false => Ok(None),
    }
}

/// Gives the answer recommended at `link` as the account the task waits for there: posted in the task's conversation, in
/// the lines its card shows, which ends the wait as any post of theirs there does.
pub(crate) fn answer(
    ctx: &ExecCtx,
    id: TaskId,
    to: String,
    read: &Recommended,
    takes: &[String],
) -> Result<(), Error> {
    stored(ctx, id)?;
    let link = address(ctx, to)?;
    let account = ctx.sender_account()?;
    let waits = all(ctx, id)?.into_iter();
    let asked = waits
        .filter(|wait| wait.link == link)
        .find(|wait| crate::waits::asks(wait, account));
    let Some(asked) = asked else {
        return Err(wrong_state(format!(
            "task {id} waits at {link} for no answer of account {account}: it was answered already, or asks someone else"
        )));
    };
    if !is_its_own_talk(ctx, id, &link)? {
        return Err(invalid(format!(
            "what task {id} asks at {link} is answered there: only a question in the task's own conversation is answered by this op"
        )));
    }
    let stands = standing(ctx, id, &link)?;
    if stands.as_ref().map(|stands| &stands.recommended) != Some(read) {
        return Err(stale(format!(
            "{}, which is not the answer you read: read Recommendations again",
            now_standing(&link, stands)
        )));
    }
    let named = |name: &String| read.parts.iter().any(|part| part.name == *name);
    if let Some(unnamed) = takes.iter().find(|name| !named(name)) {
        return Err(invalid(format!("the answer has no part {unnamed:?}")));
    }
    if takes.is_empty() && !read.parts.is_empty() {
        return Err(invalid(
            "an answer in parts takes one of them at least: to take none, answer in words of your own"
                .to_owned(),
        ));
    }
    let lines = read.answered(|part| takes.contains(&part.name));
    crate::discussed::answer(ctx, id, account, asked.at.height, lines);
    Ok(())
}

/// A wait made anew asks another question, so what was recommended for the one before goes with it.
pub(crate) fn forget_over(ctx: &ExecCtx, id: TaskId, before: &[Wait], now: &[Wait]) {
    let asked = |wait: &Wait| (wait.link.clone(), wait.awaited, wait.at);
    let over = |was: &&Wait| !now.iter().any(|wait| asked(wait) == asked(was));
    for wait in before.iter().filter(over) {
        RECOMMENDED.remove(ctx, &(id, wait.link.clone()));
    }
}

pub(crate) fn recommendations(
    ctx: &QueryCtx,
    tasks: &[TaskId],
    page: &PageRequest,
) -> Result<PageResponse<(TaskId, Open<Recommendation>)>, Error> {
    let asked = page
        .listing(ctx, PageRequest::scope_of(&tasks))?
        .slice(tasks)?;
    let mut told = Vec::new();
    for id in asked.items {
        let open = |wait: &Wait| wait.state == WaitState::Waiting;
        for wait in all(ctx, id)?.into_iter().filter(open) {
            let recommendation = RECOMMENDED.get(ctx, &(id, wait.link))?;
            told.extend(recommendation.map(|told| (id, Open::from(told))));
        }
    }
    Ok(PageResponse {
        height: asked.height,
        items: told,
        next: asked.next,
    })
}
