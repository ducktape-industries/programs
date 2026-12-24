//! The agents harness runs: an agent's setup (identity, its configuration file, its model), and
//! what it hears from whom it answers, routed to the conversation bound to its chat thread or
//! channel, else the canonical one.
use ::program::{
    BlobId, Ctx, Error, ExecCtx, Principal, QueryCtx, code, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use identity_contract::{AccountNumber, Category, Kind, Profile, Standing};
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
    AgentSetup, Body, Config, Configured, Envelope, HeardInput, HeardWhy, Named, Op, Place, Spot,
    ThreadRow, Via,
};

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

pub(crate) fn harnessed(profile: &Profile, me: &str) -> Option<(Agent, Standing)> {
    let Kind::Program { script, .. } = &profile.kind else {
        return None;
    };
    let calls_harness = script.as_ref().is_some_and(|script| script.calls == me);
    match calls_harness {
        true => scripted(profile.number, profile.name.clone(), profile.kind.clone()),
        false => None,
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
    use identity_contract::{Query, Reply};
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let program = ctx.env().program.clone();
    let found = match ctx.query(identity, &Query::RunBy { program, page })? {
        Reply::Found(found) => found,
        other => return Err(unexpected_reply(identity, "RunBy", &other)),
    };
    let faces = found.items.iter().filter_map(|face| face.read());
    let agents = faces.filter_map(|face| scripted(face.number, face.name, face.kind));
    Ok((agents.collect(), found.next))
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

pub(crate) fn read(
    ctx: &QueryCtx,
    path: &str,
    mut at: Option<BlobId>,
) -> Result<(BlobId, Vec<u8>), Error> {
    let mut bytes = Vec::new();
    loop {
        let asked = files_contract::Query::Read {
            path: path.to_owned(),
            at,
            offset: bytes.len() as u64,
            len: u64::MAX,
        };
        let contents = match ctx.query(files_contract::PROGRAM, &asked)? {
            files_contract::Reply::Contents(contents) => contents,
            other => return Err(unexpected_reply(files_contract::PROGRAM, "Read", &other)),
        };
        let stalled = contents.bytes.is_empty() && !contents.eof;
        bytes.extend(contents.bytes);
        if contents.eof {
            return Ok((contents.snapshot, bytes));
        }
        if stalled {
            return Err(::program::corrupt(
                "file",
                path.as_bytes(),
                "files answered no bytes before the end of the file",
            ));
        }
        at = Some(contents.snapshot);
    }
}

pub(crate) fn configured(ctx: &QueryCtx, path: &str) -> Result<Configured, Error> {
    Ok(configured_pinned(ctx, path)?.0)
}

pub(crate) fn opening_files(ctx: &QueryCtx, at: BlobId, paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter_map(|path| opening_file(ctx, at, path))
        .collect()
}

fn opening_file(ctx: &QueryCtx, at: BlobId, path: &str) -> Option<String> {
    match read(ctx, path, Some(at)) {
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

// `configured`, and the service or account its front matter pins the agent's model calls to
pub(crate) fn configured_pinned(ctx: &QueryCtx, path: &str) -> Result<(Configured, Pin), Error> {
    configured_file(ctx, path).map(|(configured, pin, _)| (configured, pin))
}

pub(crate) fn configured_file(
    ctx: &QueryCtx,
    path: &str,
) -> Result<(Configured, Pin, crate::config::ToolContinuation), Error> {
    let (snapshot, bytes) = match read(ctx, path, None) {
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
    let parsed = match crate::config::PromptConfig::parse(&bytes) {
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

fn prompt(ctx: &QueryCtx, path: &str) -> Option<crate::config::PromptConfig> {
    let (_, bytes) = read(ctx, path, None).ok()?;
    crate::config::PromptConfig::parse(&bytes).ok()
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
    let Some((agent, standing)) = profile(ctx, number)?
        .as_ref()
        .and_then(|profile| harnessed(profile, &ctx.env().program))
    else {
        return crate::external::setup(ctx, number);
    };
    let configured = as_it_stands(ctx, &agent.path, configured(ctx, &agent.path)?)?;
    let current = current(ctx, agent.number)?.map(|thread| thread.id);
    Ok(Some(AgentSetup {
        agent: agent.number,
        manager: agent.manager,
        standing,
        path: agent.path,
        configured,
        current,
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

// `setup` with the system prompt left out, the rest as it is
pub(crate) fn card(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<AgentSetup>, Error> {
    let mut setup = setup(ctx, number)?;
    if let Some(setup) = &mut setup
        && let Configured::Provided { config, .. } | Configured::Unprovided { config, .. } =
            &mut setup.configured
    {
        config.system = String::new();
    }
    Ok(setup)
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
    let Ok((_, bytes)) = read(ctx, &agent.path, None) else {
        return Ok(None);
    };
    Ok(crate::config::Settings::parse(&bytes).ok())
}

pub(crate) fn agent_named(ctx: &QueryCtx, number: AccountNumber) -> Result<Agent, Error> {
    harnessed_agent(ctx, number)?.ok_or_else(|| {
        not_found(format!(
            "account {number} is no agent whose script calls harness"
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
pub(crate) fn answers(ctx: &QueryCtx, agent: &Agent, actor: &Principal) -> Result<bool, Error> {
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let from = match actor {
        Principal::Account(from) => *from,
        Principal::Root => return Ok(false),
    };
    let asked = identity_contract::Query::Hears {
        account: agent.number,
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
            true => shut(ctx, id).await?,
            false => close(ctx, id).await?,
        }
    }
    Ok(())
}

pub(crate) async fn close(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let row = thread(ctx, id)?;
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
        return Err(wrong_state(format!("conversation {id} is closed already")));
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
        return Err(wrong_state(format!(
            "conversation {id} is closed already: OpenThread opens its place afresh"
        )));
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
                "conversation {id} is bound to no place: NewThread renews a canonical conversation"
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

fn links(network: &Result<String, Error>) -> String {
    let chat = |network: &str| link_to(network, chat_contract::PROGRAM, "<channel-id>/<seq>");
    let code = |network: &str| link_to(network, forge_contract::PROGRAM, CODE_TAIL);
    match network {
        Ok(network) => format!(
            "This network's id is {network}: a duck:// link to anything here starts \
             duck://{network}/. A message citation links to {chat} (or uses that URL as a \
             Markdown link target), from the channel id and seq already known; constructing a \
             link needs no lookup. Code is cited as {code} with the full commit id from a \
             forge read.",
            chat = chat(network),
            code = code(network),
        ),
        Err(error) => format!(
            "This network's id does not read now ({}). A duck:// link names it whole, label \
             and salt, as {chat} for a message and {code} for code; a link without its salt \
             opens nothing.",
            crate::calls::refusal(error),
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
    network: &Result<String, Error>,
) -> String {
    // the topic itself stays out: the system prompt opens every request, and a line in it that
    // changed would miss the prompt cache from there on
    format!(
        "ducktape resource manual\n\
         - Account: {name}, account {number}, managed by account {manager}.\n\
         {conversation}\n\
         - Topic: thread_topic sets one line on what this conversation is about and where it \
         stands, which people read beside its name; set it again when that changes.\n\
         - Work: open_work opens a work conversation of yours bound to a place (a chat \
         channel or thread, or a resource's conversation), starting from a handoff you \
         write; this conversation is told when it closes. harness `hand` (network_call) \
         gives text to another open conversation of yours, named by its number (harness \
         `bound` lists them), which hears it naming this one and wakes.\n\
         - Writes: everything written here is written as account {number}, sent by harness, \
         and the network allows only what it allows that account or harness.\n\
         - Tools: each tool call runs in a later block. A result in before your next model \
         call answers its call in place; a call still running is answered \"{receipt}\", and \
         its result arrives later as an input of its own that wakes this conversation: never \
         call again to fetch it. A call has no deadline, so end one whose machine sleeps or is \
         gone with harness LetGo. Under the default tool_continuation = \"async\" you are asked \
         again as soon as any result or message arrives, often while other calls still run: go \
         on with what is in, or, with nothing to do before the rest is, end the turn with no \
         call, and each answer wakes this conversation as it comes. With \"sync\" in your \
         settings you are asked again once every call you wait on is answered (detach: true \
         leaves a call out) or a message that gives you the turn arrives, which suits one tight \
         loop of calls, like writing code.\n\
         - Long work: a call that streams (a shell command, a build) and wait_for answer only \
         that they started, and that does not ask you again: what comes of them wakes this \
         conversation by itself. So in that same turn tell whoever waits on you what you \
         started and make the calls of any other work, or give detach: true to be asked again \
         at once. wait_for is for an event no call of yours brings: beside a call still \
         running, a wait of some blocks only wakes you with nothing learned.\n\
         - Chat: post posts at a conversation's place (a chat channel, a page or a block of \
         it); reply_to puts the post in a thread. A thread, or a block's comments, is buried \
         once {newer} newer posts were started at the top level since a person last wrote \
         there: harness refuses your post there, and what you would say goes at the top level \
         (the channel, the page) with the thread's link, which counts as said in it. {links}\n\
         - Hearing: what reaches you from each chat room is what you chose there, in chat as \
         yourself: Listen (every top-level message), SetNotices with no notices (mentions, the \
         default), Mentions (mentions only) or Off (nothing). A message wakes one agent at \
         most: the first agent it tags. Untagged, a person's message wakes you at the top level \
         of a chat room where you listen, and in a thread you started, replied in or were \
         mentioned in when it answers you (it follows a message that tagged you or that you \
         wrote, passing over a call, a message of only tags). The top level of a place whose \
         program carries it as a thread, such as a page, wakes the agent that answered last \
         there. An agent's untagged message wakes only the agent whose tag gave its author that turn there, and no further, so tag whoever else should answer next. A \
         message that tags you after another agent waits until that agent tags you, then comes \
         with the handoff. Direct messages always reach you, and a message wait still ends with its message; a reaction \
         only ends a message wait (from its reactor, or mentions_me).\n\
         - Rules: a chat room's rules (its rules meta) reach you ahead of the first message you \
         hear from it, and again when they change; follow them there.\n\
         - Programs: network_schema lists the programs that run, a program's ops and queries, \
         and one of them with an example to edit; network_query asks a program a query and \
         network_call sends it an op as account {number}.\n\
         - Images: an image a message carries comes with it, and image_view shows you an \
         image file or a PDF of files (copy one into files first).",
        name = agent.name,
        number = agent.number,
        manager = agent.manager,
        conversation = conversation_words(title, bound, also),
        links = links(network),
        newer = crate::buried::NEWER_POSTS,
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
    match conversations_contract::foreign_handle(ctx, number) {
        Ok(Some(handle)) => format!("{handle} (account {number})"),
        Ok(None) | Err(_) => format!("account {number}"),
    }
}

pub(crate) fn sender_words(ctx: &ExecCtx) -> String {
    match &ctx.env().sender {
        Some(Principal::Account(number)) => account_words(ctx, *number),
        Some(Principal::Root) | None => "the network".to_owned(),
    }
}

fn name_of(ctx: &QueryCtx, actor: &Principal) -> String {
    match actor {
        Principal::Account(number) if conversations_contract::is_foreign(*number) => {
            account_words(ctx, *number)
        }
        Principal::Account(number) => match profile(ctx, *number) {
            Ok(Some(profile)) => format!("{} (account {number})", profile.name),
            _ => format!("account {number}"),
        },
        Principal::Root => "the network".to_owned(),
    }
}

fn bare_name(ctx: &QueryCtx, actor: &Principal) -> String {
    match actor {
        Principal::Account(number) if conversations_contract::is_foreign(*number) => {
            match conversations_contract::foreign_handle(ctx, *number) {
                Ok(Some(handle)) => handle,
                Ok(None) | Err(_) => String::new(),
            }
        }
        Principal::Account(number) => match profile(ctx, *number) {
            Ok(Some(profile)) => profile.name,
            _ => String::new(),
        },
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
// reaction to a message, and a program's mention of the agent or the result it tells the agent
pub(crate) fn heard_as(
    ctx: &QueryCtx,
    program: &str,
    reason: &Reason,
) -> Result<Option<Heard>, Error> {
    let from_conversations = ctx.same_program(program, conversations_contract::PROGRAM)?;
    Ok(match reason {
        Reason::Mention if !from_conversations => Some(Heard::Mention),
        Reason::Result if !from_conversations => Some(Heard::Notice),
        Reason::Defined(name)
            if from_conversations && name == conversations_contract::attributed::REACTION =>
        {
            Some(Heard::Reaction)
        }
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
    if let Some((row, emoji)) = reacted_on(ctx, change)? {
        return reacted(ctx, row, actor, change.recipient, &emoji);
    }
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

fn reacted_on(
    ctx: &QueryCtx,
    change: &Change,
) -> Result<Option<(conversations_contract::MsgRow, String)>, Error> {
    let reaction = ctx.same_program(&change.source.program, conversations_contract::PROGRAM)?
        && change.source.object.kind() == conversations_contract::attributed::REACTION;
    if !reaction {
        return Ok(None);
    }
    let Ok(conversations_contract::attributed::Reacted { message_id, emoji }) =
        abi::decode(&change.detail)
    else {
        return Ok(None);
    };
    let asked = conversations_contract::Query::MessageById { message_id };
    match crate::reading::said_for(ctx, change.recipient, &asked)? {
        conversations_contract::Reply::Message(row) => Ok(row.map(|row| (row, emoji))),
        other => Err(unexpected_reply(
            conversations_contract::PROGRAM,
            "MessageById",
            &other,
        )),
    }
}

fn reacted(
    ctx: &QueryCtx,
    row: conversations_contract::MsgRow,
    actor: &Principal,
    reader: AccountNumber,
    emoji: &str,
) -> Result<Designation, Error> {
    let heard = heard_text(&row.blocks);
    let quoted = heard.lines().next().unwrap_or_default().to_owned();
    let why = HeardWhy::Reaction {
        emoji: emoji.to_owned(),
    };
    let envelope = Envelope {
        text: quoted,
        ..envelope_at(ctx, &row, actor, reader, why)?
    };
    let places = places_of(&crate::rooms::room(&row), row.thread)?;
    Ok(Designation {
        place: Place::at(&crate::rooms::room(&row), None)?.key(),
        heard_at: places.first().cloned(),
        envelope,
        pictures: Vec::new(),
        room: Some(crate::rooms::room(&row)),
    })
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

fn spot(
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
        Heard::Waited => HeardWhy::Waited,
        Heard::Notice => HeardWhy::Notice,
        Heard::Reaction => HeardWhy::Reaction {
            emoji: String::new(),
        },
        Heard::Agents => HeardWhy::Agents,
        Heard::Turn => HeardWhy::Turn,
    }
}

fn said_in(
    ctx: &QueryCtx,
    row: conversations_contract::MsgRow,
    reader: AccountNumber,
    actor: &Principal,
    heard: Heard,
) -> Result<Designation, Error> {
    let envelope = Envelope {
        client: client_of(ctx, &row, reader)?,
        names: named_by_notice(ctx, &row, reader)?,
        ..envelope_at(ctx, &row, actor, reader, why_of(heard))?
    };
    let places = places_of(&crate::rooms::room(&row), row.thread)?;
    Ok(Designation {
        place: Place::at(&crate::rooms::room(&row), None)?.key(),
        heard_at: places.first().cloned(),
        envelope,
        pictures: pictures::of_message(&row.blocks),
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
        text: heard_text(&named.blocks),
    }))
}

pub(crate) async fn attributed(ctx: Ctx, change: Change) -> Result<(), Error> {
    let hearing = heard(&ctx, change)?;
    settle(&ctx, hearing).await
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
    // a wait the message ends wakes its conversation at once, as a direct input does
    if let Some(thread) = woke {
        converse(ctx, thread).await;
    }
    let Some((thread, _)) = told else {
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
        let _ = crate::public_activity::posted(ctx, writer, &row);
    }
}

fn heard(ctx: &ExecCtx, change: Change) -> Result<Hearing, Error> {
    let seat = notifications_contract::seated(ctx.env());
    let from_the_role = seat.is_some_and(|seat| ctx.sent_by(&seat).is_ok());
    if !from_the_role {
        return Err(unauthorized(
            "only the program at the notifications role delivers a change",
        ));
    }
    if crate::woken::from_wake(ctx, &change)? {
        let woke = crate::woken::told(ctx, &change)?;
        return Ok(Hearing {
            woke,
            ..Hearing::default()
        });
    }
    let added = change.kind == Changed::Added;
    let actor = match &change.actor {
        Actor::Account(number) => Principal::Account(*number),
        Actor::Key(_) | Actor::Program(_) | Actor::System => return Ok(Hearing::default()),
    };
    let Some(why) = heard_as(ctx, &change.source.program, &change.reason)? else {
        return Ok(Hearing::default());
    };
    let by_another = actor != Principal::Account(change.recipient);
    let told_already =
        LAST.get(ctx, &change.recipient)? == Some((change.source.clone(), change.revision));
    let heeded = added && by_another && !told_already;
    if !heeded {
        return Ok(Hearing::default());
    }
    let Some(agent) = running(ctx, change.recipient)? else {
        return Ok(Hearing::default());
    };
    let seen = (change.source.clone(), change.revision);
    LAST.put(ctx, &agent.number, &seen);
    let told = Told::Attributed(&change);
    if why == Heard::Reaction {
        let woke = waited(ctx, &agent, &told, &actor, why, None, None)?;
        return Ok(Hearing {
            woke,
            ..Hearing::default()
        });
    }
    take(ctx, &agent, &told, &actor, why, &[])
}

pub(crate) struct Taker {
    pub(crate) account: AccountNumber,
    pub(crate) heard_first_at: Vec<String>,
}

// a post conversations told harness of: each agent it passes the turn to takes it, and each other
// agent's message wait on its channel that it matches ends
pub(crate) fn posted(
    ctx: &ExecCtx,
    row: &conversations_contract::MsgRow,
    actor: &Principal,
    takers: &[Taker],
) -> Result<Vec<Hearing>, Error> {
    let told = Told::Posted(row);
    let mut heard = Vec::new();
    for taker in takers {
        let Some(agent) = running(ctx, taker.account)? else {
            continue;
        };
        let why = crate::hearing::taken(row, taker.account);
        let first_at = &taker.heard_first_at;
        heard.push(take(ctx, &agent, &told, actor, why, first_at)?);
    }
    let mut asked: Vec<AccountNumber> = takers.iter().map(|taker| taker.account).collect();
    for (waiter, _) in crate::waits::waiting_in(ctx, &crate::rooms::room(row))? {
        let by_itself = *actor == Principal::Account(waiter);
        if by_itself || asked.contains(&waiter) {
            continue;
        }
        asked.push(waiter);
        let Some(agent) = running(ctx, waiter)? else {
            continue;
        };
        let (why, its_place) = overheard(ctx, &agent, row)?;
        let woke = waited(ctx, &agent, &told, actor, why, its_place, None)?;
        heard.push(Hearing {
            woke,
            ..Hearing::default()
        });
    }
    Ok(heard)
}

// how a post that gave an agent no turn reaches its message waits, and the conversation bound at
// the post's place when it was said to the agent
fn overheard(
    ctx: &ExecCtx,
    agent: &Agent,
    row: &conversations_contract::MsgRow,
) -> Result<(Heard, Option<u64>), Error> {
    let why = match crate::hearing::taken(row, agent.number) {
        Heard::Turn | Heard::Thread => Heard::Waited,
        said_to_it => said_to_it,
    };
    let its_place = match why.said_to_the_agent() {
        true => {
            let places = places_of(&crate::rooms::room(row), row.thread)?;
            bound_for(ctx, agent, &places)?.map(|(row, _, _)| row.id)
        }
        false => None,
    };
    Ok((why, its_place))
}

pub(crate) enum LookedBack {
    Ended { woke: Option<u64> },
    ReadUpTo(u64),
    ReadAll,
}

// a page of the messages after `seen`, each judged as a post is: the first that a wait armed after
// it matches ends that wait
pub(crate) fn said_since(
    ctx: &ExecCtx,
    wait: &crate::WaitRow,
    seen: u64,
) -> Result<LookedBack, Error> {
    let crate::WaitFor::Message { channel, .. } = &wait.event else {
        return Ok(LookedBack::ReadAll);
    };
    let Some(agent) = running(ctx, wait.agent)? else {
        return Ok(LookedBack::ReadAll);
    };
    let from = seen.saturating_add(1);
    let asked = conversations_contract::Query::MessagesAroundAt {
        at: crate::rooms::address_of(channel)?,
        seq: from,
        viewer: vec![Principal::Account(agent.number)],
        page: store::PageRequest::default(),
    };
    let rows = match crate::reading::said_for(ctx, agent.number, &asked)? {
        conversations_contract::Reply::Messages(rows) => rows,
        other => {
            return Err(unexpected_reply(
                conversations_contract::PROGRAM,
                "MessagesAroundAt",
                &other,
            ));
        }
    };
    let later: Vec<_> = rows.into_iter().filter(|row| row.seq >= from).collect();
    for row in &later {
        let by_itself = row.author == Principal::Account(agent.number);
        if by_itself || row.deleted {
            continue;
        }
        let (why, its_place) = overheard(ctx, &agent, row)?;
        if takes(ctx, wait.id, &row.author, why, its_place)? {
            let told = Told::Posted(row);
            let woke = ended_by(
                ctx,
                &agent,
                &told,
                &row.author,
                why,
                (wait.id, channel),
                None,
            )?;
            return Ok(LookedBack::Ended { woke });
        }
    }
    Ok(match later.last() {
        Some(last) => LookedBack::ReadUpTo(last.seq),
        None => LookedBack::ReadAll,
    })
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

    fn channel(&self, ctx: &QueryCtx) -> Result<Option<String>, Error> {
        match self {
            Told::Attributed(change) => message_channel(ctx, change),
            Told::Posted(row) => Ok(Some(crate::rooms::room(row))),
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

    fn source(&self) -> (String, String, String, u64) {
        match self {
            Told::Attributed(change) => {
                let Source { program, object } = &change.source;
                let (kind, id) = (object.kind().to_owned(), object.id().to_owned());
                (program.clone(), kind, id, change.seq)
            }
            Told::Posted(row) => (
                conversations_contract::PROGRAM.to_owned(),
                conversations_contract::attributed::MESSAGE.to_owned(),
                row.message_id.clone(),
                row.seq,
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

pub(crate) fn start_given(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    resource: conversations_contract::Resource,
    by: &Principal,
    heard_at: String,
    text: String,
) -> Result<(), Error> {
    let post = conversations_contract::Address::of(resource.clone());
    let threads = takes_threads(ctx, &resource.program)?;
    let envelope = Envelope {
        author: by.clone(),
        name: bare_name(ctx, by),
        client: None,
        why: HeardWhy::Notice,
        place: spot(ctx, thread.agent, resource, Some(post)),
        seq: None,
        thread: None,
        threads,
        text,
        names: None,
    };
    let body = Body::Heard {
        items: vec![HeardInput {
            envelope,
            via: Via::Heard,
        }],
    };
    crate::turns::say_from_activity(ctx, thread, body, Vec::new(), Some(heard_at))?;
    THREADS.put(ctx, &thread.id, thread);
    resume::heard(ctx, thread.id)
}

fn take(
    ctx: &ExecCtx,
    agent: &Agent,
    told: &Told,
    actor: &Principal,
    why: Heard,
    heard_first_at: &[String],
) -> Result<Hearing, Error> {
    if !answers(ctx, agent, actor)? {
        let woke = waited(ctx, agent, told, actor, why, None, None)?;
        let (reported, undelivered) = match woke {
            Some(_) => (None, None),
            None => dropped(ctx, agent, actor, why, told)?,
        };
        return Ok(Hearing {
            told: None,
            woke,
            reported,
            undelivered,
        });
    }
    let row = told.row();
    let mut places = heard_first_at.to_vec();
    if let Some(row) = row {
        places.extend(places_of(&crate::rooms::room(row), row.thread)?);
    }
    let at_its_place = bound_for(ctx, agent, &places)?;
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
    let its_place = bound.as_ref().map(|(row, _, _)| row.id);
    let owes = match row {
        Some(row) => crate::owed::owed_for(ctx, row)?,
        None => false,
    };
    let owed = match owes {
        true => Some(crate::owed::next_id(ctx)?),
        false => None,
    };
    let woke = waited(ctx, agent, told, actor, why, its_place, owed)?;
    if woke.is_some() {
        crate::owed::deliver(ctx, agent.number)?;
        return Ok(Hearing {
            woke,
            ..Hearing::default()
        });
    }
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
        told: Some((thread.id, why)),
        woke,
        reported: None,
        undelivered: None,
    })
}

// what a change brought: the conversation it reached as an input, the one whose wait it ended,
// and the manager a dropped direct message is reported to
#[derive(Default)]
pub(crate) struct Hearing {
    told: Option<(u64, Heard)>,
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
    if let Some((row, _)) = reacted_on(ctx, change)? {
        return Ok(Some(row));
    }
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

fn message_channel(ctx: &QueryCtx, change: &Change) -> Result<Option<String>, Error> {
    Ok(posted_row(ctx, change)?.map(|row| crate::rooms::room(&row)))
}

// the first of the agent's message waits a chat message matches (its channel, its author if the
// wait names one, a mention or a direct message if it asks for one) ends with the message,
// whoever wrote it: the conversation it wakes; where a conversation is bound at the message's
// place, only that one's waits take it
fn waited(
    ctx: &ExecCtx,
    agent: &Agent,
    told: &Told,
    actor: &Principal,
    why: Heard,
    its_place: Option<u64>,
    owed: Option<u64>,
) -> Result<Option<u64>, Error> {
    let waits = crate::waits::message_waits(ctx, agent.number)?;
    if waits.is_empty() {
        return Ok(None);
    }
    let Some(channel) = told.channel(ctx)? else {
        return Ok(None);
    };
    for (waited_in, wait) in waits {
        let elsewhere = waited_in != channel;
        if elsewhere || !takes(ctx, wait, actor, why, its_place)? {
            continue;
        }
        return ended_by(ctx, agent, told, actor, why, (wait, &channel), owed);
    }
    Ok(None)
}

fn takes(
    ctx: &QueryCtx,
    wait: u64,
    actor: &Principal,
    why: Heard,
    its_place: Option<u64>,
) -> Result<bool, Error> {
    let Some(crate::WaitRow {
        event: crate::WaitFor::Message {
            from, mentions_me, ..
        },
        thread: waiting,
        ..
    }) = crate::waits::wait_row(ctx, wait)?
    else {
        return Ok(false);
    };
    let to_me = matches!(
        why,
        Heard::Mention | Heard::Direct | Heard::Notice | Heard::Reaction | Heard::Agents
    );
    let theirs = from.is_none_or(|from| Principal::Account(from) == *actor);
    let said_to_whom_it_asks = to_me || !mentions_me;
    let another_is_bound_there = its_place.is_some_and(|bound| bound != waiting);
    Ok(theirs && said_to_whom_it_asks && !another_is_bound_there)
}

fn ended_by(
    ctx: &ExecCtx,
    agent: &Agent,
    told: &Told,
    actor: &Principal,
    why: Heard,
    (wait, channel): (u64, &str),
    owed: Option<u64>,
) -> Result<Option<u64>, Error> {
    let Designation {
        envelope,
        pictures,
        heard_at,
        ..
    } = told.designation(ctx, agent.number, actor, why)?;
    let via = match owed {
        Some(owed) => Via::Owed {
            owed,
            wait: Some(wait),
            closed: None,
        },
        None => Via::Wait { wait },
    };
    let heard_by = crate::waits::end_seen(
        ctx,
        wait,
        envelope.clone(),
        via,
        pictures,
        channel,
        heard_at,
    )?;
    if let (Some(by), Some(owed), Some(row)) = (heard_by, owed, told.row()) {
        crate::owed::hold(ctx, owed, agent.number, row, &envelope, by)?;
    }
    Ok(heard_by)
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
        Heard::Thread | Heard::Waited | Heard::Reaction | Heard::Agents | Heard::Turn => {
            return Ok((None, None));
        }
    };
    let (program, kind, id, seq) = told.source();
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
            "agent {} (account {}) dropped a direct message from {from} in chat channel {}, message {}, as it doesn't answer them (identity: Hears):\n{}",
            agent.name,
            agent.number,
            crate::rooms::room(&row),
            row.seq,
            heard_text(&row.blocks)
        );
        resume::dropped(ctx, agent.manager, agent.number, seq, line);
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

fn not_delivered(
    agent: &Agent,
    author: AccountNumber,
    row: &conversations_contract::MsgRow,
    message_id: &str,
) -> Result<conversations_contract::Op, Error> {
    let notice = conversations_contract::Notice {
        kind: "delivery".into(),
        group: format!("undelivered {} {message_id}", agent.number),
        subject: format!("message {} to {}", row.seq, agent.name),
        link: ducklink::path(
            chat_contract::PROGRAM,
            &[&crate::rooms::room(row), &row.seq.to_string()],
        ),
        status: conversations_contract::message::Status::Failed,
        detail: format!(
            "{} (account {}) doesn't take messages from you (identity: Hears), so it never read this one",
            agent.name, agent.number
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
