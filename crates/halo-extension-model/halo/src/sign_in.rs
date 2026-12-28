//! The sign-ins this node was told to go on with: a page opened, or what it gave back traded for the
//! login, which goes on chain as an account sealed to this node. What a page is opened with is derived
//! from one secret this node keeps, so a restart loses no page and an abandoned one leaves nothing.
use abi::role::halo::http::{Head, Method};
use abi::role::halo::{Event, FollowAsk, Lock};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use contract::sign_in::{Opening, SignIn, SignInReport, Stage};
use contract::{Op, handed};
use model_wire::sign_in::{self as catalog, Entry, GRANT_HEADER, GRANT_PREFIX, Part, Plan, Way};
use program::{Ctx, Error, invalid, wrong_state};

use crate::accounts::{self, Account, Auth, Grant, Owned, Tokens};
use crate::{antigravity, hosted, opening};

#[cfg(test)]
mod tests;

pub(crate) const FOLLOWED: u32 = 6;
const SECRET: &str = "sign-in";
const SECRET_LEN: u8 = 32;

pub(crate) fn following(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![model::TO_SIGN_IN.key(&node.to_vec())],
    }
}

pub(crate) fn keyed(
    provider: &str,
    base: &str,
    name: String,
    key: &str,
) -> Result<Account, String> {
    let way = catalog::way_held(provider, base, false)
        .ok_or_else(|| format!("{provider} takes no key at {base}"))?;
    let Entry::Key(keyed) = &way.entry else {
        return Err(format!("{} is a sign-in, not a key", way.name.english));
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
        base: way.base.to_owned(),
        auth: Auth::Key { header, value },
        headers: Vec::new(),
    })
}

pub(crate) fn planned(provider: &str, way: &str) -> Result<(&'static Way, &'static Plan), String> {
    let offered = catalog::way(provider, way)
        .ok_or_else(|| format!("{provider} offers no way called {way}"))?;
    match &offered.entry {
        Entry::Plan(plan) => Ok((offered, plan)),
        Entry::Key(_) => Err(format!("{} is a key, not a sign-in", offered.name.english)),
    }
}

