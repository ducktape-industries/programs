//! OAuth for an outside agent product (RFC 6749, 7591, 8414, 9728): the metadata a client finds the
//! door by, dynamic registration, the page where a person names the agent account and gets the code
//! to confirm in their app, the approval's outcome sent back, and the code and refresh grants. Anybody
//! reaches these, so each asks connect at this node first and lands only what connect would take.
use abi::role::halo::Lock;
use borsh::BorshDeserialize;
use connect::{
    Agent, Asking, Client, ClientRow, Issuing, Op, Query, Reply, RequestRow, RequestState, host_of,
    redirects,
};
use program::{Ctx, Error, unexpected_reply};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::hosted::{self, said};
use crate::pages::{Ahead, Naming, Waiting, again, choosing, language, naming, stopped, waiting};
use crate::wire::{Answer, Asked, FORM_BYTES, encoded, field};

type Served = Result<Answer, Answer>;

type Found = (Client, String, Vec<String>, String);

pub(crate) fn hashed(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}

pub(crate) fn drawn(secret: &[u8], purpose: &str, form: &[(String, String)]) -> String {
    abi::hex(&Sha256::digest(abi::encode(&(secret, purpose, form))))
}

pub(crate) fn confirm_code(random: &str) -> String {
    let drawn = random
        .get(..8)
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .unwrap_or(0);
    format!("{:06}", drawn % 1_000_000)
}

pub(crate) fn sent_back(uri: &str, pairs: &[(&str, &str)]) -> String {
    let joined: Vec<String> = pairs
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| format!("{name}={}", encoded(value)))
        .collect();
    let separator = match uri.contains('?') {
        true => '&',
        false => '?',
    };
    format!("{uri}{separator}{}", joined.join("&"))
}

fn failed(error: &str, description: &str) -> Answer {
    let body = json!({ "error": error, "error_description": description });
    Answer::json(400, &body).with("cache-control", "no-store")
}

fn server_error(error: Error) -> Answer {
    let body = json!({ "error": "server_error", "error_description": said(error) });
    Answer::json(500, &body)
}

async fn landed<T: BorshDeserialize>(ctx: &Ctx, op: &Op) -> Result<T, String> {
    let output = hosted::land(ctx, op).await.map_err(said)?;
    abi::decode(&output).map_err(|fault| fault.sentence)
}

pub(crate) fn resource(door: &Asked) -> Answer {
    let base = door.base();
    Answer::json(
        200,
        &json!({
            "resource": connect::resource(&base),
            "authorization_servers": [base],
            "bearer_methods_supported": ["header"],
        }),
    )
}

