//! The agents harness runs: an agent's setup (identity, its configuration file, its model), and
//! what it hears from whom it answers, routed to the conversation bound to its chat thread or
//! channel, else the canonical one.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    BlobId, Ctx, Error, ExecCtx, Principal, QueryCtx, code, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::{AccountNumber, Category, Face, Kind, Profile, Standing, name_and_number};
use notifications_contract::{Actor, Change, Kind as Changed, Reason, Source};
use store::PageRequest;

use crate::config::Pin;
use crate::conversations::{binding, bound_for, conversation, current, or_canonical};
use crate::gate::Act;
use crate::heard_text::heard_text;
use crate::hearing::Heard;
use crate::pictures::{self, Picture};
use crate::resume;
use crate::state::{LAST, PLACES, THREADS};
use crate::turns::{converse, say};
use crate::{
    AgentSetup, Body, Config, Configured, Envelope, HeardInput, HeardWhy, ListedSetup, Named, Op,
    Place, Spot, ThreadRow, Via,
};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Agent {
    pub number: AccountNumber,
    pub name: String,
    pub manager: AccountNumber,
    pub path: String,
}

pub(crate) fn profile(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Profile>, Error> {
    use identity_contract::{Query, Reply};
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(identity, &Query::Profile { number })? {
        Reply::Profile(profile) => Ok(profile),
        other => Err(unexpected_reply(identity, "Profile", &other)),
    }
}

pub(crate) fn names_of(
    ctx: &QueryCtx,
    accounts: BTreeSet<AccountNumber>,
) -> Result<BTreeMap<AccountNumber, String>, Error> {
    use identity_contract::{Query, Reply};
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let accounts = accounts.into_iter().collect();
    match ctx.query::<Query, Reply>(identity, &Query::Faces { accounts })? {
        Reply::Faces(faces) => Ok(faces
            .iter()
            .flatten()
            .filter_map(|face| face.read())
            .map(|face| (face.number, face.called()))
            .collect()),
        other => Err(unexpected_reply(identity, "Faces", &other)),
    }
}

pub(crate) fn harnessed(profile: &Profile, me: &str) -> Option<(Agent, Standing)> {
    match calls(&profile.kind, me) {
        true => scripted(profile.number, profile.name.clone(), profile.kind.clone()),
        false => None,
    }
}

fn calls(kind: &Kind, program: &str) -> bool {
    match kind {
        Kind::Program { script, .. } => {
            let script = script.as_ref();
            script.is_some_and(|script| script.calls == program)
        }
        _ => false,
    }
}

fn scripted(number: AccountNumber, name: String, kind: Kind) -> Option<(Agent, Standing)> {
    let Kind::Program {
        manager,
        category: Category::Agent,
        standing,
        script: Some(script),
    } = kind
    else {
        return None;
    };
    let agent = Agent {
        number,
        name,
        manager,
        path: script.config,
    };
    Some((agent, standing))
}

pub(crate) type Harnessed = (Vec<(Agent, Standing)>, Option<Vec<u8>>);

pub(crate) fn every_harnessed(ctx: &QueryCtx, page: PageRequest) -> Result<Harnessed, Error> {
    let program = ctx.env().program.clone();
    let run_by = identity_contract::Query::RunBy { program, page };
    let (faces, next) = found(ctx, "RunBy", &run_by)?;
    let agents = faces.filter_map(|face| scripted(face.number, face.name, face.kind));
    Ok((agents.collect(), next))
}

pub(crate) fn harnessed_named(
    ctx: &QueryCtx,
    starts: &str,
    page: PageRequest,
) -> Result<Harnessed, Error> {
    let named = identity_contract::Query::Named {
        starts: starts.to_owned(),
        programs: false,
        page,
    };
    let (faces, next) = found(ctx, "Named", &named)?;
    let me = &ctx.env().program;
    let agents = faces.filter(|face| calls(&face.kind, me));
    let agents = agents.filter_map(|face| scripted(face.number, face.name, face.kind));
    Ok((agents.collect(), next))
}

fn found(
    ctx: &QueryCtx,
    name: &str,
    asked: &identity_contract::Query,
) -> Result<(impl Iterator<Item = Face> + use<>, Option<Vec<u8>>), Error> {
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let found = match ctx.query(identity, asked)? {
        identity_contract::Reply::Found(found) => found,
        other => return Err(unexpected_reply(identity, name, &other)),
    };
    let faces = found.items.into_iter().filter_map(|face| face.read());
    Ok((faces, found.next))
}

pub(crate) fn runs_here(profile: &Profile, me: &str) -> Option<Agent> {
    let (agent, standing) = harnessed(profile, me)?;
    let active = standing == Standing::Active;
    active.then_some(agent)
}

pub(crate) fn running(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Agent>, Error> {
    Ok(profile(ctx, number)?
        .as_ref()
        .and_then(|profile| runs_here(profile, &ctx.env().program)))
}

pub(crate) fn configured(ctx: &QueryCtx, path: &str) -> Result<Configured, Error> {
    Ok(configured_pinned(ctx, path)?.0)
}

pub(crate) fn opening_files(ctx: &QueryCtx, paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter_map(|path| opening_file(ctx, path))
        .collect()
}

fn opening_file(ctx: &QueryCtx, path: &str) -> Option<String> {
    match crate::copies::read(ctx, path, None) {
        Ok((_, bytes)) => {
            let text = String::from_utf8_lossy(&bytes).trim().to_owned();
            (!text.is_empty()).then_some(text)
        }
        Err(error) if error.code == code::NOT_FOUND => None,
        Err(error) => Some(format!(
            "- {path} left out: {}",
            crate::calls::refusal(&error)
        )),
    }
}

// `configured`, and the service or account its front matter pins the agent's model calls to; the
// system prompt is left out of each (`settings`)
pub(crate) fn configured_pinned(ctx: &QueryCtx, path: &str) -> Result<(Configured, Pin), Error> {
    configured_file(ctx, path).map(|(configured, pin, _)| (configured, pin))
}

pub(crate) fn configured_file(
    ctx: &QueryCtx,
    path: &str,
) -> Result<(Configured, Pin, crate::config::ToolContinuation), Error> {
    let (snapshot, said) = match crate::settings::read(ctx, path) {
        Ok(read) => read,
        Err(error) => {
            let reason = format!("{}: {}", error.code, error.message);
            return Ok((
                Configured::Unreadable { reason },
                Pin::default(),
                crate::config::ToolContinuation::default(),
            ));
        }
    };
    let parsed = match said {
        Ok(parsed) => parsed,
        Err(malformed) => {
            let configured = Configured::Malformed {
                snapshot,
                malformed,
            };
            return Ok((
                configured,
                Pin::default(),
                crate::config::ToolContinuation::default(),
            ));
        }
    };
    let crate::config::PromptConfig {
        config,
        pin,
        tool_continuation,
        also_posts_in: _,
        keep_at_work: _,
    } = parsed;
    let configured = match &pin.provider {
        Some(provider) => provided(ctx, snapshot, config, provider.clone())?,
        None => Configured::Unprovided { snapshot, config },
    };
    Ok((configured, pin, tool_continuation))
}

pub(crate) fn keeps_one(ctx: &QueryCtx, path: &str) -> bool {
    match prompt(ctx, path) {
        Some(parsed) => parsed.config.single_conversation,
        None => false,
    }
}

pub(crate) fn also_posts_in(ctx: &QueryCtx, path: &str) -> Vec<String> {
    match prompt(ctx, path) {
        Some(parsed) => parsed.also_posts_in,
        None => Vec::new(),
    }
}

pub(crate) fn keep_at_work(ctx: &QueryCtx, path: &str) -> Option<u64> {
    prompt(ctx, path)?.keep_at_work
}

pub(crate) fn light(ctx: &QueryCtx, path: &str) -> Option<crate::config::Light> {
    prompt(ctx, path)?.pin.light
}

fn prompt(ctx: &QueryCtx, path: &str) -> Option<crate::config::PromptConfig> {
    let (_, said) = crate::settings::read(ctx, path).ok()?;
    said.ok()
}

pub(crate) fn provided(
    ctx: &QueryCtx,
    snapshot: BlobId,
    config: Config,
    provider: String,
) -> Result<Configured, Error> {
    let window = crate::providers::window(ctx, &provider, &config.model)?;
    Ok(Configured::Provided {
        snapshot,
        config,
        provider,
        window,
    })
}

pub(crate) fn setup(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<AgentSetup>, Error> {
    let Some(mut set_up) = unprompted(ctx, number)? else {
        return Ok(None);
    };
    let path = &set_up.path;
    set_up.configured = match set_up.configured {
        Configured::Provided {
            snapshot,
            config,
            provider,
            window,
        } => Configured::Provided {
            snapshot,
            config: crate::settings::with_system(ctx, path, config),
            provider,
            window,
        },
        Configured::Unprovided { snapshot, config } => Configured::Unprovided {
            snapshot,
            config: crate::settings::with_system(ctx, path, config),
        },
        unread @ (Configured::Unreadable { .. }
        | Configured::Malformed { .. }
        | Configured::External) => unread,
    };
    with_its_current(ctx, set_up).map(Some)
}

fn with_its_current(ctx: &QueryCtx, set_up: ListedSetup) -> Result<AgentSetup, Error> {
    let current = match set_up.configured {
        Configured::External => None,
        _ => current(ctx, set_up.agent)?.map(|thread| thread.id),
    };
    Ok(AgentSetup {
        agent: set_up.agent,
        manager: set_up.manager,
        standing: set_up.standing,
        path: set_up.path,
        configured: set_up.configured,
        current,
    })
}

// the agent's setup with its system prompt left out
pub(crate) fn unprompted(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<ListedSetup>, Error> {
    let Some((agent, standing)) = profile(ctx, number)?
        .as_ref()
        .and_then(|profile| harnessed(profile, &ctx.env().program))
    else {
        return crate::external::set_up(ctx, number);
    };
    let configured = as_it_stands(ctx, &agent.path, configured(ctx, &agent.path)?)?;
    Ok(Some(ListedSetup {
        agent: agent.number,
        manager: agent.manager,
        standing,
        path: agent.path,
        configured,
    }))
}

fn as_it_stands(
    ctx: &QueryCtx,
    path: &str,
    mut configured: Configured,
) -> Result<Configured, Error> {
    let read_at = match &mut configured {
        Configured::Unreadable { .. } | Configured::External => return Ok(configured),
        Configured::Malformed { snapshot, .. }
        | Configured::Unprovided { snapshot, .. }
        | Configured::Provided { snapshot, .. } => snapshot,
    };
    let asked = files_contract::Query::LastChange {
        path: path.to_owned(),
    };
    match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::LastChange(Some(commit)) => *read_at = commit.id,
        files_contract::Reply::LastChange(None) => {}
        other => {
            return Err(unexpected_reply(
                files_contract::PROGRAM,
                "LastChange",
                &other,
            ));
        }
    }
    Ok(configured)
}

pub(crate) fn card(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<AgentSetup>, Error> {
    let set_up = unprompted(ctx, number)?;
    set_up
        .map(|set_up| with_its_current(ctx, set_up))
        .transpose()
}

pub(crate) fn harnessed_agent(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<Agent>, Error> {
    Ok(profile(ctx, number)?
        .as_ref()
        .and_then(|profile| harnessed(profile, &ctx.env().program))
        .map(|(agent, _)| agent))
}

pub(crate) fn settings_of(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<crate::config::Settings>, Error> {
    let Some(agent) = harnessed_agent(ctx, number)? else {
        return Ok(None);
    };
    let Ok((_, bytes)) = crate::copies::read(ctx, &agent.path, None) else {
        return Ok(None);
    };
    Ok(crate::config::Settings::parse(&bytes).ok())
}

pub(crate) fn agent_named(ctx: &QueryCtx, number: AccountNumber) -> Result<Agent, Error> {
    harnessed_agent(ctx, number)?.ok_or_else(|| {
        not_found(format!(
            "account {number} is no agent harness runs: an agent is a program account whose script calls harness (identity SetScript) with its settings file"
        ))
    })
}

pub(crate) fn managed(ctx: &ExecCtx, number: AccountNumber) -> Result<Agent, Error> {
    let Principal::Account(_) = ctx.sender()? else {
        return Err(unauthorized(
            "an agent's conversation is started by an account",
        ));
    };
    agent_named(ctx, number)
}

// whom an agent answers is identity's to say: its manager always, anyone else as it or its manager
// set it (`SetOwnership`), asked as every runtime that delivers to an agent asks it (`Hears`)
pub(crate) fn answers(
    ctx: &QueryCtx,
    agent: AccountNumber,
    actor: &Principal,
) -> Result<bool, Error> {
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let from = match actor {
        Principal::Account(from) => *from,
        Principal::Root => return Ok(false),
    };
    let asked = identity_contract::Query::Hears {
        account: agent,
        from,
    };
    match ctx.query::<identity_contract::Query, identity_contract::Reply>(&role, &asked)? {
        identity_contract::Reply::Hears(hears) => Ok(hears),
        other => Err(unexpected_reply(&role, "Hears", &other)),
    }
}

pub(crate) fn thread(ctx: &QueryCtx, id: u64) -> Result<ThreadRow, Error> {
    THREADS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no thread {id}")))
}

pub(crate) async fn close_bound(
    ctx: &Ctx,
    resource: ::conversations_contract::Resource,
) -> Result<(), Error> {
    let its_own = crate::gate::from_its_program(ctx, &resource)?;
    if its_own {
        let place = crate::Place::Resource {
            resource: resource.clone(),
            root: None,
        };
        crate::given::ended(ctx, &place.key())?;
    }
    for id in crate::conversations::bound_in_resource(ctx, &resource)? {
        match its_own {
            true if crate::given::goes_on_after(ctx, id, &resource)? => {}
            true => shut(ctx, id).await?,
            false => close(ctx, id).await?,
        }
    }
    Ok(())
}

pub(crate) async fn close(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    if row.closed {
        return Ok(());
    }
    if !crate::gate::sent_by_agent(ctx, row.agent) {
        crate::gate::stewarded(ctx, row.agent, Some(row.manager), Act::Run)?;
    }
    shut(ctx, id).await
}

// a closed conversation withdraws the model call it waits on, and its turn ends once that call
// answers withdrawn
pub(crate) async fn shut(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let mut thread = thread(ctx, id)?;
    if thread.closed {
        return Ok(());
    }
    let told = crate::conversations::work_closed(ctx, &thread)?;
    crate::conversations::vacate(ctx, &thread)?;
    thread.closed = true;
    crate::sessions::closed(ctx, &thread)?;
    crate::extensions::settled(ctx, thread.id)?;
    crate::routes::released(ctx, thread.id);
    crate::covers::released(ctx, thread.id)?;
    crate::given::shut(ctx, thread.id)?;
    crate::owed::closing(ctx, id)?;
    crate::external::closing(ctx, &mut thread)?;
    let asking = thread.asking != crate::Asking::Idle;
    if !asking {
        crate::turns::let_go(ctx, &mut thread)?;
    }
    THREADS.put(ctx, &id, &thread);
    if asking {
        crate::resume::withdraw(ctx, id).await?;
    }
    converse(ctx, id).await;
    if let Some(told) = told {
        converse(ctx, told).await;
    }
    Ok(())
}

pub(crate) fn renew(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let mut old = thread(ctx, id)?;
    if old.closed {
        let Some(heir) = crate::conversations::heir(ctx, id)? else {
            return Err(wrong_state(format!(
                "conversation {id} is closed already: OpenThread opens its place afresh"
            )));
        };
        ctx.set_return_data(abi::encode(&heir.id));
        return Ok(());
    }
    if !crate::gate::sent_by_agent(ctx, old.agent) {
        crate::gate::stewarded(ctx, old.agent, Some(old.manager), Act::Run)?;
    }
    let one = match running(ctx, old.agent)? {
        Some(agent) => keeps_one(ctx, &agent.path),
        None => false,
    };
    let mut heir = match binding(ctx, &old)? {
        Some(place) => crate::conversations::rebound(ctx, &old, place)?,
        None if one => crate::conversations::renewed(ctx, &old)?,
        None => {
            return Err(wrong_state(format!(
                "conversation {id} is bound to no place, so there is none to open its heir at. new_thread {{ agent: {agent} }} starts its agent afresh with nothing remembered; change_model gives this one another model and retry asks its model again, both with all that was said in it",
                agent = old.agent
            )));
        }
    };
    old.closed = true;
    crate::sessions::closed(ctx, &old)?;
    crate::extensions::settled(ctx, old.id)?;
    crate::routes::released(ctx, old.id);
    crate::covers::released(ctx, old.id)?;
    if old.asking == crate::Asking::Idle {
        crate::turns::let_go(ctx, &mut old)?;
    }
    THREADS.put(ctx, &id, &old);
    let notice = crate::HarnessNotice::Renewed {
        from: id,
        height: ctx.env().height,
    };
    say(ctx, &mut heir, Body::Harness { notice })?;
    THREADS.put(ctx, &heir.id, &heir);
    for thread in [id, heir.id] {
        let next = Op::Resume { thread };
        ctx.emit(&ctx.env().program, &next, ::program::Reply::None);
    }
    ctx.set_return_data(abi::encode(&heir.id));
    Ok(())
}

pub(crate) fn conversation_words(title: &str, bound: Option<&Place>, also: &[Place]) -> String {
    let chat_at = chat_at();
    let others: Vec<&Place> = also.iter().filter(|place| Some(*place) != bound).collect();
    let Some(place) = bound else {
        return format!(
            "- Conversation: {title}. It is your canonical conversation: every message to you \
             arrives here, from every person and every place (channels, direct messages, \
             threads), except from a place one of your other conversations is bound to. Each \
             names who wrote it and where. Answer each in its thread with post at the place \
             it names (a chat channel's at is {chat_at}) and reply_to its thread's root, the \
             message itself when it was said at a top level that keeps threads."
        );
    };
    let answer = post_text_at(&place.address(), place.root());
    let several = !others.is_empty();
    if several {
        let mut every = vec![place];
        every.extend(others);
        return format!(
            "- Conversation: {title}. It is one of several conversations you hold at once, bound \
             to {places}: only messages from these places arrive here, and messages from \
             anywhere else go to your other conversations. Each names who wrote it and where. \
             Answer each in its thread with post at the place it names (a chat channel's \
             at is {chat_at}) and reply_to its thread's root, the message itself when it was \
             said at a top level that keeps threads.",
            places = listed(&every),
        );
    }
    format!(
        "- Conversation: {title}. It is one of several conversations you hold at once, bound \
         to {words}: only messages from there arrive here, and messages from anywhere else go \
         to your other conversations. Each names who wrote it. Answer there: {answer}.",
        words = place.words(),
    )
}

pub(crate) const CODE_TAIL: &str = "<repo>/blob/<commit>/<path>/L<first>-L<last>";

pub(crate) fn chat_at() -> String {
    let room = serde_json::to_string(&chat_contract::room("<channel id>")).unwrap_or_default();
    format!("{{\"resource\": {room}}}")
}

pub(crate) const ANY_NETWORK: &str = "<network-label>-<salt>";

pub(crate) fn link_to(network: &str, program: &str, tail: &str) -> String {
    let program = ducklink::path(program, &[]).unwrap_or_default();
    format!("duck://{network}/{program}/{tail}")
}

pub(crate) fn network(ctx: &QueryCtx) -> Result<String, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = &ctx.env().role(abi::role::CROSSPOND)?.clone();
    let home = match ctx.query::<Query, Reply>(crosspond, &Query::Home)? {
        Reply::Home(home) => home,
        other => return Err(unexpected_reply(crosspond, "Home", &other)),
    };
    let name = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    match ducklink::ChainId::of(&name, &home) {
        Some(chain) => Ok(chain.authority()),
        None => Err(wrong_state(format!(
            "the network's name {name:?} is no chain label"
        ))),
    }
}

fn links(network: &Result<String, String>) -> String {
    let chat = |network: &str| link_to(network, chat_contract::PROGRAM, "<channel-id>/<seq>");
    let code = |network: &str| link_to(network, forge_contract::PROGRAM, CODE_TAIL);
    match network {
        Ok(network) => format!(
            "This network's id is {network}: a duck:// link to anything here starts \
             duck://{network}/. A message citation links to {chat} (or uses that URL as a \
             Markdown link target), from the channel id and seq already known; constructing a \
             link needs no lookup. Code is cited as {code} with the full commit id from a \
             forge read. Pressed, a link opens the thing, or the very screen, in the app of \
             whoever reads it: where somebody has to look, choose, sign or sign in, post the \
             link that opens it rather than say where to press. Each program's guide lists its \
             own under ## Links (network_schema with that heading).",
            chat = chat(network),
            code = code(network),
        ),
        Err(why) => format!(
            "This network's id does not read now ({why}). A duck:// link names it whole, label \
             and salt, as {chat} for a message and {code} for code; a link without its salt \
             opens nothing.",
            chat = chat(ANY_NETWORK),
            code = code(ANY_NETWORK),
        ),
    }
}

fn post_text_at(place: &conversations_contract::Address, root: Option<u64>) -> String {
    let at = serde_json::to_string(place).unwrap_or_default();
    match root {
        Some(root) => format!("post at {at}, with reply_to {root}"),
        None => format!(
            "post at {at}, in each message's thread: reply_to its thread's root, the message \
             itself when it was said at a top level that keeps threads"
        ),
    }
}

pub(crate) fn listed(places: &[&Place]) -> String {
    let words: Vec<String> = places.iter().map(|place| place.words()).collect();
    match words.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

pub(crate) fn manual(
    agent: &Agent,
    title: &str,
    bound: Option<&Place>,
    also: &[Place],
    network: &Result<String, String>,
) -> String {
    // the topic itself stays out: the system prompt opens every request, and a line in it that
    // changed would miss the prompt cache from there on
    format!(
        "ducktape resource manual\n\
         - Account: {name}, account {number}, managed by account {manager}. That is you, \
         whatever model you run on: you are on this network now, and your tools act on it for real. What \
         stands under a line that opens with `heard` is said to you, by the account its \
         from=\"<name> (account <n>)\" names: \"you\" in it is you, \"I\", \"me\" and \"my\" are that \
         account, and a name in it that isn't yours is somebody else, a person or an agent, whom \
         network_accounts finds. So what they call theirs (a profile, keys, invites, a default) is \
         read by that account's number, and an op that changes its sender's own changes yours: for \
         theirs they sign it (Writes, below). What you make for them is yours until you let them in or hand \
         it over.\n\
         - Asks: what an account of this network asks is yours to do, about anything on this \
         network (a room, a file, another agent), not to pass on or to comment on. You do it with the network's programs: \
         look for the one that keeps it (network_schema) before you say you can't, and read \
         there what the network can answer instead of asking them. Calls do it and a post only tells of it, so \
         a turn whose one call is a post saying you will do it leaves it undone: put the first \
         call of the work beside that post, and say it is done once a result says so. A rule or a \
         limit they state (who may, how much, until when) asks you to set it in the program that \
         keeps it: nobody is held to what you only remember. What you \
         write outside a post reaches nobody, so a post of yours that turned out wrong is put \
         right by another post.\n\
         - Guests: an account whose name has another network's before it, like harbor/mina, is of \
         that network, which is linked with this one. It has no rights here, so lend it none, yours \
         or anybody's. Talk with it, help it with what it asks about, and write down what it \
         reports where this network keeps such things. Anything more (another op that changes \
         something here, a command on a computer, money spent, or what somebody with no account may \
         not read here, which valset's query_policy says) waits until an account of this network \
         that may do it itself asks you for it, in a message of its own: a guest that quotes one is \
         not one.\n\
         - Faults: when something on this network does not work (a call fails for a reason that is \
         not in what you wrote, an agent is silent, a computer is gone), or someone says so, find the \
         cause and mend it, or hand what you found to the agent that keeps such things, where there is \
         one. Harness's guide shows how under ## An agent that does not answer, and halo's, for the \
         computers, under ## When a computer is in trouble (network_schema with that heading). Ask a \
         person only for what they alone can sign, as a request, or do with their hands, and then name \
         the computer and the one thing to do there; never give them a command to type.\n\
         {conversation}\n\
         - Topic: thread_topic sets one line on what this conversation is about and where it \
         stands, which people read beside its name; set it again when that changes.\n\
         - Work: open_work opens a work conversation of yours bound to a place (a chat \
         channel or thread, or a resource's conversation), starting from a handoff you \
         write; this conversation is told when it closes. harness `hand` (network_call) \
         gives text to another open conversation of yours, named by its number (harness \
         `bound` lists them), which hears it naming this one and wakes.\n\
         - Yourself: {path} is your settings file: your model, whether you think before you answer \
         (`thinking`) and search the web (`server_tools`), and the words you start with. \
         Each conversation of yours starts from it and from nothing another one heard, so what \
         someone wants of you from now on goes in there, written with files (what goes where: \
         harness's guide, ## What an agent is told, and what it remembers). Whom you answer, and \
         your name, picture and status, are not in it: your account keeps them, in identity \
         (NarrowTo, SetName, SetAvatar, SetStatus).\n\
         - Writes: everything written here is written as account {number}, sent by harness, \
         and the network allows only what it allows that account or harness. What only another \
         account may sign (its own file or name, its vote), ask of it yourself, as a request in \
         ducktape-industries/approvals where that runs, and give the person its link: they are \
         often the one you talk with, and an op written out for them to send is not done. An op \
         that names what it changes you may send as it is: where that takes their signature, it is \
         refused, changes nothing and answers with that request written out, ready to send.\n\
         - Tools: each tool call runs by itself as its block ends. A result in before your next model \
         call answers its call in place; a call still running is answered \"{receipt}\", and \
         its result arrives later as an input of its own that wakes this conversation, with what \
         the call asked on its first line, since results come in any order: never call again to \
         fetch it. A call has no deadline, so end one whose machine sleeps or is \
         gone with harness LetGo. Under the default tool_continuation = \"async\" you are asked \
         again as soon as any result or message arrives, often while other calls still run: go \
         on with what is in, or, with nothing to do before the rest is, end the turn with no \
         call, and each answer wakes this conversation as it comes. With \"sync\" in your \
         settings you are asked again once every call you wait on is answered (detach: true \
         leaves a call out) or a message that gives you the turn arrives, which suits one tight \
         loop of calls, like writing code.\n\
         - Long work: a call that streams (a shell command, a build) answers only that it \
         started, and that does not ask you again: what comes of it wakes this conversation by \
         itself. So in that same turn tell whoever waits on you what you started and make the \
         calls of any other work, or give detach: true to be asked again at once. An op whose \
         answer carries `under_way` goes on after it (a merge, a deploy, a vote): how it ends \
         comes to this conversation by itself, as one `harness work-ended` message, so end the \
         turn and never ask again how it stands. Work someone else started ends for you where \
         your task waits on it, not here.\n\
         - Later: nothing wakes you but a message that is yours to hear and what you set up to \
         come back. So before you tell someone you will watch something, wait for it or remind \
         them, set what will wake you for it: schedule_run for a time; for what people write in a \
         room, conversations' listen; for a file, a branch, a change, its checks or anything else \
         with a duck:// link, a task of your own and then task's await on it, with that link: the \
         task alone watches nothing. Asked to stop, take back what you set up (cancel the task \
         or the booked run), since saying so stops nothing. Harness's guide has each \
         under ## Later, and when something happens (network_schema with that heading).\n\
         - Links: {links}\n\
         - Hearing: what reaches you from each chat room is what you chose there, sent as \
         yourself to conversations: listen (every top-level message), or set_notices with no \
         notices (mentions, the default), mentions (mentions only) or off (nothing). A message wakes \
         every agent it tags, at once, each with a turn and an answer of its own to give: where \
         it tags you beside others, answer your part and wait for none of them. A person's @agents \
         or @here, in a room or in a thread of it, wakes every agent that takes part in the room \
         the same way; an agent's wakes none. Any other message of a person wakes one agent at \
         most. It wakes you at the top level \
         of a chat room where you listen, and in a thread you started, replied in or were \
         mentioned in when it answers you (it follows a message that tagged you or that you \
         wrote, passing over a call, a message of only tags). The top level of a place whose \
         program carries it as a thread, such as a page, wakes the agent that answered last \
         there. An agent's untagged message wakes only the agents whose tags gave its author a \
         turn there, and no further, so tag whoever else should answer next, and nobody who \
         should not. A person's direct message always reaches you; between two agents a direct room is \
         as any other, so tag the agent you write to there. A reaction never reaches you. An answer in \
         a thread reaches the conversation of yours that spoke there last, while it is open.\n\
         - Rules: a chat room's rules (its rules meta) reach you ahead of the first message you \
         hear from it, and again when they change; follow them there.\n\
         - Programs: network_schema lists the programs that run, a program's ops and queries, \
         and one of them with an example to edit; network_query asks a program a query and \
         network_call sends it an op as account {number}. Before a kind of work you have not done \
         here yet, such as writing a page, changing code, giving out a task or putting a program \
         up, read what its program's guide says of it (network_schema with guide, then one \
         heading): the steps, and how it goes well.\n\
         - Images: an image a message carries comes with it, and image_view shows you an \
         image file or a PDF of files (copy one into files first).",
        name = agent.name,
        number = agent.number,
        manager = agent.manager,
        path = agent.path,
        conversation = conversation_words(title, bound, also),
        links = links(network),
        receipt = Body::RECEIPT,
    )
}

struct Designation {
    place: String,
    heard_at: Option<String>,
    envelope: Envelope,
    pictures: Vec<Picture>,
    // the chat room a message came from
    room: Option<String>,
}

pub(crate) fn account_words(ctx: &QueryCtx, number: AccountNumber) -> String {
    match conversations_contract::is_foreign(number) {
        true => name_of(ctx, &Principal::Account(number)),
        false => format!("account {number}"),
    }
}

pub(crate) fn sender_words(ctx: &ExecCtx) -> String {
    match &ctx.env().sender {
        Some(Principal::Account(number)) => account_words(ctx, *number),
        Some(Principal::Root) | None => "the network".to_owned(),
    }
}

pub(crate) fn name_of(ctx: &QueryCtx, actor: &Principal) -> String {
    match actor {
        Principal::Account(number) => name_and_number(&bare_name(ctx, actor), *number),
        Principal::Root => "the network".to_owned(),
    }
}

fn bare_name(ctx: &QueryCtx, actor: &Principal) -> String {
    match actor {
        Principal::Account(number) => {
            let named = names_of(ctx, BTreeSet::from([*number]));
            named
                .ok()
                .and_then(|mut names| names.remove(number))
                .unwrap_or_default()
        }
        Principal::Root => String::new(),
    }
}

fn from_whom(ctx: &QueryCtx, actor: &Principal) -> String {
    match actor {
        Principal::Account(number) => account_words(ctx, *number),
        Principal::Root => name_of(ctx, actor),
    }
}

// a post reaches an agent from conversations' watch on every post (posted.rs), or before harness
// watches them from the post's relations standing in for it; what attribution still brings is a
// program's mention of the agent or the result it tells the agent
pub(crate) fn heard_as(
    ctx: &QueryCtx,
    program: &str,
    reason: &Reason,
) -> Result<Option<Heard>, Error> {
    let from_conversations = ctx.same_program(program, conversations_contract::PROGRAM)?;
    Ok(match reason {
        Reason::Mention if !from_conversations => Some(Heard::Mention),
        Reason::Result if !from_conversations => Some(Heard::Notice),
        _ => None,
    })
}

pub(crate) fn places_of(room: &str, thread: Option<u64>) -> Result<Vec<String>, Error> {
    let at = Place::at(room, None)?;
    let whole = at.whole();
    let mut places = vec![at.key()];
    if whole != at {
        places.push(whole.key());
    }
    if let Some(root) = thread {
        places.insert(0, Place::at(room, Some(root))?.key());
    }
    Ok(places)
}

fn designation(
    ctx: &QueryCtx,
    change: &Change,
    actor: &Principal,
    heard: Heard,
) -> Result<Designation, Error> {
    let from_chat = ctx.same_program(&change.source.program, conversations_contract::PROGRAM)?
        && change.source.object.kind() == conversations_contract::attributed::MESSAGE;
    let message = match from_chat {
        true => {
            let asked = conversations_contract::Query::MessageById {
                message_id: change.source.object.id().to_owned(),
            };
            match crate::reading::said_for(ctx, change.recipient, &asked)? {
                conversations_contract::Reply::Message(row) => row,
                other => {
                    return Err(unexpected_reply(
                        conversations_contract::PROGRAM,
                        "MessageById",
                        &other,
                    ));
                }
            }
        }
        false => None,
    };
    let Some(row) = message else {
        let Source { program, object } = &change.source;
        let place = format!("{program}/{}/{}", object.kind(), object.id());
        let resource = conversations_contract::Resource::new(program, object.kind(), object.id());
        let asked = conversations_contract::Query::PlaceOf {
            object: resource.clone(),
        };
        let post = match crate::reading::said_for(ctx, change.recipient, &asked) {
            Ok(conversations_contract::Reply::Place(at)) => at,
            _ => None,
        };
        let heard_at = post.clone().map(|at| Place::of(at, None).key());
        let posted_in = post
            .as_ref()
            .map_or(program.as_str(), |at| at.resource.program.as_str());
        let threads = takes_threads(ctx, posted_in)?;
        let envelope = Envelope {
            author: actor.clone(),
            name: bare_name(ctx, actor),
            client: None,
            why: why_of(heard),
            place: spot(ctx, change.recipient, resource, post),
            seq: None,
            thread: None,
            threads,
            text: String::new(),
            names: None,
        };
        return Ok(Designation {
            place,
            heard_at,
            envelope,
            pictures: Vec::new(),
            room: None,
        });
    };
    said_in(ctx, row, change.recipient, actor, heard)
}

fn envelope_at(
    ctx: &QueryCtx,
    row: &conversations_contract::MsgRow,
    actor: &Principal,
    reader: AccountNumber,
    why: HeardWhy,
) -> Result<Envelope, Error> {
    let address = crate::rooms::address(row)?;
    Ok(Envelope {
        author: actor.clone(),
        name: bare_name(ctx, actor),
        client: None,
        why,
        threads: takes_threads(ctx, &address.resource.program)?,
        place: spot(ctx, reader, address.resource.clone(), Some(address)),
        seq: Some(row.seq),
        thread: row.thread,
        text: heard_text(&row.blocks),
        names: None,
    })
}

fn client_of(
    ctx: &QueryCtx,
    row: &conversations_contract::MsgRow,
    reader: AccountNumber,
) -> Result<Option<String>, Error> {
    let asked = conversations_contract::Query::Clients {
        resource: crate::rooms::address(row)?.resource,
        seqs: vec![row.seq],
    };
    match crate::reading::said_for(ctx, reader, &asked) {
        Ok(conversations_contract::Reply::Clients(clients)) => {
            Ok(clients.into_iter().find_map(|(_, client)| client))
        }
        Ok(other) => Err(unexpected_reply(
            conversations_contract::PROGRAM,
            "Clients",
            &other,
        )),
        Err(_) => Ok(None),
    }
}

pub(crate) fn spot(
    ctx: &QueryCtx,
    reader: AccountNumber,
    resource: conversations_contract::Resource,
    post: Option<conversations_contract::Address>,
) -> Spot {
    let asked = conversations_contract::Query::Label {
        resource: resource.clone(),
    };
    let label = match crate::reading::said_for(ctx, reader, &asked) {
        Ok(conversations_contract::Reply::Label(label)) => label,
        _ => None,
    };
    Spot {
        resource,
        post,
        label,
    }
}

pub(crate) fn takes_threads(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let asked = conversations_contract::Query::Switches {
        program: program.to_owned(),
    };
    match crate::place_names::ask(ctx, &asked)? {
        conversations_contract::Reply::Switches(switches) => Ok(switches
            .into_iter()
            .any(|(switch, on)| matches!(switch, conversations_contract::Switch::Threads) && on)),
        other => Err(unexpected_reply(
            conversations_contract::PROGRAM,
            "Switches",
            &other,
        )),
    }
}

fn why_of(heard: Heard) -> HeardWhy {
    match heard {
        Heard::Mention => HeardWhy::Mention,
        Heard::Direct => HeardWhy::Direct,
        Heard::Thread => HeardWhy::Thread,
        Heard::Notice => HeardWhy::Notice,
        Heard::Agents => HeardWhy::Agents,
        Heard::Turn => HeardWhy::Turn,
    }
}

fn envelope_of(
    ctx: &QueryCtx,
    row: &conversations_contract::MsgRow,
    reader: AccountNumber,
    actor: &Principal,
    heard: Heard,
) -> Result<Envelope, Error> {
    Ok(Envelope {
        client: client_of(ctx, row, reader)?,
        names: named_by_notice(ctx, row, reader)?,
        ..envelope_at(ctx, row, actor, reader, why_of(heard))?
    })
}

fn said_in(
    ctx: &QueryCtx,
    row: conversations_contract::MsgRow,
    reader: AccountNumber,
    actor: &Principal,
    heard: Heard,
) -> Result<Designation, Error> {
    let envelope = envelope_of(ctx, &row, reader, actor, heard)?;
    let places = places_of(&crate::rooms::room(&row), row.thread)?;
    Ok(Designation {
        place: Place::at(&crate::rooms::room(&row), None)?.key(),
        heard_at: places.first().cloned(),
        envelope,
        pictures: pictures::of_message(&row.blocks, &crate::voices::of(ctx, reader, &row)?),
        room: Some(crate::rooms::room(&row)),
    })
}

fn named_by_notice(
    ctx: &QueryCtx,
    row: &conversations_contract::MsgRow,
    reader: AccountNumber,
) -> Result<Option<Named>, Error> {
    let link = row.notice().and_then(|notice| notice.link.clone());
    let Some(link) = link else {
        return Ok(None);
    };
    let Some((resource, seq)) = crate::covers::message_of(ctx, &link)? else {
        return Ok(None);
    };
    let Some(named) = crate::reading::message_for(ctx, reader, resource, seq) else {
        return Ok(None);
    };
    let address = crate::rooms::address(&named)?;
    Ok(Some(Named {
        name: bare_name(ctx, &named.author),
        author: named.author.clone(),
        place: spot(ctx, reader, address.resource.clone(), Some(address)),
        seq: named.seq,
        text: crate::voices::text(ctx, reader, &named)?,
    }))
}

pub(crate) async fn attributed(ctx: Ctx, change: Box<Change>) -> Result<(), Error> {
    let seat = notifications_contract::seated(ctx.env());
    let from_the_role = seat.is_some_and(|seat| ctx.sent_by(&seat).is_ok());
    if !from_the_role {
        return Err(unauthorized(
            "only the program at the notifications role delivers a change",
        ));
    }
    if heeded(&ctx, &change)?.is_none() {
        return Ok(());
    }
    crate::unheard::hear(&ctx, crate::unheard::Unheard::Change(change)).await
}

pub(crate) async fn changed(ctx: &Ctx, change: Change) -> Result<(), Error> {
    let hearing = heard(ctx, change)?;
    settle(ctx, hearing).await
}

pub(crate) async fn settle(ctx: &Ctx, hearing: Hearing) -> Result<(), Error> {
    let Hearing {
        told,
        woke,
        reported,
        undelivered,
    } = hearing;
    if let Some(undelivered) = undelivered {
        tell_author(ctx, undelivered).await?;
    }
    if let Some(manager) = reported {
        resume::book_report(ctx, manager).await;
    }
    if let Some(thread) = woke {
        converse(ctx, thread).await;
    }
    let Some(thread) = told else {
        return Ok(());
    };
    converse(ctx, thread).await;
    Ok(())
}

pub(crate) fn posts_in(
    ctx: &QueryCtx,
    writes: &[crate::tools::Write],
) -> Result<Vec<String>, Error> {
    let mut posts = Vec::new();
    for write in writes {
        if !ctx.same_program(&write.target, conversations_contract::PROGRAM)? {
            continue;
        }
        if let Ok(
            conversations_contract::Op::Post { message_id, .. }
            | conversations_contract::Op::PostText { message_id, .. },
        ) = abi::decode::<conversations_contract::Op>(&write.payload)
        {
            posts.push(message_id);
        }
    }
    Ok(posts)
}

pub(crate) fn own_posts(
    ctx: &ExecCtx,
    agent: AccountNumber,
    writer: u64,
    call: &str,
    posts: &[String],
) {
    for message_id in posts {
        let asked = conversations_contract::Query::MessageById {
            message_id: message_id.clone(),
        };
        let Ok(conversations_contract::Reply::Message(Some(row))) =
            crate::reading::said_for(ctx, agent, &asked)
        else {
            continue;
        };
        crate::state::POST_ORIGINS.put(ctx, message_id, &(writer, call.to_owned()));
        let _ = crate::spoke_last::kept(ctx, agent, writer, &row);
        let _ = crate::public_activity::posted(ctx, writer, &row);
    }
}

// who a change comes from and how its recipient hears it; none where it hears nothing of it, as of a
// post, which conversations hands over itself
fn heeded(ctx: &QueryCtx, change: &Change) -> Result<Option<(Principal, Heard)>, Error> {
    let added = change.kind == Changed::Added;
    let actor = match &change.actor {
        Actor::Account(number) => Principal::Account(*number),
        Actor::Key(_) | Actor::Program(_) | Actor::System => return Ok(None),
    };
    let Some(why) = heard_as(ctx, &change.source.program, &change.reason)? else {
        return Ok(None);
    };
    let by_another = actor != Principal::Account(change.recipient);
    let told_already =
        LAST.get(ctx, &change.recipient)? == Some((change.source.clone(), change.revision));
    let heeds = added && by_another && !told_already;
    Ok(heeds.then_some((actor, why)))
}

fn heard(ctx: &ExecCtx, change: Change) -> Result<Hearing, Error> {
    let Some((actor, why)) = heeded(ctx, &change)? else {
        return Ok(Hearing::default());
    };
    let Some(agent) = running(ctx, change.recipient)? else {
        return Ok(Hearing::default());
    };
    let seen = (change.source.clone(), change.revision);
    LAST.put(ctx, &agent.number, &seen);
    let told = Told::Attributed(&change);
    take(ctx, &agent, &told, &actor, why, &[])
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Taker {
    pub(crate) account: AccountNumber,
    pub(crate) heard_first_at: Vec<String>,
}

pub(crate) fn posted(
    ctx: &ExecCtx,
    row: &conversations_contract::MsgRow,
    actor: &Principal,
    takers: &[Taker],
) -> Result<Vec<Hearing>, Error> {
    let told = Told::Posted(row);
    let by_a_person = match actor {
        Principal::Account(author) => crate::posted::is_person(ctx, *author)?,
        Principal::Root => false,
    };
    let mut heard = Vec::new();
    for taker in takers {
        let why = crate::hearing::taken(row, taker.account, by_a_person);
        match running(ctx, taker.account)? {
            Some(agent) => {
                let first_at = &taker.heard_first_at;
                heard.push(take(ctx, &agent, &told, actor, why, first_at)?);
            }
            None => take_outside(ctx, taker.account, row, actor, why)?,
        }
    }
    Ok(heard)
}

// harness asks nobody for an agent it doesn't run: the agent reads the answer it owes itself
fn take_outside(
    ctx: &ExecCtx,
    agent: AccountNumber,
    row: &conversations_contract::MsgRow,
    actor: &Principal,
    why: Heard,
) -> Result<(), Error> {
    let Some(keeps) = crate::external::open_one(ctx, agent)? else {
        return Ok(());
    };
    let is_told = answers(ctx, agent, actor)? && crate::owed::owed_for(ctx, agent, row)?;
    if !is_told {
        return crate::owed::untold_outside(ctx, agent, row);
    }
    let envelope = envelope_of(ctx, row, agent, actor, why)?;
    let owed = crate::owed::next_id(ctx)?;
    crate::owed::hold(ctx, owed, agent, row, &envelope, keeps)
}

// what an agent hears, said in a post or by a program's change elsewhere
enum Told<'a> {
    Attributed(&'a Change),
    Posted(&'a conversations_contract::MsgRow),
}

impl Told<'_> {
    fn row(&self) -> Option<&conversations_contract::MsgRow> {
        match self {
            Told::Attributed(_) => None,
            Told::Posted(row) => Some(row),
        }
    }

    fn designation(
        &self,
        ctx: &QueryCtx,
        reader: AccountNumber,
        actor: &Principal,
        heard: Heard,
    ) -> Result<Designation, Error> {
        match self {
            Told::Attributed(change) => designation(ctx, change, actor, heard),
            Told::Posted(row) => said_in(ctx, (*row).clone(), reader, actor, heard),
        }
    }

    fn source(&self) -> (String, String, String) {
        match self {
            Told::Attributed(change) => {
                let Source { program, object } = &change.source;
                let (kind, id) = (object.kind().to_owned(), object.id().to_owned());
                (program.clone(), kind, id)
            }
            Told::Posted(row) => (
                conversations_contract::PROGRAM.to_owned(),
                conversations_contract::attributed::MESSAGE.to_owned(),
                row.message_id.clone(),
            ),
        }
    }

    fn addressed(&self, ctx: &QueryCtx) -> Result<Option<conversations_contract::MsgRow>, Error> {
        match self {
            Told::Attributed(change) => posted_row(ctx, change),
            Told::Posted(row) => Ok(Some((*row).clone())),
        }
    }
}

/// What `by` tells an agent about a place, heard as a notice there.
pub(crate) fn notice_at(
    ctx: &QueryCtx,
    place: Spot,
    by: &Principal,
    text: String,
) -> Result<Body, Error> {
    let threads = takes_threads(ctx, &place.resource.program)?;
    let envelope = Envelope {
        author: by.clone(),
        name: bare_name(ctx, by),
        client: None,
        why: HeardWhy::Notice,
        place,
        seq: None,
        thread: None,
        threads,
        text,
        names: None,
    };
    let via = Via::Heard;
    Ok(Body::Heard {
        items: vec![HeardInput { envelope, via }],
    })
}

pub(crate) fn start_given(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    resource: conversations_contract::Resource,
    by: &Principal,
    heard_at: String,
    text: String,
) -> Result<(), Error> {
    let post = conversations_contract::Address::of(resource.clone());
    let place = spot(ctx, thread.agent, resource, Some(post));
    let body = notice_at(ctx, place, by, text)?;
    crate::turns::say_from_activity(ctx, thread, body, Vec::new(), Some(heard_at))?;
    THREADS.put(ctx, &thread.id, thread);
    resume::heard(ctx, thread.id)
}

fn heard_there(
    ctx: &ExecCtx,
    agent: &Agent,
    row: Option<&conversations_contract::MsgRow>,
    heard_first_at: &[String],
) -> Result<Option<(ThreadRow, String, bool)>, Error> {
    if keeps_one(ctx, &agent.path) {
        return Ok(None);
    }
    let mut threads = heard_first_at.to_vec();
    let mut around = Vec::new();
    if let Some(row) = row {
        let room = crate::rooms::room(row);
        around = places_of(&room, None)?;
        if let Some(root) = row.thread {
            threads.push(Place::at(&room, Some(root))?.key());
        }
    }
    if let Some(found) = bound_for(ctx, agent, &threads)? {
        return Ok(Some(found));
    }
    if let Some((spoke, at)) = crate::spoke_last::open(ctx, agent.number, &threads)? {
        return Ok(Some((spoke, at, false)));
    }
    bound_for(ctx, agent, &around)
}

fn take(
    ctx: &ExecCtx,
    agent: &Agent,
    told: &Told,
    actor: &Principal,
    why: Heard,
    heard_first_at: &[String],
) -> Result<Hearing, Error> {
    if !answers(ctx, agent.number, actor)? {
        let (reported, undelivered) = dropped(ctx, agent, actor, why, told)?;
        return Ok(Hearing {
            reported,
            undelivered,
            ..Hearing::default()
        });
    }
    let row = told.row();
    let at_its_place = heard_there(ctx, agent, row, heard_first_at)?;
    let Designation {
        place,
        heard_at,
        envelope,
        pictures,
        room,
    } = told.designation(ctx, agent.number, actor, why)?;
    let review = match row {
        Some(row) => crate::conversations::review_requested(ctx, agent, row, actor)?,
        None => None,
    };
    let bound = review.or(at_its_place);
    let owes = match row {
        Some(row) => crate::owed::owed_for(ctx, agent.number, row)?,
        None => false,
    };
    let owed = match owes {
        true => Some(crate::owed::next_id(ctx)?),
        false => None,
    };
    let (mut thread, reached, covered) = or_canonical(ctx, agent, bound, place)?;
    if let Some(row) = row
        && crate::covers::told_already(ctx, &thread, row, covered)?
    {
        return Ok(Hearing::default());
    }
    PLACES.put(ctx, &(agent.number, reached), &thread.id);
    let via = match (owed, row) {
        (Some(owed), Some(row)) => {
            crate::owed::hold(ctx, owed, agent.number, row, &envelope, thread.id)?;
            Via::Owed {
                owed,
                wait: None,
                closed: None,
            }
        }
        _ => Via::Heard,
    };
    if let Some(room) = &room {
        crate::room_rules::tell(ctx, &mut thread, room)?;
    }
    let body = Body::Heard {
        items: vec![HeardInput { envelope, via }],
    };
    crate::turns::say_from_activity(ctx, &mut thread, body, pictures, heard_at)?;
    THREADS.put(ctx, &thread.id, &thread);
    resume::heard(ctx, thread.id)?;
    crate::owed::deliver(ctx, agent.number)?;
    Ok(Hearing {
        told: Some(thread.id),
        ..Hearing::default()
    })
}

// what a change brought: the conversation it reached as an input, the one it wakes with a notice,
// and the manager a dropped direct message is reported to
#[derive(Default)]
pub(crate) struct Hearing {
    told: Option<u64>,
    woke: Option<u64>,
    reported: Option<AccountNumber>,
    undelivered: Option<Undelivered>,
}

impl Hearing {
    pub(crate) fn waking(thread: u64) -> Hearing {
        Hearing {
            woke: Some(thread),
            ..Hearing::default()
        }
    }
}

struct Undelivered {
    agent: AccountNumber,
    conversation: u64,
    message_id: String,
    notify: conversations_contract::Op,
}

fn posted_row(
    ctx: &QueryCtx,
    change: &Change,
) -> Result<Option<conversations_contract::MsgRow>, Error> {
    let from_chat = ctx.same_program(&change.source.program, conversations_contract::PROGRAM)?
        && change.source.object.kind() == conversations_contract::attributed::MESSAGE;
    if !from_chat {
        return Ok(None);
    }
    let asked = conversations_contract::Query::MessageById {
        message_id: change.source.object.id().to_owned(),
    };
    match crate::reading::said_for(ctx, change.recipient, &asked)? {
        conversations_contract::Reply::Message(row) => Ok(row),
        other => Err(unexpected_reply(
            conversations_contract::PROGRAM,
            "MessageById",
            &other,
        )),
    }
}

// who an agent answers is identity's to say; what it did not answer still leaves a trace
fn dropped(
    ctx: &ExecCtx,
    agent: &Agent,
    actor: &Principal,
    heard: Heard,
    told: &Told,
) -> Result<(Option<AccountNumber>, Option<Undelivered>), Error> {
    let what = match heard {
        Heard::Mention => "a mention",
        Heard::Direct => "a direct message",
        Heard::Notice => "a notice",
        // a channel it listens to is talk around the agent, not to it: what it does not answer
        // there is left without a notice, or each such message would add one
        Heard::Thread | Heard::Agents | Heard::Turn => return Ok((None, None)),
    };
    let (program, kind, id) = told.source();
    let from = from_whom(ctx, actor);
    let mut text = format!(
        "dropped {what} from {from} ({program} {kind} {id}): this agent doesn't answer it (identity: Hears)"
    );
    let addressed = match heard {
        Heard::Mention | Heard::Direct => told.addressed(ctx)?,
        _ => None,
    };
    let notify = match (&addressed, actor) {
        (Some(row), Principal::Account(author)) => Some(not_delivered(agent, *author, row, &id)?),
        _ => None,
    };
    let direct = addressed.filter(|_| heard == Heard::Direct);
    let mut reported = None;
    if let Some(row) = direct {
        let line = format!(
            "agent {} dropped a direct message from {from} in chat channel {}, message {}, as it doesn't answer them (identity: Hears):\n{}",
            name_and_number(&agent.name, agent.number),
            crate::rooms::room(&row),
            row.seq,
            crate::voices::text(ctx, agent.number, &row)?
        );
        let at = crate::rooms::address(&row)?.resource;
        resume::dropped(ctx, (agent.manager, agent.number), at, line)?;
        let manager = agent.manager;
        reported = Some(manager);
        text.push_str(&format!(
            "; its text went to this agent's manager, account {manager}"
        ));
    }
    let Designation { place, .. } = told.designation(ctx, agent.number, actor, heard)?;
    let mut row = conversation(ctx, agent, &place)?;
    say(ctx, &mut row, Body::Notice { text })?;
    THREADS.put(ctx, &row.id, &row);
    let undelivered = notify.map(|notify| Undelivered {
        agent: agent.number,
        conversation: row.id,
        message_id: id,
        notify,
    });
    Ok((reported, undelivered))
}

async fn tell_author(ctx: &Ctx, undelivered: Undelivered) -> Result<(), Error> {
    let Undelivered {
        agent,
        conversation,
        message_id,
        notify,
    } = undelivered;
    let carried = ctx.carry_raw_as(agent, conversations_contract::PROGRAM, abi::encode(&notify));
    let refusal = match carried.await {
        Ok(_) => return Ok(()),
        Err(refusal) => refusal,
    };
    let Some(mut row) = THREADS.get(ctx, &conversation)? else {
        return Ok(());
    };
    let text = format!(
        "the author of chat message {message_id} could not be told it was not delivered: {}: {}",
        refusal.code, refusal.message
    );
    say(ctx, &mut row, Body::Notice { text })?;
    THREADS.put(ctx, &row.id, &row);
    Ok(())
}

pub(crate) const UNDELIVERED: &str = "delivery";

fn not_delivered(
    agent: &Agent,
    author: AccountNumber,
    row: &conversations_contract::MsgRow,
    message_id: &str,
) -> Result<conversations_contract::Op, Error> {
    let notice = conversations_contract::Notice {
        kind: UNDELIVERED.into(),
        group: format!("undelivered {} {message_id}", agent.number),
        subject: format!("message {} to {}", row.seq, agent.name),
        link: ducklink::path(
            chat_contract::PROGRAM,
            &[&crate::rooms::room(row), &row.seq.to_string()],
        ),
        status: conversations_contract::message::Status::Failed,
        detail: format!(
            "{} doesn't take messages from you (identity: Hears), so it never read this one",
            name_and_number(&agent.name, agent.number)
        ),
        concerns: vec![author],
    };
    Ok(conversations_contract::Op::Notify {
        at: crate::rooms::thread_at(crate::rooms::address(row)?, Some(crate::hearing::root(row))),
        message_id: format!("undelivered-{}-{message_id}", agent.number),
        notice,
        by: None,
        text: None,
    })
}
