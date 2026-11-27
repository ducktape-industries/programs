//! The agents harness runs: an agent's setup (identity, its configuration file, its model), and
//! what it hears from whom it answers, routed to the conversation bound to its chat thread or
//! channel, else the canonical one.
use ::program::{
    BlobId, Ctx, Error, ExecCtx, Principal, QueryCtx, code, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use attribution::{Actor, Change, Kind as Changed, Reason, Source};
use identity_contract::{AccountNumber, Category, Kind, Profile, Standing};

use crate::config::Pin;
use crate::conversations::{binding, conversation, current, route};
use crate::hearing::{Heard, Wake};
use crate::listening::chosen;
use crate::pictures::{self, Picture};
use crate::resume;
use crate::state::{LAST, PLACES, THREADS};
use crate::turns::{converse, say};
use crate::{AgentSetup, Body, Config, Configured, Op, Place, ThreadRow};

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
    let Kind::Program {
        manager,
        category: Category::Agent,
        standing,
        script: Some(script),
    } = &profile.kind
    else {
        return None;
    };
    let calls_harness = script.calls == me;
    let agent = Agent {
        number: profile.number,
        name: profile.name.clone(),
        manager: *manager,
        path: script.config.clone(),
    };
    calls_harness.then_some((agent, *standing))
}

