//! OAuth for an outside agent product (RFC 6749, 7591, 8414, 9728): the metadata a client finds the
//! door by, dynamic registration, the page where a person names the agent account and gets the code
//! to confirm in their app, the approval's outcome sent back, and the code and refresh grants.
use borsh::BorshDeserialize;
use connect::{Agent, Asking, Client, Issuing, Op, Query, Reply, RequestState, host_of};
use program::{Ctx, Error};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::hosted::{self, said};
use crate::wire::{Answer, Asked, encoded, escaped, field};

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

fn page(status: u16, title: &str, body: &str) -> Answer {
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title></head><body style=\"font-family:system-ui,sans-serif;max-width:34rem;margin:2rem auto;padding:0 1rem;line-height:1.5\"><h1>{title}</h1>{body}</body></html>"
    );
    Answer::html(status, html)
}

fn refused(why: &str) -> Answer {
    let body = format!("<p>{}</p>", escaped(why));
    page(400, "This connection cannot go on", &body)
}

async fn landed<T: BorshDeserialize>(ctx: &Ctx, op: &Op) -> Result<T, String> {
    let output = hosted::land(ctx, op).await.map_err(said)?;
    abi::decode(&output).map_err(|fault| fault.sentence)
}

pub(crate) fn resource(door: &Asked) -> Answer {
    let base = door.base();
    let resource = format!("{base}/mcp");
    Answer::json(
        200,
        &json!({
            "resource": resource,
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
        }),
    )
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

pub(crate) async fn register(ctx: &Ctx, door: &Asked) -> Served {
    let asked: Value = serde_json::from_slice(&door.body)
        .map_err(|fault| failed("invalid_client_metadata", &fault.to_string()))?;
    let name = asked["client_name"]
        .as_str()
        .unwrap_or("an outside agent")
        .to_owned();
    let redirect_uris = uris(&asked);
    let op = Op::RegisterClient {
        name: name.clone(),
        redirect_uris: redirect_uris.clone(),
    };
    let id: String = landed(ctx, &op)
        .await
        .map_err(|why| failed("invalid_client_metadata", &why))?;
    let registered = json!({
        "client_id": id,
        "client_name": name,
        "redirect_uris": redirect_uris,
        "token_endpoint_auth_method": "none",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
    });
    Ok(Answer::json(201, &registered))
}

async fn documented(ctx: &Ctx, url: &str) -> Result<Found, String> {
    let response = hosted::fetched(ctx, url).await.map_err(said)?;
    if response.status != 200 {
        return Err(format!(
            "client {url}'s metadata document answered {}",
            response.status
        ));
    }
    let document: Value = serde_json::from_slice(&response.body)
        .map_err(|fault| format!("client {url}'s metadata document is no JSON: {fault}"))?;
    if document["client_id"].as_str() != Some(url) {
        return Err(format!(
            "client {url}'s metadata document names another client_id"
        ));
    }
    let host = host_of(url).unwrap_or_default().to_owned();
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
    let host = host_of(redirect_uri).unwrap_or_default().to_owned();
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
    if !redirect_uris.iter().any(|uri| uri == redirect_uri) {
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
    let served = format!("{base}/mcp");
    if resource != served {
        return Err(format!(
            "this door serves the resource {served}, not {resource}"
        ));
    }
    Ok(())
}

fn hidden(name: &str, value: &str) -> String {
    format!(
        "<input type=\"hidden\" name=\"{name}\" value=\"{}\">",
        escaped(value)
    )
}

pub(crate) async fn form(ctx: &Ctx, door: &Asked) -> Served {
    let asked = &door.query;
    let get = |name: &str| field(asked, name).unwrap_or_default();
    let base = door.base();
    let resource = field(asked, "resource").map_or_else(|| format!("{base}/mcp"), str::to_owned);
    let method = get("code_challenge_method");
    authorizable(
        get("response_type"),
        method,
        get("code_challenge"),
        &resource,
        &base,
    )
    .map_err(|why| refused(&why))?;
    let known = known(ctx, get("client_id"), get("redirect_uri"))
        .await
        .map_err(|why| refused(&why))?;
    let carried: String = [
        hidden("client_id", get("client_id")),
        hidden("redirect_uri", get("redirect_uri")),
        hidden("state", get("state")),
        hidden("code_challenge", get("code_challenge")),
        hidden("resource", &resource),
        hidden("page", &hosted::random(ctx).await.map_err(server_error)?),
    ]
    .concat();
    let body = format!(
        "<p><b>{name}</b> at <b>{host}</b> asks to work on this network as an agent account of its own. You approve it once in your ducktape app; after that it acts as that account until you disconnect it.</p>\
         <form method=\"post\" action=\"{action}\">{carried}\
         <p><label>Your account number<br><input name=\"user\" inputmode=\"numeric\" required></label></p>\
         <fieldset><legend>Make a new agent account</legend>\
         <p><label>Its name<br><input name=\"name\"></label></p>\
         <p><label>What it is for<br><input name=\"bio\"></label></p></fieldset>\
         <fieldset><legend>Or reconnect an agent account it used before</legend>\
         <p><label>That account's number<br><input name=\"account\" inputmode=\"numeric\"></label></p></fieldset>\
         <p><button>Ask for my approval</button></p></form>",
        name = escaped(&known.name),
        host = escaped(&known.host),
        action = escaped(&format!("{base}/authorize")),
    );
    Ok(page(200, "Connect an outside agent", &body))
}

fn agent(account: &str, name: &str, bio: &str) -> Result<Agent, String> {
    match (account.is_empty(), name.is_empty()) {
        (false, _) => account
            .parse()
            .map(|account| Agent::Existing { account })
            .map_err(|_| "the agent account's number is a number, like 240".to_owned()),
        (true, true) => {
            Err("name the new agent account, or give the number of one it used before".into())
        }
        (true, false) => Ok(Agent::New {
            name: name.to_owned(),
            bio: (!bio.is_empty()).then(|| bio.to_owned()),
        }),
    }
}

fn waiting(base: &str, id: u64, code: &str, state: &str, confirm: &str) -> Answer {
    let next = format!(
        "{base}/authorize/continue?request={id}&code={}&state={}",
        encoded(code),
        encoded(state)
    );
    let body = format!(
        "<p>Your confirm code is</p><p style=\"font-size:2.5rem;letter-spacing:.2em;margin:0\"><b>{confirm}</b></p>\
         <p>Open your ducktape app: an approval from connect is waiting for you there. Approve it only if it shows this same code, then come back to this page.</p>\
         <p><a href=\"{}\">I approved it, continue</a></p>",
        escaped(&next)
    );
    page(200, "Approve it in your ducktape app", &body)
}

pub(crate) async fn asked(ctx: &Ctx, door: &Asked) -> Served {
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
    .map_err(|why| refused(&why))?;
    let known = known(ctx, get("client_id"), get("redirect_uri"))
        .await
        .map_err(|why| refused(&why))?;
    let user: u64 = get("user")
        .parse()
        .map_err(|_| refused("your account number is a number, like 18"))?;
    let agent = agent(get("account"), get("name"), get("bio")).map_err(|why| refused(&why))?;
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
    let id: u64 = landed(ctx, &Op::Request(asking))
        .await
        .map_err(|why| refused(&why))?;
    let code = format!("{id}.{secret}");
    Ok(waiting(&base, id, &code, get("state"), &confirm))
}

async fn declined(ctx: &Ctx, n: u64) -> bool {
    let Ok(program) = ctx.env().role(abi::role::APPROVALS).cloned() else {
        return false;
    };
    let asked = approvals_contract::Query::Approval { n };
    match hosted::read::<_, approvals_contract::Reply>(ctx, &program, &asked).await {
        Ok(approvals_contract::Reply::Approval(Some(approval))) => {
            approval.state != approvals_contract::State::Open
        }
        _ => false,
    }
}

pub(crate) async fn resumed(ctx: &Ctx, door: &Asked) -> Served {
    let asked = &door.query;
    let get = |name: &str| field(asked, name).unwrap_or_default();
    let id: u64 = get("request")
        .parse()
        .map_err(|_| refused("this link names no connection request"))?;
    let reply = hosted::connect(ctx, &Query::Request { id })
        .await
        .map_err(server_error)?;
    let Reply::Request(Some(row)) = reply else {
        return Err(refused("this link names no connection request"));
    };
    let state = get("state");
    let back = |pairs: &[(&str, &str)]| Answer::redirect(&sent_back(&row.redirect_uri, pairs));
    let denied = [("error", "access_denied"), ("state", state)];
    match row.state {
        RequestState::Approved { .. } => Ok(back(&[("code", get("code")), ("state", state)])),
        RequestState::Closed => Ok(back(&denied)),
        RequestState::Pending => match declined(ctx, row.approval).await {
            true => Ok(back(&denied)),
            false => Ok(waiting(&door.base(), id, get("code"), state, &row.confirm)),
        },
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
            Op::Issue(Issuing {
                request,
                code: hashed(secret),
                client: client.to_owned(),
                redirect_uri: get("redirect_uri").to_owned(),
                verifier: get("code_verifier").to_owned(),
                access: hashed(&access),
                refresh: hashed(&refresh),
            })
        }
        _ => Op::Refresh {
            refresh: hashed(get("refresh_token")),
            client: client.to_owned(),
            access: hashed(&access),
            new_refresh: hashed(&refresh),
        },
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
    let token = field(&form, "token").unwrap_or_default();
    let op = Op::Revoke {
        token: hashed(token),
    };
    hosted::land(ctx, &op).await.map_err(server_error)?;
    Ok(Answer::empty(200))
}
