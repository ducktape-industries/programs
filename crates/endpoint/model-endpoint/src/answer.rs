//! One harness-wire ask answered: read from harness's request, spelled in the provider's wire with
//! model-wire's adapt steps, sent as each candidate account in turn, and its answer read back, a
//! streamed one's events sent as they fold.
use abi::role::egress::http::{Head, Method, Opened, Response};
use model_wire::adapt::{self, Ask, Folding, Provider};
use model_wire::{
    Class, Event, Failure, LISTED, MODELS, Request, SUMMARY, SummaryEvent, TURN, event_data, sse,
    summary_sse,
};
use program::{Ctx, Error, invalid};

use crate::accounts::{self, Account};
use crate::hosted;
use crate::split::Splitter;

const EVENT_STREAM: &str = "text/event-stream";
const JSON: &str = "application/json";
const UNAUTHORIZED: u16 = 401;
const LIMITED: u16 = 429;
const UNRELAYED: [&str; 5] = [
    "content-length",
    "content-type",
    "content-encoding",
    "transfer-encoding",
    "connection",
];

/// A harness-wire ask, read from the request harness sent the service.
pub(crate) struct Asking {
    pub(crate) provider: Provider,
    pub(crate) ask: Ask,
    pub(crate) request: Request,
    pub(crate) events: bool,
}

