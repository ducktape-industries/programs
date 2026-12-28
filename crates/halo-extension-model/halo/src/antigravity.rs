//! A Google Antigravity account on this node: a folder of its own (its seat, a name this node made) that
//! holds Antigravity's program, the sign-in that program keeps and the work it does, all run there by
//! `agy.py` in an env that reaches no other seat. The node keeps one copy of that program, which every
//! sign-in starts from, and puts Google's newest in its place after each page it opened. What is sealed
//! as the account is the seat's name alone. Work is stopped once its row is gone from the chain, or was
//! gone when this node came back; a seat is let go once the chain names its account no more.
use abi::role::halo::{
    Ended, Env, Event, FollowAsk, Isolation, Lock, Opened, ProcessAsk, Scope, Started, Stopped,
    Waited,
};
use contract::handed::{self, Done, Work};
use contract::usage::{self as readings, FULL_IN_MILLIONTHS};
use contract::{Answer, Evidence, Limit, Report, UsageWindow, Use};
use program::{Ctx, Error, invalid};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::accounts::{self, Auth};
use crate::reply::Replying;
use crate::{hosted, taking};

#[cfg(test)]
mod tests;

pub(crate) const FOLLOWED: u32 = 4;
pub(crate) const LEAVING: u32 = 5;
const AGY: &str = include_str!("antigravity/agy.py");
const SEAT: usize = 32;
const PROVEN: [&str; 2] = ["code_challenge=", "code_challenge_method=S256"];
const PROGRAM: &str = "program";
const RAN_OUT: &str = "The sign-in page ran out. Open it again for a new one.";
const NAMES: [&str; 5] = ["name", "display_name", "id", "description", "window"];

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Told {
    Ready(()),
    Program(String),
    Done(Ran),
    Limits(String),
    Jobs(Vec<u64>),
    SignedOut(String),
    Failed(String),
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
struct Ran {
    answer: String,
    error: String,
    patch: String,
    not_done: Vec<String>,
    limits: String,
}

fn made_here(seat: &str) -> Result<(), String> {
    let is_made = seat.len() == SEAT * 2
        && seat
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    match is_made {
        true => Ok(()),
        false => Err("this names no sign-in a node opened".to_owned()),
    }
}

fn env(folder: &str) -> Env {
    env_reading(folder, Vec::new())
}

fn env_reading(folder: &str, opened: Vec<Opened>) -> Env {
    Env {
        scope: Scope {
            folder: format!("{}/{folder}", handed::PROVIDER),
            opened,
        },
        isolation: Isolation::Folder,
    }
}

fn argv(asked: &[&str]) -> Vec<String> {
    let words = ["python3", "-c", AGY].iter().chain(asked);
    words.map(|word| (*word).to_owned()).collect()
}

fn signing(seat: &str) -> String {
    format!("sign-in-{seat}")
}

fn working(call: u64, seat: &str) -> String {
    format!("work-{call}-{seat}")
}

fn told(ended: &Ended) -> Told {
    let said = String::from_utf8_lossy(&ended.stdout);
    let last = said.lines().last().unwrap_or_default();
    serde_json::from_str(last).unwrap_or_else(|_| {
        let words = String::from_utf8_lossy(&ended.stderr);
        let words = words.lines().last().unwrap_or("it said nothing");
        Told::Failed(format!("Antigravity's run on this node broke: {words}"))
    })
}

fn failure(told: Told) -> String {
    match told {
        Told::Failed(why) | Told::SignedOut(why) => why,
        Told::Ready(()) | Told::Program(_) | Told::Done(_) | Told::Limits(_) | Told::Jobs(_) => {
            "Antigravity's run on this node ended out of turn".to_owned()
        }
    }
}

enum Next {
    Asked { ask: String, body: Value },
    Ended(Told),
}

async fn next(ctx: &Ctx, seat: &str, id: u64) -> Result<Next, Error> {
    let next = ProcessAsk::NextIn {
        env: env(seat),
        id,
        every_ms: None,
    };
    match hosted::process(ctx, &next).await? {
        Waited::Ended(ended) => Ok(Next::Ended(told(&ended))),
        Waited::Asked { ask, body } => {
            let asked: Value =
                serde_json::from_slice(&body).map_err(|error| invalid(error.to_string()))?;
            let body = asked.pointer("/query/query").cloned().unwrap_or_default();
            Ok(Next::Asked { ask, body })
        }
        Waited::Beat | Waited::Phase(_) | Waited::Logged { .. } | Waited::KeptFiles(_) => {
            Err(invalid("a seat's command answered as another kind of run"))
        }
    }
}

async fn answered(ctx: &Ctx, seat: &str, id: u64, ask: String, said: Value) -> Result<(), Error> {
    let answer = ProcessAsk::AnswerIn {
        env: env(seat),
        id,
        ask,
        answer: said.to_string().into_bytes(),
    };
    hosted::process(ctx, &answer).await
}

async fn started(ctx: &Ctx, env: Env, name: String, asked: &[&str]) -> Result<Started, Error> {
    let start = ProcessAsk::AskingIn {
        env,
        name,
        argv: argv(asked),
    };
    hosted::process(ctx, &start).await
}

async fn ran(ctx: &Ctx, folder: &str, asked: &[&str]) -> Result<Told, Error> {
    let run = ProcessAsk::RunIn {
        env: env(folder),
        argv: argv(asked),
    };
    let ended: Ended = hosted::process(ctx, &run).await?;
    Ok(told(&ended))
}

/// The page's code goes over the chain, where only the program that opened the page may trade it.
fn proven(url: &str) -> bool {
    PROVEN.iter().all(|part| url.contains(part))
}

/// Opens Google's sign-in page on this node, and leaves the program that opened it waiting for its code.
pub(crate) async fn opened(ctx: &Ctx, seat: &str) -> Result<Result<String, String>, Error> {
    let folder = match ran(ctx, PROGRAM, &["program"]).await? {
        Told::Program(folder) => folder,
        told => return Ok(Err(failure(told))),
    };
    // The folder and not the file: a file put in its place meanwhile is read by the same leave.
    let reading = Opened {
        path: folder.clone(),
        writable: false,
    };
    let env = env_reading(seat, vec![reading]);
    let command = started(ctx, env, signing(seat), &["login", &folder]).await?;
    let (ask, body) = match next(ctx, seat, command.id).await? {
        Next::Ended(told) => return Ok(Err(failure(told))),
        Next::Asked { ask, body } => (ask, body),
    };
    let why = match body.get("opened").and_then(Value::as_str) {
        Some(url) if proven(url) => return Ok(Ok(url.to_owned())),
        Some(_) => {
            "Antigravity opened a page whose code anyone who reads it could use, so it is not taken here"
        }
        None => "Antigravity asked for something before it opened its page",
    };
    answered(ctx, seat, command.id, ask, json!({ "refused": why })).await?;
    Ok(Err(why.to_owned()))
}

/// Fetches Google's newest program for the next sign-in on this node. Nobody waits for it.
pub(crate) async fn renewed(ctx: &Ctx) -> Result<(), Error> {
    match ran(ctx, PROGRAM, &["renew"]).await? {
        Told::Ready(()) => Ok(()),
        told => Err(invalid(failure(told))),
    }
}

/// Gives the page's code to the sign-in this node opened, which is an account once data sharing reads off.
pub(crate) async fn finished(
    ctx: &Ctx,
    seat: &str,
    code: &str,
) -> Result<Result<(), String>, Error> {
    let name = signing(seat);
    let held: Option<Started> = hosted::process(ctx, &ProcessAsk::Held { name }).await?;
    let Some(command) = held else {
        return Ok(Err(RAN_OUT.to_owned()));
    };
    loop {
        match next(ctx, seat, command.id).await? {
            Next::Asked { ask, .. } => {
                let code = json!({ "answered": code });
                answered(ctx, seat, command.id, ask, code).await?;
            }
            Next::Ended(Told::Ready(())) => return Ok(Ok(())),
            Next::Ended(told) => return Ok(Err(failure(told))),
        }
    }
}

pub(crate) fn leaving(program: &str) -> FollowAsk {
    FollowAsk {
        id: LEAVING,
        program: program.to_owned(),
        prefixes: vec![model::NUMBER.prefix().as_bytes().to_vec()],
    }
}

async fn forgotten(ctx: &Ctx, seat: &str) -> Result<(), Error> {
    made_here(seat).map_err(invalid)?;
    for call in strays(ctx, seat, &[]).await? {
        stop(ctx, seat, call).await?;
    }
    match ran(ctx, seat, &["forget"]).await? {
        Told::Ready(()) => Ok(()),
        told => Err(invalid(failure(told))),
    }
}

/// Lets go of each seat whose registration the chain replaced or removed. Its commands run outside
/// HOLD, so they hold up no other account, and its account leaves the secret only once they went well:
/// a seat that cannot be let go now is tried again as registrations change or this node comes back.
pub(crate) async fn left(ctx: &Ctx) -> Result<(), Error> {
    let mut gone = Vec::new();
    let mut failed = Ok(());
    for account in accounts::kept(ctx).await? {
        let (Some(seat), Some(id)) = (account.seat(), account.registered()) else {
            continue;
        };
        // The lock comes after the secret and before the chain's row, which is then no older than it.
        if hosted::lock(ctx, seat).await? == Lock::Busy {
            continue;
        }
        if taking::registration(ctx, &id.key())? == id {
            hosted::unlock(ctx, seat).await?;
            continue;
        }
        match forgotten(ctx, seat).await {
            Ok(()) => gone.push(id),
            Err(error) => failed = failed.and(Err(error)),
        }
    }
    if !gone.is_empty() {
        hosted::hold(ctx).await?;
        let mut kept = accounts::kept(ctx).await?;
        kept.retain(|account| account.registered().is_none_or(|id| !gone.contains(&id)));
        accounts::keep_all(ctx, &kept).await?;
    }
    failed
}

pub(crate) async fn usage(ctx: &Ctx, seat: &str) -> Result<Vec<UsageWindow>, String> {
    made_here(seat)?;
    match ran(ctx, seat, &["usage"]).await {
        Ok(Told::Limits(limits)) => windows(&limits),
        Ok(told) => Err(failure(told)),
        Err(error) => Err(error.message),
    }
}

/// One limit as `agy usage --json` lists it, with the words that stand over it.
struct Bucket {
    group: String,
    name: String,
    window: UsageWindow,
}

fn period(words: &str) -> Option<&'static str> {
    let is_weekly = words.contains("week") || words.contains("7d");
    let is_hourly = words.contains("5h") || words.contains("hour");
    match (is_weekly, is_hourly) {
        (true, _) => Some("seven_day"),
        (false, true) => Some("five_hour"),
        (false, false) => None,
    }
}

