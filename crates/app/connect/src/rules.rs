//! Who may act as whom: a node that places connect takes a person's request to connect, and that
//! node alone then issues, refreshes, revokes and acts with the request's code and tokens; the user
//! approves or declines it, and the account's manager disconnects it, voiding all before.
use ::program::{
    AccountNumber, Ctx, Error, ExecCtx, QueryCtx, Reply as Wanted, already_exists, invalid,
    not_found, stale, unauthorized, unexpected_reply, wrong_state,
};
use abi::open::Open;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use identity_contract::{Account, Control, Life, Script};

use crate::calls;
use crate::state::{ASKED, CLIENTS, GENERATION, ISSUED, NEXT_REQUEST, REQUESTS, TOKENS, UNTRADED};
use crate::{
    Agent, Asking, Client, ClientRow, Connection, Issuing, Op, PageRequest, PageRows, Product,
    RequestRow, RequestState, TokenRow, host_of, redirects, runs_named,
};

pub(crate) fn own(ctx: &QueryCtx) -> String {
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

fn managed(ctx: &QueryCtx, number: AccountNumber) -> Result<(AccountNumber, bool), Error> {
    match account(ctx, number)?.control {
        Control::Program {
            manager, script, ..
        } => Ok((manager, runs(ctx, script.as_ref()))),
        _ => Err(invalid(format!(
            "account {number} is no agent account: Connected lists the ones a person connected"
        ))),
    }
}

fn runs(ctx: &QueryCtx, script: Option<&Script>) -> bool {
    script.is_some_and(|script| script.calls == own(ctx))
}

fn reads_as(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::ReadsAs { key: key.to_vec() };
    match ctx.query(identity.clone(), &asked)? {
        identity_contract::Reply::Number(number) => Ok(number),
        other => Err(unexpected_reply(&identity, "ReadsAs", &other)),
    }
}

fn reader_keys(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut page = identity_contract::PageRequest::every();
    let mut keys = Vec::new();
    loop {
        let asked = identity_contract::Query::ReaderKeys {
            account,
            page: page.clone(),
        };
        let held = match ctx.query(identity.clone(), &asked)? {
            identity_contract::Reply::ReaderKeys(held) => held,
            other => return Err(unexpected_reply(&identity, "ReaderKeys", &other)),
        };
        keys.extend(held.items.into_iter().map(|reader| reader.key));
        if held.next.is_none() {
            return Ok(keys);
        }
        page.after = held.next;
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

fn issued(ctx: &QueryCtx, hash: &[u8], manager: AccountNumber) -> Result<Option<TokenRow>, Error> {
    let Some(row) = TOKENS.get(ctx, &hash.to_vec())? else {
        return Ok(None);
    };
    let now = GENERATION.get(ctx, &row.account)?.unwrap_or(0);
    let listed = ISSUED.has(ctx, &(row.account, hash.to_vec()));
    let current = [!row.refresh, row.generation == now, listed];
    if current.contains(&false) {
        return Ok(None);
    }
    let owned = owner_of(ctx, &row.door)? == Some(manager);
    Ok(owned.then_some(row))
}

pub(crate) fn live(ctx: &QueryCtx, hash: &[u8], door: &[u8]) -> Result<Option<TokenRow>, Error> {
    let Some(row) = TOKENS.get(ctx, &hash.to_vec())? else {
        return Ok(None);
    };
    if row.door != door {
        return Ok(None);
    }
    let (manager, _) = managed(ctx, row.account)?;
    issued(ctx, hash, manager)
}

pub(crate) fn connected(
    ctx: &QueryCtx,
    by: AccountNumber,
    page: PageRequest,
) -> Result<PageRows<Open<Connection>>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut left = page.limit();
    let mut after = page.after;
    let mut items = Vec::new();
    loop {
        let asked = identity_contract::Query::Managed {
            by,
            page: PageRequest::resume(after, left),
        };
        let managed = match ctx.query(identity.clone(), &asked)? {
            identity_contract::Reply::Accounts(accounts) => accounts,
            other => return Err(unexpected_reply(&identity, "Managed", &other)),
        };
        for account in managed.items {
            if let Some(connection) = connection(ctx, by, account)? {
                items.push(Open::from(connection));
                left -= 1;
            }
        }
        if left == 0 || managed.next.is_none() {
            return Ok(PageRows {
                items,
                next: managed.next,
            });
        }
        after = managed.next;
    }
}

fn connection(
    ctx: &QueryCtx,
    by: AccountNumber,
    account: Account,
) -> Result<Option<Connection>, Error> {
    let Control::Program {
        script,
        life: Life::Active { .. },
        ..
    } = &account.control
    else {
        return Ok(None);
    };
    if !runs(ctx, script.as_ref()) {
        return Ok(None);
    }
    let mut products = Vec::new();
    for ((_, hash), product) in ISSUED.scan(ctx, ISSUED.prefix_of(&account.number))? {
        let new = !products.contains(&product);
        if new && issued(ctx, &hash, by)?.is_some() {
            products.push(product);
        }
    }
    let connected = !products.is_empty();
    Ok(connected.then_some(Connection {
        account: account.number,
        name: account.card.name,
        products: products.iter().map(Open::of).collect(),
    }))
}

pub(crate) fn of_this_node(ctx: &QueryCtx, token: &[u8]) -> Result<TokenRow, Error> {
    let node = placed(ctx)?;
    live(ctx, token, &node)?
        .ok_or_else(|| unauthorized("this node holds no live access token with this hash"))
}

pub(crate) fn used(ctx: &QueryCtx, token: &[u8], resource: &str) -> Result<TokenRow, Error> {
    let row = of_this_node(ctx, token)?;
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
    product: Product,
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
        for hash in [access, refresh] {
            ISSUED.put(ctx, &(self.account, hash), &self.product);
        }
    }
}

fn untraded(ctx: &ExecCtx, id: u64, row: &RequestRow) {
    REQUESTS.remove(ctx, &id);
    ASKED.remove(ctx, &row.code);
    if let RequestState::Approved { account, .. } = row.state {
        UNTRADED.remove(ctx, &(account, id));
    }
}

fn dropped(
    ctx: &ExecCtx,
    account: AccountNumber,
    tokens: impl IntoIterator<Item = Vec<u8>>,
) -> Result<(), Error> {
    for hash in tokens {
        calls::dropped(ctx, &hash)?;
        TOKENS.remove(ctx, &hash);
        ISSUED.remove(ctx, &(account, hash));
    }
    Ok(())
}

pub(crate) fn registered(ctx: &QueryCtx, id: &str) -> Result<Option<ClientRow>, Error> {
    match ClientRow::carried(id) {
        Some(row) => Ok(Some(row)),
        None => CLIENTS.get(ctx, &id.to_owned()),
    }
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
            let row = registered(&ctx, &id)?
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
    if !redirects(&redirect_uris, &redirect_uri) {
        return Err(invalid(format!(
            "{redirect_uri} is no redirect URI of client {client}"
        )));
    }
    let mut row = RequestRow {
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
        approval: 0,
        door,
        state: RequestState::Pending,
    };
    if let Some(id) = ASKED.get(&ctx, &row.code)? {
        let held = waiting(&ctx, id)?;
        row.approval = held.approval;
        if row != held {
            return Err(already_exists(format!(
                "connection request {id} holds this code and asks for something else"
            )));
        }
        ctx.set_return_data(abi::encode(&id));
        return Ok(());
    }
    let id = NEXT_REQUEST.get(&ctx)?.unwrap_or(0) + 1;
    NEXT_REQUEST.put(&ctx, &id);
    ASKED.put(&ctx, &row.code, &id);
    let whom = match &row.agent {
        Agent::New { name, .. } => format!(
            "{name}, a new agent account you will manage, or the one of that name you have by then"
        ),
        Agent::Existing { account: number } => {
            let name = account(&ctx, *number)?.card.name;
            format!("your agent account {name} #{number} again")
        }
    };
    let RequestRow {
        name,
        host,
        confirm,
        ..
    } = &row;
    let why = format!(
        "{name} at {host} asks to act on this network as {whom}. Approve it only if the page that sent you here shows confirm code {confirm}."
    );
    let approvals = ctx.env().role(abi::role::APPROVALS)?.clone();
    let ask = approvals_contract::Op::Ask {
        target: approvals_contract::Target::Choice {
            program: own(&ctx),
            key: id.to_string(),
            approve: abi::encode(&Op::Approve { id }),
            decline: abi::encode(&Op::Decline { id }),
        },
        why,
        signers: vec![row.user],
    };
    row.approval = ctx.call(approvals, &ask).await?;
    REQUESTS.put(&ctx, &id, &row);
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

fn waiting(ctx: &QueryCtx, id: u64) -> Result<RequestRow, Error> {
    let row = REQUESTS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("there is no connection request {id}")))?;
    match row.state {
        RequestState::Pending => Ok(row),
        _ => Err(wrong_state(format!(
            "connection request {id} waits no longer: start again from your agent product"
        ))),
    }
}

