//! Who may act as whom: a node that places connect registers clients and takes a person's request
//! to connect, and that node alone then issues, refreshes, revokes and acts with the request's code
//! and tokens; the user approves, and the account's manager disconnects it, voiding all before.
use ::program::{
    AccountNumber, Ctx, Error, ExecCtx, QueryCtx, already_exists, invalid, not_found, stale,
    unauthorized, unexpected_reply, wrong_state,
};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use identity_contract::{Account, Control, Script};

use crate::state::{
    ATTEMPTS, CLIENTS, GENERATION, NEXT_CLIENT, NEXT_REQUEST, READERS, REQUESTS, TOKENS,
};
use crate::{
    Agent, Asking, Client, ClientRow, Issuing, Op, RequestRow, RequestState, TokenRow, host_of,
};

fn own(ctx: &QueryCtx) -> String {
    ctx.env().program.to_string()
}

fn placed(ctx: &QueryCtx) -> Result<Vec<u8>, Error> {
    let node = ctx.env().signer()?;
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = halo_contract::Query::SlotOf {
        program: own(ctx),
        node: node.clone(),
    };
    match ctx.query(halo.clone(), &asked)? {
        halo_contract::Reply::SlotOf(Some(_)) => Ok(node),
        halo_contract::Reply::SlotOf(None) => {
            Err(unauthorized("only a node that places connect signs this"))
        }
        other => Err(unexpected_reply(&halo, "SlotOf", &other)),
    }
}

fn at_door(door: &[u8], node: &[u8]) -> Result<(), Error> {
    match door == node {
        true => Ok(()),
        false => Err(unauthorized(
            "only the node that took this connection's request uses its code and tokens",
        )),
    }
}

fn owner_of(ctx: &QueryCtx, door: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let key = door.to_vec();
    let asked = halo_contract::Query::Node { key };
    match ctx.query(halo.clone(), &asked)? {
        halo_contract::Reply::Node(node) => Ok(node.and_then(|node| node.owner)),
        other => Err(unexpected_reply(&halo, "Node", &other)),
    }
}

fn owned_by(ctx: &QueryCtx, door: &[u8], user: AccountNumber) -> Result<(), Error> {
    let owns = owner_of(ctx, door)? == Some(user);
    match owns {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "this node is not one account {user} owns: connect at a node of your own"
        ))),
    }
}

fn manager_of(ctx: &QueryCtx, number: AccountNumber) -> Result<AccountNumber, Error> {
    match account(ctx, number)?.control {
        Control::Program { manager, .. } => Ok(manager),
        _ => Err(invalid(format!("account {number} is no agent account"))),
    }
}

fn reads_as(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::ReadsAs { key: key.to_vec() };
    match ctx.query(identity.clone(), &asked)? {
        identity_contract::Reply::Number(number) => Ok(number),
        other => Err(unexpected_reply(&identity, "ReadsAs", &other)),
    }
}

fn verified(ctx: &QueryCtx, verifier: &str, challenge: &str) -> bool {
    let digest = ctx.sha256(verifier.as_bytes().to_vec());
    URL_SAFE_NO_PAD.encode(digest) == challenge
}

fn account(ctx: &QueryCtx, number: AccountNumber) -> Result<Account, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Get { number };
    match ctx.query(identity.clone(), &asked)? {
        identity_contract::Reply::Account(Some(found)) => Ok(found),
        identity_contract::Reply::Account(None) => {
            Err(not_found(format!("there is no account {number}")))
        }
        other => Err(unexpected_reply(&identity, "Get", &other)),
    }
}

fn current(ctx: &QueryCtx, account: AccountNumber, generation: u64) -> Result<(), Error> {
    let now = GENERATION.get(ctx, &account)?.unwrap_or(0);
    match now == generation {
        true => Ok(()),
        false => Err(stale(format!(
            "agent account {account} was disconnected since: connect it again"
        ))),
    }
}

pub(crate) fn live(ctx: &QueryCtx, hash: &[u8], door: &[u8]) -> Result<Option<TokenRow>, Error> {
    let Some(row) = TOKENS.get(ctx, &hash.to_vec())? else {
        return Ok(None);
    };
    if row.door != door {
        return Ok(None);
    }
    let now = GENERATION.get(ctx, &row.account)?.unwrap_or(0);
    let current = !row.refresh && row.generation == now;
    if !current {
        return Ok(None);
    }
    let owned = owner_of(ctx, &row.door)? == Some(manager_of(ctx, row.account)?);
    Ok(owned.then_some(row))
}

