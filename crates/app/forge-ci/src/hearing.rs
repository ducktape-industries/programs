//! Where workflow files listen. The files of a repository's default branch are read for it as that
//! branch moves and as the repository is turned on; the first file at an address subscribes there and
//! the last lets it go. What is announced is only taken down as it comes, since it spends what its
//! announcer has, and starts its files a block later at the branch's newest commit. A file's row says
//! what its newest ended run came to, and since when an announcement has had none.
use std::collections::BTreeSet;

use ::program::within::filled_by;
use ::program::{Error, ExecCtx, QueryCtx, Reply};
use abi::open::Open;
use forge_ci_contract::{Event, Listener, ListensAt, Op, PageRequest, PageResponse, State};
use scheduler_role::{Op as Booking, RunRefused, When};
use store::ends::{Said, WaitEnd, asked};
use subscriber_trait::{Announcement, canonical, lineage, program_of, under};
use subscriptions_trait::{Hears, seated, subscribe, unsubscribe};

use crate::checks::{ended_all, newest_attempts};
use crate::events::in_its_own_run;
use crate::forge::File;
use crate::runs::{self, Started};
use crate::state::{
    ENROLLED, HeardAt, LISTENERS, LISTENERS_AMISS, LISTENERS_AT, LISTENERS_BOOKED, ListenerRow,
    NAMES, RunRow, Spoke, Unanswered, load_run, of_run,
};
use crate::workflow::Workflow;
use crate::{forge, own_account};

type ItsFile = (String, String);

fn of(run: &RunRow) -> ItsFile {
    (run.repo.clone(), run.workflow.clone())
}

fn kept(ctx: &QueryCtx, address: &str) -> Result<String, Error> {
    let program = ctx.runs_as(&program_of(address).unwrap_or_default())?;
    let kept = under(address, &NAMES.stored(ctx, &program)?);
    Ok(kept.unwrap_or_else(|| address.to_owned()))
}

fn now(ctx: &QueryCtx, path: &str) -> Result<String, Error> {
    let program = NAMES.now(ctx, &program_of(path).unwrap_or_default())?;
    Ok(under(path, &program).unwrap_or_else(|| path.to_owned()))
}

/// Refuses an address where the file's own runs announce, since each would start the next.
pub(crate) fn starts_no_loop(ctx: &QueryCtx, workflow: &Workflow) -> Result<(), String> {
    for address in &workflow.announced {
        let moved = moved_by_its_runs(ctx, address).map_err(|refused| refused.message)?;
        if let Some(what) = moved {
            return Err(format!(
                "on.announced names {address}, where {what}, so each run of this file would start the next"
            ));
        }
    }
    Ok(())
}

fn moved_by_its_runs(ctx: &QueryCtx, address: &str) -> Result<Option<&'static str>, Error> {
    let Some(address) = canonical(ctx, address)? else {
        return Ok(None);
    };
    let me = &ctx.env().program;
    let program = program_of(&address);
    if program.as_ref() == Some(me) {
        return Ok(Some("forge-ci announces each check"));
    }
    if program == Some(forge::program(ctx)?) {
        return Ok(Some("forge announces how each check stands"));
    }
    if program.is_some() && program == filled_by::<runner_trait::Op>(ctx) {
        return Ok(Some("whoever runs the checks announces each run"));
    }
    let is_above =
        |one: &String, other: &String| lineage(other).is_some_and(|above| above.contains(one));
    let logs = files_trait::link(ctx, &format!("/home/{me}"));
    let holds_logs =
        logs.is_some_and(|logs| is_above(&logs, &address) || is_above(&address, &logs));
    Ok(holds_logs.then_some("each check's log is kept"))
}

fn why_nothing_comes(ctx: &QueryCtx, address: &str) -> Result<Option<String>, Error> {
    let Some((program, tail)) = ducklink::parts(address) else {
        return Ok(None);
    };
    let said = match asked(ctx, &ctx.runs_as(&program)?, tail) {
        Ok(said) => said,
        Err(refused) => return Ok(Some(refused.message)),
    };
    Ok(match said {
        Said::Ends(WaitEnd::Comes | WaitEnd::AnAct) => None,
        Said::Ends(WaitEnd::Came { text }) => Some(format!("what came there is over: {text}")),
        Said::Never => Some(format!("{program} says that nothing comes there")),
        Said::Unsaid => Some(format!(
            "no program runs here as {program}, or its code says of no address what comes there"
        )),
    })
}

