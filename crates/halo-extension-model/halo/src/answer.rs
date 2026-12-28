//! One call answered: harness's ask read from its parts, spelled in the provider's wire with
//! model-wire's adapt steps, sent as the account model named, and its answer read back, a streamed
//! one's events sent as they fold; a call limited, refused or never sent goes back to model to hand on.
//! A key just added is shown to its provider by the one ask that costs nothing.
use abi::role::halo::http::{Head, Method, Opened, Response};
use abi::{Blob, BlobId};
use contract::{Ask, Evidence, Limit, Report, UsageWindow, Use};
use model_wire::adapt::{self, Ask as Asked, Folding, Provider, Summarizing};
use model_wire::budget::ACCOUNT;
use model_wire::forming::Forming;
use model_wire::{
    Class, Event, Failure, LISTED, MODELS, Request, SUMMARY, Summarized, SummaryEvent, TURN,
    Target, event_data, summary_sse,
};
use program::{Ctx, Error, EventSplitter, code};

use crate::accounts::{self, Account, Auth, Reached};
use crate::hosted;
use crate::kept::kept;
use crate::reply::Replying;

const EVENT_STREAM: &str = "text/event-stream";
const JSON: &str = "application/json";
const UNAUTHORIZED: u16 = 401;
const LIMITED: u16 = 429;
const NEVER_OPENED: [&str; 2] = [code::NOT_FOUND, code::INVALID_INPUT];
const UNRELAYED: [&str; 5] = [
    "content-length",
    "content-type",
    "content-encoding",
    "transfer-encoding",
    "connection",
];

pub(crate) struct Asking {
    pub(crate) provider: Provider,
    pub(crate) ask: Asked,
    pub(crate) request: Request,
    pub(crate) events: bool,
}

