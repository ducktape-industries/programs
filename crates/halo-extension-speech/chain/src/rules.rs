//! What each op checks and writes: a session's sealed offer handed to a serving node with the
//! program's own setup and data-channel events, its close, a ring and its answer, and the setup.
use ::program::{
    AccountNumber, Cause, Ctx, Error, ExecCtx, QueryCtx, corrupt, decoded, invalid, not_found,
    stale, unauthorized, unexpected_reply, wrong_state,
};
use abi::role::halo::MAX_PAGE;
use awaits_contract::{Ending, Ends as _, WorkEnd};
use halo_queue::Delivery;
use identity_contract::AsksAccount as _;
use scheduler_contract::Schedule as _;
use serde_json::{Map as Object, Value, json};
use store::{Item, Map, Set};

use crate::{
    AGENT, Asked, CLIENT_EVENTS, Config, Created, Endpoint, FIRST_SETUP, Listed, Op, PROGRAM,
    PageRequest, PageResponse, RECIPIENT, RESPONSE_EVENTS, RING_MS, Ring, RingAnswer, SEALED,
    SERVER_EVENTS, Served, Session, Spending, Spent, Standing, seconds,
};
use ownership_contract::GroupId;

pub(crate) const CONFIG: Item<Config> = Item::new("config");
pub(crate) const SETUP: Item<String> = Item::new("setup");
pub(crate) const SESSIONS: Map<String, Session> = Map::new("session/");
pub(crate) const RINGS: Map<String, Ring> = Map::new("ring/");
pub(crate) const OPEN: Map<AccountNumber, String> = Map::new("open/");
pub(crate) const BILLED: Map<String, u64> = Map::new("billed/");
pub(crate) const BILLED_TOTAL: Item<u64> = Item::new("billed");
pub(crate) const BUDGET: Item<Option<u64>> = Item::new("budget");
pub(crate) const RUNG: Set<(AccountNumber, u64, String)> = Set::new("ringing/");
pub(crate) const OPENERS: Item<Vec<AccountNumber>> = Item::new("openers");
pub(crate) const SERVING: Map<Vec<u8>, Endpoint> = Map::new("serving/");
pub(crate) const ASKED: Map<String, u64> = Map::new("asked/");

pub(crate) fn init(ctx: &ExecCtx, config: Config) -> Result<(), Error> {
    let brings_a_setup = !config.setup.is_empty();
    if brings_a_setup {
        setup_object(&config.setup)?;
        SETUP.put(ctx, &config.setup);
    }
    CONFIG.put(ctx, &config);
    Ok(())
}

pub(crate) fn setup(ctx: &QueryCtx) -> Result<String, Error> {
    let set = SETUP.get(ctx)?;
    Ok(set.unwrap_or_else(|| FIRST_SETUP.trim_end().to_owned()))
}

fn setup_object(setup: &str) -> Result<Object<String, Value>, Error> {
    let parsed: Value = serde_json::from_str(setup)
        .map_err(|error| invalid(format!("the setup is not JSON: {error}")))?;
    match parsed {
        Value::Object(fields) => Ok(fields),
        _ => Err(invalid(
            "the setup is a JSON object: the session config the service takes",
        )),
    }
}

fn each_text(told: &mut Value, change: &mut dyn FnMut(&mut String)) {
    match told {
        Value::String(text) => change(text),
        Value::Array(items) => (items.iter_mut()).for_each(|item| each_text(item, change)),
        Value::Object(fields) => (fields.values_mut()).for_each(|field| each_text(field, change)),
        _ => {}
    }
}

fn name_the_agent(told: &mut Value, name: &str) {
    each_text(told, &mut |text| *text = text.replace(AGENT, name));
}

