//! A red check or run of a push or a dispatch, told where someone can act on it: at the place its
//! workflow's `notify` names, and, where a change's merge made the pushed commit, in that change's
//! conversation, tagging its author, with the commit the check last passed at there.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Reply};
use conversations_contract::{Address, Notice, Resource, message::Status, namespace};
use forge_ci_contract::Event;
use forge_contract::change_conversation;

use crate::forge;
use crate::runs::{branch, short};
use crate::state::{CHANGE_LANDED_AS, CheckRow, LAST_RUN_PASSED, RunRow, load_run};

pub(crate) struct Red<'a> {
    pub(crate) word: &'a str,
    pub(crate) context: String,
    pub(crate) about: String,
    pub(crate) summary: &'a str,
    pub(crate) log: Option<&'a str>,
    pub(crate) id: String,
    pub(crate) group: String,
}

pub(crate) fn tell(ctx: &ExecCtx, run: &RunRow, red: Red) -> Result<(), Error> {
    let place = match &run.event {
        Event::Push { reference } => branch(reference),
        Event::Dispatch { event_type } => format!("dispatch {event_type}"),
        Event::Opened { .. } | Event::Updated { .. } | Event::Merge { .. } | Event::Trigger => {
            return Ok(());
        }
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
    if let Some(named) = &run.notify {
        let by = run.by.as_ref().and_then(|by| by.account());
        let notice = Notice {
            concerns: by.into_iter().collect(),
            ..notice.clone()
        };
        let at = Resource::new(&named.program, &named.kind, &named.id);
        post(ctx, at, &red.id, notice, None);
    }
    tell_who_landed_it(ctx, run, &red, notice)
}

fn tell_who_landed_it(
    ctx: &ExecCtx,
    run: &RunRow,
    red: &Red,
    mut notice: Notice,
) -> Result<(), Error> {
    let Event::Push { reference } = &run.event else {
        return Ok(());
    };
    let Some((n, author)) = landed(ctx, run, reference)? else {
        return Ok(());
    };
    let on = (run.repo.clone(), reference.clone(), red.context.clone());
    if let Some(newest) = LAST_RUN_PASSED.get(ctx, &on)? {
        let passed_at = load_run(ctx, newest)?.commit;
        let last = format!(". It last passed on {} at {passed_at}", branch(reference));
        notice.detail.push_str(&last);
    }
    notice.concerns = vec![author];
    let at = change_conversation(&forge::program(ctx)?, &run.repo, n);
    post(ctx, at, &red.id, notice, Some(format!("<@{author}>")));
    Ok(())
}

fn landed(
    ctx: &QueryCtx,
    run: &RunRow,
    reference: &[u8],
) -> Result<Option<(u64, AccountNumber)>, Error> {
    let Some(n) = CHANGE_LANDED_AS.get(ctx, &(run.repo.clone(), run.commit.clone()))? else {
        return Ok(None);
    };
    let (change, _) = forge::change(ctx, &run.repo, n)?;
    let landed_here = change.into == reference;
    let author = change.author.account().filter(|_| landed_here);
    Ok(author.map(|author| (n, author)))
}

fn post(ctx: &ExecCtx, at: Resource, id: &str, notice: Notice, text: Option<String>) {
    let line = conversations_contract::Op::Notify {
        at: Address::of(at),
        message_id: namespace::id(&ctx.env().program, id),
        notice,
        by: None,
        text,
    };
    ctx.emit(conversations_contract::PROGRAM, &line, Reply::Wanted);
}

pub(crate) fn passed(ctx: &ExecCtx, run: &RunRow, check: &CheckRow) -> Result<(), Error> {
    let Event::Push { reference } = &run.event else {
        return Ok(());
    };
    let on = (run.repo.clone(), reference.clone(), run.context(check));
    let a_newer_run_passed = LAST_RUN_PASSED
        .get(ctx, &on)?
        .is_some_and(|held| held > run.id);
    if !a_newer_run_passed {
        LAST_RUN_PASSED.put(ctx, &on, &run.id);
    }
    Ok(())
}

pub(crate) fn log_link(log: &str) -> Option<String> {
    if log.contains("://") {
        return Some(log.to_owned());
    }
    let path: Vec<&str> = log.split('/').filter(|part| !part.is_empty()).collect();
    ducklink::path(files_contract::PROGRAM, &path)
}
