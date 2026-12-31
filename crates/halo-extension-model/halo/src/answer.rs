//! One call answered: harness's ask read from its parts, fitted to who reads it now, written by the
//! program that calls its provider, sent as the account model named, and its answer read back by that
//! program, a streamed one's events sent as they come, and those of one whose words are encrypted once it
//! ended (`holding`); a call limited, refused or never sent goes back to model to hand on. A key just added is shown
//! to its provider by the one ask that costs nothing.
use abi::role::halo::http::{Head, Opened, Response};
use abi::{BLOCK_BYTES, Blob, BlobId};
use contract::{Ask, Evidence, Limit, Report, UsageWindow, Use, usage};
use model_adapter_trait::fit::{self, Plains, Reader};
use model_adapter_trait::summary::public_counts;
use model_adapter_trait::{
    Answer, Ask as Asked, Call, Json, Piece, Told, Window, Written, json, read_json,
};
use model_wire::budget::ACCOUNT;
use model_wire::forming::Forming;
use model_wire::pace::{self, Pace};
use model_wire::{
    Class, Event, Failure, LISTED, MODELS, Request, SUMMARY, SummaryEvent, TURN, Target,
    summary_sse,
};
use program::{Ctx, Error, capacity, invalid};
use turn_words::of_whole;

use crate::accounts::{self, Account, Auth};
use crate::adapting::{self, Adapter};
use crate::files;
use crate::hosted;
use crate::kept::kept;
use crate::reply::Replying;
use crate::sending::{self, Sent, sent};

const EVENT_STREAM: &str = "text/event-stream";
const JSON: &str = "application/json";
const READ: u16 = 200;
const MALFORMED: u16 = 400;
const UNANSWERED: u16 = 502;
const UNAUTHORIZED: u16 = 401;
const LIMITED: u16 = 429;
const UNRELAYED: [&str; 6] = [
    pace::HEADER,
    "content-length",
    "content-type",
    "content-encoding",
    "transfer-encoding",
    "connection",
];

#[derive(Debug)]
pub(crate) struct Asking {
    pub(crate) ask: Asked,
    pub(crate) request: Request,
    pub(crate) events: bool,
}

impl Asking {
    pub(crate) fn of(head: &Head, body: &[u8]) -> Result<Asking, Failure> {
        let path = head.target.split('?').next().unwrap_or_default();
        let ask = match (path, path.strip_prefix(MODELS)) {
            (TURN, _) => Asked::Turn,
            (SUMMARY, _) => Asked::Summary,
            (LISTED, _) => Asked::Models,
            (_, Some(model)) => Asked::Model {
                name: model.to_owned(),
            },
            (_, None) => {
                let words = format!("nothing answers {path} in the harness wire");
                return Err(Failure::new(Class::Wire, words));
            }
        };
        let request = match ask {
            Asked::Turn | Asked::Summary => serde_json::from_slice(body).map_err(|error| {
                let words = format!("the request is not the harness wire: {error}");
                Failure::new(Class::Wire, words)
            })?,
            _ => Request::default(),
        };
        if ask == Asked::Summary {
            unblank(&request)?;
        }
        let events = head.headers.iter().any(|(name, value)| {
            let accepts = name.eq_ignore_ascii_case("accept");
            accepts && value.contains(EVENT_STREAM)
        });
        Ok(Asking {
            ask,
            request,
            events,
        })
    }

    fn holds_a_conversation(&self) -> bool {
        matches!(self.ask, Asked::Turn | Asked::Summary)
    }
}

fn unblank(asked: &Request) -> Result<(), Failure> {
    let instruction = asked.compaction_instruction.as_deref();
    match instruction.is_some_and(|instruction| instruction.trim().is_empty()) {
        true => {
            let words = "compaction_instruction must not be blank";
            Err(Failure::new(Class::Wire, words))
        }
        false => Ok(()),
    }
}

fn response(
    status: u16,
    mut headers: Vec<(String, String)>,
    kind: &str,
    body: Vec<u8>,
) -> Response {
    headers.push(("content-type".to_owned(), kind.to_owned()));
    Response {
        status,
        headers,
        body,
    }
}

/// An answer that is neither a turn nor a summary: of a request whose words are encrypted how it failed,
/// without what was said of that, which may repeat them.
fn told(replying: &Replying, status: u16, headers: Vec<(String, String)>, body: Json) -> Response {
    let body = match replying.words {
        Some(_) => json(&of_whole(&body)),
        None => body,
    };
    response(status, headers, JSON, body)
}