pub(crate) fn session_of(setup: &str, agent: &str) -> Result<String, Error> {
    let mut session = setup_object(setup)?;
    session
        .values_mut()
        .for_each(|field| name_the_agent(field, agent));
    let response_events = RESPONSE_EVENTS
        .iter()
        .map(|nested| json!({ "type": "response.event", "response_event": nested }));
    let server_events: Vec<Value> = SERVER_EVENTS
        .iter()
        .map(|event| json!({ "type": event }))
        .chain(response_events)
        .collect();
    let client = json!({
        "data_channel": {
            "allowed_client_events": CLIENT_EVENTS,
            "allowed_server_events": server_events,
        }
    });
    session.insert("client".to_owned(), client);
    Ok(Value::Object(session).to_string())
}

fn now(ctx: &QueryCtx) -> u64 {
    seconds(ctx.env().time)
}

fn agent(ctx: &QueryCtx, with: AccountNumber) -> Result<String, Error> {
    use identity_contract::{Category, Kind, Profile, Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let profile = match ctx.query::<Query, Reply>(&identity, &Query::Profile { number: with })? {
        Reply::Profile(profile) => profile,
        other => return Err(unexpected_reply(&identity, "Profile", &other)),
    };
    match profile {
        Some(Profile {
            name,
            kind:
                Kind::Program {
                    category: Category::Agent,
                    ..
                },
            ..
        }) => Ok(name),
        _ => Err(invalid(format!(
            "account {with} is not an agent, and a voice session is between a person and an agent: people call each other with huddle's Start"
        ))),
    }
}

pub(crate) struct Opening {
    pub(crate) session: String,
    pub(crate) room: String,
    pub(crate) with: AccountNumber,
    pub(crate) node: Vec<u8>,
    pub(crate) offer: Vec<u8>,
    pub(crate) to: Vec<u8>,
    pub(crate) answers: Option<String>,
}

pub(crate) async fn open(ctx: Ctx, opening: Opening) -> Result<(), Error> {
    let Opening {
        session,
        room,
        with,
        node,
        offer,
        to,
        answers,
    } = opening;
    let by = ctx.sender_account()?;
    may_open(&ctx, by)?;
    if !offer.starts_with(SEALED) {
        return Err(invalid(
            "the offer is sealed to the node it names: a plain offer is not sent",
        ));
    }
    if to.len() != RECIPIENT {
        return Err(invalid(format!(
            "to is the {RECIPIENT}-byte X25519 key the answer is sealed to, not {} bytes",
            to.len()
        )));
    }
    let endpoint = SERVING.get(&ctx, &node)?.ok_or_else(|| {
        not_found(format!(
            "node {} opens no speech sessions: Serving names the nodes that do",
            abi::hex(&node)
        ))
    })?;
    if SESSIONS.has(&ctx, &session) {
        return Err(wrong_state(format!(
            "session {session} exists already: open a session under an id of its own"
        )));
    }
    let agent = agent(&ctx, with)?;
    if let Some(id) = &answers {
        let ring = rung(&ctx, id, by)?;
        if let Some(given) = &ring.answer {
            return Err(wrong_state(match given {
                RingAnswer::Session(_) => "you answered this call already",
                RingAnswer::Declined => "you declined this call already",
                RingAnswer::RanOut => {
                    "this call rang out before it was answered: open a session that names no ring"
                }
            }));
        }
        let answer = RingAnswer::Session(session.clone());
        ended(&ctx, id.clone(), ring, answer)?;
    }
    let setup = setup(&ctx)?;
    let asked = Asked {
        id: session.clone(),
        setup: session_of(&setup, &agent)?,
        offer,
        to,
        endpoint,
    };
    let connecting = Session {
        by,
        room,
        with,
        answers,
        opened: now(&ctx),
        standing: Standing::Connecting,
    };
    let before = match OPEN.get(&ctx, &by)? {
        Some(id) => SESSIONS.get(&ctx, &id)?.map(|row| (id, row)),
        None => None,
    };
    if let Some((id, row)) = before {
        let why = format!("account {by} opened another session before {id} opened");
        closed(&ctx, id, row, why).await?;
    }
    OPEN.put(&ctx, &by, &session);
    SESSIONS.put(&ctx, &session, &connecting);
    let answered = relayed(&ctx, node, asked).await;
    ASKED.remove(&ctx, &session);
    let row = SESSIONS.get(&ctx, &session)?.ok_or_else(|| {
        corrupt(
            SESSIONS.prefix(),
            session.as_bytes(),
            "a session opened while connecting is gone",
        )
    })?;
    if row.standing != Standing::Connecting {
        return Ok(());
    }
    match answered {
        Ok(created) => {
            let standing = Standing::Answered {
                live: created.live,
                sealed: created.sealed,
            };
            SESSIONS.put(&ctx, &session, &Session { standing, ..row });
            Ok(())
        }
        Err(refused) => {
            let reason = refused.message;
            end(&ctx, session, row, Standing::Refused { reason })
        }
    }
}

fn end(ctx: &Ctx, id: String, row: Session, standing: Standing) -> Result<(), Error> {
    let over = matches!(
        row.standing,
        Standing::Refused { .. } | Standing::Closed { .. }
    );
    if over {
        return Ok(());
    }
    if OPEN.get(ctx, &row.by)?.as_ref() == Some(&id) {
        OPEN.remove(ctx, &row.by);
    }
    SESSIONS.put(ctx, &id, &Session { standing, ..row });
    Ok(())
}

async fn closed(ctx: &Ctx, id: String, row: Session, why: String) -> Result<(), Error> {
    let asked = ASKED.get(ctx, &id)?;
    ASKED.remove(ctx, &id);
    end(ctx, id, row, Standing::Closed { at: now(ctx) })?;
    match asked {
        Some(asked) => halo_queue::cut(ctx, asked, why).await,
        None => Ok(()),
    }
}

async fn relayed(ctx: &Ctx, node: Vec<u8>, asked: Asked) -> Result<Created, Error> {
    let own = ctx.env().program.clone();
    let output = ctx
        .call_raw(own, abi::encode(&Op::Relay { node, asked }))
        .await?;
    decoded(PROGRAM, "Created", &output)
}

pub(crate) async fn relay(ctx: Ctx, node: Vec<u8>, asked: Asked) -> Result<(), Error> {
    let own = ctx.env().program.clone();
    let called = matches!(ctx.env().cause, Cause::Call { .. });
    let by_itself = called && ctx.env().sending_program().ok() == Some(own);
    if !by_itself {
        return Err(unauthorized(
            "a session's ask is handed to its node by this program's own Open alone",
        ));
    }
    let session = asked.id.clone();
    let queued = halo_queue::Asked {
        ask: abi::encode(&asked),
        node,
        delivery: Delivery::Whole,
        wait: None,
    };
    let id = halo_queue::request(&ctx, queued, |id| Op::Lapse { id }).await?;
    ASKED.put(&ctx, &session, &id);
    Ok(())
}

pub(crate) async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    let (ids, left) = halo_queue::left_by(ctx, &node, limit)?;
    for id in ids {
        halo_queue::lose_left(ctx, &node, id).await?;
    }
    if halo_queue::off_the_list(ctx, &node)? {
        SERVING.remove(ctx, &node);
    }
    halo_queue::lost_on(ctx, left, &Op::Lost { node, limit }).await?;
    ctx.set_return_data(abi::encode(&left));
    Ok(())
}