fn used(ctx: &QueryCtx, token: &[u8], resource: &str) -> Result<TokenRow, Error> {
    let node = placed(ctx)?;
    let Some(row) = live(ctx, token, &node)? else {
        return Err(unauthorized(
            "this node holds no live access token with this hash",
        ));
    };
    if row.resource != resource {
        return Err(unauthorized("the token was issued for another resource"));
    }
    Ok(row)
}

fn unused(ctx: &QueryCtx, access: &[u8], refresh: &[u8]) -> Result<(), Error> {
    let distinct = access != refresh;
    let taken = [access, refresh]
        .iter()
        .any(|hash| TOKENS.has(ctx, &hash.to_vec()));
    match (distinct, taken) {
        (true, false) => Ok(()),
        _ => Err(already_exists(
            "a token with one of these hashes is held already",
        )),
    }
}

struct Pair {
    account: AccountNumber,
    client: String,
    resource: String,
    generation: u64,
    door: Vec<u8>,
}

impl Pair {
    fn put(self, ctx: &ExecCtx, access: Vec<u8>, refresh: Vec<u8>) {
        let row = |refreshes: bool, partner: &Vec<u8>| TokenRow {
            account: self.account,
            client: self.client.clone(),
            resource: self.resource.clone(),
            generation: self.generation,
            refresh: refreshes,
            partner: partner.clone(),
            door: self.door.clone(),
        };
        TOKENS.put(ctx, &access, &row(false, &refresh));
        TOKENS.put(ctx, &refresh, &row(true, &access));
    }
}

pub(crate) fn register_client(
    ctx: &ExecCtx,
    name: String,
    redirect_uris: Vec<String>,
) -> Result<(), Error> {
    placed(ctx)?;
    if redirect_uris.is_empty() {
        return Err(invalid("a client names at least one redirect URI"));
    }
    let n = NEXT_CLIENT.get(ctx)?.unwrap_or(0) + 1;
    NEXT_CLIENT.put(ctx, &n);
    let id = format!("dcr-{n}");
    let row = ClientRow {
        name,
        redirect_uris,
    };
    CLIENTS.put(ctx, &id, &row);
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

pub(crate) async fn request(ctx: Ctx, asking: Asking) -> Result<(), Error> {
    let door = placed(&ctx)?;
    let Asking {
        client,
        redirect_uri,
        user,
        agent,
        challenge,
        code,
        confirm,
        resource,
    } = asking;
    owned_by(&ctx, &door, user)?;
    if challenge.is_empty() {
        return Err(invalid("a request carries its PKCE challenge"));
    }
    let (client, name, redirect_uris, host) = match client {
        Client::Registered { id } => {
            let row = CLIENTS
                .get(&ctx, &id)?
                .ok_or_else(|| not_found(format!("no client {id} is registered")))?;
            let host = host_of(&redirect_uri).map(str::to_owned);
            (id, row.name, row.redirect_uris, host)
        }
        Client::Document {
            url,
            name,
            redirect_uris,
        } => {
            let host = host_of(&url).map(str::to_owned);
            (url, name, redirect_uris, host)
        }
    };
    let host = host.ok_or_else(|| invalid(format!("client {client} names no host")))?;
    if !redirect_uris.contains(&redirect_uri) {
        return Err(invalid(format!(
            "{redirect_uri} is no redirect URI of client {client}"
        )));
    }
    let attempt = (client.clone(), challenge.clone());
    let id = match ATTEMPTS.get(&ctx, &attempt)? {
        Some(id) => taken_back(&ctx, id, &door, user, &redirect_uri).await?,
        None => {
            let id = NEXT_REQUEST.get(&ctx)?.unwrap_or(0) + 1;
            NEXT_REQUEST.put(&ctx, &id);
            ATTEMPTS.put(&ctx, &attempt, &id);
            id
        }
    };
    let whom = match &agent {
        Agent::New {
            name: agent_name, ..
        } => format!("a new agent account named {agent_name}, which you will manage"),
        Agent::Existing { account } => format!("your agent account {account} again"),
    };
    let why = format!(
        "{name} at {host} asks to act on this network as {whom}. Approve it only if the page that sent you here shows confirm code {confirm}."
    );
    let approvals = ctx.env().role(abi::role::APPROVALS)?.clone();
    let ask = approvals_contract::Op::Ask {
        target: approvals_contract::Target::Op {
            program: own(&ctx),
            payload: abi::encode(&Op::Approve { id }),
        },
        why,
        signers: vec![user],
    };
    let approval: u64 = ctx.call(approvals, &ask).await?;
    let row = RequestRow {
        client,
        name,
        host,
        redirect_uri,
        user,
        agent,
        challenge,
        code,
        confirm,
        resource,
        approval,
        door,
        state: RequestState::Pending,
    };
    REQUESTS.put(&ctx, &id, &row);
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

async fn taken_back(
    ctx: &Ctx,
    id: u64,
    door: &[u8],
    user: AccountNumber,
    redirect_uri: &str,
) -> Result<u64, Error> {
    let row = REQUESTS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("there is no connection request {id}")))?;
    at_door(&row.door, door)?;
    if row.state != RequestState::Pending {
        return Err(wrong_state(format!(
            "connection request {id} for this sign-in was answered already: start again from your agent product"
        )));
    }
    if (row.user, row.redirect_uri.as_str()) != (user, redirect_uri) {
        return Err(invalid(format!(
            "connection request {id} for this sign-in names another user or redirect URI"
        )));
    }
    let approvals = ctx.env().role(abi::role::APPROVALS)?.clone();
    let withdraw = approvals_contract::Op::Withdraw { n: row.approval };
    ctx.call_raw(approvals, abi::encode(&withdraw)).await?;
    Ok(id)
}