fn buckets(value: &Value, over: &str, found: &mut Vec<Bucket>) {
    let named = |entry: &Value| {
        let words = NAMES
            .iter()
            .filter_map(|name| entry.get(*name)?.as_str().map(str::to_lowercase));
        words.collect::<Vec<_>>().join(" ")
    };
    let left = value.get("remaining_fraction").and_then(Value::as_f64);
    if let Some(left) = left {
        let words = named(value);
        let used = (1. - left.clamp(0., 1.)) * FULL_IN_MILLIONTHS as f64;
        let reset = value.get("reset_time").and_then(Value::as_str);
        found.push(Bucket {
            group: format!("{over} {words}"),
            name: period(&words).map_or(words, str::to_owned),
            window: UsageWindow {
                name: String::new(),
                used: used.round() as u64,
                reset: reset.and_then(readings::unix_ms).unwrap_or(0),
            },
        });
        return;
    }
    let over = format!("{over} {}", named(value));
    match value {
        Value::Object(fields) => fields
            .values()
            .for_each(|field| buckets(field, &over, found)),
        Value::Array(entries) => entries
            .iter()
            .for_each(|entry| buckets(entry, &over, found)),
        _ => {}
    }
}

/// The limits of the group of Gemini models, the one the work spends, named as model names a period.
fn windows(limits: &str) -> Result<Vec<UsageWindow>, String> {
    let unread = || {
        let said: String = limits.chars().take(600).collect();
        format!("Antigravity named no limit of its Gemini models: {said}")
    };
    let value: Value = serde_json::from_str(limits).map_err(|_| unread())?;
    let mut found = Vec::new();
    buckets(&value, "", &mut found);
    let gemini = found.into_iter().filter(|b| b.group.contains("gemini"));
    let windows: Vec<UsageWindow> = gemini
        .map(|bucket| UsageWindow {
            name: bucket.name,
            ..bucket.window
        })
        .collect();
    match windows.is_empty() {
        true => Err(unread()),
        false => Ok(windows),
    }
}