pub(crate) fn hear(ctx: &ExecCtx) -> Result<(), Error> {
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::hear_lost(ctx, &lost)
}

pub(crate) async fn answered(ctx: &Ctx, id: u64, answer: halo_queue::Answer) -> Result<(), Error> {
    if let halo_queue::Answer::Output(output) = &answer {
        decoded::<Created>(PROGRAM, "Created", output)?;
    }
    halo_queue::answer(ctx, id, answer).await
}

pub(crate) fn serve(ctx: &Ctx, node: Vec<u8>, endpoint: Option<Endpoint>) -> Result<(), Error> {
    owners_own(ctx, "nodes")?;
    let Some(endpoint) = endpoint else {
        SERVING.remove(ctx, &node);
        return Ok(());
    };
    if endpoint.url.is_empty() || !endpoint.sealed.starts_with(SEALED) {
        return Err(invalid(
            "url is the address the voice service creates sessions at, and sealed is what `ducktape seal` printed for this program and this node, whole",
        ));
    }
    SERVING.put(ctx, &node, &endpoint);
    Ok(())
}

pub(crate) fn serving(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Served>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    Ok(SERVING
        .range(ctx, &page)?
        .map(|(node, endpoint)| Served { node, endpoint }))
}

fn rung(ctx: &QueryCtx, id: &str, by: AccountNumber) -> Result<Ring, Error> {
    let ring = RINGS.get(ctx, &id.to_owned())?.ok_or_else(|| {
        not_found(format!(
            "no ring {id}: Ringing lists the calls an account is being rung for"
        ))
    })?;
    if ring.to != by {
        return Err(unauthorized(format!(
            "ring {id} rings account {}, not {by}: only the person rung answers it",
            ring.to
        )));
    }
    Ok(ring)
}

