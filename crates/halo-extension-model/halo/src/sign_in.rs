//! An ask on the sign-in lane, answered on its stream: what was sealed to this node opened, a key made
//! into its account or a plan sign-in's code traded at the plan's token address from here, and the
//! account sealed back to this node for model; anything else is answered with why.
use abi::open::Open;
use abi::role::halo::{LaneAsk, StreamId};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use contract::sign_in::{Answer, Given, Request};
use model_adapter_trait::{Entry, Plan, Way};
use program::{Ctx, Error, invalid, wrong_state};

use crate::accounts::{self, Account, Auth, Grant, Owned, Tokens};
use crate::{adapting, hosted};

#[cfg(test)]
mod tests;

/// The header every plan's login stands in, by OAuth, and what stands before it there.
const GRANT_HEADER: &str = "authorization";
const GRANT_PREFIX: &str = "Bearer ";

async fn offered(ctx: &Ctx, provider: &str, way: &str) -> Result<Way, String> {
    let words = |error: Error| error.message;
    let adapter = adapting::of(ctx, provider).await.map_err(words)??;
    let about = adapter.about().await.map_err(words)?;
    let mut ways = about.ways.iter().filter_map(Open::read);
    ways.find(|offered| offered.id == way)
        .ok_or_else(|| format!("{provider} offers no way called {way}"))
}

fn called_at(way: &Way) -> Result<String, String> {
    way.base
        .clone()
        .ok_or_else(|| format!("{} names no server its accounts are called at", way.id))
}

pub(crate) fn keyed(
    provider: &str,
    offered: &Way,
    name: String,
    key: &str,
) -> Result<Account, String> {
    let Entry::Key(keyed) = &offered.entry else {
        return Err(format!("{} takes no key", offered.id));
    };
    let key = key.trim();
    if key.is_empty() {
        return Err("no key was given".to_owned());
    }
    Ok(Account {
        registration: None,
        name,
        provider: provider.to_owned(),
        base: called_at(offered)?,
        auth: Auth::Key {
            header: keyed.header.clone(),
            value: format!("{}{key}", keyed.prefix),
        },
        headers: Vec::new(),
    })
}

fn planned(offered: &Way) -> Result<&Plan, String> {
    match &offered.entry {
        Entry::Plan(plan) => Ok(plan),
        Entry::Key(_) | Entry::Nothing => Err(format!("{} is no sign-in", offered.id)),
    }
}

pub(crate) fn exchange_body(
    plan: &Plan,
    code: &str,
    state: &str,
    verifier: &str,
) -> (String, Vec<u8>) {
    let fields = [
        ("grant_type", "authorization_code".to_owned()),
        ("code", code.to_owned()),
        ("redirect_uri", plan.redirect_uri.to_owned()),
        ("client_id", plan.client_id.to_owned()),
        ("code_verifier", verifier.to_owned()),
        ("state", state.to_owned()),
    ];
    accounts::token_body(&fields, plan.form)
}

pub(crate) fn code_of(returned: &str, state: &str) -> Result<String, String> {
    let (code, said) = page_returned(returned);
    if code.is_empty() {
        return Err("Paste the code the sign-in page showed.".to_owned());
    }
    match said.is_some_and(|said| said != state) {
        true => Err("That code belongs to another sign-in: sign in again.".to_owned()),
        false => Ok(code),
    }
}

/// The code a sign-in's page gave, pasted alone, with the state after a `#`, or as the address it ended
/// on, and the state that came with it.
fn page_returned(pasted: &str) -> (String, Option<String>) {
    let pasted = pasted.trim();
    if let Some((_, query)) = pasted.split_once('?') {
        let query = query.split('#').next().unwrap_or_default();
        let pairs: Vec<(String, String)> = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(name, value)| (decoded(name), decoded(value)))
            .collect();
        let named = |wanted: &str| {
            let found = pairs.iter().find(|(name, _)| name == wanted);
            found.map(|(_, value)| value.clone())
        };
        if let Some(code) = named("code") {
            return (code, named("state"));
        }
    }
    match pasted.split_once('#') {
        Some((code, state)) => (code.to_owned(), Some(state.to_owned())),
        None => (pasted.to_owned(), None),
    }
}

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = bytes[at] == b'%' && at + 2 < bytes.len();
        let hex = escaped
            .then(|| std::str::from_utf8(&bytes[at + 1..at + 3]).ok())
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (_, Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (b'+', None) => {
                out.push(b' ');
                at += 1;
            }
            (byte, None) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn claim(token: &str, pointer: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let claims: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let found = claims.pointer(pointer)?;
    Some(match found.as_str() {
        Some(text) => text.to_owned(),
        None => found.to_string(),
    })
}

pub(crate) struct Signed<'a> {
    pub provider: &'a str,
    pub way: &'a Way,
    pub plan: &'a Plan,
    pub name: String,
}