/// Takes down where the files a default branch holds now listen. One that no longer reads listens on
/// where it did, and its run says that it does not read.
pub(crate) fn follow(ctx: &ExecCtx, repo: &str, files: &[File]) -> Result<(), Error> {
    for file in listening(ctx, repo)? {
        let held = files.iter().find(|held| held.name == file);
        let listens_on = held.is_some_and(|held| match &held.workflow {
            Ok(workflow) => !workflow.announced.is_empty(),
            Err(_) => true,
        });
        if !listens_on {
            forget(ctx, repo, &file)?;
        }
    }
    for File { name, workflow } in files {
        match workflow {
            Ok(workflow) if !workflow.announced.is_empty() => listen(ctx, repo, name, workflow)?,
            _ => {}
        }
    }
    Ok(())
}

fn listening(ctx: &QueryCtx, repo: &str) -> Result<Vec<String>, Error> {
    let of_repo = LISTENERS.prefix_of(&repo.to_owned());
    let files = LISTENERS.scan(ctx, of_repo)?.into_iter();
    Ok(files.map(|((_, file), _)| file).collect())
}

fn listen(ctx: &ExecCtx, repo: &str, file: &str, workflow: &Workflow) -> Result<(), Error> {
    let file = (repo.to_owned(), file.to_owned());
    let before = LISTENERS.get(ctx, &file)?.unwrap_or_default();
    let mut hears = Vec::new();
    for address in &workflow.announced {
        let path = kept(ctx, address)?;
        let silent = match seated(ctx) {
            Some(_) => {
                hear(ctx, &path, &file)?;
                why_nothing_comes(ctx, address)?
            }
            None => Some("no program fills this network's subscriptions role".to_owned()),
        };
        hears.push(HeardAt {
            address: address.clone(),
            path,
            silent,
        });
    }
    for at in &before.hears {
        let still_heard = hears.iter().any(|now| now.path == at.path);
        if !still_heard {
            leave(ctx, &at.path, &file)?;
        }
    }
    let row = ListenerRow {
        name: workflow.name.clone(),
        hears,
        ..before
    };
    put(ctx, &file, &row);
    Ok(())
}

fn put(ctx: &ExecCtx, file: &ItsFile, row: &ListenerRow) {
    let is_amiss = row.is_red() || !row.unanswered.is_empty();
    match is_amiss {
        true => LISTENERS_AMISS.insert(ctx, file),
        false => LISTENERS_AMISS.remove(ctx, file),
    }
    LISTENERS.put(ctx, file, row);
}

fn is_heard(ctx: &QueryCtx, path: &str) -> Result<bool, Error> {
    let first = LISTENERS_AT.prefix_of(&path.to_owned()).limit(1);
    Ok(!LISTENERS_AT.scan(ctx, first)?.is_empty())
}

fn hear(ctx: &ExecCtx, path: &str, (repo, file): &ItsFile) -> Result<(), Error> {
    if !is_heard(ctx, path)? {
        subscribe(ctx, now(ctx, path)?, Hears::WhatAnyoneMayRead)?;
    }
    LISTENERS_AT.insert(ctx, &(path.to_owned(), repo.clone(), file.clone()));
    Ok(())
}

fn leave(ctx: &ExecCtx, path: &str, (repo, file): &ItsFile) -> Result<(), Error> {
    LISTENERS_AT.remove(ctx, &(path.to_owned(), repo.clone(), file.clone()));
    if !is_heard(ctx, path)? {
        unsubscribe(ctx, now(ctx, path)?);
    }
    Ok(())
}

fn forget(ctx: &ExecCtx, repo: &str, file: &str) -> Result<(), Error> {
    let file = (repo.to_owned(), file.to_owned());
    let Some(row) = LISTENERS.get(ctx, &file)? else {
        return Ok(());
    };
    LISTENERS.remove(ctx, &file);
    LISTENERS_AMISS.remove(ctx, &file);
    for at in &row.hears {
        leave(ctx, &at.path, &file)?;
    }
    Ok(())
}

pub(crate) fn turned_off(ctx: &ExecCtx, repo: &str) -> Result<(), Error> {
    for file in listening(ctx, repo)? {
        forget(ctx, repo, &file)?;
    }
    Ok(())
}