pub(crate) async fn parts(ctx: &Ctx, ask: &Ask) -> Result<Vec<u8>, String> {
    let read = hosted::blobs(ctx, ask.body.clone()).await;
    let read = read.map_err(|error| error.message.to_string())?;
    body_of(&ask.body, read)
}

pub(crate) fn body_of(parts: &[BlobId], read: Vec<Option<Blob>>) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    for (part, blob) in parts.iter().zip(read) {
        let Some(blob) = blob else {
            return Err(format!(
                "part {} is not held on this node",
                abi::hex(part.digest())
            ));
        };
        bytes.extend(blob.body);
    }
    Ok(bytes)
}

pub(crate) fn windows(limits: Vec<Window>) -> Vec<UsageWindow> {
    let windows = limits.into_iter().map(|limit| UsageWindow {
        name: limit.name,
        used: limit.used,
        reset: limit.reset,
    });
    usage::reported(windows.collect())
}

/// The conversation as the one who answers it now is asked it: what another sealed or cited in it goes
/// as the words the program that calls that one gives, and where none does, or it fails, it says nothing.
async fn fitted(adapter: &Adapter<'_>, request: &Request) -> Result<Request, Error> {
    let mut plains = Plains::new();
    for (provider, blocks) in fit::unread(request) {
        let Ok(writer) = adapting::of(adapter.ctx, &provider).await? else {
            continue;
        };
        let (places, blocks): (Vec<_>, Vec<_>) = blocks.into_iter().unzip();
        match writer.plain(blocks).await {
            Ok(words) => plains.extend(places.into_iter().zip(words)),
            Err(why) if provider == adapter.provider => return Err(why),
            Err(_) => {}
        }
    }
    let reader = Reader {
        provider: &adapter.provider,
        seals: adapter.about().await?.seals,
    };
    Ok(fit::fit(request, reader, &plains))
}

pub(crate) async fn answer(
    ctx: &Ctx,
    row: &contract::Call,
    (ask, body): (&Ask, Result<Vec<u8>, String>),
    replying: &mut Replying,
) -> Result<(), Error> {
    let failed =
        |replying: &Replying, failure: Json| told(replying, MALFORMED, Vec::new(), failure);
    let body = match body {
        Ok(body) => body,
        Err(why) => {
            let response = failed(replying, json(&Failure::new(Class::Wire, why)));
            return replying.respond(ctx, response).await;
        }
    };
    let mut asking = match Asking::of(&ask.head, &body) {
        Ok(asking) => asking,
        Err(failure) => {
            let response = failed(replying, json(&failure));
            return replying.respond(ctx, response).await;
        }
    };
    if let Some(words) = &mut replying.words {
        let attached = words.put_into(&mut asking.request);
        files::shown(ctx, &mut asking.request, attached).await;
    }
    if asking.ask == Asked::Turn {
        replying.forms(Forming::of(&ask.head.headers));
    }
    if let Err(failure) = crate::named::shown(ctx, &mut asking.request).await {
        let response = failed(replying, json(&failure));
        return replying.respond(ctx, response).await;
    }
    asking.request.target = Target::Pinned {
        service: ask.provider.clone(),
        account: ask.account.clone(),
    };
    let id = &replying.attempt.account;
    let Some(account) = accounts::named(ctx, id).await? else {
        let (provider, name) = (&ask.provider, &ask.account);
        let readable = hosted::keeps_secrets(&hosted::placement(ctx).await?);
        let why = match readable {
            true => format!("this node holds no {provider} account {name} in its accounts secret"),
            false => format!(
                "this node lets model keep no secrets, so {provider} account {name} can't be read"
            ),
        };
        return unsent(ctx, replying, why, readable).await;
    };
    let adapter = match adapting::of(ctx, &ask.provider).await? {
        Ok(adapter) => adapter,
        Err(why) => return unsent(ctx, replying, why, false).await,
    };
    let call = match written(&adapter, &asking, &account).await? {
        Written::Call(call) => call,
        Written::Known(known) => {
            let (status, body) = said(known, READ);
            let response = told(replying, status, Vec::new(), body);
            return replying.respond(ctx, response).await;
        }
        Written::Failed(failure) => {
            let response = failed(replying, failure);
            return replying.respond(ctx, response).await;
        }
    };
    let now_ms = ctx.env().time;
    if asking.holds_a_conversation() {
        replying.evidence = Evidence {
            outcome: Use::Unconfirmed,
            at: now_ms,
            windows: Vec::new(),
        };
    }
    let first = sent(ctx, Some(row), &account, &call, now_ms).await?;
    let unauthorized = matches!(&first, Sent::Opened(opened) if opened.status == UNAUTHORIZED);
    let since_renewed =
        match unauthorized {
            true => accounts::named(ctx, id).await?.filter(|renewed| {
                match (&account.auth, &renewed.auth) {
                    (Auth::Grant(before), Auth::Grant(after)) => before.access != after.access,
                    _ => *renewed != account,
                }
            }),
            false => None,
        };
    let (account, sending) = match since_renewed {
        Some(renewed) => {
            let again = sent(ctx, Some(row), &renewed, &call, now_ms).await?;
            (renewed, again)
        }
        None => (account, first),
    };
    let opened = match sending {
        Sent::Opened(opened) => opened,
        Sent::Refused(why) => {
            return hosted::land(ctx, &replying.report(Report::Refused { why }))
                .await
                .map(drop);
        }
        Sent::Unsent(why) => return unsent(ctx, replying, why, false).await,
    };
    let limits = adapter.limits(opened.headers.clone()).await?;
    replying.evidence.at = now_ms;
    replying.evidence.windows = windows(limits);
    let answering = Answering {
        adapter,
        asking: &asking,
        account: &account,
    };
    answering.answered(replying, &call, opened).await
}

