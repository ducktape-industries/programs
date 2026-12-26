//! A view's ask on the sign-in lane, answered on its stream: what it sealed to this node opened, a
//! key made into its account, a plan sign-in's code traded at the plan's token address from here, or
//! Antigravity's own sign-in opened and finished here, and the account sealed back to this node for
//! model; anything else is answered with why.
use abi::role::halo::http::{Head, Method};
use abi::role::halo::{LaneAsk, StreamId};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use contract::handed;
use contract::sign_in::{Answer, Given, Request};
use model_wire::sign_in::{self as catalog, Entry, GRANT_HEADER, GRANT_PREFIX, Plan, Way};
use program::{Ctx, Error, invalid, wrong_state};

use crate::accounts::{self, Account, Auth, Grant, Tokens};
use crate::{antigravity, hosted};

#[cfg(test)]
mod tests;

fn offered(provider: &str, way: &str) -> Result<&'static Way, String> {
    catalog::way(provider, way).ok_or_else(|| format!("{provider} offers no way called {way}"))
}

pub(crate) fn keyed(provider: &str, way: &str, name: String, key: &str) -> Result<Account, String> {
    let offered = offered(provider, way)?;
    let Entry::Key(keyed) = &offered.entry else {
        return Err(format!("{} is a sign-in, not a key", offered.name.english));
    };
    let key = key.trim();
    if key.is_empty() {
        return Err("no key was given".to_owned());
    }
    let (header, value) = keyed.header_value(key);
    Ok(Account {
        registration: None,
        name,
        service: provider.to_owned(),
        base: offered.base.to_owned(),
        auth: Auth::Key { header, value },
        headers: Vec::new(),
    })
}

pub(crate) fn planned(provider: &str, way: &str) -> Result<(&'static Way, &'static Plan), String> {
    let offered = offered(provider, way)?;
    match &offered.entry {
        Entry::Plan(plan) => Ok((offered, plan)),
        Entry::Key(_) => Err(format!("{} is a key, not a sign-in", offered.name.english)),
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
    let (code, said) = catalog::returned(returned);
    if code.is_empty() {
        return Err("Paste the code the sign-in page showed.".to_owned());
    }
    match said.is_some_and(|said| said != state) {
        true => Err("That code belongs to another sign-in: sign in again.".to_owned()),
        false => Ok(code),
    }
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
    let mut headers: Vec<(String, String)> = plan
        .headers
        .iter()
        .map(|(header, value)| (header.to_string(), value.to_string()))
        .collect();
    for (header, pointer) in plan.claims {
        let claimed = tokens
            .id_token
            .as_deref()
            .and_then(|token| claim(token, pointer));
        let value = claimed.ok_or_else(|| format!("the ID token names no {pointer}"))?;
        headers.push((header.to_string(), value));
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
    };
    Ok(Account {
        registration: None,
        name,
        service: provider.to_owned(),
        base: way.base.to_owned(),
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
    let (way, plan) = match planned(&provider, &way) {
        Ok(planned) => planned,
        Err(why) => return Ok(Err(why)),
    };
    let code = match code_of(&returned, &state) {
        Ok(code) => code,
        Err(why) => return Ok(Err(why)),
    };
    let now_ms = ctx.env().time;
    let (kind, body) = exchange_body(plan, &code, &state, &verifier);
    let head = Head {
        method: Method::Post,
        target: plan.token_url.to_owned(),
        headers: vec![("content-type".to_owned(), kind)],
    };
    let answered = ctx.http(&head, &body).await?;
    if answered.status != 200 {
        let said = accounts::refusal(plan.token_url, answered.status, &answered.body);
        return Ok(Err(said));
    }
    let tokens: Tokens = match serde_json::from_slice(&answered.body) {
        Ok(tokens) => tokens,
        Err(error) => {
            return Ok(Err(format!(
                "{} answered no tokens: {error}",
                plan.token_url
            )));
        }
    };
    let signed = Signed {
        provider: &provider,
        way,
        plan,
        name,
    };
    Ok(granted(signed, tokens, now_ms))
}

fn is_antigravity(provider: &str, way: &str) -> Result<(), String> {
    match (provider, way) == (handed::PROVIDER, handed::WAY) {
        true => Ok(()),
        false => Err(format!("{provider} signs in to no {way} on a node")),
    }
}

async fn seated(
    ctx: &Ctx,
    name: String,
    seat: String,
    code: &str,
) -> Result<Result<Account, String>, Error> {
    let code = code.trim();
    if code.is_empty() {
        return Ok(Err("Paste the code the sign-in page showed.".to_owned()));
    }
    let signed_in = antigravity::finished(ctx, &seat, code).await?;
    Ok(signed_in.map(|()| Account {
        registration: None,
        name,
        service: handed::PROVIDER.to_owned(),
        base: handed::BASE.to_owned(),
        auth: Auth::Kept { seat },
        headers: Vec::new(),
    }))
}

async fn made(ctx: &Ctx, given: Given) -> Result<Result<Account, String>, Error> {
    match given {
        Given::Key {
            provider,
            way,
            name,
            key,
        } => Ok(keyed(&provider, &way, name, &key)),
        Given::Code {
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
            traded(ctx, code).await
        }
        Given::Finish {
            provider,
            way,
            name,
            seat,
            code,
        } => match is_antigravity(&provider, &way) {
            Ok(()) => seated(ctx, name, seat, &code).await,
            Err(why) => Ok(Err(why)),
        },
        Given::Open { .. } => Ok(Err("a page to open makes no account".to_owned())),
    }
}

async fn sealed_here(ctx: &Ctx, node: &[u8], account: &Account) -> Result<Vec<u8>, Error> {
    let ed25519: [u8; 32] = node
        .try_into()
        .map_err(|_| wrong_state(format!("node {} is no ed25519 key", abi::hex(node))))?;
    let recipient = delivery::node_recipient(&ed25519)
        .map_err(|refused| wrong_state(format!("node {}: {refused}", abi::hex(node))))?;
    let json = serde_json::to_vec(account).map_err(|error| invalid(error.to_string()))?;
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
    if let Given::Open { provider, way } = &given {
        let opened = match is_antigravity(provider, way) {
            Ok(()) => antigravity::opened(ctx).await?,
            Err(why) => Err(why),
        };
        return Ok(match opened {
            Ok((url, seat)) => Answer::Opened { url, seat },
            Err(why) => Answer::Failed(why),
        });
    }
    let account = match made(ctx, given).await? {
        Ok(account) => account,
        Err(why) => return Ok(Answer::Failed(why)),
    };
    Ok(Answer::Made {
        base: account.base.clone(),
        kind: account.kind(),
        sealed: sealed_here(ctx, node, &account).await?,
    })
}

pub(crate) async fn asked(ctx: &Ctx, node: &[u8], stream: StreamId) -> Result<(), Error> {
    let given = given(ctx, stream).await;
    let opens_a_page = matches!(&given, Ok(Given::Open { provider, way }) if is_antigravity(provider, way).is_ok());
    let answer = match given {
        Ok(given) => answered(ctx, node, given).await,
        Err(why) => Err(why),
    };
    let answer = answer.unwrap_or_else(|why| Answer::Failed(why.message));
    let bytes = abi::encode(&answer);
    hosted::lane(ctx, &LaneAsk::Write { stream, bytes }).await?;
    hosted::lane(ctx, &LaneAsk::Finish { stream }).await?;
    match opens_a_page {
        true => antigravity::renewed(ctx).await,
        false => Ok(()),
    }
}