pub(crate) fn granted(signed: Signed<'_>, tokens: Tokens, now_ms: u64) -> Result<Account, String> {
    let Signed {
        provider,
        way,
        plan,
        name,
    } = signed;
    let expires_at = tokens.expires_at(now_ms);
    let refresh = tokens
        .refresh_token
        .ok_or_else(|| "the provider granted no refresh token".to_owned())?;
    let mut headers = plan.headers.clone();
    for (header, pointer) in &plan.claims {
        let claimed = tokens
            .id_token
            .as_deref()
            .and_then(|token| claim(token, pointer));
        let value = claimed.ok_or_else(|| format!("the ID token names no {pointer}"))?;
        headers.push((header.clone(), value));
    }
    let grant = Grant {
        header: GRANT_HEADER.to_owned(),
        prefix: GRANT_PREFIX.to_owned(),
        access: tokens.access_token,
        expires_at,
        refresh,
        token_url: plan.token_url.to_owned(),
        client_id: plan.client_id.to_owned(),
        scopes: Vec::new(),
        form: plan.form,
        refused: None,
        renewal: None,
        tried_early: false,
    };
    Ok(Account {
        registration: None,
        name,
        provider: provider.to_owned(),
        base: called_at(way)?,
        auth: Auth::Grant(grant),
        headers,
    })
}

struct Traded {
    provider: String,
    way: String,
    name: String,
    returned: String,
    state: String,
    verifier: String,
}

async fn traded(ctx: &Ctx, traded: Traded) -> Result<Result<Account, String>, Error> {
    let Traded {
        provider,
        way,
        name,
        returned,
        state,
        verifier,
    } = traded;
    let way = match offered(ctx, &provider, &way).await {
        Ok(way) => way,
        Err(why) => return Ok(Err(why)),
    };
    let plan = match planned(&way) {
        Ok(plan) => plan,
        Err(why) => return Ok(Err(why)),
    };
    let code = match code_of(&returned, &state) {
        Ok(code) => code,
        Err(why) => return Ok(Err(why)),
    };
    let now_ms = ctx.env().time;
    let asked = exchange_body(plan, &code, &state, &verifier);
    let answered = accounts::asked_for_tokens(ctx, &plan.token_url, asked).await?;
    if !accounts::grants(answered.status) {
        let said = accounts::refusal(&plan.token_url, answered.status, &answered.body);
        return Ok(Err(said));
    }
    let tokens = match accounts::tokens(&plan.token_url, &answered.body) {
        Ok(tokens) => tokens,
        Err(why) => return Ok(Err(why)),
    };
    let signed = Signed {
        provider: &provider,
        way: &way,
        plan,
        name,
    };
    Ok(granted(signed, tokens, now_ms))
}

async fn made(ctx: &Ctx, given: Given) -> Result<Result<Owned, String>, Error> {
    let (owner, account) = match given {
        Given::Key {
            owner,
            provider,
            way,
            name,
            key,
        } => {
            let way = offered(ctx, &provider, &way).await;
            let account = way.and_then(|way| keyed(&provider, &way, name, &key));
            (owner, account)
        }
        Given::Code {
            owner,
            provider,
            way,
            name,
            returned,
            state,
            verifier,
            nonce: _,
            proof: _,
        } => {
            let code = Traded {
                provider,
                way,
                name,
                returned,
                state,
                verifier,
            };
            (owner, traded(ctx, code).await?)
        }
    };
    Ok(account.map(|account| Owned { owner, account }))
}

async fn sealed_here(ctx: &Ctx, node: &[u8], owned: &Owned) -> Result<Vec<u8>, Error> {
    let ed25519: [u8; 32] = node
        .try_into()
        .map_err(|_| wrong_state(format!("node {} is no ed25519 key", abi::hex(node))))?;
    let recipient = delivery::node_recipient(&ed25519)
        .map_err(|refused| wrong_state(format!("node {}: {refused}", abi::hex(node))))?;
    let json = serde_json::to_vec(owned).map_err(|error| invalid(error.to_string()))?;
    let plain = abi::encode(&(ctx.env().program.clone(), json));
    hosted::sealed(ctx, recipient.to_vec(), plain).await
}

async fn given(ctx: &Ctx, stream: StreamId) -> Result<Given, Error> {
    let asked = hosted::lane_read(ctx, stream).await?;
    let request = abi::decode::<Request>(&asked)
        .map_err(program::kernel::error_from)
        .map_err(|why| invalid(format!("this is no sign-in ask: {}", why.message)))?;
    let opened = hosted::opened(ctx, request.sealed).await?;
    abi::decode::<Given>(&opened)
        .map_err(program::kernel::error_from)
        .map_err(|why| invalid(format!("the sealed sign-in is none: {}", why.message)))
}

async fn answered(ctx: &Ctx, node: &[u8], given: Given) -> Result<Answer, Error> {
    let owned = match made(ctx, given).await? {
        Ok(owned) => owned,
        Err(why) => return Ok(Answer::Failed(why)),
    };
    Ok(Answer::Made {
        base: owned.account.base.clone(),
        kind: owned.account.kind(),
        sealed: sealed_here(ctx, node, &owned).await?,
    })
}

pub(crate) async fn asked(ctx: &Ctx, node: &[u8], stream: StreamId) -> Result<(), Error> {
    let given = given(ctx, stream).await;
    let answer = match given {
        Ok(given) => answered(ctx, node, given).await,
        Err(why) => Err(why),
    };
    let answer = answer.unwrap_or_else(|why| Answer::Failed(why.message));
    let bytes = abi::encode(&answer);
    hosted::lane(ctx, &LaneAsk::Write { stream, bytes }).await?;
    hosted::lane(ctx, &LaneAsk::Finish { stream }).await?;
    Ok(())
}