async fn written(
    adapter: &Adapter<'_>,
    asking: &Asking,
    account: &Account,
) -> Result<Written, Error> {
    let request = match asking.holds_a_conversation() {
        true => json(&fitted(adapter, &asking.request).await?),
        false => Json::new(),
    };
    let writing = sending::writing(account, &asking.ask, request);
    adapter.write(writing).await
}

pub(crate) fn limited_report(
    evidence: &Evidence,
    failure: Failure,
    refused: Option<u64>,
) -> Option<Report> {
    let named = failure.reset.and_then(|reset| reset.checked_mul(1000));
    let shown = |until: u64| (until != u64::MAX).then_some(until);
    let ended = named.is_some() || refused.is_some();
    let Some(item) = failure.limit.filter(|_| ended) else {
        return refused.map(|until| Report::Limited {
            until: shown(until),
            evidence: evidence.clone(),
        });
    };
    let until = match (named, refused.and_then(shown)) {
        (Some(named), Some(refused)) => Some(named.max(refused)),
        (named, refused) => named.or(refused),
    };
    let limit = Limit {
        item: Some(item),
        said: failure.message,
    };
    Some(Report::LimitedBy {
        until,
        limit,
        evidence: evidence.clone(),
    })
}

pub(crate) fn refusal(sent_as: &Account, status: u16, why: String) -> Report {
    match &sent_as.auth {
        Auth::Grant(grant) if status == UNAUTHORIZED => match grant.id() {
            model::Access::Until(ends) => Report::RefusedAccess { why, ends },
            model::Access::Renewal(number) => Report::RefusedRenewal { why, number },
        },
        _ => Report::Refused { why },
    }
}

/// Why a key's provider refuses it, asked for its list of models. A provider that gives no answer
/// refuses nothing here: the first call tells. The reason is public, and a provider may repeat what it
/// was sent, so none of its words are in it.
pub(crate) async fn key_refused(ctx: &Ctx, account: &Account) -> Option<String> {
    if !matches!(account.auth, Auth::Key { .. }) {
        return None;
    }
    match sending::told(ctx, account, Asked::Models).await {
        Ok(Told::Refused(_)) => {
            let provider = &account.provider;
            Some(format!(
                "{provider} refuses this key, asked by it for its models"
            ))
        }
        _ => None,
    }
}

async fn unsent(ctx: &Ctx, replying: &Replying, why: String, gone: bool) -> Result<(), Error> {
    let unsent = replying.report(Report::Unsent { why, gone });
    hosted::land(ctx, &unsent).await.map(drop)
}

