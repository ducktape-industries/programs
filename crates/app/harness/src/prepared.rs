//! What a conversation's model calls open with (the request's system prompt and tools), kept beside how
//! each of its sources stood and made anew once one moved. It is made of `Sources` and the rows beside
//! them alone: what the making is to read goes in there first, or a change of it would reach no model.
use std::collections::BTreeSet;

use ::program::{AccountNumber, BlobId, Error, ExecCtx, HashKind, ProgramId, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_provider_trait::Reads;
use store::Map;

use crate::agents::{
    Agent, Answers, Managed, conversation_words, managed_by, manual, opening_files,
};
use crate::calls::refusal;
use crate::config::{Config, Pin, ServerTool};
use crate::copies::{self, Unread};
use crate::network_context::{self, ContextStands};
use crate::network_list::{self, Told};
use crate::tools::file;
use crate::tools::image::{View, shows_too};
use crate::tools::turn_end::within_a_whole_turn;
use crate::tools::{NAMES_ITS_TALK, Tool};
use crate::turns::held_on;
use crate::whole_turns::{self, Known};
use crate::wire::{self, Header};
use crate::{
    Frame, PART, Place, Thinking, ThreadRow, context_told_before, kept_system, kept_tools,
};

pub(crate) const PREPARED: Map<u64, Prepared> = Map::new("prepared-opening/");
/// What the provider's models read beside images, which `image_view` was offered with in those parts; no row
/// where it says nothing. It stands beside `Prepared` because a harness that is put back reads that row whole.
pub(crate) const PREPARED_READS: Map<u64, Reads> = Map::new("prepared-reads/");
pub(crate) const PREPARED_CONTEXT: Map<u64, ContextStands> = Map::new("prepared-context/");
/// The agents its agent manages, whom the manual names; no row where it manages nobody.
pub(crate) const PREPARED_MANAGED: Map<u64, Managed> = Map::new("prepared-managed/");

/// The parts, and what they were made of; the row stands while the lines under `header` hold just these.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Prepared {
    sources: Sources,
    asks: Asks,
    pub parts: Vec<BlobId>,
}

/// Each thing the words are made of as it stands: a file or a folder by the id of what it holds, the
/// programs by their code, the rest by value, and one that does not read by why.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Sources {
    agent: Agent,
    files: Vec<(String, Stood)>,
    folders: Result<Vec<String>, String>,
    programs: Result<Vec<(String, BlobId)>, String>,
    title: String,
    bound: Option<Place>,
    also: Vec<Place>,
    network: Result<String, String>,
    /// The program that keeps the rooms, as the words and the tools name it.
    rooms: ProgramId,
}

type Stood = Result<Option<BlobId>, String>;

/// What the header asks of the model beside its words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Asks {
    model: String,
    max_tokens: u32,
    thinking: Option<Thinking>,
    server_tools: Vec<ServerTool>,
}

impl Asks {
    pub(crate) fn of(config: &Config) -> Asks {
        Asks {
            model: config.model.clone(),
            max_tokens: config.max_tokens,
            thinking: config.thinking,
            server_tools: config.server_tools.clone(),
        }
    }
}

pub(crate) enum Opens {
    With(Opening),
    /// Files the words are made of that harness has no copy of as they are now.
    Reads(Vec<Unread>),
    /// Programs of the list every agent is told whose code was not read yet.
    Lists(Vec<(String, BlobId)>),
}

pub(crate) struct Opening {
    pub parts: Vec<BlobId>,
    tools_since: u64,
    made: Option<Box<Made>>,
}

struct Made {
    row: Prepared,
    reads: Option<Reads>,
    context: Option<ContextStands>,
    managed: Managed,
    system: kept_system::Planned,
    tools: kept_tools::Planned,
    read_whole: bool,
}

impl Opening {
    pub(crate) fn still_told(&self, frames: Vec<Frame>) -> Vec<Frame> {
        kept_tools::still_told(frames, self.tools_since)
    }
}

fn stood(ctx: &QueryCtx, path: &str) -> Result<Option<BlobId>, Error> {
    let entry = files_trait::stat(ctx, path, None)?;
    Ok(entry.and_then(|entry| match entry.node {
        files_trait::Node::File { file, .. } => Some(file),
        files_trait::Node::Dir { tree, .. } => Some(tree),
        files_trait::Node::Symlink { .. } => None,
    }))
}

fn untried(unread: Vec<Unread>, tried: &BTreeSet<Unread>) -> Vec<Unread> {
    let is_untried = |one: &Unread| !tried.contains(one);
    unread.into_iter().filter(is_untried).collect()
}

fn or_why<T>(read: Result<T, Error>) -> Result<T, String> {
    read.map_err(|error| refusal(&error))
}

