//! What a conversation's model calls open with (the system prompt and the tools, as the parts of the
//! request's header), kept beside how each of its sources stood as it was made. A call asks how they
//! stand now and makes it anew only where one moved. It is made of `Sources` alone: what the making
//! is to read goes in there first, or a change of it would reach no model.
use std::collections::BTreeSet;

use ::program::{AccountNumber, BlobId, Error, ExecCtx, HashKind, ProgramId, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_provider_trait::Reads;
use store::Map;

use crate::agents::{Agent, Answers, manual, opening_files};
use crate::calls::refusal;
use crate::config::{Config, Pin, ServerTool};
use crate::copies::{self, Unread};
use crate::network_list::{self, Told};
use crate::tools::Tool;
use crate::tools::file;
use crate::tools::image::{View, shows_too};
use crate::tools::turn_end::within_a_whole_turn;
use crate::turns::held_on;
use crate::whole_turns::{self, Known};
use crate::wire::{self, Header};
use crate::{Frame, PART, Place, Thinking, ThreadRow, kept_system, kept_tools};

pub(crate) const PREPARED: Map<u64, Prepared> = Map::new("prepared-opening/");
/// What the provider's models read beside images, which `image_view` was offered with in those parts; no row
/// where it says nothing. It stands beside `Prepared` because a harness that is put back reads that row whole.
pub(crate) const PREPARED_READS: Map<u64, Reads> = Map::new("prepared-reads/");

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
    let reads = crate::model_program::reads(ctx, provider, thread.agent);
    let sources = Sources::now(ctx, thread, agent, &pin.opens_with)?;
    let asks = Asks::of(config);
    if let Some(tools_since) = kept_tools::since(ctx, thread)? {
        let kept = PREPARED.get(ctx, &thread.id)?;
        let reads_the_same = PREPARED_READS.get(ctx, &thread.id)? == reads;
        let stands =
            |kept: &Prepared| kept.sources == sources && kept.asks == asks && reads_the_same;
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
    let read_whole = unread.is_empty();
    let untried: Vec<Unread> = unread
        .into_iter()
        .filter(|one| !tried.contains(one))
        .collect();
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
    let mut system = system(ctx, &sources, pin, person, answers);
    system.extend(programs);
    system.extend(file::left_out(&written.problems));
    let system = kept_system::planned(ctx, thread, system)?;
    let named = named.as_deref();
    let offered_here = (sources.rooms.as_str(), written.tools.as_slice());
    let mut offers = match person {
        Some(_) => crate::talks::offers(ctx, (thread.id, agent.number), named, offered_here),
        None => {
            let mut offers = crate::tools::offers(&sources.rooms, &written.tools);
            offers.retain(|offer| crate::light::has(named, &offer.name));
            offers
        }
    };
    if whole.is_some() {
        offers.iter_mut().for_each(within_a_whole_turn);
    }
    if let Some(reads) = &reads {
        let views = offers.iter_mut().filter(|offer| offer.name == View::NAME);
        views.for_each(|view| view.description.push_str(&shows_too(reads)));
    }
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
            system,
            tools,
            read_whole,
        })),
    }))
}

fn system(
    ctx: &ExecCtx,
    sources: &Sources,
    pin: &Pin,
    talks_with: Option<AccountNumber>,
    answers: Answers,
) -> Vec<String> {
    let (agent, bound) = (&sources.agent, sources.bound.as_ref());
    let (also, network, rooms) = (&sources.also, &sources.network, &sources.rooms);
    let light = pin.light.as_ref();
    let manual = match (talks_with, light) {
        (Some(person), Some(light)) => crate::talks::light_manual(agent, person, light),
        (Some(person), None) => crate::talks::manual(agent, person, bound),
        (None, Some(light)) => crate::light::manual(agent, bound, also, network, light),
        (None, None) => {
            let title = &sources.title;
            manual(agent, title, bound, also, network, rooms, answers)
        }
    };
    let mut system = opening_files(ctx, &pin.opens_with);
    system.extend(crate::settings::paragraphs(ctx, &sources.agent.path));
    system.push(manual);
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
    kept_system::delivered(ctx, thread, &made.system)?;
    let told_the_tools = kept_tools::delivered(ctx, thread, &made.tools)?;
    let settled = told_the_tools && made.read_whole;
    if settled {
        PREPARED.put(ctx, &thread.id, &made.row);
        match &made.reads {
            Some(reads) => PREPARED_READS.put(ctx, &thread.id, reads),
            None => PREPARED_READS.remove(ctx, &thread.id),
        }
    }
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    PREPARED.remove(ctx, &thread);
    PREPARED_READS.remove(ctx, &thread);
    ctx.blob_release_lines(held_on(thread, LINE));
}