/// What an adapter read as harness is answered it: the status, and the body.
pub(crate) fn said(told: Told, status: u16) -> (u16, Json) {
    let failed = match status {
        READ => UNANSWERED,
        status => status,
    };
    match told {
        Told::Model(model) => (READ, model),
        Told::Models(models) => {
            let list = [&b"["[..], &models.join(&b','), &b"]"[..]].concat();
            (READ, list)
        }
        Told::Failed(failure) => (failed, failure),
        Told::Usage(_) | Told::Login(_) | Told::Refused(_) => {
            let words = "the provider's adapter read another answer than was asked for";
            (failed, json(&Failure::new(Class::Wire, words)))
        }
    }
}

/// What has come of an answer that streams, given on a line or more at a time: the adapter is asked with
/// a line that holds a whole picture once, and not with each piece it comes in.
struct Lines {
    stream: u64,
    unended: Vec<u8>,
}

impl Lines {
    fn of(stream: u64) -> Lines {
        Lines {
            stream,
            unended: Vec::new(),
        }
    }

    /// What came since, and whether nothing comes after.
    async fn next(&mut self, ctx: &Ctx, replying: &mut Replying) -> Result<(Vec<u8>, bool), Error> {
        while let Some(mut chunk) = replying.next(ctx, self.stream).await? {
            let ended = chunk.iter().rposition(|byte| *byte == b'\n');
            let after = ended.map_or(0, |at| at + 1);
            let unended = chunk.split_off(after);
            if ended.is_some() {
                let mut lines = std::mem::replace(&mut self.unended, unended);
                lines.extend(chunk);
                return Ok((lines, false));
            }
            self.unended.extend(unended);
            if self.unended.len() > BLOCK_BYTES {
                return Err(capacity(format!(
                    "one line of the answer goes on past {BLOCK_BYTES} bytes, more than a block carries"
                )));
            }
        }
        Ok((std::mem::take(&mut self.unended), true))
    }
}

struct Answering<'a> {
    adapter: Adapter<'a>,
    asking: &'a Asking,
    account: &'a Account,
}

