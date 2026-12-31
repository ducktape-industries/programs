//! Each sealed account and its current grant belong to one registration. A renewal locks that
//! registration, asks its provider outside HOLD, then checks it again under HOLD and keeps the
//! answer at once; what this node holds is said to model, never of a grant another run is renewing.
use abi::role::halo::Lock;
use abi::role::halo::http::{Head, Method, Response};
use contract::address::{is_outside, same_server};
use contract::{Kind, Op, Registered};
use program::{Ctx, Error, QueryCtx, invalid};
use serde::de::DeserializeOwned;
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
    /// The provider it was added as.
    #[serde(default, rename = "service")]
    pub provider: String,
    pub base: String,
    pub auth: Auth,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
}

/// An account as it goes sealed on chain, where anyone reads the sealed bytes: good for its owner alone.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Owned {
    pub owner: u64,
    #[serde(flatten)]
    pub account: Account,
}

impl Account {
    pub(crate) fn key(&self) -> (String, String) {
        (self.provider.clone(), self.name.clone())
    }

    pub(crate) fn registered(&self) -> Registered {
        model::registered(&self.key(), self.registration)
    }

    pub(crate) fn kind(&self) -> Kind {
        match self.auth {
            Auth::Grant(_) => Kind::Grant,
            Auth::Key { .. } => Kind::Key,
            Auth::None => Kind::None,
        }
    }

    pub(crate) fn as_asked(&self) -> model_adapter_trait::Account {
        model_adapter_trait::Account {
            base: self.base.clone(),
            signed_in: self.kind() == Kind::Grant,
        }
    }