fn answered(ctx: &ExecCtx, id: u64) -> Result<RequestRow, Error> {
    let row = REQUESTS.get(ctx, &id)?.ok_or_else(|| {
        not_found(format!(
            "connection request {id} is over: it was declined, or its product is connected, as Connected lists"
        ))
    })?;
    let sender = ctx.sender_account()?;
    match sender == row.user {
        true => Ok(row),
        false => Err(unauthorized(format!(
            "only account {} answers connection request {id}",
            row.user
        ))),
    }
}

fn traded(id: u64) -> Error {
    wrong_state(format!(
        "connection request {id} is over: its product is connected already"
    ))
}

fn settle(ctx: &ExecCtx, id: u64, by: AccountNumber, approved: bool) -> Result<(), Error> {
    let approvals = ctx.env().role(abi::role::APPROVALS)?.clone();
    let settled = approvals_contract::Op::Settle {
        key: id.to_string(),
        by,
        approved,
    };
    ctx.emit(approvals, &settled, Wanted::None);
    Ok(())
}

pub(crate) fn decline(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let row = answered(ctx, id)?;
    match row.state {
        RequestState::Pending => {
            untraded(ctx, id, &row);
            settle(ctx, id, row.user, false)
        }
        RequestState::Approved { account, .. } => Err(wrong_state(format!(
            "connection request {id} was approved and connects agent account {account}: Disconnect ends that"
        ))),
        RequestState::Closed => Err(traded(id)),
    }
}