/// What a run comes to: a spent limit is read off the limits themselves, never guessed from an error's
/// words, and a run cut short by anything else fails with its reason.
fn reported(told: Told, now_ms: u64) -> Report {
    let mut evidence = Evidence {
        outcome: Use::Unconfirmed,
        windows: Vec::new(),
        at: now_ms,
    };
    let ran = match told {
        Told::SignedOut(why) => return Report::Refused { why },
        Told::Done(ran) => ran,
        told => return Report::Answer(Answer::Failed(failure(told)), evidence),
    };
    evidence.windows = windows(&ran.limits).unwrap_or_default();
    if ran.error.is_empty() {
        evidence.outcome = Use::Completed;
        let done = Done {
            answer: ran.answer,
            patch: ran.patch,
            not_done: ran.not_done,
        };
        return Report::Answer(Answer::Output(abi::encode(&done)), evidence);
    }
    match readings::full_until(&evidence.windows, now_ms) {
        Some(until) => Report::LimitedBy {
            until: (until != u64::MAX).then_some(until),
            limit: Limit {
                item: None,
                said: ran.error,
            },
            evidence,
        },
        None => Report::Answer(Answer::Failed(ran.error), evidence),
    }
}

fn wanted(ctx: &Ctx, call: u64) -> Result<Option<Work>, Error> {
    model::WORKS.row_of(ctx, &ctx.env().program, &call)
}

