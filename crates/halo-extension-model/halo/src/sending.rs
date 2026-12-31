//! A provider's call sent as an account: the call its adapter wrote, with the account's key or login put
//! in it here, to the account's own server alone, and an answer read whole. What an adapter writes goes
//! nowhere else and never stands where the key does.
use abi::role::halo::http::{Head, Opened};
use contract::address;
use model_adapter_trait::{self as adapter, Answer, Ask, Call, Json, Path, Told, Writing, Written};
use program::log::Text;
use program::{Ctx, Error, code, invalid, log};

use crate::accounts::{self, Account, Reached};
use crate::adapting;

/// How a call is refused before a byte of it left: by its address, or as this computer does not let model
/// reach that server.
const NEVER_OPENED: [&str; 3] = [code::NOT_FOUND, code::INVALID_INPUT, code::UNAUTHORIZED];
/// The server a call reaches is the account's to say, by its address and by this header alike.
const HOST: &str = "host";
const ENCODING: &str = "accept-encoding";
/// Where a request ends on its connection: whoever wrote these could begin a second one behind it, on
/// the connection an account's next call goes over.
const FRAMING: [&str; 6] = [
    "connection",
    "content-length",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

pub(crate) enum Sent {
    Opened(Opened),
    Refused(String),
    Unsent(String),
}

pub(crate) fn writing(account: &Account, ask: &Ask, request: Json) -> Writing {
    Writing {
        ask: ask.clone(),
        account: account.as_asked(),
        request,
    }
}

pub(crate) fn answer(
    account: &Account,
    ask: &Ask,
    (status, headers): (u16, Vec<(String, String)>),
    body: Vec<u8>,
    now: u64,
) -> Answer {
    Answer {
        ask: ask.clone(),
        account: account.as_asked(),
        status,
        headers,
        body,
        now,
    }
}

/// A header model alone writes that an adapter named, for the call or for the way its account came by.
fn of_models_own<'a>(account: &'a Account, call: &'a Call) -> Option<&'a str> {
    let is_models = |name: &&str| {
        let mut kept = [HOST, ENCODING].into_iter().chain(FRAMING);
        kept.any(|kept| kept.eq_ignore_ascii_case(name))
    };
    let its_key = account.shows_in();
    let is_its_keys = |name: &str| its_key.is_some_and(|key| key.eq_ignore_ascii_case(name));
    let written = call.headers.iter().chain(&account.headers);
    let mut written = written.map(|(name, _)| name.as_str());
    its_key
        .filter(is_models)
        .or_else(|| written.find(|name| is_models(name) || is_its_keys(name)))
}

/// A call as it goes out, with what its account shows beside it.
pub(crate) fn headed(
    account: &Account,
    call: &Call,
    shown: Vec<(String, String)>,
) -> Result<Head, String> {
    let target = match &call.path {
        Path::OfBase(path) => address::under(&account.base, path),
        Path::OfServer(path) => address::at_the_root(&account.base, path),
    }?;
    if let Some(name) = of_models_own(account, call) {
        return Err(format!(
            "what calls {} wrote the header {name}, which model alone writes",
            account.provider
        ));
    }
    let encoding = (ENCODING.to_owned(), "identity".to_owned());
    let headers = call.headers.iter().cloned().chain([encoding]);
    Ok(Head {
        method: call.method.clone(),
        target,
        headers: merged_into(headers.collect(), shown),
    })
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

/// Sends a call to an account's provider: for `row`, the call of this network it answers, no longer than
/// that one is open here, or for model itself.
pub(crate) async fn sent(
    ctx: &Ctx,
    row: Option<&contract::Call>,
    account: &Account,
    call: &Call,
    now_ms: u64,
) -> Result<Sent, Error> {
    let shown = match accounts::reached(account, now_ms) {
        Reached::Credential(shown) => shown,
        Reached::Refused(why) => return Ok(Sent::Refused(why)),
        Reached::Expired(why) => return Ok(Sent::Unsent(why)),
    };
    let head = headed(account, call, shown).map_err(invalid)?;
    let opened = match row {
        Some(row) => {
            log!(ctx, "asks the provider", call = row.id);
            let opened =
                halo_queue::placed_http_open(ctx, &row.node, row.id, &head, &call.body).await;
            match &opened {
                Ok(Opened { status, .. }) => {
                    log!(ctx, "the provider answers", call = row.id, status = *status);
                }
                Err(error) => {
                    log!(
                        ctx,
                        "the provider doesn't answer",
                        call = row.id,
                        code = Text(&error.code)
                    );
                }
            }
            opened
        }
        None => ctx.http_open(&head, &call.body).await,
    };
    match opened {
        Ok(opened) => Ok(Sent::Opened(opened)),
        Err(error) if NEVER_OPENED.contains(&&*error.code) => Ok(Sent::Unsent(error.message)),
        Err(error) => Err(error),
    }
}

/// What a provider tells of an account itself, or why nothing came of asking.
pub(crate) async fn told(ctx: &Ctx, account: &Account, ask: Ask) -> Result<Told, String> {
    let words = |error: Error| error.message;
    let adapter = adapting::of(ctx, &account.provider).await;
    let adapter = adapter.map_err(words)??;
    let now = ctx.env().time;
    let written = adapter.write(writing(account, &ask, Vec::new())).await;
    let call = match written.map_err(words)? {
        Written::Call(call) => call,
        Written::Known(told) => return Ok(told),
        Written::Failed(failure) => return Ok(Told::Failed(failure)),
    };
    let opened = match sent(ctx, None, account, &call, now).await.map_err(words)? {
        Sent::Opened(opened) => opened,
        Sent::Refused(why) | Sent::Unsent(why) => return Err(why),
    };
    let body = ctx.http_rest(opened.stream).await.map_err(words)?;
    let answered = answer(account, &ask, (opened.status, opened.headers), body, now);
    adapter.read(answered).await.map_err(words)
}

/// Why an ask came to nothing, in words.
pub(crate) fn why(failure: &[u8]) -> String {
    match adapter::read_json::<adapter::Failure>("Failure", failure) {
        Ok(failure) => failure.message,
        Err(error) => error.message,
    }
}
