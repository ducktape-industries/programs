//! Each sealed account and its current grant belong to one registration. A renewal locks that
//! registration, asks its provider outside HOLD, then checks it again under HOLD and keeps the
//! answer at once; what this node holds is said to model, never of a grant another run is renewing.
use abi::role::halo::Lock;
use abi::role::halo::http::{Head, Method};
use contract::{Kind, Op, Registered};
use model_wire::adapt::{Credential, Provider};
use model_wire::dpop;
use program::{Ctx, Error, QueryCtx, invalid};
use serde::{Deserialize, Serialize};

use crate::hosted;

pub(crate) const ACCOUNTS: &str = "accounts";
const GRANT: &str = "grant-";
const AHEAD_MS: u64 = 60_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Account {
    #[serde(default)]
    pub registration: Option<u64>,
    pub name: String,
    #[serde(default)]
    pub service: String,
    pub base: String,
    pub auth: Auth,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
}

impl Account {
    pub(crate) fn key(&self) -> Option<(String, String)> {
        let provider = Provider::serving(&self.base)?;
        Some((provider.word().to_owned(), self.name.clone()))
    }

    pub(crate) fn registered(&self) -> Option<Registered> {
        Some(model::registered(&self.key()?, self.registration))
    }

    pub(crate) fn kind(&self) -> Kind {
        match self.auth {
            Auth::Grant(_) => Kind::Grant,
            Auth::Key { .. } => Kind::Key,
            Auth::None => Kind::None,
        }
    }