impl Asking {
    pub(crate) fn of(name: &str, head: &Head, body: &[u8]) -> Result<Asking, Failure> {
        let word = name.split('.').next().unwrap_or(name);
        let Some(provider) = Provider::named(word) else {
            let words = format!("{name} is named for no provider the harness wire is adapted to");
            return Err(Failure::new(Class::Wire, words));
        };
        let path = head.target.split('?').next().unwrap_or_default();
        let ask = match (path, path.strip_prefix(MODELS)) {
            (TURN, _) => Ask::Turn,
            (SUMMARY, _) => Ask::Summary,
            (LISTED, _) => Ask::Models,
            (_, Some(model)) => Ask::Model {
                name: model.to_owned(),
            },
            (_, None) => {
                let words = format!("nothing answers {path} in the harness wire");
                return Err(Failure::new(Class::Wire, words));
            }
        };
        let asks_a_prompt = matches!(ask, Ask::Turn | Ask::Summary);
        let request = match asks_a_prompt {
            true => serde_json::from_slice(body).map_err(|error| {
                let words = format!("the request is not the harness wire: {error}");
                Failure::new(Class::Wire, words)
            })?,
            false => Request::default(),
        };
        if ask == Ask::Summary {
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

fn respond(ctx: &Ctx, status: u16, mut headers: Vec<(String, String)>, kind: &str, body: Vec<u8>) {
    headers.push(("content-type".to_owned(), kind.to_owned()));
    ctx.set_return_data(abi::encode(&Response {
        status,
        headers,
        body,
    }));
}

fn sent_event(ctx: &Ctx, lines: &str) {
    let event = lines.strip_suffix('\n').unwrap_or(lines);
    ctx.event(event.as_bytes().to_vec());
}

pub(crate) async fn answer(
    ctx: &Ctx,
    service: &str,
    head: &Head,
    body: &[u8],
) -> Result<(), Error> {
    let asking = match Asking::of(service, head, body) {
        Ok(asking) => asking,
        Err(failure) => {
            respond(ctx, 400, Vec::new(), JSON, adapt::failed(&failure));
            return Ok(());
        }
    };
    if let Some(model) = adapt::known(asking.provider, &asking.ask) {
        let body = serde_json::to_vec(&model).unwrap_or_default();
        respond(ctx, 200, Vec::new(), JSON, body);
        return Ok(());
    }
    let spelled = match adapt::spell(asking.provider, &asking.ask, &asking.request) {
        Ok(spelled) => spelled,
        Err(failure) => {
            respond(ctx, 400, Vec::new(), JSON, adapt::failed(&failure));
            return Ok(());
        }
    };
    let held = accounts::held(ctx, service).await?;
    let pool: Vec<String> = held.iter().map(|account| account.name.clone()).collect();
    let candidates = accounts::candidates(&held, &asking.request.target);
    let Some(last) = candidates.len().checked_sub(1) else {
        let words = format!("this node holds no account that serves {service}");
        return Err(invalid(words));
    };
    for (at, account) in candidates.iter().enumerate() {
        let mut opened = sent(ctx, account, &spelled, false).await?;
        let refused_credential = opened.status == UNAUTHORIZED;
        if refused_credential {
            opened = sent(ctx, account, &spelled, true).await?;
        }
        let limited = opened.status == LIMITED;
        let another_left = at < last;
        let falls_over = limited && another_left;
        if falls_over {
            continue;
        }
        let streams = spelled.head.streams;
        return answered(ctx, &asking, opened, streams, &account.name, pool).await;
    }
    let words = format!("no account that serves {service} answered");
    Err(invalid(words))
}

async fn sent(
    ctx: &Ctx,
    account: &Account,
    spelled: &adapt::Spelled,
    stale: bool,
) -> Result<Opened, Error> {
    let credential = accounts::reached(ctx, account, stale).await?;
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
    hosted::open(ctx, &head, spelled.body.clone()).await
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
    asking: &Asking,
    opened: Opened,
    streams: bool,
    account: &str,
    pool: Vec<String>,
) -> Result<(), Error> {
    let budget = adapt::budget(
        asking.provider,
        &opened.headers,
        Some(account.to_owned()),
        Some(pool),
    );
    let headers: Vec<(String, String)> = opened
        .headers
        .iter()
        .filter(|(name, _)| {
            !UNRELAYED
                .iter()
                .any(|unrelayed| name.eq_ignore_ascii_case(unrelayed))
        })
        .cloned()
        .chain(budget)
        .collect();
    let streamed = opened.status == 200 && streams;
    if !streamed {
        let bytes = hosted::whole(ctx, opened.stream).await?;
        let now = ctx.env().time / 1000;
        let read = adapt::read(
            asking.provider,
            &asking.ask,
            &asking.request.model,
            opened.status,
            &opened.headers,
            &bytes,
            now,
        );
        respond(ctx, read.status, headers, JSON, read.body);
        return Ok(());
    }
    let summary = asking.ask == Ask::Summary;
    let mut folded = Folded {
        folding: Folding::new(asking.provider, &asking.request.model),
        summary,
        quiet: summary && !asking.events,
        ended: None,
    };
    let mut split = Splitter::default();
    while let Some(chunk) = hosted::next(ctx, opened.stream).await? {
        for event in split.push(&chunk) {
            folded.heard(ctx, &event);
        }
    }
    for event in split.finish() {
        folded.heard(ctx, &event);
    }
    if folded.quiet {
        let read = adapt::summary_of(folded.ending(), folded.folding.reported_usage());
        match read {
            Ok(summarized) => {
                let body = serde_json::to_vec(&summarized).unwrap_or_default();
                respond(ctx, 200, headers, JSON, body);
            }
            Err(failure) => respond(ctx, 502, headers, JSON, adapt::failed(&failure)),
        }
        return Ok(());
    }
    folded.last(ctx);
    respond(ctx, 200, headers, EVENT_STREAM, Vec::new());
    Ok(())
}

/// A provider's stream folded into harness-wire events as its events arrive.
struct Folded {
    folding: Folding,
    summary: bool,
    quiet: bool,
    ended: Option<Event>,
}

impl Folded {
    fn heard(&mut self, ctx: &Ctx, event: &[u8]) {
        let folded = event_data(event)
            .map(|data| self.folding.event(&data))
            .unwrap_or_default();
        let mut said = false;
        for event in folded {
            if self.ended.is_some() {
                break;
            }
            let ends = event.ends();
            let streams_events = !self.summary;
            if streams_events {
                sent_event(ctx, &sse(&event));
                said = true;
            }
            if ends {
                self.ended = Some(event);
            }
        }
        let silent = !said && self.ended.is_none() && !self.quiet;
        if silent {
            sent_event(ctx, &format!(": {}\n\n", named(event)));
        }
    }

    fn ending(&mut self) -> Option<Event> {
        if self.ended.is_none() {
            self.ended = self.folding.end();
        }
        self.ended.clone()
    }

    fn last(&mut self, ctx: &Ctx) {
        let unended = self.ended.is_none();
        let ending = self.ending();
        let ends_now = !self.summary && unended;
        if let (true, Some(event)) = (ends_now, ending.as_ref()) {
            sent_event(ctx, &sse(event));
        }
        if self.summary {
            let read = adapt::summary_of(self.ended.take(), self.folding.reported_usage());
            let lines = summary_sse(&SummaryEvent::from(read)).unwrap_or_default();
            sent_event(ctx, &lines);
        }
    }
}

pub(crate) fn named(event: &[u8]) -> String {
    let text = String::from_utf8_lossy(event);
    let name = text
        .split(['\n', '\r'])
        .find_map(|line| line.strip_prefix("event:"))
        .map(str::trim)
        .filter(|name| !name.is_empty());
    name.unwrap_or("event").to_owned()
}