pub(crate) fn page(plan: &Plan, verifier: &str) -> Opening {
    let challenge = catalog::challenge(verifier);
    let back = match plan.comes_back_here() {
        true => plan.redirect_uri.to_owned(),
        false => String::new(),
    };
    Opening {
        url: plan.authorize(&challenge, &challenge),
        back,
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
        return Err("No code was given.".to_owned());
    }
    match said.is_some_and(|said| said != state) {
        true => Err("That code belongs to another sign-in.".to_owned()),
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

/// Why no account came of what a page gave back: the page still gives another code, or it is over.
enum Untraded {
    Refused(String),
    Over(String),
}

async fn traded(
    ctx: &Ctx,
    sign_in: &SignIn,
    page: &Opening,
    returned: &str,
    secret: &[u8],
) -> Result<Account, Untraded> {
    use Untraded::{Over, Refused};
    let (way, plan) = planned(&sign_in.provider, &sign_in.way).map_err(Over)?;
    let verifier = catalog::verifier(secret, sign_in.number);
    let state = catalog::challenge(&verifier);
    if !page.url.contains(&state) {
        let why = "the node no longer holds what it opened this page with: open a new sign-in";
        return Err(Over(why.to_owned()));
    }
    let code = code_of(returned, &state).map_err(Refused)?;
    let now_ms = ctx.env().time;
    let (kind, body) = exchange_body(plan, &code, &state, &verifier);
    let head = Head {
        method: Method::Post,
        target: plan.token_url.to_owned(),
        headers: vec![("content-type".to_owned(), kind)],
    };
    let answered = ctx.http(&head, &body).await;
    let answered = answered.map_err(|error| Refused(error.message))?;
    if !accounts::grants(answered.status) {
        let said = accounts::refusal(plan.token_url, answered.status, &answered.body);
        return Err(Refused(said));
    }
    let tokens = accounts::tokens(plan.token_url, &answered.body).map_err(Refused)?;
    let signed = Signed {
        provider: &sign_in.provider,
        way,
        plan,
        name: sign_in.name.clone(),
    };
    granted(signed, tokens, now_ms).map_err(Refused)
}

fn seat_of(secret: &[u8], number: u64) -> String {
    abi::hex(&catalog::derived(secret, number, Part::Seat))
}

async fn seated(
    ctx: &Ctx,
    sign_in: &SignIn,
    returned: &str,
    secret: &[u8],
) -> Result<Account, Untraded> {
    let seat = seat_of(secret, sign_in.number);
    let signed_in = antigravity::finished(ctx, &seat, returned).await;
    signed_in
        .map_err(|error| Untraded::Over(error.message))?
        .map_err(Untraded::Over)?;
    Ok(Account {
        registration: None,
        name: sign_in.name.clone(),
        service: handed::PROVIDER.to_owned(),
        base: handed::BASE.to_owned(),
        auth: Auth::Kept { seat },
        headers: Vec::new(),
    })
}

async fn sealed_here(ctx: &Ctx, sign_in: &SignIn, account: Account) -> Result<Vec<u8>, Error> {
    let recipient = opening::recipient(&sign_in.node)
        .ok_or_else(|| wrong_state(format!("node {} is no key", abi::hex(&sign_in.node))))?;
    let owned = Owned {
        owner: sign_in.opener,
        account,
    };
    let json = serde_json::to_vec(&owned).map_err(|error| invalid(error.to_string()))?;
    let plain = abi::encode(&(ctx.env().program.clone(), json));
    hosted::sealed(ctx, recipient.to_vec(), plain).await
}

async fn opened(ctx: &Ctx, sign_in: &SignIn, secret: &[u8]) -> Result<SignInReport, Error> {
    let page = match sign_in.provider == handed::PROVIDER {
        true => {
            let url = antigravity::opened(ctx, &seat_of(secret, sign_in.number)).await?;
            url.map(|url| Opening {
                url,
                back: String::new(),
            })
        }
        false => planned(&sign_in.provider, &sign_in.way)
            .map(|(_, plan)| page(plan, &catalog::verifier(secret, sign_in.number))),
    };
    Ok(page.map_or_else(SignInReport::Failed, SignInReport::Opened))
}

async fn finished(
    ctx: &Ctx,
    sign_in: &SignIn,
    page: &Opening,
    returned: &str,
    secret: &[u8],
) -> Result<SignInReport, Error> {
    let account = match sign_in.provider == handed::PROVIDER {
        true => seated(ctx, sign_in, returned, secret).await,
        false => traded(ctx, sign_in, page, returned, secret).await,
    };
    Ok(match account {
        Ok(account) => SignInReport::SignedIn(sealed_here(ctx, sign_in, account).await?),
        Err(Untraded::Refused(why)) => SignInReport::Refused(why),
        Err(Untraded::Over(why)) => SignInReport::Failed(why),
    })
}

async fn step(ctx: &Ctx, sign_in: &SignIn) -> Result<SignInReport, Error> {
    let secret = hosted::made(ctx, SECRET, SECRET_LEN).await?;
    match &sign_in.stage {
        Stage::Opening => opened(ctx, sign_in, &secret).await,
        Stage::Finishing { page, returned } => {
            finished(ctx, sign_in, page, returned, &secret).await
        }
        Stage::Open { .. } | Stage::SignedIn(_) | Stage::Failed(_) => Err(wrong_state(
            "the sign-in stands where its node has nothing to do",
        )),
    }
}

fn told(ctx: &Ctx, node: &[u8], number: u64) -> Result<Option<SignIn>, Error> {
    let program = &ctx.env().program;
    if !model::TO_SIGN_IN.row_of(ctx, program, &(node.to_vec(), number))? {
        return Ok(None);
    }
    let row = model::SIGN_INS.row_of(ctx, program, &number)?;
    Ok(row.map(|row| row.sign_in))
}

async fn went_on(ctx: &Ctx, node: &[u8], number: u64, broke: Option<&String>) -> Result<(), Error> {
    // A follow that was cut hands a step again while a run is still at it, and a code trades once.
    let lock = format!("sign-in-{number}");
    if hosted::lock(ctx, &lock).await? == Lock::Busy {
        return Ok(());
    }
    let Some(sign_in) = told(ctx, node, number)? else {
        return Ok(());
    };
    let report = match broke {
        Some(why) => SignInReport::Failed(why.clone()),
        None => {
            (step(ctx, &sign_in).await).unwrap_or_else(|error| SignInReport::Failed(error.message))
        }
    };
    let opens_antigravity =
        sign_in.provider == handed::PROVIDER && matches!(report, SignInReport::Opened(_));
    hosted::land(ctx, &Op::ReportSignIn { number, report }).await?;
    hosted::unlock(ctx, &lock).await?;
    match opens_antigravity {
        true => antigravity::renewed(ctx).await,
        false => Ok(()),
    }
}

pub(crate) async fn followed(ctx: &Ctx, node: &[u8], event: &Event) -> Result<(), Error> {
    let written = halo_queue::written(event, FOLLOWED).unwrap_or_default();
    let mut numbers = Vec::new();
    for (key, stands) in written {
        if stands {
            numbers.push(model::TO_SIGN_IN.key_of(&key)?.1);
        }
    }
    let broke = match event {
        Event::Unanswered { why, .. } => Some(why),
        _ => None,
    };
    let steps = numbers.iter();
    let ran = program::all(steps.map(|number| went_on(ctx, node, *number, broke))).await;
    crate::first_refusal(ran)
}