    pub(crate) fn credential(&self) -> Credential {
        match self.auth {
            Auth::Grant(_) => Credential::Login,
            Auth::None | Auth::Key { .. } => Credential::Key,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Auth {
    None,
    Key { header: String, value: String },
    Grant(Grant),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Grant {
    pub header: String,
    pub prefix: String,
    pub access: String,
    pub expires_at: u64,
    pub refresh: String,
    pub token_url: String,
    pub client_id: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub form: bool,
    #[serde(default)]
    pub refused: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<Box<Proof>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Proof {
    pub key: dpop::Key,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub id_token: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
}

impl Tokens {
    pub(crate) fn expires_at(&self, now_ms: u64) -> u64 {
        let lasts_ms = self.expires_in.unwrap_or(3600).saturating_mul(1000);
        now_ms.saturating_add(lasts_ms)
    }

    pub(crate) fn bound(&self, token_url: &str) -> Option<String> {
        dpop::binds_access(self.token_type.as_deref()).then(|| {
            format!(
                "{token_url} bound the access token to the proof key (token_type DPoP), and this account sends it as a Bearer token"
            )
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reached {
    Credential(Vec<(String, String)>),
    Refused(String),
    Expired(String),
}

pub(crate) async fn kept(ctx: &Ctx) -> Result<Vec<Account>, Error> {
    let Some(text) = hosted::secret(ctx, ACCOUNTS).await? else {
        return Ok(Vec::new());
    };
    serde_json::from_slice(&text)
        .map_err(|error| invalid(format!("the {ACCOUNTS} secret is not accounts: {error}")))
}

pub(crate) fn grant_secret(ctx: &QueryCtx, account: &Registered) -> String {
    format!("login-{}", abi::hex(&ctx.sha256(abi::encode(account))))
}

pub(crate) fn former_secret(name: &str) -> String {
    let mut secret = GRANT.to_owned();
    for byte in name.bytes() {
        let plain = byte.is_ascii_alphanumeric() || byte == b'-';
        match plain {
            true => secret.push(byte as char),
            false => secret.push_str(&format!("_{byte:02x}")),
        }
    }
    secret
}

pub(crate) async fn rotated(ctx: &Ctx, secret: &str) -> Result<Option<Grant>, Error> {
    let Some(text) = hosted::secret(ctx, secret).await? else {
        return Ok(None);
    };
    if text.is_empty() {
        return Ok(None);
    }
    serde_json::from_slice(&text)
        .map(Some)
        .map_err(|error| invalid(format!("the {secret} secret is not a grant: {error}")))
}

impl Grant {
    pub(crate) fn replaced_by(&self, rotated: &Grant) -> bool {
        rotated.expires_at >= self.expires_at
    }
}

pub(crate) fn current(kept: Grant, rotated: Option<Grant>) -> Grant {
    rotated
        .filter(|grant| kept.replaced_by(grant))
        .unwrap_or(kept)
}

pub(crate) async fn named(ctx: &Ctx, id: &Registered) -> Result<Option<Account>, Error> {
    let held = kept(ctx).await?;
    credential(ctx, &held, id).await
}

pub(crate) async fn credential(
    ctx: &Ctx,
    held: &[Account],
    id: &Registered,
) -> Result<Option<Account>, Error> {
    let Some(mut account) = held
        .iter()
        .find(|entry| entry.registered().as_ref() == Some(id))
        .cloned()
    else {
        return Ok(None);
    };
    if let Auth::Grant(grant) = account.auth {
        let latest = rotated(ctx, &grant_secret(ctx, id)).await?;
        account.auth = Auth::Grant(current(grant, latest));
    }
    Ok(Some(account))
}

async fn granted(ctx: &Ctx) -> Result<Vec<(Registered, Grant)>, Error> {
    granted_of(ctx, |_| true).await
}

async fn granted_of(
    ctx: &Ctx,
    wanted: impl Fn(&Registered) -> bool,
) -> Result<Vec<(Registered, Grant)>, Error> {
    let mut granted = Vec::new();
    for account in kept(ctx).await? {
        let Some(id) = account.registered().filter(&wanted) else {
            continue;
        };
        if let Auth::Grant(grant) = account.auth {
            let grant = current(grant, rotated(ctx, &grant_secret(ctx, &id)).await?);
            granted.push((id, grant));
        }
    }
    Ok(granted)
}

pub(crate) fn expiring(grant: &Grant, now_ms: u64) -> bool {
    grant.expires_at <= now_ms.saturating_add(AHEAD_MS)
}

pub(crate) fn due(grant: &Grant, now_ms: u64) -> bool {
    grant.refused.is_none() && expiring(grant, now_ms)
}

fn percent_encoded(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        let plain = byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte);
        match plain {
            true => encoded.push(byte as char),
            false => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

pub(crate) fn refresh_body(grant: &Grant) -> (String, Vec<u8>) {
    let mut fields = vec![
        ("grant_type", "refresh_token".to_owned()),
        ("refresh_token", grant.refresh.clone()),
        ("client_id", grant.client_id.clone()),
    ];
    if let Some(secret) = &grant.client_secret {
        fields.push(("client_secret", secret.clone()));
    }
    let scoped = !grant.scopes.is_empty();
    if scoped {
        fields.push(("scope", grant.scopes.join(" ")));
    }
    token_body(&fields, grant.form)
}

pub(crate) fn token_body(fields: &[(&str, String)], form: bool) -> (String, Vec<u8>) {
    if form {
        let pairs: Vec<String> = fields
            .iter()
            .map(|(name, value)| format!("{name}={}", percent_encoded(value)))
            .collect();
        let kind = "application/x-www-form-urlencoded".to_owned();
        return (kind, pairs.join("&").into_bytes());
    }
    let object: serde_json::Map<String, serde_json::Value> = fields
        .iter()
        .map(|(name, value)| ((*name).to_owned(), serde_json::Value::String(value.clone())))
        .collect();
    let body = serde_json::to_vec(&object).unwrap_or_default();
    ("application/json".to_owned(), body)
}

pub(crate) fn renewed(grant: &Grant, answered: &[u8], now_ms: u64) -> Result<Grant, Error> {
    let tokens: Tokens = serde_json::from_slice(answered)
        .map_err(|error| invalid(format!("{} answered no tokens: {error}", grant.token_url)))?;
    if let Some(sentence) = tokens.bound(&grant.token_url) {
        return Ok(Grant {
            refused: Some(sentence),
            ..grant.clone()
        });
    }
    Ok(Grant {
        expires_at: tokens.expires_at(now_ms),
        refresh: tokens
            .refresh_token
            .unwrap_or_else(|| grant.refresh.clone()),
        access: tokens.access_token,
        refused: None,
        ..grant.clone()
    })
}

pub(crate) fn refusal(url: &str, status: u16, answered: &[u8]) -> String {
    let said: serde_json::Value = serde_json::from_slice(answered).unwrap_or_default();
    let told = ["/error/message", "/error_description", "/message", "/error"];
    let words = told.iter().find_map(|at| said.pointer(at)?.as_str());
    let words = words.map(str::to_owned);
    let words = words.or_else(|| model_wire::page_words(answered));
    let words = words.unwrap_or_else(|| {
        let raw = String::from_utf8_lossy(answered);
        raw.chars().take(300).collect()
    });
    format!("{url} answered {status}: {words}")
}

pub(crate) fn lapses(status: u16) -> bool {
    matches!(status, 400 | 401)
}

pub(crate) fn answered_refresh(
    grant: &Grant,
    status: u16,
    answered: &[u8],
    now_ms: u64,
) -> Result<Grant, Error> {
    if status == 200 {
        return renewed(grant, answered, now_ms);
    }
    let sentence = refusal(&grant.token_url, status, answered);
    match lapses(status) {
        true => Ok(Grant {
            refused: Some(sentence),
            ..grant.clone()
        }),
        false => Err(invalid(sentence)),
    }
}

pub(crate) struct Answered {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub nonce: Option<String>,
}

fn proof_id(grant: &Grant, now_ms: u64, attempt: u64) -> String {
    dpop::id_of(&format!("{}:{now_ms}:{attempt}", grant.refresh))
}

fn offered_nonce(headers: &[(String, String)]) -> Option<String> {
    headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(dpop::NONCE_HEADER))
        .map(|(_, value)| value.clone())
}

pub(crate) fn nonce_asked(answered: &Answered) -> Option<String> {
    let said: serde_json::Value = serde_json::from_slice(&answered.body).ok()?;
    let asks = said["error"] == dpop::NONCE_ASKED;
    let offered = offered_nonce(&answered.headers)?;
    let fresh = answered.nonce.as_deref() != Some(offered.as_str());
    (asks && fresh).then_some(offered)
}

pub(crate) fn settled(grant: &Grant, answered: &Answered, now_ms: u64) -> Result<Grant, Error> {
    let renewed = answered_refresh(grant, answered.status, &answered.body, now_ms)?;
    let nonce = offered_nonce(&answered.headers).or_else(|| answered.nonce.clone());
    let proof = grant.proof.as_ref().map(|proof| {
        Box::new(Proof {
            key: proof.key.clone(),
            nonce,
        })
    });
    Ok(Grant { proof, ..renewed })
}

async fn asked_refresh(
    ctx: &Ctx,
    grant: &Grant,
    now_ms: u64,
    attempt: u64,
    nonce: Option<String>,
) -> Result<Answered, Error> {
    let (kind, body) = refresh_body(grant);
    let mut headers = vec![("content-type".to_owned(), kind)];
    if let Some(proof) = &grant.proof {
        let id = proof_id(grant, now_ms, attempt);
        let at_seconds = now_ms / 1000;
        let proven = dpop::proof(
            &proof.key,
            &grant.token_url,
            &id,
            at_seconds,
            nonce.as_deref(),
        )
        .map_err(|error| invalid(format!("the grant's proof key: {error}")))?;
        headers.push((dpop::HEADER.to_owned(), proven));
    }
    let head = Head {
        method: Method::Post,
        target: grant.token_url.clone(),
        headers,
    };
    let opened = hosted::open(ctx, &head, body).await?;
    let body = hosted::whole(ctx, opened.stream).await?;
    Ok(Answered {
        status: opened.status,
        headers: opened.headers,
        body,
        nonce,
    })
}

async fn refreshed(ctx: &Ctx, grant: &Grant, now_ms: u64) -> Result<Grant, Error> {
    let nonce = grant.proof.as_ref().and_then(|proof| proof.nonce.clone());
    let first = asked_refresh(ctx, grant, now_ms, 0, nonce).await?;
    let answered = match nonce_asked(&first) {
        Some(nonce) => asked_refresh(ctx, grant, now_ms, 1, Some(nonce)).await?,
        None => first,
    };
    settled(grant, &answered, now_ms)
}

async fn grant_of(ctx: &Ctx, id: &Registered) -> Result<Option<Grant>, Error> {
    let account = named(ctx, id).await?;
    let Some(Auth::Grant(grant)) = account.map(|account| account.auth) else {
        return Ok(None);
    };
    Ok(Some(grant))
}

pub(crate) fn still_held(current: &[(Registered, Grant)], id: &Registered, from: &Grant) -> bool {
    current
        .iter()
        .any(|(registration, grant)| registration == id && grant == from)
}

struct Renewed {
    id: Registered,
    from: Grant,
    to: Grant,
}

async fn renewed_by_its_provider(
    ctx: &Ctx,
    id: &Registered,
    now_ms: u64,
) -> Result<Option<Renewed>, Error> {
    let still_due = grant_of(ctx, id).await?.filter(|grant| due(grant, now_ms));
    let Some(from) = still_due else {
        return Ok(None);
    };
    let to = refreshed(ctx, &from, now_ms).await?;
    let id = id.clone();
    Ok(Some(Renewed { id, from, to }))
}

async fn keep_renewed(ctx: &Ctx, renewed: &[Renewed]) -> Result<(), Error> {
    if renewed.is_empty() {
        return Ok(());
    }
    hosted::hold(ctx).await?;
    let now = granted_of(ctx, |id| renewed.iter().any(|one| one.id == *id)).await?;
    for Renewed { id, from, to } in renewed {
        if still_held(&now, id, from) {
            let text = serde_json::to_vec(to).map_err(|error| invalid(error.to_string()))?;
            hosted::keep(ctx, &grant_secret(ctx, id), text).await?;
        }
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Renewal {
    pub(crate) in_another_run: Vec<Registered>,
    pub(crate) failed: Option<Error>,
}

async fn renewed_here(ctx: &Ctx, renewal: &mut Renewal) -> Result<(), Error> {
    let now_ms = ctx.env().time;
    let mut locked = Vec::new();
    for (id, grant) in granted(ctx).await? {
        let renews_now = due(&grant, now_ms)
            && crate::taking::renewable(ctx, &id)?
            && crate::taking::is_renewal_under_way(ctx, &id)?;
        if !renews_now {
            continue;
        }
        match hosted::lock(ctx, &grant_secret(ctx, &id)).await? {
            Lock::Busy => renewal.in_another_run.push(id),
            Lock::Taken => locked.push(id),
        }
    }
    let asked = locked
        .iter()
        .map(|id| renewed_by_its_provider(ctx, id, now_ms));
    let mut renewed = Vec::new();
    for answered in program::all(asked).await {
        match answered {
            Ok(answered) => renewed.extend(answered),
            Err(error) => {
                renewal.failed.get_or_insert(error);
            }
        }
    }
    keep_renewed(ctx, &renewed).await?;
    for id in &locked {
        hosted::unlock(ctx, &grant_secret(ctx, id)).await?;
    }
    Ok(())
}

pub(crate) async fn renew(ctx: &Ctx) -> Renewal {
    let mut renewal = Renewal::default();
    if let Err(error) = renewed_here(ctx, &mut renewal).await {
        renewal.failed.get_or_insert(error);
    }
    renewal
}

pub(crate) fn renews_at(grant: &Grant, now_ms: u64) -> u64 {
    match due(grant, now_ms) {
        true => now_ms.saturating_add(AHEAD_MS),
        false => grant.expires_at.saturating_sub(AHEAD_MS),
    }
}

pub(crate) async fn announced(ctx: &Ctx, renewal: &Renewal) -> Result<(), Error> {
    let program = &ctx.env().program;
    let known_here = |id: &Registered| !renewal.in_another_run.contains(id);
    for (account, grant) in granted_of(ctx, known_here).await? {
        if !crate::taking::renewable(ctx, &account)? {
            continue;
        }
        if let Some(why) = grant.refused {
            hosted::land(ctx, &Op::Lapsed { account, why }).await?;
            continue;
        }
        let key = account.key();
        let ends = grant.expires_at;
        let is_said = model::ACCESS.row_of(ctx, program, &key)? == Some(ends)
            && model::RENEWALS.row_of(ctx, program, &key)?.is_some();
        if !is_said {
            let renews_at = renews_at(&grant, ctx.env().time);
            let holds = Op::Holds {
                account,
                ends,
                renews_at,
            };
            hosted::land(ctx, &holds).await?;
        }
    }
    Ok(())
}

pub(crate) fn reached(account: &Account, now_ms: u64) -> Reached {
    let mut headers = account.headers.clone();
    match &account.auth {
        Auth::None => {}
        Auth::Key { header, value } => headers.push((header.clone(), value.clone())),
        Auth::Grant(grant) => {
            if let Some(why) = &grant.refused {
                return Reached::Refused(why.clone());
            }
            if grant.expires_at <= now_ms {
                return Reached::Expired(format!(
                    "the grant of {} expired at {} ms and this node has not renewed it yet",
                    account.name, grant.expires_at
                ));
            }
            let value = format!("{}{}", grant.prefix, grant.access);
            headers.push((grant.header.clone(), value));
        }
    }
    Reached::Credential(headers)
}