pub(crate) async fn approve(ctx: Ctx, id: u64) -> Result<(), Error> {
    let mut row = REQUESTS
        .get(&ctx, &id)?
        .ok_or_else(|| not_found(format!("there is no connection request {id}")))?;
    if row.state != RequestState::Pending {
        return Err(wrong_state(format!(
            "connection request {id} waits no longer"
        )));
    }
    let sender = ctx.sender_account()?;
    if sender != row.user {
        return Err(unauthorized(format!(
            "only account {} approves connection request {id}",
            row.user
        )));
    }
    let account = match &row.agent {
        Agent::New { name, bio } => made(&ctx, name, bio.clone(), row.user).await?,
        Agent::Existing { account } => reused(&ctx, *account, row.user)?,
    };
    let generation = GENERATION.get(&ctx, &account)?.unwrap_or(0);
    row.state = RequestState::Approved {
        account,
        generation,
    };
    REQUESTS.put(&ctx, &id, &row);
    ctx.set_return_data(abi::encode(&account));
    Ok(())
}

async fn made(
    ctx: &Ctx,
    name: &str,
    bio: Option<String>,
    user: AccountNumber,
) -> Result<AccountNumber, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let create = identity_contract::Op::CreateAgent {
        name: name.to_owned(),
    };
    let account: AccountNumber = ctx.call(identity.clone(), &create).await?;
    let script = identity_contract::Op::SetScript {
        account,
        script: Some(Script {
            calls: own(ctx),
            config: String::new(),
        }),
    };
    let profile = identity_contract::Op::SetProfile {
        account,
        avatar: None,
        bio,
    };
    let manager = identity_contract::Op::SetManager {
        account,
        manager: user,
    };
    ctx.call_raw(identity.clone(), abi::encode(&script)).await?;
    ctx.call_raw(identity.clone(), abi::encode(&profile))
        .await?;
    ctx.call_raw(identity, abi::encode(&manager)).await?;
    Ok(account)
}

fn reused(
    ctx: &QueryCtx,
    number: AccountNumber,
    user: AccountNumber,
) -> Result<AccountNumber, Error> {
    let Control::Program {
        manager,
        script: Some(script),
        ..
    } = account(ctx, number)?.control
    else {
        return Err(invalid(format!(
            "account {number} is no agent account that connect runs"
        )));
    };
    if manager != user {
        return Err(unauthorized(format!(
            "account {user} does not manage agent account {number}"
        )));
    }
    if script.calls != own(ctx) {
        return Err(invalid(format!(
            "agent account {number}'s script calls {}, not connect",
            script.calls
        )));
    }
    Ok(number)
}

