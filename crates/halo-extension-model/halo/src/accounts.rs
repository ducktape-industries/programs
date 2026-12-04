//! The accounts this node answers model calls as: its `accounts` secret, the JSON it took sealed
//! from the chain, and each grant's newest form in its own `grant-<name>` secret, refreshed a minute
//! before it expires by the one run holding its lock, outside HOLD, and kept under HOLD only over
//! the grant it began from or an older one.
use abi::role::halo::Lock;
use abi::role::halo::http::{Head, Method};
use model_wire::adapt::{Credential, Provider};
use program::{Ctx, Error, invalid};
use serde::{Deserialize, Serialize};

use crate::hosted;

pub(crate) const ACCOUNTS: &str = "accounts";
const GRANT: &str = "grant-";
const AHEAD_MS: u64 = 60_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Account {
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
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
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

pub(crate) fn grant_secret(name: &str) -> String {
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

async fn rotated(ctx: &Ctx, name: &str) -> Result<Option<Grant>, Error> {
    let secret = grant_secret(name);
    let Some(text) = hosted::secret(ctx, &secret).await? else {
        return Ok(None);
    };
    if text.is_empty() {
        return Ok(None);
    }
    serde_json::from_slice(&text)
        .map(Some)
        .map_err(|error| invalid(format!("the {secret} secret is not a grant: {error}")))
}

pub(crate) fn current(kept: Grant, rotated: Option<Grant>) -> Grant {
    match rotated {
        Some(rotated) if rotated.expires_at >= kept.expires_at => rotated,
        _ => kept,
    }
}

pub(crate) async fn held(ctx: &Ctx, provider: &str) -> Result<Vec<Account>, Error> {
    let mut held = Vec::new();
    for mut account in kept(ctx).await? {
        let its = account
            .key()
            .is_some_and(|(serving, _)| serving == provider);
        if !its {
            continue;
        }
        if let Auth::Grant(grant) = &account.auth {
            let grant = current(grant.clone(), rotated(ctx, &account.name).await?);
            account.auth = Auth::Grant(grant);
        }
        held.push(account);
    }
    Ok(held)
}

pub(crate) async fn named(ctx: &Ctx, provider: &str, name: &str) -> Result<Option<Account>, Error> {
    let held = held(ctx, provider).await?;
    Ok(held.into_iter().find(|account| account.name == name))
}

async fn granted(ctx: &Ctx) -> Result<Vec<(String, Grant)>, Error> {
    let mut granted = Vec::new();
    for account in kept(ctx).await? {
        if let Auth::Grant(grant) = account.auth {
            let grant = current(grant, rotated(ctx, &account.name).await?);
            granted.push((account.name, grant));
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
    let scoped = !grant.scopes.is_empty();
    if scoped {
        fields.push(("scope", grant.scopes.join(" ")));
    }
    if grant.form {
        let pairs: Vec<String> = fields
            .iter()
            .map(|(name, value)| format!("{name}={}", percent_encoded(value)))
            .collect();
        let kind = "application/x-www-form-urlencoded".to_owned();
        return (kind, pairs.join("&").into_bytes());
    }
    let object: serde_json::Map<String, serde_json::Value> = fields
        .into_iter()
        .map(|(name, value)| (name.to_owned(), serde_json::Value::String(value)))
        .collect();
    let body = serde_json::to_vec(&object).unwrap_or_default();
    ("application/json".to_owned(), body)
}

pub(crate) fn renewed(grant: &Grant, answered: &[u8], now_ms: u64) -> Result<Grant, Error> {
    let tokens: Tokens = serde_json::from_slice(answered)
        .map_err(|error| invalid(format!("{} answered no tokens: {error}", grant.token_url)))?;
    let lasts_ms = tokens.expires_in.unwrap_or(3600).saturating_mul(1000);
    Ok(Grant {
        expires_at: now_ms.saturating_add(lasts_ms),
        refresh: tokens
            .refresh_token
            .unwrap_or_else(|| grant.refresh.clone()),
        access: tokens.access_token,
        refused: None,
        ..grant.clone()
    })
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
    let words: String = String::from_utf8_lossy(answered)
        .chars()
        .take(300)
        .collect();
    let sentence = format!("{} answered {status}: {words}", grant.token_url);
    match lapses(status) {
        true => Ok(Grant {
            refused: Some(sentence),
            ..grant.clone()
        }),
        false => Err(invalid(sentence)),
    }
}

async fn refreshed(ctx: &Ctx, grant: &Grant, now_ms: u64) -> Result<Grant, Error> {
    let (kind, body) = refresh_body(grant);
    let head = Head {
        method: Method::Post,
        target: grant.token_url.clone(),
        headers: vec![("content-type".to_owned(), kind)],
    };
    let opened = hosted::open(ctx, &head, body).await?;
    let answered = hosted::whole(ctx, opened.stream).await?;
    answered_refresh(grant, opened.status, &answered, now_ms)
}

async fn grant_of(ctx: &Ctx, name: &str) -> Result<Option<Grant>, Error> {
    let granted = granted(ctx).await?;
    let named = granted.into_iter().find(|(kept, _)| kept == name);
    Ok(named.map(|(_, grant)| grant))
}

pub(crate) async fn renew(ctx: &Ctx) -> Result<(), Error> {
    let now_ms = ctx.env().time;
    let mut refreshes = Vec::new();
    let mut failed = None;
    for (name, grant) in granted(ctx).await? {
        if !due(&grant, now_ms) {
            continue;
        }
        let lock = grant_secret(&name);
        let another_run_refreshes = hosted::lock(ctx, &lock).await? == Lock::Busy;
        if another_run_refreshes {
            continue;
        }
        let still_due = grant_of(ctx, &name)
            .await?
            .filter(|grant| due(grant, now_ms));
        let Some(from) = still_due else {
            hosted::unlock(ctx, &lock).await?;
            continue;
        };
        match refreshed(ctx, &from, now_ms).await {
            Ok(grant) => refreshes.push((name, from, grant)),
            Err(error) => {
                hosted::unlock(ctx, &lock).await?;
                failed.get_or_insert(error);
            }
        }
    }
    if !refreshes.is_empty() {
        hosted::hold(ctx).await?;
        let now = granted(ctx).await?;
        for (name, from, grant) in refreshes {
            let kept = now
                .iter()
                .find(|(kept, _)| *kept == name)
                .map(|(_, kept)| kept);
            if supersedes(&grant, &from, kept) {
                let text = serde_json::to_vec_pretty(&grant).unwrap_or_default();
                hosted::keep(ctx, &grant_secret(&name), text).await?;
            }
            hosted::unlock(ctx, &grant_secret(&name)).await?;
        }
    }
    match failed {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

pub(crate) fn supersedes(refreshed: &Grant, from: &Grant, kept: Option<&Grant>) -> bool {
    let Some(kept) = kept else {
        return false;
    };
    let unchanged = kept == from;
    let renewed_later = refreshed.refused.is_none() && refreshed.expires_at > kept.expires_at;
    unchanged | renewed_later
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