async fn worked(ctx: &Ctx, seat: &str, call: u64, work: &Work) -> Result<Told, Error> {
    let command = started(ctx, env(seat), working(call, seat), &["work"]).await?;
    if wanted(ctx, call)?.is_none() {
        stop(ctx, seat, call).await?;
    }
    let mut to_hand = Some(json!({
        "id": call,
        "prompt": work.prompt,
        "model": work.model,
        "code": work.code.as_ref().map(|code| json!({
            "remote": code.remote,
            "node": code.node,
            "commit": code.commit,
        })),
    }));
    loop {
        match next(ctx, seat, command.id).await? {
            Next::Ended(told) => return Ok(told),
            Next::Asked { ask, .. } => {
                let said = match to_hand.take() {
                    Some(work) => json!({ "answered": work }),
                    None => json!({ "refused": "handed work asks this network for nothing" }),
                };
                answered(ctx, seat, command.id, ask, said).await?;
            }
        }
    }
}

pub(crate) async fn work(ctx: &Ctx, replying: &Replying) -> Result<(), Error> {
    let call = replying.attempt.call;
    let Some(work) = wanted(ctx, call)? else {
        return Ok(());
    };
    let account = accounts::named(ctx, &replying.attempt.account).await?;
    let report = match account.map(|account| account.auth) {
        Some(Auth::Kept { seat }) => match worked(ctx, &seat, call, &work).await {
            Ok(told) => reported(told, ctx.env().time),
            Err(error) => reported(Told::Failed(error.message), ctx.env().time),
        },
        _ => Report::Unsent {
            why: "this node holds no such Antigravity sign-in".to_owned(),
            gone: true,
        },
    };
    hosted::land(ctx, &replying.report(report)).await.map(drop)
}

pub(crate) fn following(program: &str) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![model::WORKS.prefix().as_bytes().to_vec()],
    }
}

/// The calls whose rows the event says stand, or are gone.
fn rows(event: &Event, standing: bool) -> Result<Vec<u64>, Error> {
    let written = halo_queue::written(event, FOLLOWED).unwrap_or_default();
    let meant = written
        .into_iter()
        .filter(|(_, stands)| *stands == standing);
    meant.map(|(key, _)| model::WORKS.key_of(&key)).collect()
}

async fn stop(ctx: &Ctx, seat: &str, call: u64) -> Result<bool, Error> {
    let name = working(call, seat);
    let held: Option<Started> = hosted::process(ctx, &ProcessAsk::Held { name }).await?;
    let Some(command) = held else {
        return Ok(false);
    };
    let stop = ProcessAsk::StopIn {
        env: env(seat),
        id: command.id,
    };
    let _: Option<Stopped> = hosted::process(ctx, &stop).await?;
    Ok(true)
}

async fn cleared(ctx: &Ctx, seat: &str, call: u64) -> Result<(), Error> {
    match ran(ctx, seat, &["clear", &call.to_string()]).await? {
        Told::Ready(()) => Ok(()),
        told => Err(invalid(failure(told))),
    }
}

/// The work this seat still has a folder for and no row stands for: its row went while this node was away.
async fn strays(ctx: &Ctx, seat: &str, standing: &[u64]) -> Result<Vec<u64>, Error> {
    match ran(ctx, seat, &["jobs"]).await? {
        Told::Jobs(mut jobs) => {
            jobs.retain(|call| !standing.contains(call));
            Ok(jobs)
        }
        told => Err(invalid(failure(told))),
    }
}

pub(crate) async fn stopped(ctx: &Ctx, event: &Event) -> Result<(), Error> {
    let came_back = matches!(event, Event::Seeded { .. });
    let rows = rows(event, came_back)?;
    if rows.is_empty() && !came_back {
        return Ok(());
    }
    for account in accounts::kept(ctx).await? {
        let Auth::Kept { seat } = account.auth else {
            continue;
        };
        if came_back {
            for call in strays(ctx, &seat, &rows).await? {
                stop(ctx, &seat, call).await?;
                cleared(ctx, &seat, call).await?;
            }
            continue;
        }
        for call in &rows {
            if stop(ctx, &seat, *call).await? {
                cleared(ctx, &seat, *call).await?;
            }
        }
    }
    Ok(())
}