fn ended(ctx: &Ctx, id: String, mut ring: Ring, answer: RingAnswer) -> Result<(), Error> {
    RUNG.remove(ctx, &(ring.to, ring.at, id.clone()));
    let to = ring.to;
    let how = match &answer {
        RingAnswer::Session(session) => {
            WorkEnd::done(format!("account {to} answered: session {session}"))
        }
        RingAnswer::Declined => WorkEnd::failed(format!("account {to} declined")),
        RingAnswer::RanOut => WorkEnd::failed(format!("account {to} did not answer")),
    };
    ctx.end(&id, how)?;
    ring.answer = Some(answer);
    RINGS.put(ctx, &id, &ring);
    crate::told::ended(ctx, &id)
}

pub(crate) async fn close(ctx: &Ctx, session: String) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let row = SESSIONS
        .get(ctx, &session)?
        .ok_or_else(|| not_found(format!("no session {session}")))?;
    let in_the_session = [row.by, row.with].contains(&by);
    if !in_the_session {
        return Err(unauthorized(format!(
            "session {session} is between accounts {} and {}: only they close it",
            row.by, row.with
        )));
    }
    let why = format!("account {by} closed session {session} before it opened");
    closed(ctx, session, row, why).await
}

fn could_answer(ctx: &Ctx, to: AccountNumber) -> Result<(), Error> {
    may_open(ctx, to)?;
    let first = PageRequest {
        after: None,
        limit: Some(1),
    };
    let nobody_serves = serving(ctx, &first)?.items.is_empty();
    match nobody_serves {
        false => Ok(()),
        true => Err(wrong_state(
            "no node here opens speech sessions, so nobody could answer a ring: Serving names the nodes that do, and speech's owners name one with Serve once speech is placed on it",
        )),
    }
}

pub(crate) async fn ring(
    ctx: Ctx,
    id: String,
    to: AccountNumber,
    room: String,
    reason: String,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    agent(&ctx, by)?;
    could_answer(&ctx, to)?;
    if RINGS.has(&ctx, &id) {
        return Err(wrong_state(format!(
            "ring {id} exists already: ring under an id of its own"
        )));
    }
    let at = ctx.env().height;
    let own = ctx.env().program.clone();
    ctx.ending(Ending::later(&id, ducklink::path(&own, &[&room, &id])))?;
    let ring = Ring {
        by,
        to,
        room,
        reason,
        at,
        answer: None,
    };
    RINGS.put(&ctx, &id, &ring);
    RUNG.insert(&ctx, &(to, at, id.clone()));
    crate::told::rings(&ctx, &id, by, to)?;
    let until = ctx.env().time.saturating_add(RING_MS);
    ctx.schedule_at(until, own, &Op::Expire { ring: id })
        .await?;
    Ok(())
}