impl Asking {
    pub(crate) fn of(name: &str, head: &Head, body: &[u8]) -> Result<Asking, Failure> {
        let Some(provider) = Provider::named(name) else {
            let words = format!("{name} is named for no provider the harness wire is adapted to");
            return Err(Failure::new(Class::Wire, words));
        };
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
        let asks_a_prompt = matches!(ask, Asked::Turn | Asked::Summary);
        let request = match asks_a_prompt {
            true => serde_json::from_slice(body).map_err(|error| {
                let words = format!("the request is not the harness wire: {error}");
                Failure::new(Class::Wire, words)
            })?,
            false => Request::default(),
        };
        if ask == Asked::Summary {
            adapt::unblank(&request)?;
        }
        let events = head.headers.iter().any(|(name, value)| {
            let accepts = name.eq_ignore_ascii_case("accept");
            accepts && value.contains(EVENT_STREAM)
        });
        Ok(Asking {
            provider,
            ask,
            request,
            events,
        })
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

async fn parts(ctx: &Ctx, ask: &Ask) -> Result<Vec<u8>, String> {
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

pub(crate) fn periods(provider: Provider, headers: &[(String, String)]) -> Vec<UsageWindow> {
    let windows = match provider {
        Provider::Anthropic => model_wire::anthropic::usage_windows(headers),
        Provider::Codex => model_wire::codex::usage_windows(headers),
        Provider::Google => Vec::new(),
    };
    let mut readings: Vec<_> = windows
        .into_iter()
        .filter_map(|window| {
            let share: f64 = window.used.parse().ok()?;
            if !share.is_finite() || share < 0.0 {
                return None;
            }
            let used = (share * 1_000_000.0).round() as u64;
            let reset = window.reset.checked_mul(1000)?;
            Some(UsageWindow {
                name: window.name,
                used,
                reset,
            })
        })
        .collect();
    let page = abi::role::halo::MAX_PAGE as usize;
    if readings.len() > page {
        readings.sort_by_key(|period| !contract::usage::identified(period));
        readings.truncate(page);
    }
    readings
}

pub(crate) async fn answer(
    ctx: &Ctx,
    requester: &str,
    ask: &Ask,
    replying: &mut Replying,
) -> Result<(), Error> {
    let failed = |failure: &Failure| response(400, Vec::new(), JSON, adapt::failed(failure));
    let body = match parts(ctx, ask).await {
        Ok(body) => body,
        Err(why) => {
            return replying
                .respond(ctx, failed(&Failure::new(Class::Wire, why)))
                .await;
        }
    };
    let mut asking = match Asking::of(&ask.provider, &ask.head, &body) {
        Ok(asking) => asking,
        Err(failure) => return replying.respond(ctx, failed(&failure)).await,
    };
    if asking.ask == Asked::Turn {
        replying.forms(Forming::of(&ask.head.headers));
    }
    crate::sealed::opened(ctx, &mut asking.request, requester).await?;
    if let Err(failure) = crate::named::shown(ctx, &mut asking.request).await {
        return replying.respond(ctx, failed(&failure)).await;
    }
    asking.request.target = Target::Pinned {
        service: ask.provider.clone(),
        account: ask.account.clone(),
    };
    let id = &replying.attempt.account;
    let Some(account) = accounts::named(ctx, id).await? else {
        let why = format!(
            "this node holds no {} account {} in its accounts secret",
            ask.provider, ask.account
        );
        return unsent(ctx, replying, why, true).await;
    };
    let credential = account.credential();
    if let Some(body) = adapt::known(asking.provider, &asking.ask) {
        return replying
            .respond(ctx, response(200, Vec::new(), JSON, body))
            .await;
    }
    let spelled = match adapt::spell(asking.provider, &asking.ask, &asking.request, credential) {
        Ok(spelled) => spelled,
        Err(failure) => return replying.respond(ctx, failed(&failure)).await,
    };
    let now_ms = ctx.env().time;
    let consumes = matches!(asking.ask, Asked::Turn | Asked::Summary);
    if consumes {
        replying.evidence = Evidence {
            outcome: Use::Unconfirmed,
            at: now_ms,
            windows: Vec::new(),
        };
    }
    let first = sent(ctx, &account, &spelled, now_ms).await?;
    let unauthorized = matches!(&first, Sent::Opened(opened) if opened.status == UNAUTHORIZED);
    let since_renewed = match unauthorized {
        true => accounts::named(ctx, id)
            .await?
            .filter(|renewed| *renewed != account),
        false => None,
    };
    let (account, sending) = match since_renewed {
        Some(renewed) => {
            let again = sent(ctx, &renewed, &spelled, now_ms).await?;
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
    replying.evidence.at = now_ms;
    replying.evidence.windows = periods(asking.provider, &opened.headers);
    let mut read = None;
    if opened.status == LIMITED {
        let bytes = ctx.http_rest(opened.stream).await?;
        let windows = &replying.evidence.windows;
        let account_wide = contract::usage::full_until(windows, now_ms).is_some();
        let refused = contract::usage::refused_until(windows, now_ms);
        replying.evidence.outcome = match account_wide {
            true => Use::None,
            false => Use::LimitUnclear,
        };
        let now = now_ms / 1000;
        let failure = adapt::refused(asking.provider, LIMITED, &opened.headers, &bytes, now);
        if let Some(limited) = limited_report(&replying.evidence, failure, refused) {
            return hosted::land(ctx, &replying.report(limited)).await.map(drop);
        }
        read = Some(bytes);
    }
    let streams = spelled.head.streams;
    answered(ctx, replying, &asking, opened, streams, &account, read).await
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
        Auth::Grant(grant) if status == UNAUTHORIZED => Report::RefusedAccess {
            why,
            ends: grant.expires_at,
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
    let (named, _) = account.key()?;
    let provider = Provider::named(&named)?;
    let asked = Request::default();
    let spelled = adapt::spell(provider, &Asked::Models, &asked, account.credential()).ok()?;
    let Ok(Sent::Opened(opened)) = sent(ctx, account, &spelled, ctx.env().time).await else {
        return None;
    };
    let said = ctx.http_rest(opened.stream).await.ok()?;
    let status = opened.status;
    adapt::account_refused(provider, status, &said)
        .map(|_| format!("{named} refuses this key: asked for its models, it answered {status}"))
}

enum Sent {
    Opened(Opened),
    Refused(String),
    Unsent(String),
}

async fn unsent(ctx: &Ctx, replying: &Replying, why: String, gone: bool) -> Result<(), Error> {
    let unsent = replying.report(Report::Unsent { why, gone });
    hosted::land(ctx, &unsent).await.map(drop)
}

async fn sent(
    ctx: &Ctx,
    account: &Account,
    spelled: &adapt::Spelled,
    now_ms: u64,
) -> Result<Sent, Error> {
    let credential = match accounts::reached(account, now_ms) {
        Reached::Credential(credential) => credential,
        Reached::Refused(why) => return Ok(Sent::Refused(why)),
        Reached::Expired(why) => return Ok(Sent::Unsent(why)),
    };
    let method = match spelled.head.method.as_str() {
        "GET" => Method::Get,
        _ => Method::Post,
    };
    let base = account.base.trim_end_matches('/');
    let target = format!("{base}{}", spelled.head.target);
    let identity = ("accept-encoding".to_owned(), "identity".to_owned());
    let asked = spelled
        .head
        .headers
        .iter()
        .cloned()
        .chain([identity])
        .collect();
    let headers = merged_into(asked, credential);
    let head = Head {
        method,
        target,
        headers,
    };
    match ctx.http_open(&head, &spelled.body).await {
        Ok(opened) => Ok(Sent::Opened(opened)),
        Err(error) if NEVER_OPENED.contains(&&*error.code) => Ok(Sent::Unsent(error.message)),
        Err(error) => Err(error),
    }
}

pub(crate) fn merged_into(
    mut headers: Vec<(String, String)>,
    added: Vec<(String, String)>,
) -> Vec<(String, String)> {
    for (name, value) in added {
        let same = headers
            .iter_mut()
            .find(|(held, _)| held.eq_ignore_ascii_case(&name));
        match same {
            Some((_, held)) => *held = format!("{held}, {value}"),
            None => headers.push((name, value)),
        }
    }
    headers
}

async fn answered(
    ctx: &Ctx,
    replying: &mut Replying,
    asking: &Asking,
    opened: Opened,
    streams: bool,
    account: &Account,
    read: Option<Vec<u8>>,
) -> Result<(), Error> {
    let headers: Vec<(String, String)> = opened
        .headers
        .iter()
        .filter(|(name, _)| {
            !UNRELAYED
                .iter()
                .any(|unrelayed| name.eq_ignore_ascii_case(unrelayed))
        })
        .cloned()
        .chain([(ACCOUNT.to_owned(), account.name.clone())])
        .collect();
    let streamed = opened.status == 200 && streams;
    if !streamed {
        let bytes = match read {
            Some(bytes) => bytes,
            None => ctx.http_rest(opened.stream).await?,
        };
        let refused = adapt::account_refused(asking.provider, opened.status, &bytes);
        if let Some(why) = refused {
            let refusal = refusal(account, opened.status, why);
            return hosted::land(ctx, &replying.report(refusal)).await.map(drop);
        }
        let now = ctx.env().time / 1000;
        let read = adapt::read(
            asking.provider,
            &asking.ask,
            opened.status,
            &opened.headers,
            &bytes,
            now,
        );
        return replying
            .respond(ctx, response(read.status, headers, JSON, read.body))
            .await;
    }
    if asking.ask == Asked::Summary {
        return answered_summary(ctx, replying, asking, opened.stream, headers).await;
    }
    let mut folded = Folded {
        folding: Folding::new(asking.provider, &asking.request.model),
        ended: None,
    };
    let mut split = EventSplitter::default();
    while let Some(chunk) = replying.next(ctx, opened.stream).await? {
        for event in split.push(&chunk)? {
            folded.heard(ctx, replying, &event).await;
        }
    }
    for event in split.finish() {
        folded.heard(ctx, replying, &event).await;
    }
    folded.last(ctx, replying).await;
    if matches!(folded.ended, Some(Event::Reply(_))) {
        replying.evidence.outcome = Use::Completed;
    }
    replying
        .respond(ctx, response(200, headers, EVENT_STREAM, Vec::new()))
        .await
}

async fn answered_summary(
    ctx: &Ctx,
    replying: &mut Replying,
    asking: &Asking,
    stream: u64,
    headers: Vec<(String, String)>,
) -> Result<(), Error> {
    let mut summary = Summary::new(asking);
    let mut split = EventSplitter::default();
    while let Some(chunk) = replying.next(ctx, stream).await? {
        for event in split.push(&chunk)? {
            summary.heard(&event);
        }
    }
    for event in split.finish() {
        summary.heard(&event);
    }
    let read = summary.outcome();
    if read.is_ok() {
        replying.evidence.outcome = Use::Completed;
    }
    if !asking.events {
        let said = match read {
            Ok(summarized) => {
                let body = serde_json::to_vec(&summarized).unwrap_or_default();
                response(200, headers, JSON, body)
            }
            Err(failure) => response(502, headers, JSON, adapt::failed(&failure)),
        };
        return replying.respond(ctx, said).await;
    }
    let lines = summary_sse(&SummaryEvent::from(read)).unwrap_or_default();
    replying.event(&lines);
    replying
        .respond(ctx, response(200, headers, EVENT_STREAM, Vec::new()))
        .await
}

pub(crate) struct Summary {
    summarizing: Summarizing,
    read: Option<Result<Summarized, Failure>>,
}

impl Summary {
    pub(crate) fn new(asking: &Asking) -> Summary {
        Summary {
            summarizing: Summarizing::new(asking.provider, &asking.request.model),
            read: None,
        }
    }

    pub(crate) fn heard(&mut self, event: &[u8]) {
        if self.read.is_some() {
            return;
        }
        let data = event_data(event);
        self.read = data.and_then(|data| self.summarizing.event(&data));
    }

    pub(crate) fn outcome(mut self) -> Result<Summarized, Failure> {
        match self.read.take() {
            Some(read) => read,
            None => self.summarizing.end(),
        }
    }
}

struct Folded {
    folding: Folding,
    ended: Option<Event>,
}

impl Folded {
    async fn heard(&mut self, ctx: &Ctx, replying: &mut Replying, event: &[u8]) {
        let folded = event_data(event)
            .map(|data| self.folding.event(&data))
            .unwrap_or_default();
        for event in folded {
            if self.ended.is_some() {
                break;
            }
            let event = kept(ctx, event).await;
            if event.ends() {
                self.ended = Some(event.clone());
            }
            replying.heard(event);
        }
    }

    async fn last(&mut self, ctx: &Ctx, replying: &mut Replying) {
        if self.ended.is_some() {
            return;
        }
        if let Some(event) = self.folding.end() {
            let event = kept(ctx, event).await;
            if event.ends() {
                self.ended = Some(event.clone());
            }
            replying.heard(event);
        }
    }
}