/// Takes down an announcement for each file it reaches. What forge-ci did itself starts nothing: a
/// red run told in a conversation a file listens to would otherwise start that file again.
pub(crate) fn announced(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    if activity.by == Some(own_account(ctx)?) {
        return Ok(());
    }
    let mut paths = BTreeSet::new();
    for address in &activity.addresses {
        paths.extend(lineage(&kept(ctx, address)?).unwrap_or_default());
    }
    let mut starts = BTreeSet::new();
    for path in paths {
        for (_, repo, file) in LISTENERS_AT.scan(ctx, LISTENERS_AT.prefix_of(&path))? {
            let file = (repo, file);
            let address = came(ctx, &file, &path, activity.closed)?;
            starts.extend(address.map(|address| (file.0, address)));
        }
    }
    for (repo, address) in starts {
        book(ctx, repo, address)?;
    }
    Ok(())
}

/// Notes that an announcement came for a file at one of its paths, and answers its address there. One
/// that closes may be the last, so the address's program is asked whether more comes.
fn came(ctx: &ExecCtx, file: &ItsFile, path: &str, closes: bool) -> Result<Option<String>, Error> {
    let Some(mut row) = LISTENERS.get(ctx, file)? else {
        return Ok(None);
    };
    let Some(at) = row.hears.iter_mut().find(|at| at.path == path) else {
        return Ok(None);
    };
    at.silent = match closes {
        true => why_nothing_comes(ctx, &at.address)?,
        false => None,
    };
    let address = at.address.clone();
    let one_waits_for_its_run = row.unanswered.iter().any(|one| one.run.is_none());
    if !one_waits_for_its_run {
        let since = ctx.env().time;
        row.unanswered.push(Unanswered { since, run: None });
    }
    put(ctx, file, &row);
    Ok(Some(address))
}

fn book(ctx: &ExecCtx, repo: String, address: String) -> Result<(), Error> {
    let next_block = ctx.env().height + 1;
    let start = (repo, address);
    if LISTENERS_BOOKED.get(ctx, &start)? == Some(next_block) {
        return Ok(());
    }
    LISTENERS_BOOKED.put(ctx, &start, &next_block);
    let (repo, address) = start;
    let told = RunRefused::told_as(|refused| Op::NotStarted {
        repo: repo.clone(),
        address: address.clone(),
        refused,
    });
    let booking = Booking::Book {
        when: When::Height(next_block),
        target: ctx.env().program.clone(),
        payload: abi::encode(&Op::StartAnnounced { repo, address }),
        told: Some(told),
    };
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.emit(scheduler, &booking, Reply::None);
    Ok(())
}

fn no_longer_booked(ctx: &ExecCtx, repo: &str, address: &str) -> Result<(), Error> {
    let start = (repo.to_owned(), address.to_owned());
    let has_come = |height: u64| height <= ctx.env().height;
    if LISTENERS_BOOKED.get(ctx, &start)?.is_some_and(has_come) {
        LISTENERS_BOOKED.remove(ctx, &start);
    }
    Ok(())
}

fn started_by(ctx: &QueryCtx, repo: &str, address: &str) -> Result<Option<Started>, Error> {
    let address = address.to_owned();
    let newest = forge::newest(ctx, repo)?;
    Ok(newest.map(|commit| Started::new(repo, &commit, Event::Announced { address }, None)))
}

pub(crate) fn start(ctx: &ExecCtx, repo: &str, address: &str) -> Result<(), Error> {
    in_its_own_run(ctx)?;
    no_longer_booked(ctx, repo, address)?;
    if !ENROLLED.has(ctx, &repo.to_owned()) {
        return Ok(());
    }
    let Some(started) = started_by(ctx, repo, address)? else {
        return Ok(());
    };
    runs::start(ctx, &started).map(drop)
}

pub(crate) fn not_started(
    ctx: &ExecCtx,
    repo: &str,
    address: &str,
    refused: &RunRefused,
) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.sent_by(&scheduler)?;
    no_longer_booked(ctx, repo, address)?;
    let Some(started) = started_by(ctx, repo, address)? else {
        return Ok(());
    };
    let why = &refused.refusal.sentence;
    for file in listening(ctx, repo)? {
        let row = LISTENERS.get(ctx, &(repo.to_owned(), file.clone()))?;
        let listens_there = row.is_some_and(|row| row.hears.iter().any(|at| at.address == address));
        if listens_there {
            let run = runs::broken(ctx, &started, &file, vec![file.clone()], None, why.clone())?;
            answered_by(ctx, run)?;
        }
    }
    Ok(())
}