pub(crate) async fn approve(ctx: Ctx, id: u64) -> Result<(), Error> {
    let mut row = answered(&ctx, id)?;
    match row.state {
        RequestState::Pending => {}
        RequestState::Approved { account, .. } => {
            ctx.set_return_data(abi::encode(&account));
            return Ok(());
        }
        RequestState::Closed => return Err(traded(id)),
    }
    let account = match &row.agent {
        Agent::New { name, bio } => match held(&ctx, row.user, name)?.as_slice() {
            [] => made(&ctx, name, bio.clone(), row.user).await?,
            [one] => *one,
            _ => {
                return Err(wrong_state(format!(
                    "several of your agent accounts are named {name}: start again from your agent product and choose one"
                )));
            }
        },
        Agent::Existing { account } => reused(&ctx, *account, row.user)?,
    };
    let generation = GENERATION.get(&ctx, &account)?.unwrap_or(0);
    row.state = RequestState::Approved {
        account,
        generation,
    };
    REQUESTS.put(&ctx, &id, &row);
    UNTRADED.insert(&ctx, &(account, id));
    settle(&ctx, id, row.user, true)?;
    ctx.set_return_data(abi::encode(&account));
    Ok(())
}

fn held(ctx: &QueryCtx, user: AccountNumber, name: &str) -> Result<Vec<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut page = identity_contract::PageRequest::every();
    let mut held = Vec::new();
    loop {
        let asked = identity_contract::Query::Managed {
            by: user,
            page: page.clone(),
        };
        let accounts = match ctx.query(identity.clone(), &asked)? {
            identity_contract::Reply::Accounts(accounts) => accounts,
            other => return Err(unexpected_reply(&identity, "Managed", &other)),
        };
        let ours = (accounts.items.iter()).filter(|one| runs_named(one, &own(ctx), name));
        held.extend(ours.map(|one| one.number));
        if accounts.next.is_none() {
            return Ok(held);
        }
        page.after = accounts.next;
    }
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
    let (manager, runs) = managed(ctx, number)?;
    if manager != user {
        return Err(unauthorized(format!(
            "account {user} does not manage agent account {number}: start again from your agent product and pick one of yours"
        )));
    }
    match runs {
        true => Ok(number),
        false => Err(invalid(format!(
            "agent account {number}'s script does not call connect, so no product works as it: start again from your agent product under a new name"
        ))),
    }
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
    let row = REQUESTS
        .get(ctx, &request)?
        .ok_or_else(|| not_found(format!("there is no connection request {request}")))?;
    at_door(&row.door, &node)?;
    let RequestState::Approved {
        account,
        generation,
    } = row.state
    else {
        return Err(wrong_state(format!(
            "connection request {request} is not approved"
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
    untraded(ctx, request, &row);
    let pair = Pair {
        account,
        client,
        product: Product {
            name: row.name,
            host: row.host,
        },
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
    let product = ISSUED
        .get(ctx, &(row.account, refresh.clone()))?
        .ok_or_else(|| {
            stale("this connection is from before connect kept its product: connect it again")
        })?;
    calls::taken_along(ctx, &row.partner, &access)?;
    dropped(ctx, row.account, [row.partner, refresh])?;
    let pair = Pair {
        account: row.account,
        client: row.client,
        product,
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
    let product = ISSUED.get(&ctx, &(row.account, token))?;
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
        label: product.map(|product| format!("connect · {}", product.name)),
    };
    ctx.call_raw_as(row.account, identity, abi::encode(&add))
        .await?;
    Ok(())
}

pub(crate) async fn disconnect(ctx: Ctx, number: AccountNumber) -> Result<(), Error> {
    let sender = ctx.sender_account()?;
    let (manager, runs) = managed(&ctx, number)?;
    if manager != sender {
        return Err(unauthorized(format!(
            "only agent account {number}'s manager disconnects it. {}",
            ctx.env()
                .ask_to_sign(&format!("account {manager}"), "this op")
        )));
    }
    let next = GENERATION.get(&ctx, &number)?.unwrap_or(0) + 1;
    GENERATION.put(&ctx, &number, &next);
    let issued = ISSUED.scan(&ctx, ISSUED.prefix_of(&number))?;
    dropped(&ctx, number, issued.into_iter().map(|((_, hash), _)| hash))?;
    for (_, id) in UNTRADED.scan(&ctx, UNTRADED.prefix_of(&number))? {
        if let Some(row) = REQUESTS.get(&ctx, &id)? {
            untraded(&ctx, id, &row);
        }
    }
    match runs {
        true => unread(&ctx, number).await,
        false => Ok(()),
    }
}

async fn unread(ctx: &Ctx, number: AccountNumber) -> Result<(), Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    for key in reader_keys(ctx, number)? {
        let remove = identity_contract::Op::RemoveKey {
            account: number,
            key,
        };
        ctx.call_raw_as(number, identity.clone(), abi::encode(&remove))
            .await?;
    }
    Ok(())
}

pub(crate) fn revoke(ctx: &ExecCtx, token: Vec<u8>) -> Result<(), Error> {
    let node = placed(ctx)?;
    if let Some(row) = TOKENS.get(ctx, &token)? {
        at_door(&row.door, &node)?;
        dropped(ctx, row.account, [row.partner, token])?;
    }
    Ok(())
}