pub(crate) fn expire(ctx: &Ctx, id: String) -> Result<(), Error> {
    let own = ctx.env().program.clone();
    let scheduled = matches!(ctx.env().cause, Cause::Scheduled { .. });
    let sent_by_this_program = ctx.env().sending_program().ok() == Some(own);
    let by_its_own_scheduled_run = scheduled && sent_by_this_program;
    if !by_its_own_scheduled_run {
        return Err(unauthorized(
            "a ring runs out in this program's own scheduled run, which Ring books",
        ));
    }
    let Some(ring) = RINGS.get(ctx, &id)? else {
        return Err(not_found(format!(
            "no ring {id}: Ringing lists the calls an account is being rung for"
        )));
    };
    if !ring.rings() {
        return Ok(());
    }
    ended(ctx, id, ring, RingAnswer::RanOut)
}

pub(crate) fn decline(ctx: &Ctx, ring: String) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let row = rung(ctx, &ring, by)?;
    match row.answer {
        None => ended(ctx, ring, row, RingAnswer::Declined),
        Some(RingAnswer::Declined | RingAnswer::RanOut) => Ok(()),
        Some(RingAnswer::Session(_)) => Err(wrong_state("you answered this call already")),
    }
}

pub(crate) fn bill(ctx: &Ctx, session: String, seconds: u64) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let row = SESSIONS
        .get(ctx, &session)?
        .ok_or_else(|| not_found(format!("no session {session}")))?;
    if row.by != by {
        return Err(unauthorized(format!(
            "session {session} was opened by account {}: only they bill it",
            row.by
        )));
    }
    let before = BILLED.get(ctx, &session)?.unwrap_or_default();
    let total = BILLED_TOTAL.get(ctx)?.unwrap_or_default();
    let total = total.saturating_sub(before).saturating_add(seconds);
    BILLED.put(ctx, &session, &seconds);
    BILLED_TOTAL.put(ctx, &total);
    Ok(())
}

enum Managers {
    Group(GroupId),
    Account(AccountNumber),
}

fn managers(ctx: &QueryCtx) -> Result<Option<Managers>, Error> {
    if let Some(config) = CONFIG.get(ctx)? {
        return Ok(Some(Managers::Account(config.owner)));
    }
    let group = ownership_contract::network_owners(ctx)?;
    Ok(group.map(Managers::Group))
}

pub(crate) fn manages(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    match managers(ctx)? {
        Some(Managers::Group(group)) => {
            let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
            let asked = ownership_contract::Query::InGroup { group, account };
            match ctx.query::<_, ownership_contract::Reply>(&ownership, &asked)? {
                ownership_contract::Reply::InGroup(member) => Ok(member),
                other => Err(unexpected_reply(&ownership, "InGroup", &other)),
            }
        }
        Some(Managers::Account(owner)) => Ok(account == owner),
        None => Ok(false),
    }
}

fn owners_own(ctx: &Ctx, what: &str) -> Result<(), Error> {
    if manages(ctx, ctx.sender_account()?)? {
        return Ok(());
    }
    Err(match managers(ctx)? {
        Some(Managers::Group(group)) => unauthorized(format!(
            "speech's {what} is set by a member of the network's owners, group {group}. {}",
            ownership_contract::signer::asked_of_a_member(ctx, group, "this op")?
        )),
        Some(Managers::Account(owner)) => unauthorized(format!(
            "speech's {what} is its owner's, account {owner}, to set. {}",
            ctx.ask_account_to_sign(owner, "this op")?
        )),
        None => wrong_state(format!(
            "speech's {what} is the network's owners' to set, and none are named yet: ownership's NameOwners names their group"
        )),
    })
}

fn may_open(ctx: &Ctx, by: AccountNumber) -> Result<(), Error> {
    let Some(openers) = OPENERS.get(ctx)? else {
        return Ok(());
    };
    match openers.contains(&by) || manages(ctx, by)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {by} may not open a speech session: speech's owners let it with SetOpener"
        ))),
    }
}

pub(crate) fn set_openers(ctx: &Ctx, mut accounts: Vec<AccountNumber>) -> Result<(), Error> {
    owners_own(ctx, "openers list")?;
    accounts.sort_unstable();
    accounts.dedup();
    OPENERS.put(ctx, &accounts);
    Ok(())
}