impl Sources {
    fn now(
        ctx: &QueryCtx,
        thread: &ThreadRow,
        agent: &Agent,
        opens_with: &[String],
    ) -> Result<Sources, Error> {
        let folders = or_why(file::folders(ctx, agent.number));
        let programs = or_why(crate::schema::roster(ctx));
        let mut paths = vec![agent.path.clone()];
        paths.extend_from_slice(opens_with);
        paths.extend(file::looked_in(&folders));
        let files = paths.into_iter().map(|path| {
            let stood = or_why(stood(ctx, &path));
            (path, stood)
        });
        Ok(Sources {
            agent: agent.clone(),
            files: files.collect(),
            programs,
            title: thread.title.clone(),
            bound: crate::conversations::binding(ctx, thread)?,
            also: crate::conversations::also(ctx, thread.id)?,
            network: or_why(crate::agents::network(ctx)),
            rooms: crate::place_names::keeps_rooms(ctx)?,
            folders,
        })
    }

    fn roster(&self) -> &[(String, BlobId)] {
        self.programs.as_deref().unwrap_or_default()
    }
}

pub(crate) fn opening(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    agent: &Agent,
    pin: &Pin,
    (config, provider): (&Config, &str),
    whole: Option<Known>,
    tried: &BTreeSet<Unread>,
) -> Result<Opens, Error> {
    context_told_before::joins_the_prompt(ctx, thread.id)?;
    let unread = copies::unread(ctx, network_context::untold(ctx, agent)?)?;
    let has_the_context = unread.is_empty();
    let untried_context = untried(unread, tried);
    if !untried_context.is_empty() {
        return Ok(Opens::Reads(untried_context));
    }
    let context = network_context::stands(ctx, agent)?;
    let reads = crate::model_program::reads(ctx, provider, thread.agent);
    let managed = managed_by(ctx, agent.number)?;
    let sources = Sources::now(ctx, thread, agent, &pin.opens_with)?;
    let asks = Asks::of(config);
    if let Some(tools_since) = kept_tools::since(ctx, thread)? {
        let kept = PREPARED.get(ctx, &thread.id)?;
        let reads_the_same = PREPARED_READS.get(ctx, &thread.id)? == reads;
        let context_the_same = has_the_context && PREPARED_CONTEXT.get(ctx, &thread.id)? == context;
        let managed_the_same =
            PREPARED_MANAGED.get(ctx, &thread.id)?.unwrap_or_default() == managed;
        let beside_the_same = reads_the_same && context_the_same && managed_the_same;
        let stands =
            |kept: &Prepared| kept.sources == sources && kept.asks == asks && beside_the_same;
        if let Some(kept) = kept.filter(stands) {
            return Ok(Opens::With(Opening {
                parts: kept.parts,
                tools_since,
                made: None,
            }));
        }
    }
    let mut paths: Vec<String> = sources.files.iter().map(|(path, _)| path.clone()).collect();
    paths.extend(file::unlisted(ctx, &sources.folders, sources.roster()));
    let unread = copies::unread(ctx, paths)?;
    let read_whole = has_the_context && unread.is_empty();
    let untried = untried(unread, tried);
    if !untried.is_empty() {
        return Ok(Opens::Reads(untried));
    }
    let programs = match &pin.light {
        Some(_) => None,
        None => match network_list::told(ctx, sources.programs.as_deref())? {
            Told::Whole(list) => Some(list),
            Told::Unread(programs) => return Ok(Opens::Lists(programs)),
        },
    };
    let named = whole_turns::tools(pin, whole);
    let written = file::loaded(ctx, &sources.folders, sources.roster());
    let written = match &named {
        Some(named) => written.only(named),
        None => written,
    };
    let person = crate::talks::person(ctx, thread.id)?;
    let answers = match whole {
        Some(_) => Answers::InWholeTurns,
        None => Answers::ByReplies,
    };
    let mut system = system(
        ctx,
        (&sources, &managed),
        pin,
        person,
        answers,
        [
            programs,
            file::left_out(&written.problems),
            network_context::words(ctx, agent)?,
        ],
    );
    let named = named.as_deref();
    let offered_here = (sources.rooms.as_str(), written.tools.as_slice());
    let mut offers = match person {
        Some(_) => crate::talks::offers(ctx, (thread.id, agent.number), named, offered_here)?,
        None => {
            let mut offers = crate::tools::offers(&sources.rooms, &written.tools);
            offers.retain(|offer| crate::light::has(named, &offer.name));
            offers
        }
    };
    if whole.is_some() {
        for offer in &mut offers {
            within_a_whole_turn(offer, &sources.rooms);
        }
    }
    if let Some(reads) = &reads {
        let views = offers.iter_mut().filter(|offer| offer.name == View::NAME);
        views.for_each(|view| view.description.push_str(&shows_too(reads)));
    }
    let is_named_here = offers.iter().any(|offer| offer.name == NAMES_ITS_TALK);
    if let Some(own_words) = system.last_mut().filter(|_| is_named_here) {
        own_words.push_str(&crate::talks::name_words());
    }
    let system = kept_system::planned(ctx, thread, system)?;
    let tools = kept_tools::planned(ctx, thread, offers)?;
    let cache_key = whole_turns::name(ctx, thread, whole)?;
    let parts = held(ctx, thread.id, &asks, &system.sent, &tools.sent, &cache_key)?;
    Ok(Opens::With(Opening {
        parts: parts.clone(),
        tools_since: tools.since(),
        made: Some(Box::new(Made {
            row: Prepared {
                sources,
                asks,
                parts,
            },
            reads,
            context,
            managed,
            system,
            tools,
            read_whole,
        })),
    }))
}