pub(crate) fn server(door: &Asked) -> Answer {
    let base = door.base();
    let at = |path: &str| format!("{base}{path}");
    Answer::json(
        200,
        &json!({
            "issuer": at(""),
            "authorization_endpoint": at("/authorize"),
            "token_endpoint": at("/token"),
            "registration_endpoint": at("/register"),
            "revocation_endpoint": at("/revoke"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": ["none"],
            "revocation_endpoint_auth_methods_supported": ["none"],
            "client_id_metadata_document_supported": true,
            "jwks_uri": at("/jwks"),
            "subject_types_supported": [],
            "id_token_signing_alg_values_supported": [],
        }),
    )
}

pub(crate) fn keys() -> Answer {
    Answer::json(200, &json!({ "keys": [] }))
}

fn uris(value: &Value) -> Vec<String> {
    value["redirect_uris"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

pub(crate) fn register(door: &Asked) -> Served {
    let asked: Value = serde_json::from_slice(&door.body)
        .map_err(|fault| failed("invalid_client_metadata", &fault.to_string()))?;
    let name = asked["client_name"]
        .as_str()
        .unwrap_or("an outside agent")
        .to_owned();
    let client = ClientRow {
        name,
        redirect_uris: uris(&asked),
    };
    let sends_back = |uri: &String| host_of(uri).is_some();
    if !client.redirect_uris.iter().any(sends_back) {
        let why = "a client names at least one redirect URI that has a host";
        return Err(failed("invalid_redirect_uri", why));
    }
    let registered = json!({
        "client_id": client.id(),
        "client_name": client.name,
        "redirect_uris": client.redirect_uris,
        "token_endpoint_auth_method": "none",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
    });
    Ok(Answer::json(201, &registered))
}

/// The host a client is known by, without which connect takes no request of it.
fn hosts(client: &str, url: &str) -> Result<String, String> {
    let host = host_of(url).ok_or_else(|| format!("client {client} names no host"))?;
    Ok(host.to_owned())
}

async fn documented(ctx: &Ctx, url: &str) -> Result<Found, String> {
    let host = hosts(url, url)?;
    let response = hosted::fetched(ctx, url).await.map_err(said)?;
    if response.status != 200 {
        return Err(format!(
            "client {url}'s metadata document answered {}",
            response.status
        ));
    }
    if response.body.len() > FORM_BYTES {
        return Err(format!(
            "client {url}'s metadata document is longer than {FORM_BYTES} bytes"
        ));
    }
    let document: Value = serde_json::from_slice(&response.body)
        .map_err(|fault| format!("client {url}'s metadata document is no JSON: {fault}"))?;
    if document["client_id"].as_str() != Some(url) {
        return Err(format!(
            "client {url}'s metadata document names another client_id"
        ));
    }
    let name = document["client_name"].as_str().unwrap_or(&host).to_owned();
    let redirect_uris = uris(&document);
    let client = Client::Document {
        url: url.to_owned(),
        name: name.clone(),
        redirect_uris: redirect_uris.clone(),
    };
    Ok((client, name, redirect_uris, host))
}

async fn registered(ctx: &Ctx, id: &str, redirect_uri: &str) -> Result<Found, String> {
    let asked = Query::Client { id: id.to_owned() };
    let Reply::Client(Some(row)) = hosted::connect(ctx, &asked).await.map_err(said)? else {
        return Err(format!("no client {id} is registered here"));
    };
    let host = hosts(id, redirect_uri)?;
    let client = Client::Registered { id: id.to_owned() };
    Ok((client, row.name, row.redirect_uris, host))
}

struct Known {
    client: Client,
    name: String,
    host: String,
}

async fn known(ctx: &Ctx, id: &str, redirect_uri: &str) -> Result<Known, String> {
    let (client, name, redirect_uris, host) = match id.starts_with("https://") {
        true => documented(ctx, id).await?,
        false => registered(ctx, id, redirect_uri).await?,
    };
    if !redirects(&redirect_uris, redirect_uri) {
        return Err(format!("{redirect_uri} is no redirect URI of client {id}"));
    }
    Ok(Known { client, name, host })
}

fn authorizable(
    response_type: &str,
    method: &str,
    challenge: &str,
    resource: &str,
    base: &str,
) -> Result<(), String> {
    if response_type != "code" {
        return Err("only the authorization code flow (response_type=code) connects".into());
    }
    if method != "S256" {
        return Err("a client connects with PKCE, its challenge method S256".into());
    }
    if challenge.is_empty() {
        return Err("a client connects with PKCE, and this request carries no challenge".into());
    }
    let served = connect::resource(base);
    if resource != served {
        return Err(format!(
            "this door serves the resource {served}, not {resource}"
        ));
    }
    Ok(())
}

pub(crate) async fn form(ctx: &Ctx, door: &Asked) -> Served {
    let language = language(door);
    let asked = &door.query;
    let get = |name: &str| field(asked, name).unwrap_or_default();
    let base = door.base();
    let served = connect::resource(&base);
    let resource = field(asked, "resource").unwrap_or(&served);
    let method = get("code_challenge_method");
    authorizable(
        get("response_type"),
        method,
        get("code_challenge"),
        resource,
        &base,
    )
    .map_err(|why| stopped(language, &why))?;
    let known = known(ctx, get("client_id"), get("redirect_uri"))
        .await
        .map_err(|why| stopped(language, &why))?;
    let page = hosted::random(ctx).await.map_err(server_error)?;
    let carried = [
        ("client_id", get("client_id")),
        ("redirect_uri", get("redirect_uri")),
        ("state", get("state")),
        ("code_challenge", get("code_challenge")),
        ("resource", resource),
        ("page", page.as_str()),
    ];
    let shown = Naming {
        product: &known.name,
        host: &known.host,
        carried: &carried,
    };
    Ok(naming(language, &base, &shown))
}

pub(crate) fn own_page(door: &Asked) -> Result<(), String> {
    match door.header("origin") == Some(door.origin()) {
        true => Ok(()),
        false => Err("this form was sent from another site".to_owned()),
    }
}

const CARRIED: [&str; 7] = [
    "client_id",
    "redirect_uri",
    "state",
    "code_challenge",
    "resource",
    "page",
    "name",
];

/// What a name typed on the page means: one agent account, or several for the person to choose from.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Meant {
    One(Agent),
    Several(Vec<u64>),
}

pub(crate) fn meant(name: &str, held: Vec<u64>, chosen: Option<&str>) -> Result<Meant, String> {
    if let Some(chosen) = chosen {
        let account = held.into_iter().find(|held| held.to_string() == chosen);
        let account = account.ok_or_else(|| format!("account {chosen} is not named {name}"))?;
        return Ok(Meant::One(Agent::Existing { account }));
    }
    Ok(match held.as_slice() {
        [] => Meant::One(Agent::New {
            name: name.to_owned(),
            bio: None,
        }),
        [account] => Meant::One(Agent::Existing { account: *account }),
        _ => Meant::Several(held),
    })
}

async fn named(ctx: &Ctx, user: u64, form: &[(String, String)]) -> Result<Meant, String> {
    let name = field(form, "name").unwrap_or_default().trim();
    if name.is_empty() {
        return Err("the agent account has no name".to_owned());
    }
    let held = hosted::named(ctx, user, name).await.map_err(said)?;
    meant(name, held, field(form, "account"))
}

/// Which request the sent page goes on with.
enum Taken {
    /// Its own, made just now or by the same page sent before.
    Own(u64),
    /// None: another one is ahead of it.
    After(Ahead),
}

/// One page at a time asks what waits and lands its request, since the node's head shows nobody what
/// another page is landing.
async fn take(ctx: &Ctx, node: Vec<u8>, asking: Asking) -> Result<Taken, String> {
    if hosted::lock(ctx).await.map_err(said)? == Lock::Busy {
        return Ok(Taken::After(Ahead::Lands));
    }
    let taken = next(ctx, node, asking).await;
    hosted::unlock(ctx).await.map_err(said)?;
    taken
}

async fn next(ctx: &Ctx, node: Vec<u8>, asking: Asking) -> Result<Taken, String> {
    let Some(id) = waits(ctx, node).await.map_err(said)? else {
        return landed(ctx, &Op::Request(asking)).await.map(Taken::Own);
    };
    let row = kept(ctx, id).await.map_err(said)?;
    Ok(match row.is_some_and(|row| row.code == asking.code) {
        true => Taken::Own(id),
        false => Taken::After(Ahead::Waits),
    })
}

pub(crate) async fn asked(ctx: &Ctx, door: &Asked) -> Served {
    let language = language(door);
    let wrong = |why: String| stopped(language, &why);
    own_page(door).map_err(wrong)?;
    let form = door.form();
    let get = |name: &str| field(&form, name).unwrap_or_default().trim();
    let base = door.base();
    authorizable(
        "code",
        "S256",
        get("code_challenge"),
        get("resource"),
        &base,
    )
    .map_err(wrong)?;
    let known = known(ctx, get("client_id"), get("redirect_uri"))
        .await
        .map_err(wrong)?;
    let node = hosted::node(ctx).await.map_err(server_error)?;
    let owner = hosted::owner(ctx, &node).await.map_err(server_error)?;
    let user = owner.ok_or_else(|| wrong("no account owns this node".to_owned()))?;
    let agent = named(ctx, user, &form).await.map_err(wrong)?;
    let carried: Vec<(&str, &str)> = CARRIED
        .into_iter()
        .filter_map(|name| Some((name, field(&form, name)?)))
        .collect();
    let shown = Naming {
        product: &known.name,
        host: &known.host,
        carried: &carried,
    };
    let agent = match agent {
        Meant::One(agent) => agent,
        Meant::Several(accounts) => {
            return Ok(choosing(language, &base, &shown, get("name"), &accounts));
        }
    };
    let kept = hosted::page_secret(ctx).await.map_err(server_error)?;
    let secret = drawn(&kept, "code", &form);
    let confirm = confirm_code(&drawn(&kept, "confirm", &form));
    let asking = Asking {
        client: known.client,
        redirect_uri: get("redirect_uri").to_owned(),
        user,
        agent,
        challenge: get("code_challenge").to_owned(),
        code: hashed(&secret),
        confirm: confirm.clone(),
        resource: get("resource").to_owned(),
    };
    let id = match take(ctx, node, asking).await.map_err(wrong)? {
        Taken::Own(id) => id,
        Taken::After(ahead) => return Ok(again(language, &base, &shown, ahead)),
    };
    let code = format!("{id}.{secret}");
    let asked = Waiting {
        request: id,
        code: &code,
        state: get("state"),
        client: get("client_id"),
        redirect_uri: get("redirect_uri"),
    };
    Ok(waiting(language, &base, &asked, &confirm))
}

async fn waits(ctx: &Ctx, door: Vec<u8>) -> Result<Option<u64>, Error> {
    match hosted::connect(ctx, &Query::Waits { door }).await? {
        Reply::Waits(id) => Ok(id),
        other => Err(unexpected_reply(connect::PROGRAM, "Waits", &other)),
    }
}

async fn holds(ctx: &Ctx, token: &[u8]) -> Result<bool, Error> {
    let token = token.to_vec();
    match hosted::connect(ctx, &Query::Holds { token }).await? {
        Reply::Holds(held) => Ok(held),
        other => Err(unexpected_reply(connect::PROGRAM, "Holds", &other)),
    }
}

async fn granted(ctx: &Ctx, request: u64, code: &[u8]) -> Result<bool, Error> {
    let row = kept(ctx, request).await?;
    Ok(row.is_some_and(|row| {
        let approved = matches!(row.state, RequestState::Approved { .. });
        approved & (row.code == code)
    }))
}

async fn kept(ctx: &Ctx, id: u64) -> Result<Option<Box<RequestRow>>, Error> {
    match hosted::connect(ctx, &Query::Request { id }).await? {
        Reply::Request(row) => Ok(row),
        other => Err(unexpected_reply(connect::PROGRAM, "Request", &other)),
    }
}

async fn row(ctx: &Ctx, door: &Asked) -> Result<(u64, Option<Box<RequestRow>>), Answer> {
    let language = language(door);
    let unnamed = || stopped(language, "this link names no connection request");
    let request = field(&door.query, "request").unwrap_or_default();
    let id: u64 = request.parse().map_err(|_| unnamed())?;
    Ok((id, kept(ctx, id).await.map_err(server_error)?))
}

pub(crate) async fn told(ctx: &Ctx, door: &Asked) -> Served {
    let (_, row) = row(ctx, door).await?;
    let waits = row.is_some_and(|row| row.state == RequestState::Pending);
    let answer = Answer::json(200, &json!({ "waiting": waits }));
    Ok(answer.with("cache-control", "no-store"))
}

pub(crate) async fn resumed(ctx: &Ctx, door: &Asked) -> Served {
    let language = language(door);
    let asked = &door.query;
    let get = |name: &str| field(asked, name).unwrap_or_default();
    let (request, row) = row(ctx, door).await?;
    if row.is_none() {
        known(ctx, get("client_id"), get("redirect_uri"))
            .await
            .map_err(|why| stopped(language, &why))?;
    }
    let asked = Waiting {
        request,
        code: get("code"),
        state: get("state"),
        client: get("client_id"),
        redirect_uri: get("redirect_uri"),
    };
    Ok(standing(language, &door.base(), row.as_deref(), &asked))
}

pub(crate) fn standing(
    language: &str,
    base: &str,
    row: Option<&RequestRow>,
    asked: &Waiting,
) -> Answer {
    let state = ("state", asked.state);
    let denied = |to: &str| {
        let why = [("error", "access_denied"), state];
        Answer::redirect(&sent_back(to, &why))
    };
    let Some(row) = row else {
        return denied(asked.redirect_uri);
    };
    match row.state {
        RequestState::Pending => {
            let asked = Waiting {
                client: &row.client,
                redirect_uri: &row.redirect_uri,
                ..*asked
            };
            waiting(language, base, &asked, &row.confirm)
        }
        RequestState::Closed => denied(&row.redirect_uri),
        RequestState::Approved { .. } => {
            let granted = [("code", asked.code), state];
            Answer::redirect(&sent_back(&row.redirect_uri, &granted))
        }
    }
}

pub(crate) async fn token(ctx: &Ctx, door: &Asked) -> Served {
    let form = door.form();
    let get = |name: &str| field(&form, name).unwrap_or_default();
    let client = get("client_id");
    if client.is_empty() {
        return Err(failed(
            "invalid_client",
            "a public client names its client_id",
        ));
    }
    let grant = get("grant_type");
    if !["authorization_code", "refresh_token"].contains(&grant) {
        let why = format!("this door grants authorization_code and refresh_token, not {grant}");
        return Err(failed("unsupported_grant_type", &why));
    }
    let access = hosted::random(ctx).await.map_err(server_error)?;
    let refresh = hosted::random(ctx).await.map_err(server_error)?;
    let op = match grant {
        "authorization_code" => {
            let unread = || failed("invalid_grant", "the code does not read");
            let (request, secret) = get("code").split_once('.').ok_or_else(unread)?;
            let request: u64 = request.parse().map_err(|_| unread())?;
            let code = hashed(secret);
            if !granted(ctx, request, &code).await.map_err(server_error)? {
                let why = "this door granted no such code, or it is used already";
                return Err(failed("invalid_grant", why));
            }
            Op::Issue(Issuing {
                request,
                code,
                client: client.to_owned(),
                redirect_uri: get("redirect_uri").to_owned(),
                verifier: get("code_verifier").to_owned(),
                access: hashed(&access),
                refresh: hashed(&refresh),
            })
        }
        _ => {
            let held = hashed(get("refresh_token"));
            if !holds(ctx, &held).await.map_err(server_error)? {
                let why = "this door holds no such refresh token";
                return Err(failed("invalid_grant", why));
            }
            Op::Refresh {
                refresh: held,
                client: client.to_owned(),
                access: hashed(&access),
                new_refresh: hashed(&refresh),
            }
        }
    };
    hosted::land(ctx, &op)
        .await
        .map_err(|error| failed("invalid_grant", &said(error)))?;
    let tokens = json!({
        "access_token": access,
        "token_type": "Bearer",
        "refresh_token": refresh,
    });
    Ok(Answer::json(200, &tokens).with("cache-control", "no-store"))
}

pub(crate) async fn revoke(ctx: &Ctx, door: &Asked) -> Served {
    let form = door.form();
    let token = hashed(field(&form, "token").unwrap_or_default());
    if holds(ctx, &token).await.map_err(server_error)? {
        let revoked = Op::Revoke { token };
        hosted::land(ctx, &revoked).await.map_err(server_error)?;
    }
    Ok(Answer::empty(200))
}