impl Answering<'_> {
    async fn answered(
        self,
        replying: &mut Replying,
        call: &Call,
        opened: Opened,
    ) -> Result<(), Error> {
        let ctx = self.adapter.ctx;
        let Opened {
            status,
            headers,
            stream,
        } = opened;
        let relays = replying.words.is_none();
        let relayed = headers
            .iter()
            .filter(|(name, _)| {
                let mut unrelayed = UNRELAYED.iter();
                relays & !unrelayed.any(|unrelayed| name.eq_ignore_ascii_case(unrelayed))
            })
            .cloned()
            .chain([(ACCOUNT.to_owned(), self.account.name.clone())])
            .collect();
        if status == READ && call.streams {
            return match self.asking.ask {
                Asked::Summary => self.heard_summary(replying, stream, relayed).await,
                _ => self.heard_turn(replying, stream, relayed).await,
            };
        }
        let body = ctx.http_rest(stream).await?;
        let read = self.read((status, headers), body).await?;
        if let Told::Refused(why) = read {
            let refusal = refusal(self.account, status, why);
            return hosted::land(ctx, &replying.report(refusal)).await.map(drop);
        }
        if let (LIMITED, Told::Failed(failure)) = (status, &read) {
            let failure = read_json("Failure", failure)?;
            if let Some(limited) = limited(&mut replying.evidence, failure) {
                return hosted::land(ctx, &replying.report(limited)).await.map(drop);
            }
        }
        let (status, body) = said(read, status);
        let response = told(replying, status, relayed, body);
        replying.respond(ctx, response).await
    }

    async fn read(&self, head: (u16, Vec<(String, String)>), body: Vec<u8>) -> Result<Told, Error> {
        let now = self.adapter.ctx.env().time;
        let answer: Answer = sending::answer(self.account, &self.asking.ask, head, body, now);
        self.adapter.read(answer).await
    }

    /// What comes of an answer that streams, each time more of it has come and once when none will.
    /// Nothing is read past what ended it.
    async fn heard<T: serde::de::DeserializeOwned>(
        &self,
        state: &mut Vec<u8>,
        bytes: Vec<u8>,
        last: bool,
    ) -> Result<Vec<T>, Error> {
        let piece = Piece {
            ask: self.asking.ask.clone(),
            model: self.asking.request.model.clone(),
            state: std::mem::take(state),
            bytes,
            last,
        };
        let heard = self.adapter.hear(piece).await?;
        *state = heard.state;
        let said = heard.said.iter();
        said.map(|said| read_json("event", said)).collect()
    }

    async fn heard_turn(
        &self,
        replying: &mut Replying,
        stream: u64,
        mut headers: Vec<(String, String)>,
    ) -> Result<(), Error> {
        let ctx = self.adapter.ctx;
        let mut lines = Lines::of(stream);
        let mut state = Vec::new();
        let mut first = None;
        let mut ended = false;
        while !ended {
            let (bytes, last) = lines.next(ctx, replying).await?;
            if replying.had_enough() {
                return replying.rest(ctx).await;
            }
            for event in self.heard::<Event>(&mut state, bytes, last).await? {
                if ended || event.says_nothing() {
                    continue;
                }
                if first.is_none() {
                    first = Some(came_after(ctx, stream).await);
                }
                let event = match replying.words {
                    Some(_) => event,
                    None => kept(ctx, event).await,
                };
                ended = event.ends();
                if matches!(event, Event::Reply(_)) {
                    replying.evidence.outcome = Use::Completed;
                }
                replying.heard(event);
            }
            if last && !ended {
                return Err(unended(&self.adapter.provider));
            }
        }
        let pace = pace_of(ctx, stream, first.flatten()).await;
        headers.extend(pace.map(|pace| pace.header()));
        replying
            .respond(ctx, response(READ, headers, EVENT_STREAM, Vec::new()))
            .await
    }

    async fn heard_summary(
        &self,
        replying: &mut Replying,
        stream: u64,
        headers: Vec<(String, String)>,
    ) -> Result<(), Error> {
        let ctx = self.adapter.ctx;
        let mut lines = Lines::of(stream);
        let mut state = Vec::new();
        let summary = loop {
            let (bytes, last) = match lines.next(ctx, replying).await {
                Ok(piece) => piece,
                Err(mut error) => {
                    let last = self.heard::<SummaryEvent>(&mut state, Vec::new(), true);
                    let counts = last
                        .await
                        .ok()
                        .and_then(|events| events.first().and_then(public_counts));
                    if let Some(counts) = counts {
                        error.message.push_str("; ");
                        error.message.push_str(&counts);
                    }
                    return Err(error);
                }
            };
            let said = self.heard::<SummaryEvent>(&mut state, bytes, last);
            match said.await?.into_iter().next() {
                Some(summary) => break summary,
                None if last => return Err(unended(&self.adapter.provider)),
                None => {}
            }
        };
        if matches!(summary, SummaryEvent::Summary(_)) {
            replying.evidence.outcome = Use::Completed;
        }
        let summary = match &mut replying.words {
            Some(words) => words.summary(summary),
            None => summary,
        };
        let said = match self.asking.events {
            true => {
                let lines = summary_sse(&summary).map_err(|error| invalid(error.to_string()))?;
                replying.event(&lines);
                response(READ, headers, EVENT_STREAM, Vec::new())
            }
            false => match summary {
                SummaryEvent::Summary(summary) => response(READ, headers, JSON, json(&summary)),
                SummaryEvent::Failed(failure) => {
                    response(UNANSWERED, headers, JSON, json(&failure))
                }
                SummaryEvent::Unknown => return Err(unended(&self.adapter.provider)),
            },
        };
        replying.respond(ctx, said).await
    }
}

/// How long after the request the newest of its answer came. None where nobody can say it any more, as of a
/// stream that is over, or this halo doesn't know how: an answer stands without it.
async fn came_after(ctx: &Ctx, stream: u64) -> Option<u64> {
    ctx.http_pace(stream).await.ok()?.newest_us
}

async fn pace_of(ctx: &Ctx, stream: u64, first_us: Option<u64>) -> Option<Pace> {
    let first_us = first_us?;
    let whole_us = came_after(ctx, stream).await?;
    let on = hosted::placement(ctx).await.ok()?.node;
    Some(Pace {
        first_us,
        whole_us,
        on: abi::hex(&on),
    })
}

fn unended(provider: &str) -> Error {
    invalid(format!(
        "what calls {provider} said neither an answer nor a failure by the end of what came"
    ))
}

/// The report of a call its account's limit refused, and None where the answer does not show that it
/// was the account's.
pub(crate) fn limited(evidence: &mut Evidence, failure: Failure) -> Option<Report> {
    let account_wide = usage::full_until(&evidence.windows, evidence.at).is_some();
    let refused = usage::refused_until(&evidence.windows, evidence.at);
    evidence.outcome = match account_wide {
        true => Use::None,
        false => Use::LimitUnclear,
    };
    limited_report(evidence, failure, refused)
}