pub(crate) fn issue(ctx: &ExecCtx, issuing: Issuing) -> Result<(), Error> {
    let node = placed(ctx)?;
    let Issuing {
        request,
        code,
        client,
        redirect_uri,
        verifier,
        access,
        refresh,
    } = issuing;
    let mut row = REQUESTS
        .get(ctx, &request)?
        .ok_or_else(|| not_found(format!("there is no connection request {request}")))?;
    at_door(&row.door, &node)?;
    let RequestState::Approved {
        account,
        generation,
    } = row.state
    else {
        return Err(wrong_state(format!(
            "connection request {request} is not approved, or its code was used"
        )));
    };
    let matched = [
        row.code == code,
        row.client == client,
        row.redirect_uri == redirect_uri,
        verified(ctx, &verifier, &row.challenge),
    ];
    if matched.contains(&false) {
        return Err(unauthorized(
            "the code, client, redirect URI or PKCE verifier is not the request's",
        ));
    }
    current(ctx, account, generation)?;
    unused(ctx, &access, &refresh)?;
    row.state = RequestState::Closed;
    REQUESTS.put(ctx, &request, &row);
    let pair = Pair {
        account,
        client,
        resource: row.resource,
        generation,
        door: node,
    };
    pair.put(ctx, access, refresh);
    Ok(())
}

pub(crate) fn renew(
    ctx: &ExecCtx,
    refresh: Vec<u8>,
    client: String,
    access: Vec<u8>,
    new_refresh: Vec<u8>,
) -> Result<(), Error> {
    let node = placed(ctx)?;
    let row = TOKENS
        .get(ctx, &refresh)?
        .filter(|row| row.refresh)
        .ok_or_else(|| unauthorized("no refresh token has this hash"))?;
    at_door(&row.door, &node)?;
    if row.client != client {
        return Err(unauthorized(
            "the refresh token was issued to another client",
        ));
    }
    current(ctx, row.account, row.generation)?;
    unused(ctx, &access, &new_refresh)?;
    TOKENS.remove(ctx, &row.partner);
    TOKENS.remove(ctx, &refresh);
    let pair = Pair {
        account: row.account,
        client: row.client,
        resource: row.resource,
        generation: row.generation,
        door: row.door,
    };
    pair.put(ctx, access, new_refresh);
    Ok(())
}

pub(crate) async fn act(
    ctx: Ctx,
    token: Vec<u8>,
    resource: String,
    target: String,
    payload: Vec<u8>,
) -> Result<(), Error> {
    let row = used(&ctx, &token, &resource)?;
    let output = ctx.call_raw_as(row.account, target, payload).await?;
    ctx.set_return_data(output);
    Ok(())
}

pub(crate) async fn reader(
    ctx: Ctx,
    token: Vec<u8>,
    resource: String,
    key: Vec<u8>,
) -> Result<(), Error> {
    let row = used(&ctx, &token, &resource)?;
    let read_as = reads_as(&ctx, &key)?;
    if read_as == Some(row.account) {
        return Ok(());
    }
    if let Some(other) = read_as {
        return Err(already_exists(format!(
            "this key reads as account {other}, not account {}",
            row.account
        )));
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let add = identity_contract::Op::AddReaderKey {
        account: row.account,
        scheme: ::program::Scheme::Ed25519,
        key: key.clone(),
        label: Some(format!("connect · {}", row.client)),
    };
    ctx.call_raw_as(row.account, identity, abi::encode(&add))
        .await?;
    READERS.insert(&ctx, &(row.account, key));
    Ok(())
}

pub(crate) async fn disconnect(ctx: Ctx, number: AccountNumber) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    let Control::Program {
        manager, script, ..
    } = account(&ctx, number)?.control
    else {
        return Err(invalid(format!("account {number} is no agent account")));
    };
    if manager != sender {
        return Err(unauthorized(format!(
            "only agent account {number}'s manager disconnects it"
        )));
    }
    let next = GENERATION.get(&ctx, &number)?.unwrap_or(0) + 1;
    GENERATION.put(&ctx, &number, &next);
    let runs = script.is_some_and(|script| script.calls == own(&ctx));
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    for (_, key) in READERS.scan(&ctx, READERS.prefix_of(&number))? {
        READERS.remove(&ctx, &(number, key.clone()));
        let held = runs && reads_as(&ctx, &key)? == Some(number);
        if held {
            let remove = identity_contract::Op::RemoveKey {
                account: number,
                key,
            };
            ctx.call_raw_as(number, identity.clone(), abi::encode(&remove))
                .await?;
        }
    }
    Ok(())
}

pub(crate) fn revoke(ctx: &ExecCtx, token: Vec<u8>) -> Result<(), Error> {
    let node = placed(ctx)?;
    if let Some(row) = TOKENS.get(ctx, &token)? {
        at_door(&row.door, &node)?;
        TOKENS.remove(ctx, &row.partner);
        TOKENS.remove(ctx, &token);
    }
    Ok(())
}