pub(crate) fn set_opener(ctx: &Ctx, account: AccountNumber, may: bool) -> Result<(), Error> {
    owners_own(ctx, "openers list")?;
    let Some(mut openers) = OPENERS.get(ctx)? else {
        return match may {
            true => Ok(()),
            false => Err(wrong_state(
                "anyone may open a session while no openers are named: SetOpeners names who may",
            )),
        };
    };
    match (openers.binary_search(&account), may) {
        (Err(at), true) => openers.insert(at, account),
        (Ok(at), false) => {
            openers.remove(at);
        }
        (Ok(_), true) | (Err(_), false) => return Ok(()),
    }
    OPENERS.put(ctx, &openers);
    Ok(())
}

pub(crate) fn set_budget(ctx: &Ctx, cents: Option<u64>) -> Result<(), Error> {
    owners_own(ctx, "budget")?;
    BUDGET.put(ctx, &cents);
    Ok(())
}

pub(crate) fn spent(ctx: &QueryCtx) -> Result<Spent, Error> {
    Ok(Spent {
        budget_cents: BUDGET.get(ctx)?.flatten(),
        billed_seconds: BILLED_TOTAL.get(ctx)?.unwrap_or_default(),
    })
}

pub(crate) fn spending(ctx: &QueryCtx) -> Result<Spending, Error> {
    let config = CONFIG.get(ctx)?.ok_or_else(|| {
        wrong_state(
            "speech has no owner account here: Spent answers what was spent, Manages who may manage it",
        )
    })?;
    let spent = spent(ctx)?;
    Ok(Spending {
        owner: config.owner,
        budget_cents: spent.budget_cents,
        billed_seconds: spent.billed_seconds,
    })
}

pub(crate) fn set_setup(ctx: &Ctx, setup: String) -> Result<(), Error> {
    owners_own(ctx, "setup")?;
    setup_object(&setup)?;
    SETUP.put(ctx, &setup);
    Ok(())
}

pub(crate) fn write_setup(ctx: &Ctx, written: String, over: String) -> Result<(), Error> {
    owners_own(ctx, "setup")?;
    let stands = setup(ctx)?;
    if stands == written {
        return Ok(());
    }
    if stands != over {
        return Err(stale(
            "the setup changed since you read it: read Setup again, put your change into what it says now and send that",
        ));
    }
    setup_object(&written)?;
    SETUP.put(ctx, &written);
    Ok(())
}

pub(crate) fn reword_setup(ctx: &Ctx, find: &str, with: &str) -> Result<(), Error> {
    owners_own(ctx, "setup")?;
    if find.is_empty() {
        return Err(invalid(
            "find is blank: it is the words of the setup that change, as Setup answers them",
        ));
    }
    let mut told = Value::Object(setup_object(&setup(ctx)?)?);
    let mut times = 0;
    each_text(&mut told, &mut |text| {
        times += text.matches(find).count();
        *text = text.replace(find, with);
    });
    match times {
        1 => {
            SETUP.put(ctx, &told.to_string());
            Ok(())
        }
        0 => Err(invalid(format!(
            "no text of the setup says {find:?}: read Setup and copy the words from it"
        ))),
        times => Err(invalid(format!(
            "the setup says {find:?} {times} times: give more of the words around the ones you mean"
        ))),
    }
}

pub(crate) fn ringing(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Listed>, Error> {
    RUNG.range_of(ctx, &account, page)?.try_map(|(_, _, id)| {
        let ring = RINGS
            .get(ctx, &id)?
            .ok_or_else(|| corrupt(RUNG.prefix(), id.as_bytes(), "a ringing row with no ring"))?;
        Ok(Listed { id, ring })
    })
}

pub(crate) fn link_label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let [room, id] = path else {
        return Ok(None);
    };
    let ring = RINGS.get(ctx, id)?.filter(|ring| &ring.room == room);
    if let Some(ring) = ring {
        return Ok(Some(ring.reason));
    }
    let session = SESSIONS.get(ctx, id)?.filter(|row| &row.room == room);
    match session {
        Some(session) => crate::told::talked(ctx, &session).map(Some),
        None => Ok(None),
    }
}