/// What waits for a run of a file waits for this one: what came since the last one was made, and what
/// waited for one that has given way.
pub(crate) fn answered_by(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let run = load_run(ctx, id)?;
    if !speaks_for_its_file(ctx, &run)? {
        return Ok(());
    }
    let Some(mut row) = LISTENERS.get(ctx, &of(&run))? else {
        return Ok(());
    };
    let mut wait_on = Vec::new();
    let mut since = None;
    for one in row.unanswered {
        let another_goes = match one.run {
            Some(other) if other != id => !ended_all(&of_run(ctx, other)?),
            _ => false,
        };
        match another_goes {
            true => wait_on.push(one),
            false => since = Some(since.map_or(one.since, |first: u64| first.min(one.since))),
        }
    }
    let has_ended = ended_all(&of_run(ctx, id)?);
    let waits = since.filter(|_| !has_ended);
    wait_on.extend(waits.map(|since| Unanswered {
        since,
        run: Some(id),
    }));
    row.unanswered = wait_on;
    put(ctx, &of(&run), &row);
    Ok(())
}

/// Whether what a run says is what its file says now, which the row and its figures tell.
pub(crate) fn speaks_for_its_file(ctx: &QueryCtx, run: &RunRow) -> Result<bool, Error> {
    if !LISTENERS.has(ctx, &of(run)) {
        return Ok(false);
    }
    match &run.event {
        Event::Announced { .. } => Ok(true),
        Event::Push { reference } => Ok(*reference == forge::default_branch(ctx, &run.repo)?),
        _ => Ok(false),
    }
}

/// Whether an ended run is red, or nothing where it goes on or gave way.
fn verdict(ctx: &QueryCtx, run: &RunRow) -> Result<Option<bool>, Error> {
    if run.error.is_some() {
        return Ok(Some(true));
    }
    let checks = of_run(ctx, run.id)?;
    let states: Vec<State> = newest_attempts(&checks).map(|check| check.state).collect();
    let is_red = |state: &State| matches!(state, State::Failed | State::Errored);
    let has_passed = states.iter().all(|state| *state == State::Passed);
    Ok(match ended_all(&checks) {
        true if states.iter().any(is_red) => Some(true),
        true if has_passed => Some(false),
        _ => None,
    })
}

/// Takes down what a run that moved comes to, in the row of its file.
pub(crate) fn run_moved(ctx: &ExecCtx, run: &RunRow) -> Result<(), Error> {
    if !speaks_for_its_file(ctx, run)? {
        return Ok(());
    }
    let (Some(red), Some(mut row)) = (verdict(ctx, run)?, LISTENERS.get(ctx, &of(run))?) else {
        return Ok(());
    };
    let waits_on = |one: &Unanswered| one.run.is_none_or(|awaited| awaited > run.id);
    row.unanswered.retain(waits_on);
    let is_newest = row.spoke.as_ref().is_none_or(|spoke| spoke.run <= run.id);
    if is_newest {
        row.spoke = Some(Spoke { run: run.id, red });
    }
    put(ctx, &of(run), &row);
    Ok(())
}

pub(crate) fn listeners(
    ctx: &QueryCtx,
    amiss: bool,
    page: &PageRequest,
) -> Result<PageResponse<Open<Listener>>, Error> {
    match amiss {
        true => LISTENERS_AMISS.range(ctx, page)?.try_map(|file| {
            let row = LISTENERS.get(ctx, &file)?.unwrap_or_default();
            Ok(shown(file, row))
        }),
        false => LISTENERS
            .range(ctx, page)?
            .try_map(|(file, row)| Ok(shown(file, row))),
    }
}

fn shown((repo, workflow): ItsFile, row: ListenerRow) -> Open<Listener> {
    let red = row.is_red();
    let unanswered = row.unanswered.iter().map(|one| one.since).min();
    let addresses = row.hears.into_iter().map(|at| ListensAt {
        address: at.address,
        silent: at.silent,
    });
    Open::from(Listener {
        file: format!("{repo} {workflow}"),
        repo,
        workflow,
        name: row.name,
        addresses: addresses.collect(),
        run: row.spoke.map(|spoke| spoke.run),
        red,
        unanswered,
    })
}