fn runs_here(profile: &Profile, me: &str) -> Option<Agent> {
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
        let asked = files::Query::Read {
            path: path.to_owned(),
            at,
            offset: bytes.len() as u64,
            len: u64::MAX,
        };
        let contents = match ctx.query(files::PROGRAM, &asked)? {
            files::Reply::Contents(contents) => contents,
            other => return Err(unexpected_reply(files::PROGRAM, "Read", &other)),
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
        .filter_map(|path| match crate::prompts::left_out(ctx, path) {
            Ok(Some(reason)) => Some(format!("- {path} left out: {reason}")),
            Err(error) => Some(format!(
                "- {path} left out: {}",
                crate::calls::refusal(&error)
            )),
            Ok(None) => opening_file(ctx, at, path),
        })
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
    configured_file(ctx, path).map(|(configured, pin, _, _)| (configured, pin))
}

pub(crate) fn configured_file(
    ctx: &QueryCtx,
    path: &str,
) -> Result<
    (
        Configured,
        Pin,
        Option<String>,
        crate::config::ToolContinuation,
    ),
    Error,
> {
    if let Some(reason) = crate::prompts::left_out(ctx, path)? {
        return Ok((
            Configured::Unreadable { reason },
            Pin::default(),
            None,
            crate::config::ToolContinuation::default(),
        ));
    }
    let (snapshot, bytes) = match read(ctx, path, None) {
        Ok(read) => read,
        Err(error) => {
            let reason = format!("{}: {}", error.code, error.message);
            return Ok((
                Configured::Unreadable { reason },
                Pin::default(),
                None,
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
                None,
                crate::config::ToolContinuation::default(),
            ));
        }
    };
    let crate::config::PromptConfig {
        config,
        pin,
        compaction_instruction,
        tool_continuation,
        also_posts_in: _,
    } = parsed;
    let configured = match &pin.provider {
        Some(provider) => routed(ctx, snapshot, config, provider.clone())?,
        None => Configured::Unprovided { snapshot, config },
    };
    Ok((configured, pin, compaction_instruction, tool_continuation))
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

fn prompt(ctx: &QueryCtx, path: &str) -> Option<crate::config::PromptConfig> {
    let (_, bytes) = read(ctx, path, None).ok()?;
    crate::config::PromptConfig::parse(&bytes).ok()
}

pub(crate) fn routed(
    ctx: &QueryCtx,
    snapshot: BlobId,
    config: Config,
    provider: String,
) -> Result<Configured, Error> {
    let Some(route) = crate::state::PROVIDER_ROUTES.get(ctx, &provider)? else {
        return Ok(Configured::NoRoute {
            snapshot,
            config,
            provider,
        });
    };
    let window = crate::providers::window(ctx, &provider, &config.model)?;
    Ok(Configured::Routed {
        snapshot,
        config,
        provider,
        route: route.services,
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
    let configured = configured(ctx, &agent.path)?;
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

// `setup` with the system prompt left out, the rest as it is
pub(crate) fn card(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<AgentSetup>, Error> {
    let mut setup = setup(ctx, number)?;
    if let Some(setup) = &mut setup
        && let Configured::Routed { config, .. }
        | Configured::Unprovided { config, .. }
        | Configured::NoRoute { config, .. } = &mut setup.configured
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
fn answers(ctx: &QueryCtx, agent: &Agent, actor: &Principal) -> Result<bool, Error> {
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let from = match actor {
        Principal::Account(from) => *from,
        Principal::Root => return Ok(false),
    };
    let asked = identity::Query::Hears {
        account: agent.number,
        from,
    };
    match ctx.query::<identity::Query, identity::Reply>(&role, &asked)? {
        identity::Reply::Hears(hears) => Ok(hears),
        other => Err(unexpected_reply(&role, "Hears", &other)),
    }
}

pub(crate) fn thread(ctx: &QueryCtx, id: u64) -> Result<ThreadRow, Error> {
    THREADS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no thread {id}")))
}

// a closed conversation's turn ends at once when its model call was cut off, else once the call's
// answer comes back
pub(crate) async fn close(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let mut thread = thread(ctx, id)?;
    if thread.closed {
        return Err(wrong_state(format!("conversation {id} is closed already")));
    }
    if !crate::gate::sent_by_agent(ctx, thread.agent) {
        crate::gate::stewarded(ctx, thread.agent)?;
    }
    let told = crate::conversations::work_closed(ctx, &thread)?;
    crate::conversations::vacate(ctx, &thread)?;
    thread.closed = true;
    crate::sessions::closed(ctx, &thread);
    crate::extensions::settled(ctx, thread.id)?;
    crate::routes::released(ctx, thread.id);
    crate::unanswered::closing(ctx, id)?;
    crate::external::closing(ctx, &mut thread)?;
    if thread.asking == crate::Asking::Idle {
        crate::turns::let_go(ctx, &mut thread)?;
    }
    THREADS.put(ctx, &id, &thread);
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
        crate::gate::stewarded(ctx, old.agent)?;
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
    crate::sessions::closed(ctx, &old);
    crate::extensions::settled(ctx, old.id)?;
    crate::routes::released(ctx, old.id);
    if old.asking == crate::Asking::Idle {
        crate::turns::let_go(ctx, &mut old)?;
    }
    THREADS.put(ctx, &id, &old);
    let text = format!(
        "This conversation renews conversation {id}, closed at block {}: its waits and \
         unanswered messages are here now.",
        ctx.env().height
    );
    let author = Principal::Root;
    say(ctx, &mut heir, Body::Post { author, text })?;
    THREADS.put(ctx, &heir.id, &heir);
    for thread in [id, heir.id] {
        let next = Op::Resume { thread };
        ctx.emit(&ctx.env().program, &next, ::program::Reply::None);
    }
    ctx.set_return_data(abi::encode(&heir.id));
    Ok(())
}

fn conversation_words(title: &str, bound: Option<&Place>, also: &[Place]) -> String {
    let others: Vec<&Place> = also.iter().filter(|place| Some(*place) != bound).collect();
    let Some(place) = bound else {
        return format!(
            "- Conversation: {title}. It is your canonical conversation: every message to you \
             arrives here, from every person and every place (channels, direct messages, \
             threads), except from a place one of your other conversations is bound to. Each \
             names who wrote it and where. Answer each where it came from: chat_post to its \
             channel, with reply_to for its thread."
        );
    };
    let answer = match place {
        Place::Channel { channel } => {
            format!("chat_post to channel {channel}, with reply_to for a message's thread")
        }
        Place::Thread { channel, root } => {
            format!("chat_post to channel {channel}, with reply_to {root}")
        }
        Place::Resource { resource, root } => post_text_at(resource, *root),
    };
    let several = !others.is_empty();
    if several {
        let mut every = vec![place];
        every.extend(others);
        return format!(
            "- Conversation: {title}. It is one of several conversations you hold at once, bound \
             to {places}: only messages from these places arrive here, and messages from \
             anywhere else go to your other conversations. Each names who wrote it and where. \
             Answer each where it came from: chat_post to its channel, with reply_to for a \
             message's thread.",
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

fn post_text_at(resource: &conversations::Resource, root: Option<u64>) -> String {
    let at = format!(
        "{{\"resource\": {{\"program\": \"{}\", \"kind\": \"{}\", \"id\": \"{}\"}}",
        resource.program, resource.kind, resource.id
    );
    match root {
        Some(root) => format!(
            "network_call conversations post_text, at {at}, \"anchor\": [{{\"kind\": \"message\", \"id\": \"{root}\"}}]}}"
        ),
        None => format!(
            "network_call conversations post_text, at {at}, \"anchor\": []}}, or anchor [{{\"kind\": \"message\", \"id\": \"<root seq>\"}}] for a message's thread"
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

pub(crate) fn manual(agent: &Agent, title: &str, bound: Option<&Place>, also: &[Place]) -> String {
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
         write; this conversation is told when it closes.\n\
         - Writes: everything written here is written as account {number}, sent by harness, \
         and the network allows only what it allows that account or harness.\n\
         - Tools: each tool call runs in a later block, and its result arrives before the next \
         model call.\n\
         - Chat: chat_post posts to a channel; reply_to puts the post in a thread. \
         A message citation links to duck://<network-label>-<salt>/chat/<channel-id>/<seq> \
         (or uses that URL as a Markdown link target). Use the network id from your instructions \
         and the channel id and seq already known; constructing a link needs no lookup. \
         Code is cited as \
         duck://<network-label>-<salt>/forge/<repo>/blob/<commit>/<path>/L<first>-L<last> with \
         the full commit id from a forge read.\n\
         - Hearing: what reaches you from each chat room is what you chose there, in chat as \
         yourself: Listen (every top-level message), SetNotices with no notices (mentions, the \
         default), Mentions (mentions only) or Off (nothing). A message wakes one agent at \
         most: the first agent it tags. Untagged, a person's message wakes you where you listen \
         (top level) and in a thread you started, replied in or were mentioned in when it answers \
         you (it follows a message that tagged you or that you wrote, passing over a call, a \
         message of only tags); an agent's untagged \
         message wakes no one, so tag whoever should answer next. A message that tags you after \
         another agent waits until that agent tags you, then comes with the handoff. Direct \
         messages always reach you, and a message wait still ends with its message; a reaction \
         only ends a message wait (from its reactor, or mentions_me).\n\
         - Rules: a chat room's rules (its rules meta) reach you ahead of the first message you \
         hear from it, and again when they change; follow them there.\n\
         - Forge: forge_commit commits files to a git repository and pushes them as account \
         {number}, creating the repository if it does not exist.\n\
         - Programs: network_schema lists the programs that run, a program's ops and queries, \
         and one of them with an example to edit; network_query asks a program a query and \
         network_call sends it an op as account {number}.\n\
         - Images: an image a message carries comes with it, and image_view shows you an \
         image file of files (copy one into files first).",
        name = agent.name,
        number = agent.number,
        manager = agent.manager,
        conversation = conversation_words(title, bound, also),
    )
}

struct Designation {
    place: String,
    places: Vec<String>,
    text: String,
    pictures: Vec<Picture>,
    // the chat room a message came from
    room: Option<String>,
}

pub(crate) fn account_words(ctx: &QueryCtx, number: AccountNumber) -> String {
    match conversations::foreign_handle(ctx, number) {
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
        Principal::Account(number) if conversations::is_foreign(*number) => {
            account_words(ctx, *number)
        }
        Principal::Account(number) => match profile(ctx, *number) {
            Ok(Some(profile)) => format!("{} (account {number})", profile.name),
            _ => format!("account {number}"),
        },
        Principal::Root => "the network".to_owned(),
    }
}

fn from_whom(ctx: &QueryCtx, actor: &Principal) -> String {
    match actor {
        Principal::Account(number) => account_words(ctx, *number),
        Principal::Root => name_of(ctx, actor),
    }
}

pub(crate) fn heard_as(program: &str, reason: &Reason) -> Option<Heard> {
    let from_chat = program == conversations::PROGRAM;
    let from_pages = program == pages::PROGRAM;
    match reason {
        Reason::Mention => Some(Heard::Mention),
        Reason::Defined(name) if from_pages => match name.as_str() {
            pages::attributed::ANSWER => Some(Heard::Thread),
            pages::attributed::FOLLOW => None,
            _ => None,
        },
        Reason::Defined(_) if !from_chat => None,
        Reason::Defined(name) => match name.as_str() {
            conversations::attributed::DIRECT => Some(Heard::Direct),
            conversations::attributed::THREAD => Some(Heard::Thread),
            conversations::attributed::LISTEN => Some(Heard::Listen),
            conversations::attributed::AGENTS => Some(Heard::Agents),
            conversations::attributed::WATCH => Some(Heard::Watch),
            conversations::attributed::NOTICE => Some(Heard::Notice),
            conversations::attributed::REACTION => Some(Heard::Reaction),
            _ => None,
        },
        Reason::Authorship
        | Reason::Ownership
        | Reason::Assignment
        | Reason::Credit
        | Reason::Result
        | Reason::Report => None,
    }
}

pub(crate) fn places_of(room: &str, thread: Option<u64>) -> Vec<String> {
    let whole = Place::at(room, None);
    let Some(root) = thread else {
        return vec![whole.key()];
    };
    vec![Place::at(room, Some(root)).key(), whole.key()]
}

fn designation(
    ctx: &QueryCtx,
    change: &Change,
    actor: &Principal,
    heard: Heard,
) -> Result<Designation, Error> {
    if let Some((row, emoji)) = reacted_on(ctx, change)? {
        return Ok(reacted(ctx, row, actor, &emoji));
    }
    let from_chat = change.source.program == conversations::PROGRAM
        && change.source.object.kind == conversations::attributed::MESSAGE;
    let message = match from_chat {
        true => {
            let asked = conversations::Query::MessageById {
                message_id: change.source.object.id.clone(),
            };
            match crate::reading::said_for(ctx, change.recipient, &asked)? {
                conversations::Reply::Message(row) => row,
                other => {
                    return Err(unexpected_reply(
                        conversations::PROGRAM,
                        "MessageById",
                        &other,
                    ));
                }
            }
        }
        false => None,
    };
    let Some(row) = message else {
        let who = name_of(ctx, actor);
        let Source { program, object } = &change.source;
        let place = format!("{program}/{}/{}", object.kind, object.id);
        let text = match placed_of(change) {
            Some(placed) => {
                let verb = match heard {
                    Heard::Thread => "answered you",
                    _ => "mentioned you",
                };
                format!(
                    "{who} {verb} in {program}'s {} {} (place {}).",
                    object.kind, object.id, placed.key
                )
            }
            None => format!(
                "{who} related you to {program}'s {} {} ({:?}).",
                object.kind, object.id, change.reason
            ),
        };
        return Ok(Designation {
            place,
            places: Vec::new(),
            text,
            pictures: Vec::new(),
            room: None,
        });
    };
    said_in(ctx, row, change.recipient, actor, heard)
}

fn tagged_agent_is_told(
    ctx: &QueryCtx,
    account: AccountNumber,
    row: &conversations::MsgRow,
    actor: &Principal,
) -> Result<bool, Error> {
    let Some(agent) = running(ctx, account)? else {
        return Ok(false);
    };
    let direct = chat::is_direct(&crate::rooms::room(&row));
    let turned_off = matches!(
        chosen(ctx, account, &crate::rooms::room(&row))?,
        (false, Some(conversations::Notices::Off))
    );
    let silenced = turned_off && !direct;
    if silenced {
        return Ok(false);
    }
    answers(ctx, &agent, actor)
}

fn with_also_tagged(
    ctx: &QueryCtx,
    text: String,
    also_tagged: &[AccountNumber],
    held_for_them: bool,
) -> String {
    if also_tagged.is_empty() {
        return text;
    }
    let names: Vec<String> = also_tagged
        .iter()
        .map(|account| name_of(ctx, &Principal::Account(*account)))
        .collect();
    format!("{text}\n{}", also_tagged_note(&names, held_for_them))
}

pub(crate) fn also_tagged_note(names: &[String], held_for_them: bool) -> String {
    let next = match held_for_them {
        true => "Tag whoever should take it next: they get this message with your tag.",
        false => "Mention whoever should take it next in your reply: your reply wakes them.",
    };
    format!(
        "(Also tagged in this message, not woken: {}. {next})",
        names.join(", ")
    )
}

fn reacted_on(
    ctx: &QueryCtx,
    change: &Change,
) -> Result<Option<(conversations::MsgRow, String)>, Error> {
    let reaction = change.source.program == conversations::PROGRAM
        && change.source.object.kind == conversations::attributed::REACTION;
    if !reaction {
        return Ok(None);
    }
    let Ok(conversations::attributed::Reacted { message_id, emoji }) = abi::decode(&change.detail)
    else {
        return Ok(None);
    };
    let asked = conversations::Query::MessageById { message_id };
    match crate::reading::said_for(ctx, change.recipient, &asked)? {
        conversations::Reply::Message(row) => Ok(row.map(|row| (row, emoji))),
        other => Err(unexpected_reply(
            conversations::PROGRAM,
            "MessageById",
            &other,
        )),
    }
}

fn reacted(
    ctx: &QueryCtx,
    row: conversations::MsgRow,
    actor: &Principal,
    emoji: &str,
) -> Designation {
    let who = name_of(ctx, actor);
    let in_thread = match row.thread {
        Some(root) => format!(", in the thread of message {root} (reply_to {root})"),
        None => String::new(),
    };
    let quoted = row.text.lines().next().unwrap_or_default();
    let text = format!(
        "{who} reacted {emoji} to your message {seq} in {place}{in_thread}:\n{quoted}",
        seq = row.seq,
        place = said_where(ctx, &row),
    );
    let places = places_of(&crate::rooms::room(&row), row.thread);
    Designation {
        place: Place::at(&crate::rooms::room(&row), None).key(),
        places,
        text,
        pictures: Vec::new(),
        room: Some(crate::rooms::room(&row)),
    }
}

fn said_where(ctx: &QueryCtx, row: &conversations::MsgRow) -> String {
    let resource = crate::rooms::resource(row);
    if let Some(channel) = chat::room_of(&resource.key()) {
        return format!("chat channel {channel}");
    }
    let named = format!("{}'s {} {}", resource.program, resource.kind, resource.id);
    let asked = conversations::Query::Label {
        resource: resource.clone(),
    };
    let label = match ctx.query(conversations::PROGRAM, &asked) {
        Ok(conversations::Reply::Label(label)) => label,
        _ => None,
    };
    let Some(label) = label else {
        return format!("the conversation of {named}");
    };
    let tail: Vec<&str> = label.path.iter().map(String::as_str).collect();
    match ducklink::path(&resource.program, &tail) {
        Some(link) => format!("the conversation of {} ({named}, link {link})", label.title),
        None => format!("the conversation of {} ({named})", label.title),
    }
}

fn said_in(
    ctx: &QueryCtx,
    row: conversations::MsgRow,
    reader: AccountNumber,
    actor: &Principal,
    heard: Heard,
) -> Result<Designation, Error> {
    let who = name_of(ctx, actor);
    let asked = conversations::Query::Clients {
        resource: crate::rooms::resource(&row),
        seqs: vec![row.seq],
    };
    let client = match crate::reading::said_for(ctx, reader, &asked) {
        Ok(conversations::Reply::Clients(clients)) => {
            clients.into_iter().find_map(|(_, client)| client)
        }
        Ok(other) => return Err(unexpected_reply(conversations::PROGRAM, "Clients", &other)),
        Err(_) => None,
    };
    let from = client
        .map(|client| format!(" from {client}"))
        .unwrap_or_default();
    let verb = match heard {
        Heard::Mention => "mentioned you",
        Heard::Direct => "wrote to you directly",
        Heard::Thread => "continued a thread with you",
        Heard::Notice => "sent you a notice",
        Heard::Listen | Heard::Watch | Heard::Waited => "wrote",
        Heard::Reaction => "reacted to your message",
        Heard::Agents => "called the room's agents",
    };
    let listened = match heard {
        Heard::Listen => ", which you listen to",
        Heard::Mention
        | Heard::Direct
        | Heard::Thread
        | Heard::Watch
        | Heard::Waited
        | Heard::Notice
        | Heard::Reaction
        | Heard::Agents => "",
    };
    let in_thread = match row.thread {
        Some(root) => format!(", in the thread of message {root} (reply_to {root})"),
        None => format!(" (reply_to {} to answer in its thread)", row.seq),
    };
    let text = format!(
        "{who}{from} {verb} in {place}{listened}, message {seq}{in_thread}:\n{body}",
        place = said_where(ctx, &row),
        seq = row.seq,
        body = row.text,
    );
    let places = places_of(&crate::rooms::room(&row), row.thread);
    Ok(Designation {
        place: Place::at(&crate::rooms::room(&row), None).key(),
        places,
        text,
        pictures: pictures::of_message(&row.blocks),
        room: Some(crate::rooms::room(&row)),
    })
}

pub(crate) async fn attributed(ctx: Ctx, change: Change) -> Result<(), Error> {
    let Hearing {
        told,
        woke,
        reported,
        undelivered,
    } = heard(&ctx, change)?;
    if let Some(undelivered) = undelivered {
        tell_author(&ctx, undelivered).await?;
    }
    if let Some(manager) = reported {
        resume::book_report(&ctx, manager).await;
    }
    // a wait the message ends wakes its conversation at once, as a direct input does
    if let Some(thread) = woke {
        converse(&ctx, thread).await;
    }
    let Some((thread, _)) = told else {
        return Ok(());
    };
    converse(&ctx, thread).await;
    Ok(())
}

pub(crate) fn hear_again(ctx: &ExecCtx, changes: Vec<Change>) {
    for change in changes {
        let resent = Op::Attributed(Box::new(change));
        ctx.emit(&ctx.env().program, &resent, ::program::Reply::None);
    }
}

pub(crate) fn posts_in(writes: &[crate::tools::Write]) -> Vec<String> {
    let said = writes
        .iter()
        .filter(|write| write.target == conversations::PROGRAM);
    said.filter_map(
        |write| match abi::decode::<conversations::Op>(&write.payload) {
            Ok(
                conversations::Op::Post { message_id, .. }
                | conversations::Op::PostText { message_id, .. },
            ) => Some(message_id),
            _ => None,
        },
    )
    .collect()
}

pub(crate) fn own_posts(
    ctx: &ExecCtx,
    agent: AccountNumber,
    writer: u64,
    call: &str,
    posts: &[String],
) {
    for message_id in posts {
        let asked = conversations::Query::MessageById {
            message_id: message_id.clone(),
        };
        let Ok(conversations::Reply::Message(Some(row))) =
            crate::reading::said_for(ctx, agent, &asked)
        else {
            continue;
        };
        crate::state::POST_ORIGINS.put(ctx, message_id, &(writer, call.to_owned()));
        crate::public_activity::posted(ctx, writer, &row);
        let _ = crate::hearing::said_to_by(ctx, &row, Some(agent));
        let _ = crate::unanswered::answered(ctx, agent, &crate::rooms::room(&row), row.thread);
    }
}

fn heard(ctx: &ExecCtx, change: Change) -> Result<Hearing, Error> {
    let from_attribution = ctx.env().sent_by(attribution::PROGRAM).is_ok();
    let held_back_by_harness = ctx.env().sent_by(&ctx.env().program).is_ok();
    if !(from_attribution || held_back_by_harness) {
        return Err(unauthorized(
            "only attribution delivers a change, and harness one it held back",
        ));
    }
    if crate::woken::from_wake(&change) {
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
    let Some(why) = heard_as(&change.source.program, &change.reason) else {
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
    let posted = posted(ctx, &change)?;
    let placed = placed_of(&change);
    let hearing = match (&posted, &placed) {
        (None, Some(placed)) => {
            let takes_tag = |mentioned| placed_agent_is_told(ctx, mentioned, &actor);
            Some(crate::hearing::hear_placed(
                ctx,
                &actor,
                placed,
                why,
                agent.number,
                takes_tag,
            )?)
        }
        (Some(row), _) => {
            let takes_tag = |tagged| tagged_agent_is_told(ctx, tagged, row, &actor);
            let chose_to_hear = chooses(ctx, &agent, &change, why)?.is_some();
            let will_be_told = chose_to_hear && answers(ctx, &agent, &actor)?;
            let hearer = crate::hearing::Hearer {
                agent: agent.number,
                will_be_told,
            };
            Some(crate::hearing::hear(ctx, row, why, hearer, takes_tag)?)
        }
        (None, None) => None,
    };
    let woke = waited(ctx, &agent, &change, &actor, why)?;
    let seen = (change.source.clone(), change.revision);
    // what the agent chose not to hear is never delivered: nothing of it is written, so another
    // relation of the same message may still bring it
    let Some(why) = chooses(ctx, &agent, &change, why)? else {
        if woke.is_some() {
            LAST.put(ctx, &agent.number, &seen);
        }
        return Ok(Hearing {
            woke,
            ..Hearing::default()
        });
    };
    if !answers(ctx, &agent, &actor)? {
        let (reported, undelivered) = match woke {
            Some(_) => {
                LAST.put(ctx, &agent.number, &seen);
                (None, None)
            }
            None => dropped(ctx, &agent, &actor, why, &change)?,
        };
        return Ok(Hearing {
            told: None,
            woke,
            reported,
            undelivered,
        });
    }
    LAST.put(ctx, &agent.number, &seen);
    let Designation {
        place,
        places,
        text,
        pictures,
        room,
    } = designation(ctx, &change, &actor, why)?;
    let queued = posted.as_ref().filter(|_| why.addressed());
    if let Some(waiter) = woke {
        if let Some(row) = queued {
            crate::unanswered::kept(ctx, agent.number, change.seq, row, &text, waiter);
        }
        crate::unanswered::deliver(ctx, agent.number)?;
        return Ok(Hearing {
            woke,
            ..Hearing::default()
        });
    }
    match hearing.as_ref().map_or(Wake::Now, |hearing| hearing.wake) {
        Wake::Now => {}
        Wake::Held => {
            if let Some(row) = &posted {
                crate::hearing::hold(ctx, agent.number, row, text)?;
            }
            return Ok(Hearing::default());
        }
        Wake::Not => return Ok(Hearing::default()),
    }
    let review = match &posted {
        Some(row) => crate::conversations::review_requested(ctx, &agent, row)?,
        None => None,
    };
    let (mut thread, reached) = match review {
        Some(found) => found,
        None => route(ctx, &agent, &places, place)?,
    };
    PLACES.put(ctx, &(agent.number, reached), &thread.id);
    if let Some(row) = queued {
        crate::unanswered::kept(ctx, agent.number, change.seq, row, &text, thread.id);
    }
    if let Some(room) = &room {
        crate::room_rules::tell(ctx, &mut thread, room)?;
    }
    if let Some(row) = &posted {
        for tag in crate::hearing::take_held(ctx, agent.number, row)? {
            let held = Body::Post {
                author: tag.author,
                text: tag.text,
            };
            say(ctx, &mut thread, held)?;
        }
    }
    let also_tagged = hearing
        .map(|hearing| hearing.also_tagged)
        .unwrap_or_default();
    let text = with_also_tagged(ctx, text, &also_tagged, posted.is_some());
    let body = Body::Post {
        author: actor,
        text,
    };
    crate::turns::say_from_activity(ctx, &mut thread, body, pictures, places.first().cloned())?;
    THREADS.put(ctx, &thread.id, &thread);
    resume::heard(ctx, thread.id)?;
    crate::unanswered::deliver(ctx, agent.number)?;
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
struct Hearing {
    told: Option<(u64, Heard)>,
    woke: Option<u64>,
    reported: Option<AccountNumber>,
    undelivered: Option<Undelivered>,
}

struct Undelivered {
    agent: AccountNumber,
    conversation: u64,
    message_id: String,
    notify: conversations::Op,
}

fn placed_of(change: &Change) -> Option<attribution::Placed> {
    let from_chat = change.source.program == conversations::PROGRAM;
    if from_chat {
        return None;
    }
    abi::decode(&change.detail).ok()
}

fn placed_agent_is_told(
    ctx: &QueryCtx,
    account: AccountNumber,
    actor: &Principal,
) -> Result<bool, Error> {
    let Some(agent) = running(ctx, account)? else {
        return Ok(false);
    };
    answers(ctx, &agent, actor)
}

fn posted(ctx: &QueryCtx, change: &Change) -> Result<Option<conversations::MsgRow>, Error> {
    if let Some((row, _)) = reacted_on(ctx, change)? {
        return Ok(Some(row));
    }
    let from_chat = change.source.program == conversations::PROGRAM
        && change.source.object.kind == conversations::attributed::MESSAGE;
    if !from_chat {
        return Ok(None);
    }
    let asked = conversations::Query::MessageById {
        message_id: change.source.object.id.clone(),
    };
    match crate::reading::said_for(ctx, change.recipient, &asked)? {
        conversations::Reply::Message(row) => Ok(row),
        other => Err(unexpected_reply(
            conversations::PROGRAM,
            "MessageById",
            &other,
        )),
    }
}

fn message_channel(ctx: &QueryCtx, change: &Change) -> Result<Option<String>, Error> {
    Ok(posted(ctx, change)?.map(|row| crate::rooms::room(&row)))
}

// whether a chat message reaches the agent, by what it chose for the message's room in chat:
// where it listens, every top-level message and a reply in a thread it takes part in; else a
// mention or a reply in its thread by default, a mention alone when cut to mentions, nothing when
// off. A direct message always reaches it, and what chat
// relates to it only for a wait (`watch`) never does
fn chooses(
    ctx: &QueryCtx,
    agent: &Agent,
    change: &Change,
    why: Heard,
) -> Result<Option<Heard>, Error> {
    if matches!(why, Heard::Watch | Heard::Waited) {
        return Ok(None);
    }
    let Some(row) = posted(ctx, change)? else {
        return Ok(Some(why));
    };
    if chat::is_direct(&crate::rooms::room(&row)) {
        return Ok(Some(why));
    }
    Ok(
        match chosen(ctx, agent.number, &crate::rooms::room(&row))? {
            (true, _) => match why {
                Heard::Listen if row.thread.is_some() => None,
                other => Some(other),
            },
            (false, None) => matches!(
                why,
                Heard::Mention
                    | Heard::Direct
                    | Heard::Thread
                    | Heard::Notice
                    | Heard::Reaction
                    | Heard::Agents
            )
            .then_some(why),
            (false, Some(conversations::Notices::Mentions)) => matches!(
                why,
                Heard::Mention | Heard::Direct | Heard::Notice | Heard::Reaction | Heard::Agents
            )
            .then_some(why),
            (false, Some(conversations::Notices::Off)) => None,
        },
    )
}

// the first of the agent's message waits a chat message matches (its channel, its author if the
// wait names one, a mention or a direct message if it asks for one) ends with the message,
// whoever wrote it: the conversation it wakes
fn waited(
    ctx: &ExecCtx,
    agent: &Agent,
    change: &Change,
    actor: &Principal,
    why: Heard,
) -> Result<Option<u64>, Error> {
    let waits = crate::waits::message_waits(ctx, agent.number)?;
    if waits.is_empty() {
        return Ok(None);
    }
    let Some(channel) = message_channel(ctx, change)? else {
        return Ok(None);
    };
    let to_me = matches!(
        why,
        Heard::Mention | Heard::Direct | Heard::Notice | Heard::Reaction | Heard::Agents
    );
    for (waited_in, wait) in waits {
        let Some(crate::WaitRow {
            event: crate::WaitFor::Message {
                from, mentions_me, ..
            },
            ..
        }) = crate::waits::wait_row(ctx, wait)?
        else {
            continue;
        };
        let theirs = from.is_none_or(|from| Principal::Account(from) == *actor);
        if waited_in != channel || !theirs || (mentions_me && !to_me) {
            continue;
        }
        let quoted = match why {
            Heard::Listen | Heard::Watch => Heard::Waited,
            other => other,
        };
        let Designation {
            text,
            pictures,
            places,
            ..
        } = designation(ctx, change, actor, quoted)?;
        return crate::waits::end_seen(
            ctx,
            wait,
            text,
            pictures,
            &channel,
            places.first().cloned(),
        );
    }
    Ok(None)
}

// who an agent answers is identity's to say; what it did not answer still leaves a trace
fn dropped(
    ctx: &ExecCtx,
    agent: &Agent,
    actor: &Principal,
    heard: Heard,
    change: &Change,
) -> Result<(Option<AccountNumber>, Option<Undelivered>), Error> {
    let what = match heard {
        Heard::Mention => "a mention",
        Heard::Direct => "a direct message",
        Heard::Notice => "a notice",
        // a channel it listens to is talk around the agent, not to it: what it does not answer
        // there is left without a notice, or each such message would add one
        Heard::Thread
        | Heard::Listen
        | Heard::Watch
        | Heard::Waited
        | Heard::Reaction
        | Heard::Agents => {
            return Ok((None, None));
        }
    };
    let Source { program, object } = &change.source;
    let from = from_whom(ctx, actor);
    let mut text = format!(
        "dropped {what} from {from} ({program} {} {}): this agent doesn't answer it (identity: Answers)",
        object.kind, object.id
    );
    let addressed = match heard {
        Heard::Mention | Heard::Direct => posted(ctx, change)?,
        _ => None,
    };
    let notify = match (&addressed, actor) {
        (Some(row), Principal::Account(author)) => {
            Some(not_delivered(agent, *author, row, &object.id))
        }
        _ => None,
    };
    let direct = addressed.filter(|_| heard == Heard::Direct);
    let mut reported = None;
    if let Some(row) = direct {
        let line = format!(
            "agent {} (account {}) dropped a direct message from {from} in chat channel {}, message {}, as it doesn't answer them (identity: Answers):\n{}",
            agent.name,
            agent.number,
            crate::rooms::room(&row),
            row.seq,
            row.text
        );
        resume::dropped(ctx, agent.manager, agent.number, change.seq, line);
        let manager = agent.manager;
        reported = Some(manager);
        text.push_str(&format!(
            "; its text went to this agent's manager, account {manager}"
        ));
    }
    let Designation { place, .. } = designation(ctx, change, actor, heard)?;
    let mut row = conversation(ctx, agent, &place)?;
    say(ctx, &mut row, Body::Notice { text })?;
    THREADS.put(ctx, &row.id, &row);
    let undelivered = notify.map(|notify| Undelivered {
        agent: agent.number,
        conversation: row.id,
        message_id: object.id.clone(),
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
    let carried = ctx.carry_raw_as(agent, conversations::PROGRAM, abi::encode(&notify));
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
    row: &conversations::MsgRow,
    message_id: &str,
) -> conversations::Op {
    let notice = conversations::Notice {
        kind: "delivery".into(),
        group: format!("undelivered {} {message_id}", agent.number),
        subject: format!("message {} to {}", row.seq, agent.name),
        link: Some(format!("chat/{}/{}", crate::rooms::room(&row), row.seq)),
        status: conversations::message::Status::Failed,
        detail: format!(
            "{} (account {}) doesn't take messages from you (identity: Answers), so it never read this one",
            agent.name, agent.number
        ),
        concerns: vec![author],
    };
    conversations::Op::Notify {
        at: ::conversations::Address::in_thread(
            crate::rooms::resource(row),
            Some(crate::hearing::root(row)),
        ),
        message_id: format!("undelivered-{}-{message_id}", agent.number),
        notice,
        by: None,
        text: None,
    }
}