    /// The header its key or login stands in.
    pub(crate) fn shows_in(&self) -> Option<&str> {
        match &self.auth {
            Auth::None => None,
            Auth::Key { header, .. } => Some(header),
            Auth::Grant(grant) => Some(&grant.header),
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
    pub renewal: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tried_early: bool,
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
}

impl Tokens {
    pub(crate) fn expires_at(&self, now_ms: u64) -> u64 {
        let lasts_ms = self.expires_in.unwrap_or(3600).saturating_mul(1000);
        now_ms.saturating_add(lasts_ms)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reached {
    Credential(Vec<(String, String)>),
    Refused(String),
    Expired(String),
}

/// Why it stops is told on chain, and serde_json's own words quote the key or token that stands there.
pub(crate) fn unquoted<T: DeserializeOwned>(secret: &[u8]) -> Result<T, String> {
    let stops = |error: serde_json::Error| {
        let (line, column) = (error.line(), error.column());
        format!("it stops reading at line {line}, column {column}")
    };
    serde_json::from_slice(secret).map_err(stops)
}

/// The accounts a node keeps, without what an earlier build kept beside them for one signed in by a
/// program of its provider's: the name of a folder, and no credential.
pub(crate) fn read(secret: &[u8]) -> Result<Vec<Account>, String> {
    let mut entries: Vec<serde_json::Value> = unquoted(secret)?;
    entries.retain(|entry| entry.pointer("/auth/kept").is_none());
    let accounts: Result<Vec<Account>, serde_json::Error> =
        entries.into_iter().map(serde_json::from_value).collect();
    accounts.map_err(|_| "an entry of it is no account".to_owned())
}

/// The accounts a node keeps with what they hold: a key, a login, or headers of their own.
pub(crate) async fn kept(ctx: &Ctx) -> Result<Vec<Account>, Error> {
    if !hosted::keeps_secrets(&hosted::placement(ctx).await?) {
        return Ok(Vec::new());
    }
    let Some(text) = hosted::secret(ctx, ACCOUNTS).await? else {
        return Ok(Vec::new());
    };
    read(&text).map_err(|why| invalid(format!("the {ACCOUNTS} secret is not accounts: {why}")))
}

/// An account added here: its provider and name, and what the chain keeps of it.
pub(crate) type Row = ((String, String), model::Kept);

/// The accounts a node keeps, each as the provider it was added as. An earlier build read the provider
/// from an account's address and kept another word beside it, which this puts right by the row of the
/// account added here under the name.
pub(crate) fn as_added(mut kept: Vec<Account>, here: &[Row]) -> Vec<Account> {
    for account in &mut kept {
        if here.iter().any(|(key, _)| *key == account.key()) {
            continue;
        }
        let added = here.iter().find(|((_, name), row)| {
            *name == account.name && same_server(row.base(), &account.base)
        });
        if let Some(((provider, _), _)) = added {
            account.provider = provider.clone();
        }
    }
    kept
}

pub(crate) fn rows_here(ctx: &QueryCtx, node: &Vec<u8>) -> Result<Vec<Row>, Error> {
    let program = &ctx.env().program;
    let on_node = model::ON_NODE.rows_of(ctx, program, model::ON_NODE.prefix_of(node))?;
    let mut here = Vec::new();
    for (_, key) in on_node {
        let row = model::ACCOUNTS.row_of(ctx, program, &key)?;
        here.extend(row.map(|row| (key, row)));
    }
    Ok(here)
}

/// Every account of this node: those it keeps, and those that hold nothing, as the chain has them.
pub(crate) async fn held(ctx: &Ctx) -> Result<Vec<Account>, Error> {
    let node = hosted::placement(ctx).await?.node;
    let here = rows_here(ctx, &node)?;
    let mut held = as_added(kept(ctx).await?, &here);
    for (key, row) in &here {
        let is_kept = held.iter().any(|account| account.key() == *key);
        if row.kind() == Kind::None && !is_kept {
            let id = crate::taking::registration(ctx, key)?;
            held.push(crate::taking::unsealed(&id, row)?);
        }
    }
    Ok(held)
}

pub(crate) async fn keep_all(ctx: &Ctx, accounts: &[Account]) -> Result<(), Error> {
    let text = serde_json::to_vec_pretty(accounts).map_err(|error| invalid(error.to_string()))?;
    hosted::keep(ctx, ACCOUNTS, text).await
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
    let grant = unquoted(&text)
        .map_err(|why| invalid(format!("the {secret} secret is not a grant: {why}")))?;
    Ok(Some(grant))
}

impl Grant {
    pub(crate) fn replaced_by(&self, rotated: &Grant) -> bool {
        rotated.id() >= self.id()
    }

    pub(crate) fn id(&self) -> model::Access {
        match self.renewal {
            Some(number) => model::Access::Renewal(number),
            None => model::Access::Until(self.expires_at),
        }
    }
}

pub(crate) fn current(kept: Grant, rotated: Option<Grant>) -> Grant {
    rotated
        .filter(|grant| kept.replaced_by(grant))
        .unwrap_or(kept)
}

pub(crate) async fn named(ctx: &Ctx, id: &Registered) -> Result<Option<Account>, Error> {
    match credential(ctx, &kept(ctx).await?, id).await? {
        Some(account) => Ok(Some(account)),
        None => credential(ctx, &held(ctx).await?, id).await,
    }
}

pub(crate) async fn credential(
    ctx: &Ctx,
    held: &[Account],
    id: &Registered,
) -> Result<Option<Account>, Error> {
    let Some(mut account) = held.iter().find(|entry| entry.registered() == *id).cloned() else {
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
    for account in held(ctx).await? {
        let id = account.registered();
        if !wanted(&id) {
            continue;
        }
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

pub(crate) fn grants(status: u16) -> bool {
    (200..300).contains(&status)
}

pub(crate) fn tokens(url: &str, answered: &[u8]) -> Result<Tokens, String> {
    unquoted(answered).map_err(|why| format!("{url} answered no tokens: {why}"))
}

pub(crate) fn renewed(grant: &Grant, answered: &[u8], now_ms: u64) -> Result<Grant, Error> {
    let tokens = tokens(&grant.token_url, answered).map_err(invalid)?;
    Ok(Grant {
        renewal: Some(
            grant
                .renewal
                .unwrap_or_default()
                .checked_add(1)
                .ok_or_else(|| invalid("no further renewal number remains"))?,
        ),
        tried_early: false,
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
    if grants(status) {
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

/// What is answered where a login's tokens are given. An adapter or whoever sealed the login says where
/// that is, and what is inside this computer is its owner's to open, so nothing there is asked.
pub(crate) async fn asked_for_tokens(
    ctx: &Ctx,
    url: &str,
    (kind, body): (String, Vec<u8>),
) -> Result<Response, Error> {
    if !is_outside(url) {
        return Err(invalid(format!(
            "{url} is no address outside this computer, where a login's tokens are asked for"
        )));
    }
    let head = Head {
        method: Method::Post,
        target: url.to_owned(),
        headers: vec![("content-type".to_owned(), kind)],
    };
    ctx.http(&head, &body).await
}

async fn refreshed(ctx: &Ctx, grant: &Grant, now_ms: u64) -> Result<Grant, Error> {
    let answer = asked_for_tokens(ctx, &grant.token_url, refresh_body(grant)).await?;
    answered_refresh(grant, answer.status, &answer.body, now_ms)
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

enum Reason {
    Scheduled,
    Early,
}

fn reason(ctx: &QueryCtx, id: &Registered, grant: &Grant) -> Result<Option<Reason>, Error> {
    if grant.refused.is_some() {
        return Ok(None);
    }
    let key = id.key();
    let program = &ctx.env().program;
    let lapse = model::LAPSES.row_of(ctx, program, &key)?;
    let early = !grant.tried_early && lapse == Some(model::Lapse::Early(grant.id()));
    if early {
        return Ok(Some(Reason::Early));
    }
    let scheduled = due(grant, ctx.env().time) && crate::taking::is_renewal_under_way(ctx, id)?;
    if scheduled {
        let known = model::RENEWED
            .row_of(ctx, program, &key)?
            .map(|held| held.number);
        return Ok((known == grant.renewal).then_some(Reason::Scheduled));
    }
    Ok(None)
}

struct Renewed {
    id: Registered,
    from: Grant,
    to: Grant,
}

async fn renewed_by_its_provider(ctx: &Ctx, id: &Registered) -> Result<Option<Renewed>, Error> {
    let Some(from) = grant_of(ctx, id).await? else {
        return Ok(None);
    };
    let Some(reason) = reason(ctx, id, &from)? else {
        return Ok(None);
    };
    let to = match refreshed(ctx, &from, ctx.env().time).await {
        Ok(to) => to,
        Err(_) if matches!(reason, Reason::Early) => Grant {
            tried_early: true,
            ..from.clone()
        },
        Err(error) => return Err(error),
    };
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
    let mut locked = Vec::new();
    for (id, grant) in granted(ctx).await? {
        let renews_now = reason(ctx, &id, &grant)?.is_some() && crate::taking::renewable(ctx, &id)?;
        if !renews_now {
            continue;
        }
        match hosted::lock(ctx, &grant_secret(ctx, &id)).await? {
            Lock::Busy => renewal.in_another_run.push(id),
            Lock::Taken => locked.push(id),
        }
    }
    let asked = locked.iter().map(|id| renewed_by_its_provider(ctx, id));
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
        let missed = grant.tried_early
            && model::LAPSES.row_of(ctx, program, &key)? == Some(model::Lapse::Early(grant.id()));
        if missed {
            let outcome = Op::Unrenewed {
                account,
                number: grant.renewal,
                ends,
                renews_at: renews_at(&grant, ctx.env().time),
            };
            hosted::land(ctx, &outcome).await?;
            continue;
        }
        let known = model::RENEWED
            .row_of(ctx, program, &key)?
            .map(|held| held.number);
        let is_said = known == grant.renewal
            && model::ACCESS.row_of(ctx, program, &key)? == Some(ends)
            && model::RENEWALS.row_of(ctx, program, &key)?.is_some();
        if !is_said {
            let renews_at = renews_at(&grant, ctx.env().time);
            let holds = match grant.renewal {
                Some(number) => Op::Renewed {
                    account,
                    number,
                    ends,
                    renews_at,
                },
                None => Op::Holds {
                    account,
                    ends,
                    renews_at,
                },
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
