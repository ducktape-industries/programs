//! A red check or run of a push or a dispatch, told where someone can act on it: in the room its
//! workflow's `notify.channel` names, and, where a change's merge made the pushed commit, in that
//! change's conversation, tagging its author, with the commit the check last passed at there.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Reply};
use conversations_contract::message::Status;
use conversations_contract::{Address, Notice};

use super::{branch, context, load_run, short};
use crate::conversation::change_conversation;
use crate::state::{CI_LANDED, CI_PASSED, load_change};
use crate::{CiCheck, CiEvent, CiRun};

pub(super) struct Red<'a> {
    pub(super) word: &'a str,
    pub(super) context: String,
    pub(super) about: String,
    pub(super) summary: &'a str,
    pub(super) log: Option<&'a str>,
    pub(super) message_id: String,
    pub(super) group: String,
}

pub(super) fn tell(ctx: &ExecCtx, run: &CiRun, red: Red) -> Result<(), Error> {
    let place = match &run.event {
        CiEvent::Push { reference } => branch(reference),
        CiEvent::Dispatch { event_type } => format!("dispatch {event_type}"),
        CiEvent::Opened { .. }
        | CiEvent::Updated { .. }
        | CiEvent::Merge { .. }
        | CiEvent::Manual => return Ok(()),
    };
    let workflow = run.name.as_deref().unwrap_or(&run.workflow);
    let mut detail = format!("{} at {}: {}", red.word, short(&run.commit), red.about);
    if !red.summary.is_empty() {
        detail.push_str(&format!(". {}", red.summary));
    }
    let notice = Notice {
        kind: "check".into(),
        group: red.group.clone(),
        subject: format!("{workflow} on {} {place}", run.repo),
        link: red.log.and_then(log_link),
        status: Status::Failed,
        detail,
        concerns: Vec::new(),
    };
    if let Some(channel) = &run.notify {
        let by = run.by.as_ref().and_then(|by| by.account());
        let notice = Notice {
            concerns: by.into_iter().collect(),
            ..notice.clone()
        };
        let room = Address::of(chat_contract::room(channel));
        post(ctx, room, red.message_id.clone(), notice, None);
    }
    tell_who_landed_it(ctx, run, &red, notice)
}

fn tell_who_landed_it(
    ctx: &ExecCtx,
    run: &CiRun,
    red: &Red,
    mut notice: Notice,
) -> Result<(), Error> {
    let CiEvent::Push { reference } = &run.event else {
        return Ok(());
    };
    let Some((n, author)) = landed(ctx, run, reference)? else {
        return Ok(());
    };
    let on = (run.repo.clone(), reference.clone(), red.context.clone());
    if let Some(newest) = CI_PASSED.get(ctx, &on)? {
        let passed_at = load_run(ctx, newest)?.commit;
        let last = format!(". It last passed on {} at {passed_at}", branch(reference));
        notice.detail.push_str(&last);
    }
    notice.concerns = vec![author];
    let program = &ctx.env().program;
    let at = Address::of(change_conversation(program, &run.repo, n));
    let message_id = conversations_contract::namespace::id(program, &red.message_id);
    post(ctx, at, message_id, notice, Some(format!("<@{author}>")));
    Ok(())
}

fn landed(
    ctx: &QueryCtx,
    run: &CiRun,
    reference: &[u8],
) -> Result<Option<(u64, AccountNumber)>, Error> {
    let Some(n) = CI_LANDED.get(ctx, &(run.repo.clone(), run.commit.clone()))? else {
        return Ok(None);
    };
    let change = load_change(ctx, &run.repo, n)?;
    let landed_here = change.into == reference;
    let author = change.author.account().filter(|_| landed_here);
    Ok(author.map(|author| (n, author)))
}

fn post(ctx: &ExecCtx, at: Address, message_id: String, notice: Notice, text: Option<String>) {
    let line = conversations_contract::Op::Notify {
        at,
        message_id,
        notice,
        by: None,
        text,
    };
    ctx.emit(conversations_contract::PROGRAM, &line, Reply::Wanted);
}

pub(super) fn passed(ctx: &ExecCtx, check: &CiCheck) -> Result<(), Error> {
    let run = load_run(ctx, check.run)?;
    let CiEvent::Push { reference } = run.event else {
        return Ok(());
    };
    let on = (run.repo, reference, context(check));
    let a_newer_run_passed = CI_PASSED.get(ctx, &on)?.is_some_and(|held| held > run.id);
    if !a_newer_run_passed {
        CI_PASSED.put(ctx, &on, &run.id);
    }
    Ok(())
}

fn log_link(log: &str) -> Option<String> {
    if log.contains("://") {
        return Some(log.to_owned());
    }
    let path: Vec<&str> = log.split('/').filter(|part| !part.is_empty()).collect();
    ducklink::path(files_contract::PROGRAM, &path)
}