fn system(
    ctx: &ExecCtx,
    (sources, managed): (&Sources, &Managed),
    pin: &Pin,
    talks_with: Option<AccountNumber>,
    answers: Answers,
    shared: [Option<String>; 3],
) -> Vec<String> {
    let (agent, bound) = (&sources.agent, sources.bound.as_ref());
    let (also, network, rooms) = (&sources.also, &sources.network, &sources.rooms);
    let (mut manual, conversation) = match (talks_with, pin.light.as_ref()) {
        (Some(person), Some(light)) => (
            crate::talks::light_manual(agent, light),
            crate::talks::light_conversation_words(person),
        ),
        (Some(person), None) => (
            crate::talks::manual(agent),
            crate::talks::conversation_words(person, bound),
        ),
        (None, Some(light)) => {
            let manual = crate::light::manual(agent, network, light);
            let mut conversation = crate::light::conversation_words(bound, also);
            if answers == Answers::InWholeTurns {
                conversation.push(' ');
                conversation.push_str(Answers::FINAL_REPLY);
            }
            (manual, conversation)
        }
        (None, None) => (
            manual(agent, network, rooms, answers),
            conversation_words(&sources.title, bound, also, rooms, answers),
        ),
    };
    if let Some(agents) = crate::manual::agents(managed) {
        manual.push('\n');
        manual.push_str(&agents);
    }
    let mut system = opening_files(ctx, &pin.opens_with);
    system.extend(crate::settings::paragraphs(ctx, &sources.agent.path));
    system.push(manual);
    system.extend(shared.into_iter().flatten());
    system.push(conversation);
    system
}

fn held(
    ctx: &ExecCtx,
    thread: u64,
    asks: &Asks,
    system: &[String],
    tools: &[crate::ToolOffer],
    cache_key: &str,
) -> Result<Vec<BlobId>, Error> {
    let header = Header {
        name: &asks.model,
        max_tokens: asks.max_tokens,
        thinking: asks.thinking,
        server_tools: &asks.server_tools,
        system,
        tools,
        cache_key,
    };
    let_go(ctx, thread);
    let parts = wire::header(&header).into_iter();
    let parts = (0u32..).zip(parts).map(|(n, text)| {
        let line = held_on(thread, &[LINE, b"/", &n.to_be_bytes()].concat());
        ctx.blob_put_on(HashKind::Sha256, PART, text.into_bytes(), line)
    });
    parts.collect()
}

const LINE: &[u8] = b"header";

// tells the conversation what changed of its words since it was last told, and keeps what was made
// where every file in it was read as it is now and nothing is left to tell
pub(crate) fn delivered(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    opening: &Opening,
) -> Result<(), Error> {
    let Some(made) = &opening.made else {
        return Ok(());
    };
    let told_the_system = kept_system::delivered(ctx, thread, &made.system)?;
    let told_the_tools = kept_tools::delivered(ctx, thread, &made.tools)?;
    let settled = told_the_system && told_the_tools && made.read_whole;
    if settled {
        PREPARED.put(ctx, &thread.id, &made.row);
        match &made.reads {
            Some(reads) => PREPARED_READS.put(ctx, &thread.id, reads),
            None => PREPARED_READS.remove(ctx, &thread.id),
        }
        match &made.context {
            Some(context) => PREPARED_CONTEXT.put(ctx, &thread.id, context),
            None => PREPARED_CONTEXT.remove(ctx, &thread.id),
        }
        match made.managed == Managed::default() {
            true => PREPARED_MANAGED.remove(ctx, &thread.id),
            false => PREPARED_MANAGED.put(ctx, &thread.id, &made.managed),
        }
    }
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    PREPARED.remove(ctx, &thread);
    PREPARED_READS.remove(ctx, &thread);
    PREPARED_CONTEXT.remove(ctx, &thread);
    PREPARED_MANAGED.remove(ctx, &thread);
    ctx.blob_release_lines(held_on(thread, LINE));
}
