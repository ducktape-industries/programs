mod accounts;
mod at_work;
mod blocks;
mod both_edits;
mod busy;
mod by_trait;
mod calls;
mod card;
mod coding_agent;
mod compact_at;
mod context;
mod conversation;
mod conversations;
mod day;
mod ended;
mod external;
mod faces;
mod failing;
mod frame_capture;
mod heard;
mod held;
mod hiding;
mod interval_usage;
mod kept;
mod lately;
mod live_calls;
mod many;
mod model_list;
mod narrow;
mod pages;
mod parts;
mod payload;
mod phone;
mod places;
mod plans;
mod policies;
mod read_results;
mod reads;
mod record;
mod revoked;
mod roster;
mod sends;
mod server_tools;
mod setup;
mod stats;
mod suspended;
mod team;
mod thinking;
mod tokens;
mod two_writers;
mod under_way;
mod unseen;
mod waits;
mod ways;
mod wide;
mod work;

use files_trait::Snapshot;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::*;
use abi::open::{Later, Open};
use harness::{
    AgentSetup, BlobId, Body, CallRow, CallState, Config, Configured, Context as Fill, Flow,
    Forming, Frame, Partial, Principal, Said, Standing, Stop, ThreadRow, ToolKind, ToolOf, Usage,
    Window, Wire, WithheldFrame,
};
use harness_provider_trait::Standstill;
use identity_role::Contract as Identity;
use model_wire::naming::Naming;
use view::block_clock::BlockClock;
use view::methods::{
    BlobBody, BlobSection, Call, ChainHeads, ClipboardWrite, Head, LinkPlace, NamedQuery,
    NodeStatus, OpPut, Putting, Query, Sectioned, Session, Submitted,
};
use view::testing::TestAppContext;

const EDDY: u64 = 7;
const ADA: u64 = 8;
const SCOUT: u64 = 12;
const PAGER: u64 = 19;
const ATLAS: u64 = 24;
const ROVER: u64 = 31;

fn channel_of(row: &ThreadRow) -> Option<String> {
    match row.place.strip_prefix("chat/") {
        Some(room) => Some(room.to_owned()),
        None if row.place.is_empty() => None,
        None => Some(format!("/{}", row.place)),
    }
}

/// The link of the task the conversation is at.
fn task_link(row: &ThreadRow) -> Option<String> {
    let task = row.place.strip_prefix("ducktape-industries/task task ")?;
    ducklink::mint("garage#0a1b2c3d", ::task::PROGRAM, &[task])
}

fn stands(net: &Net, row: &ThreadRow) -> harness::BoundConversation {
    let mut under_way = net.under_way.iter();
    let waiting = under_way.find(|work| work.conversation == Some(row.id));
    harness::BoundConversation {
        conversation: row.id,
        agent: row.agent,
        asking: row.asking,
        opened: row.opened,
        last_time: row.last_time,
        kept: None,
        waiting: waiting.map(|work| harness::WaitFor::Work {
            program: work.program.clone(),
            about: work.about.clone(),
        }),
    }
}

/// What was held of the fake harness is answered, asked by its own queries or by the trait.
fn answer_held(host: &view::testing::FakeHost) {
    host.answer_held::<Query<harness::Harness>>();
    host.answer_held::<Query<agents_trait::Asked>>();
}

fn rows<T>(items: Vec<T>) -> ::store::PageRows<T> {
    ::store::PageRows { items, next: None }
}

/// What a person is shown of a provider: its name, how its models are told apart, and how many of its
/// accounts are held and ready.
fn known_of(net: &Net, provider: &str) -> Option<Open<harness_provider_trait::Provider>> {
    let claude = Naming {
        prefix: "claude".into(),
        families: ["Opus", "Fable", "Haiku"].map(Into::into).to_vec(),
        family_last: false,
        dated: true,
    };
    let (name, naming) = match provider {
        ANTHROPIC => ("Anthropic", Some(claude)),
        "google" => ("Google", None),
        "openai" => ("OpenAI", None),
        _ => return None,
    };
    let held = net.models.iter().filter(|held| *held == provider).count() as u64;
    let ready = net.serving.iter().find(|(name, _)| name == provider);
    let ready = ready.map_or(0, |(_, count)| *count as u64);
    let nobody_answers = Standstill {
        adds_at: Vec::new(),
        limited: None,
        out: Vec::new(),
    };
    Some(Open::of(&harness_provider_trait::Provider {
        word: provider.into(),
        remembers: None,
        name: Later(Some(name.into())),
        naming: Later(naming),
        adapter: Later((provider != UNADAPTED).then(|| adapter_of(provider))),
        plans: Later::default(),
        reads: Later::default(),
        accounts: Later(Some(harness_provider_trait::Accounts { held, ready })),
        standstill: Later((ready == 0).then_some(nobody_answers)),
        hides_steps: Later(None),
        takes: Later(None),
        closing_ends: Later(None),
    }))
}

/// A provider whose adapter nobody says, as a model from before that says none.
const UNADAPTED: &str = "google";
const ADAPTERS: &str = "ducktape-industries/model-adapter-";

fn adapter_of(word: &str) -> String {
    format!("{ADAPTERS}{word}")
}

fn word_of(provider: String) -> String {
    match provider.strip_prefix(ADAPTERS) {
        Some(word) => word.to_owned(),
        None => provider,
    }
}

/// As harness answers it: by the ready accounts of the provider an agent's settings name, or by the
/// program that takes its turns itself.
fn serving(net: &Net, of: harness::ServingOf) -> Option<harness::Serving> {
    let (agent, has_begun) = match of {
        harness::ServingOf::Agent(agent) => (agent, false),
        harness::ServingOf::Conversation(id) => {
            let mut open = net.threads.iter().filter(|row| !row.closed);
            (
                open.find(|row| row.id == id)?.agent,
                net.begun.contains(&id),
            )
        }
    };
    let setup = net.setups.iter().find(|setup| setup.agent == agent)?;
    let provider = setup.configured.reached()?.provider;
    let word = word_of(provider.to_owned());
    let (ready, accounts_of) = match provider == TAKES_TURNS {
        true => (1, None),
        false => {
            let ready = net.serving.iter().find(|(name, _)| *name == word);
            let known = known_of(net, &word).and_then(|known| known.read());
            let name = known.and_then(|known| known.name.0);
            let ready = ready.map_or(0, |(_, count)| *count as u64);
            (ready, Some(name.unwrap_or_else(|| word.clone())))
        }
    };
    if let Some(why) = net.untaken.filter(|_| !has_begun) {
        return Some(harness::Serving {
            ready: 0,
            held: Some(why.to_owned()),
            accounts_of,
            lacks_an_account: false,
        });
    }
    let lacks_an_account = ready == 0;
    Some(harness::Serving {
        ready,
        held: lacks_an_account.then(|| format!("no node holds a ready {word} account")),
        accounts_of,
        lacks_an_account,
    })
}

fn page<T>(items: Vec<T>) -> harness::PageResponse<T> {
    harness::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn account(number: u64, name: &str, control: identity_role::Control) -> identity_role::Account {
    identity_role::Account {
        number,
        card: identity_role::Card {
            name: name.into(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control,
    }
}

/// What identity knows of the account: the looks it has a picture for, and whom it answers.
fn known(net: &Net, account: &identity_role::Account) -> identity_role::Known {
    let of_it = |of: &u64| *of == account.number;
    let looks = net.looks.iter().filter(|(of, _)| of_it(of));
    let answers = net.answers.iter().find(|(agent, _)| of_it(agent));
    let known = identity_role::Known::of(account);
    identity_role::Known {
        looks: looks.map(|(_, shown)| Open::of(shown)).collect(),
        answers: answers.map(|(_, list)| list.clone()).or(known.answers),
        ..known
    }
}

fn person(number: u64, name: &str) -> identity_role::Account {
    account(number, name, identity_role::mock::user(number))
}

fn home_of(manager: u64) -> &'static str {
    match manager {
        EDDY => "Eddy",
        ADA => "Ada",
        other => panic!("no person is account {other}"),
    }
}

fn path_of(manager: u64, name: &str) -> String {
    format!(
        "/home/{}/agents/{}.md",
        home_of(manager),
        name.to_lowercase()
    )
}

fn agent(number: u64, name: &str, manager: u64, scripted: bool) -> identity_role::Account {
    account(
        number,
        name,
        identity_role::Control::Program {
            manager,
            category: identity_role::Category::Agent,
            life: identity_role::Life::Active { keys: Vec::new() },
            script: scripted.then(|| identity_role::Script {
                calls: harness::PROGRAM.into(),
                config: path_of(manager, name),
            }),
        },
    )
}

const SNAPSHOT: BlobId = BlobId::Sha256([0xab; 32]);

fn named_by(seed: u8, path: &str) -> BlobId {
    let mut id = [seed; 32];
    for (at, byte) in path.bytes().enumerate() {
        id[at % 32] = id[at % 32].rotate_left(3) ^ byte;
    }
    BlobId::Sha256(id)
}

fn object_of(path: &str) -> BlobId {
    named_by(0x0b, path)
}

fn chunk_of(path: &str) -> BlobId {
    named_by(0xc0, path)
}

fn paths_of(net: &Net) -> impl Iterator<Item = &str> {
    let setups = net.setups.iter().map(|setup| setup.path.as_str());
    setups.chain(net.files.iter().map(|(path, _)| path.as_str()))
}

fn text_at(net: &Net, path: &str) -> Option<String> {
    let named = net.files.iter().find(|(at, _)| *at == path);
    let setup = net.setups.iter().find(|setup| setup.path == path);
    let written = setup
        .and_then(|setup| setup.configured.config())
        .map(|(_, config)| config.write(&provided()));
    named.map(|(_, text)| text.clone()).or(written)
}
const SONNET: &str = "claude-sonnet-5-5";
const ANTHROPIC: &str = "anthropic";

// the pin a configuration file names: the provider of the pool's accounts that answer its model
fn provided() -> harness::Pin {
    harness::Pin {
        provider: Some(ANTHROPIC.into()),
        ..harness::Pin::default()
    }
}

// what the file of an agent made now names: the program that adapts that provider
fn adapted() -> harness::Pin {
    harness::Pin {
        provider: Some(adapter_of(ANTHROPIC)),
        ..harness::Pin::default()
    }
}

fn config_of(name: &str) -> Config {
    Config {
        model: SONNET.into(),
        max_tokens: 4096,
        wait: None,
        thinking: None,
        server_tools: Vec::new(),
        listen: Vec::new(),
        compact_at: None,
        single_conversation: false,
        system: format!("You are {name}."),
    }
}

fn setup(agent: u64, name: &str, manager: u64, window: Window) -> AgentSetup {
    AgentSetup {
        agent,
        manager,
        standing: Standing::Active,
        path: path_of(manager, name),
        configured: Configured::Provided {
            snapshot: SNAPSHOT,
            config: config_of(name),
            provider: ANTHROPIC.into(),
            window,
        },
        current: None,
    }
}

// a setup as harness's `Card` answers it: the system prompt left out
fn card(mut setup: AgentSetup) -> AgentSetup {
    if let Configured::Provided { config, .. } = &mut setup.configured {
        config.system = String::new();
    }
    setup
}

fn cards_of(net: &Net) -> Vec<harness::AgentCard> {
    let scripted = net.accounts.iter().filter(|account| {
        let records = net.setups.iter().any(|setup| setup.agent == account.number && setup.configured == Configured::External);
        records || matches!(
            &account.control,
            identity_role::Control::Program { script: Some(script), .. } if script.calls == harness::PROGRAM
        )
    });
    let cards = scripted.filter_map(|account| {
        let setup = net
            .setups
            .iter()
            .find(|setup| setup.agent == account.number)?;
        let mut rows: Vec<&ThreadRow> = net
            .threads
            .iter()
            .filter(|thread| thread.agent == account.number)
            .collect();
        rows.sort_by_key(|thread| u64::MAX - thread.id);
        let spoken = |thread: &&ThreadRow| harness::Spoken {
            thread: (*thread).clone(),
            topic: net
                .topics
                .iter()
                .find(|(id, _)| *id == thread.id)
                .map(|(_, topic)| topic.clone()),
        };
        let open = rows.iter().filter(|thread| !thread.closed).count() as u64;
        Some(harness::AgentCard {
            setup: card(setup.clone()),
            open,
            closed: rows.len() as u64 - open,
            last_time: rows
                .iter()
                .map(|thread| thread.last_time)
                .max()
                .unwrap_or(0),
            newest: rows.first().map(spoken),
            asking: rows
                .iter()
                .filter(|thread| !thread.closed && thread.asking != Asking::Idle)
                .map(spoken)
                .collect(),
            serving: serving(net, harness::ServingOf::Agent(setup.agent))
                .map(|serving| serving.ready),
        })
    });
    cards.collect()
}

fn now_of(net: &Net, agent: u64) -> harness::AgentNow {
    let mut cards = cards_of(net).into_iter();
    let card = cards.find(|card| card.setup.agent == agent);
    let under_way = net.under_way.iter().filter(|row| row.agent == agent);
    harness::AgentNow {
        last_time: (card.as_ref())
            .filter(|card| card.newest.is_some())
            .map(|card| card.last_time),
        newest: card.as_ref().and_then(|card| card.newest.clone()),
        asking: (card.as_ref()).map_or_else(Vec::new, |card| card.asking.clone()),
        under_way: harness::UnderWayOf {
            count: under_way.clone().count() as u64,
            newest: under_way.max_by_key(|row| row.ticket).cloned(),
        },
    }
}

fn thread(id: u64, agent: u64, manager: u64, place: &str) -> ThreadRow {
    ThreadRow {
        id,
        agent,
        manager,
        place: place.into(),
        title: format!("conversation {id}"),
        opened: 8960,
        closed: false,
        frames: 0,
        last_input: 0,
        seen: 0,
        last_stop: None,
        asking: Asking::Idle,
        open_calls: 0,
        held: 0,
        sealed: 0,
        base: 1,
        tail_from: 1,
        summary: None,
        context: Fill::Measured(72_140),
        compact_before: None,
        last_height: 9003,
        last_time: LAST_TIME,
    }
}

const LAST_TIME: u64 = 1_760_000_003_000;

fn since() -> String {
    format!("since {}", design::clock(LAST_TIME))
}

/// The newest block's time: five minutes after the threads last moved.
const NOW: u64 = LAST_TIME + 300_000;
const TIP: BlockClock = BlockClock {
    height: 9010,
    time: NOW,
    block_ms: 1_000,
};

fn frame(seq: u64, body: Body) -> Frame {
    Frame {
        seq,
        height: 9000 + seq,
        time: 1_760_000_000_000 + seq * 1000,
        body,
    }
}

fn made(id: &str, tool: &str, input: &str) -> Vec<harness::GistTold> {
    use harness::gathered::{GATHER, calls_of};
    use harness::{GistPart, GistTold};
    let part = |nth: usize| GistPart {
        call: id.to_owned(),
        nth: nth as u32,
    };
    let called = |nth: usize, tool: &str| GistTold::Called {
        part: part(nth),
        doing: tool.replace('_', " "),
        kind: None,
    };
    let input: serde_json::Value = serde_json::from_str(input).unwrap_or_default();
    match (tool, input["text"].as_str()) {
        ("post", Some(text)) => vec![GistTold::Posted {
            part: part(0),
            message: format!("harness-{id}"),
            at: (input["room"].as_str()).and_then(|room| harness::Place::at(room, None).ok()),
            linked: Vec::new(),
            text: text.to_owned(),
            with: abi::open::Later(harness::PostedWith::of(&input)),
        }],
        ("chat_react", _) => vec![
            called(0, tool),
            GistTold::Nodded {
                part: part(0),
                emoji: input["emoji"].as_str().map(str::to_owned),
            },
        ],
        (GATHER, _) => (calls_of(&input).enumerate())
            .map(|(nth, (tool, _))| called(nth, tool))
            .collect(),
        _ => vec![called(0, tool)],
    }
}

/// A frame as harness makes a gist of it, for the frames the tests keep: a call says its tool's name.
fn gist(net: &Net, thread: u64, frame: &Frame) -> abi::open::Open<harness::Gist> {
    use harness::{Asked, GistTold};
    let told = match &frame.body {
        Body::Heard { items } => (items.iter())
            .map(|item| {
                GistTold::Asked(Asked {
                    by: item.envelope.author.clone(),
                    name: Some(item.envelope.name.clone()),
                    at: Some(item.envelope.place.clone()),
                    text: item.envelope.text.clone(),
                    heard: abi::open::Later(Some(Box::new(harness::HeardAs {
                        why: item.envelope.why.clone(),
                        seq: item.envelope.seq,
                        thread: item.envelope.thread,
                        names: item.envelope.names.clone(),
                        settled: abi::open::Later(match item.via {
                            harness::Via::Owed { owed, .. } => net
                                .settlements
                                .iter()
                                .find(|(id, _)| *id == owed)
                                .map(|(_, end)| *end),
                            _ => None,
                        }),
                        owed: match item.via {
                            harness::Via::Owed { owed, .. } => Some(owed),
                            _ => None,
                        },
                    }))),
                    answered_at: Vec::new(),
                })
            })
            .collect(),
        Body::Notice { text } => vec![GistTold::Noted { text: text.clone() }],
        Body::Compaction { .. } => vec![GistTold::SummedUp],
        Body::Harness {
            notice:
                harness::HarnessNotice::Call {
                    call,
                    said: harness::CallSaid::Ended { .. },
                    ..
                },
        } => {
            let reason = net.stream_failures.get(call).map(|why| (0, why.clone()));
            vec![GistTold::CameBack {
                call: call.clone(),
                links: Vec::new(),
                ended_badly: abi::open::Later(reason.into_iter().collect()),
            }]
        }
        Body::Harness { notice } => {
            let news = !notice.guides() && !notice.is_of_its_call();
            news.then(|| GistTold::Noticed {
                notice: notice.clone(),
            })
            .into_iter()
            .collect()
        }
        Body::Post { author, text } => vec![GistTold::Asked(Asked {
            by: author.clone(),
            name: None,
            at: None,
            text: text.clone(),
            heard: abi::open::Later(None),
            answered_at: Vec::new(),
        })],
        Body::Turn { said, stop, .. } => (said.iter())
            .flat_map(|said| match said {
                Said::ToolUse { id, name, input } => made(id, name, input),
                Said::ServerToolUse { id, name, input } => {
                    let mut calls = made(id, name, input);
                    calls.push(GistTold::CameBack {
                        ended_badly: abi::open::Later(Vec::new()),
                        call: id.clone(),
                        links: Vec::new(),
                    });
                    calls
                }
                _ => Vec::new(),
            })
            .chain((*stop == Stop::EndTurn).then(|| GistTold::end_of(said)))
            .collect(),
        Body::Refused { call, .. } => vec![GistTold::Refused {
            call: call.clone(),
            parts: Vec::new(),
        }],
        Body::Result {
            call, text, failed, ..
        }
        | Body::Arrived {
            call, text, failed, ..
        } => {
            let back = GistTold::CameBack {
                ended_badly: abi::open::Later(Vec::new()),
                call: call.clone(),
                links: text
                    .split_whitespace()
                    .filter(|word| word.starts_with("duck://"))
                    .map(str::to_owned)
                    .collect(),
            };
            let refused = GistTold::Refused {
                call: call.clone(),
                parts: Vec::new(),
            };
            [back]
                .into_iter()
                .chain(failed.then_some(refused))
                .collect()
        }
        _ => Vec::new(),
    };
    let mut current = Vec::new();
    for one in told {
        if let GistTold::Posted { part, .. } = &one {
            let end = kept::call_end(net, thread, &part.call);
            let failed = matches!(
                end.map(|frame| frame.body),
                Some(
                    Body::Result { failed: true, .. }
                        | Body::Arrived { failed: true, .. }
                        | Body::Refused { .. },
                )
            );
            if failed {
                current.push(GistTold::Called {
                    part: part.clone(),
                    doing: "posting".into(),
                    kind: Some(harness::ToolKind::Writes),
                });
                current.push(GistTold::Unsent { part: part.clone() });
                continue;
            }
        }
        current.push(one);
    }
    abi::open::Open::of(&harness::Gist {
        seq: frame.seq,
        time: frame.time,
        told: current.iter().map(abi::open::Open::of).collect(),
    })
}

fn post(seq: u64, text: &str) -> Frame {
    frame(
        seq,
        Body::Post {
            author: Principal::Account(ADA),
            text: text.into(),
        },
    )
}

/// A model as harness last listed it: its provider, id and name.
type Listed = (&'static str, &'static str, &'static str);

/// The network the fake host answers from. A test changes it before it seats the view,
/// or through its handle after.
struct Net {
    usage: Vec<harness::UsageRecord>,
    accounts: Vec<identity_role::Account>,
    setups: Vec<AgentSetup>,
    threads: Vec<ThreadRow>,
    frames: Vec<(u64, Frame)>,
    unnoted: Vec<u64>,
    calls: Vec<CallRow>,
    held: Vec<(u64, Body)>,
    holdings: Vec<(u64, harness::Holding)>,
    settlements: Vec<(u64, harness::Settlement)>,
    stream_failures: std::collections::BTreeMap<String, String>,
    withheld: Vec<(u64, WithheldFrame)>,
    contexts: Vec<(u64, harness::ContextReport)>,
    partials: Vec<(u64, Partial)>,
    /// The number of the reply each of them is.
    reply: u64,
    /// Whether what they say is for others than the reader.
    is_for_others: bool,
    pieces: Vec<harness::Piece>,
    /// Where the replies being written are heard.
    heard: Vec<harness::LiveFeed>,
    serving: Vec<(String, usize)>,
    /// Why whoever takes the turns takes none that begins a conversation, whatever accounts are ready.
    untaken: Option<&'static str>,
    /// The conversations whose turns are taken all the same, since they began before.
    begun: Vec<u64>,
    // the provider of each account the network holds
    models: Vec<String>,
    listed: Vec<Listed>,
    answers: Vec<(u64, identity_role::Ownership)>,
    /// The rooms there are: (id, name).
    rooms: Vec<(String, String)>,
    /// What each other thing a conversation is at is called, by its id.
    things: fn(id: &str) -> Option<String>,
    /// each thread's topic, as its agent set it
    topics: Vec<(u64, String)>,
    bound: Vec<u64>,
    // what nobody answered yet of what programs asked models
    /// The conversations whose ask of their model no account has taken.
    unanswered: Vec<u64>,
    runs_no_model: bool,
    account_glance: Option<::store::glance::Glance>,
    harness_runs_as: &'static str,
    under_way: Vec<harness::UnderWay>,
    owed: fn(program: &str, number: &str) -> Option<u64>,
    stages: fn(program: &str, number: &str) -> Option<::store::standings::Stage>,
    /// How forge's labels say its changes stand.
    changes_stand: &'static str,
    said: Vec<::store::said::Line>,
    line: &'static str,
    // configuration files by path where one is not its setup's configuration as `write` puts it
    files: Vec<(String, String)>,
    // whether every file runs, and its meta
    files_stand_with: (bool, BTreeMap<String, String>),
    failing: Vec<harness::FinalError>,
    wakes: Vec<(u64, harness::Wake)>,
    turns: Vec<harness::TurnNow>,
    between_asks: Vec<u64>,
    kept: Vec<harness::ConversationModel>,
    prices: Vec<harness::ModelPrice>,
    frames_a_page: Option<usize>,
    refuses: Option<fn(&harness::Query) -> bool>,
    holds: Option<fn(&harness::Query) -> bool>,
    /// the tasks that are to be done by whoever reads
    due: Vec<u64>,
    runs_task: bool,
    // who starts any agent's conversations beside its manager
    starters: Vec<u64>,
    looks: Vec<(u64, identity_role::Shown)>,
    /// Whether no policy says who may write a configuration file.
    files_are_open: bool,
    refuses_managed: bool,
    /// The plans of a person's own that an agent of `TAKES_TURNS` uses up.
    plans: Vec<harness_provider_trait::Plan>,
    fails_at_plans: bool,
    /// Whether an agent of `TAKES_TURNS` hides its steps. None: what takes them there can hide none.
    hides_steps: Option<bool>,
    /// What takes the turns of an agent of `TAKES_TURNS` says of closing its conversations.
    closing_ends: Option<bool>,
}

const FORGE_CODE: [u8; 32] = [7; 32];
const TASK_CODE: [u8; 32] = [6; 32];
const ADAPTER_CODE: [u8; 32] = [5; 32];

// The one node model's accounts are held on.

const PROVIDER_CODE: [u8; 32] = [0x23; 32];

/// The program that fills the role `harness-provider` here.
const ASKS_MODELS: &str = "acme/models";

impl Default for Net {
    // Eddy manages Scout (working in #general, a closed thread in #release) and Pager
    // (no script hands it to harness yet); Ada manages Atlas (idle) and the route
    // anthropic. model holds one anthropic account, on one node.
    fn default() -> Self {
        let mut general = thread(7, SCOUT, EDDY, "chat/general");
        general.asking = Asking::Asked { upto: 3 };
        general.frames = 3;
        let mut release = thread(3, SCOUT, EDDY, "chat/release");
        release.closed = true;
        Net {
            usage: vec![interval_usage::sample()],
            accounts: vec![
                person(EDDY, "Eddy"),
                person(ADA, "Ada"),
                agent(SCOUT, "Scout", EDDY, true),
                agent(PAGER, "Pager", EDDY, false),
                agent(ATLAS, "Atlas", ADA, true),
            ],
            setups: vec![
                AgentSetup {
                    current: Some(7),
                    ..setup(SCOUT, "Scout", EDDY, Window::Tokens(200_000))
                },
                AgentSetup {
                    current: Some(9),
                    ..setup(ATLAS, "Atlas", ADA, Window::Tokens(200_000))
                },
            ],
            threads: vec![general, release, thread(9, ATLAS, ADA, "chat/deploys")],
            frames: vec![
                (
                    7,
                    post(
                        1,
                        "Ada mentioned you in chat channel general:\nWhy is payments slow?",
                    ),
                ),
                (
                    7,
                    frame(
                        2,
                        Body::Turn {
                            model: "claude-sonnet-5-5".into(),
                            config: SNAPSHOT,
                            said: vec![
                                Said::Text("Reading the deploy log first.".into()),
                                Said::ToolUse {
                                    id: "toolu_01".into(),
                                    name: "forge_log".into(),
                                    input: r#"{"repo":"payments","limit":20}"#.into(),
                                },
                            ],
                            stop: Stop::ToolUse,
                            usage: Usage {
                                input: 1204,
                                output: 312,
                                cache_read: 38_410,
                                cache_write: 0,
                            },
                        },
                    ),
                ),
                (
                    7,
                    frame(
                        3,
                        Body::Result {
                            call: "toolu_01".into(),
                            tool: "forge_log".into(),
                            text: "c41a90e2 payments: timeout 3s -> 0.8s".into(),
                            failed: false,
                        },
                    ),
                ),
            ],
            calls: vec![CallRow {
                thread: 7,
                id: "toolu_01".into(),
                tool: "forge_log".into(),
                input: r#"{"repo":"payments","limit":20}"#.into(),
                made: 8962,
                state: CallState::Done {
                    height: 8964,
                    failed: false,
                },
            }],
            held: Vec::new(),
            holdings: Vec::new(),
            settlements: Vec::new(),
            stream_failures: Default::default(),
            withheld: Vec::new(),
            contexts: Vec::new(),
            partials: Vec::new(),
            reply: 1,
            is_for_others: false,
            pieces: Vec::new(),
            heard: Vec::new(),
            serving: vec![("anthropic".into(), 1)],
            untaken: None,
            begun: Vec::new(),
            models: vec![ANTHROPIC.into()],
            listed: vec![(ANTHROPIC, "claude-listed", "Claude Listed")],
            answers: vec![(SCOUT, identity_role::Ownership::Owner)],
            things: work::is_called,
            rooms: ["general", "release", "deploys"]
                .map(|room| (room.to_owned(), room.to_owned()))
                .into(),
            topics: Vec::new(),
            bound: Vec::new(),
            unanswered: Vec::new(),
            under_way: Vec::new(),
            owed: |_, _| None,
            stages: |_, _| None,
            changes_stand: "open",
            said: Vec::new(),
            line: "",
            files: Vec::new(),
            files_stand_with: Default::default(),
            failing: Vec::new(),
            wakes: Vec::new(),
            unnoted: Vec::new(),
            turns: Vec::new(),
            between_asks: Vec::new(),
            kept: Vec::new(),
            prices: Vec::new(),
            frames_a_page: None,
            refuses: None,
            holds: None,
            due: Vec::new(),
            runs_task: false,
            starters: Vec::new(),
            looks: Vec::new(),
            files_are_open: false,
            refuses_managed: false,
            plans: Vec::new(),
            fails_at_plans: false,
            hides_steps: None,
            closing_ends: None,
            runs_no_model: false,
            account_glance: None,
            harness_runs_as: harness::PROGRAM,
        }
    }
}

const HARNESS_LISTED: usize = 20;

fn session_of(net: &Net, row: &ThreadRow) -> harness::Session {
    let mut tally = harness::Tally::default();
    for (_, frame) in net.frames.iter().filter(|(id, _)| *id == row.id) {
        tally.count(&frame.body);
    }
    let topic = net.topics.iter().find(|(id, _)| *id == row.id);
    let kept = net.kept.iter().find(|kept| kept.thread == row.id);
    harness::Session {
        row: row.clone(),
        topic: topic.map(|(_, topic)| topic.clone()),
        tally: Some(tally),
        kept: kept.and_then(|kept| kept.kept.clone()),
        window: kept.map_or(Window::Unasked, |kept| kept.window),
    }
}

fn sessions_of(
    net: &Net,
    agent: u64,
    status: harness::SessionStatus,
    asked: &harness::PageRequest,
) -> harness::PageResponse<harness::Session> {
    let mut rows: Vec<&ThreadRow> = net
        .threads
        .iter()
        .filter(|row| row.agent == agent && status.admits(row))
        .collect();
    rows.sort_by_key(|row| u64::MAX - row.id);
    let start = asked.after.as_ref().map_or(0, |after| {
        u64::from_be_bytes(after[..].try_into().expect("an 8-byte offset")) as usize
    });
    let limit = asked.limit.map_or(HARNESS_LISTED, |limit| limit as usize);
    let end = start.saturating_add(limit).min(rows.len());
    harness::PageResponse {
        height: 1,
        items: rows[start..end]
            .iter()
            .map(|row| session_of(net, row))
            .collect(),
        next: (end < rows.len()).then(|| (end as u64).to_be_bytes().to_vec()),
    }
}

fn kept_card(net: &Net, thread: u64, mut setup: AgentSetup) -> AgentSetup {
    let kept = net.kept.iter().find(|row| row.thread == thread);
    let Some(harness::ConversationModel {
        kept: Some(kept),
        window: at,
        ..
    }) = kept.cloned()
    else {
        return setup;
    };
    if let Configured::Provided {
        config,
        provider,
        window,
        ..
    } = &mut setup.configured
    {
        config.model = kept.model;
        config.max_tokens = kept.max_tokens;
        config.thinking = kept.thinking;
        config.compact_at = kept.compact_at;
        *provider = kept.provider;
        *window = at;
    }
    setup
}

type Shared = Rc<RefCell<Net>>;

/// The view open over `net`, seated as `me`, at the newest head.
fn seated(net: Net, me: u64) -> (TestAppContext, Shared) {
    seated_wearing(net, me, |_| {})
}

fn seated_wearing(net: Net, me: u64, dress: fn(&mut Agents)) -> (TestAppContext, Shared) {
    let (mut cx, net) = seated_before_any_head(net, me, dress);
    // the newest head, which says how long ago a conversation moved
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    cx.run_until_parked();
    (cx, net)
}

/// The view open over `net`, seated as `me`, before any head.
fn seated_before_a_head(net: Net, me: u64) -> (TestAppContext, Shared) {
    seated_before_any_head(net, me, |_| {})
}

fn seated_before_any_head(net: Net, me: u64, dress: fn(&mut Agents)) -> (TestAppContext, Shared) {
    seated_in(TestAppContext::new(), net, me, |cx| {
        cx.open_dressed::<Agents>(dress);
    })
}

/// The view opened after `quit` ended, over the store that one left on the device.
fn seated_after(quit: &TestAppContext, net: Net, me: u64) -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host().share_store(&quit.host());
    let open = |cx: &mut TestAppContext| {
        cx.open::<Agents>();
    };
    seated_in(cx, net, me, open).0
}

/// What a program answers of a room or a thing of its own.
fn is_called(net: &Net, asked: resource_trait::Query) -> resource_trait::Reply {
    use resource_trait::{Address, Described, Label, Query, Reply, Resource, What};
    let Query::Describe {
        what: What::Object { kind, id, part },
    } = asked
    else {
        panic!("unexpected question of a thing: {asked:?}");
    };
    let room = net.rooms.iter().find(|(room, _)| *room == id);
    let title = match kind.as_str() {
        rooms_trait::ROOM => room.map(|(_, name)| name.clone()),
        _ => (net.things)(&id),
    };
    Reply::Described(title.map(|title| {
        let parts = part.into_iter().map(|part| part.id);
        Described {
            at: Address::of(Resource::new("", &kind, &id)),
            seq: None,
            label: Some(Label {
                title,
                path: [id].into_iter().chain(parts).collect(),
            }),
        }
    }))
}

fn waiting_on_the_reader(tasks: Vec<u64>) -> notifications_trait::Reply {
    use notifier_trait::{PanelMark, PanelRow};
    let row = |task: u64| {
        let row = PanelRow {
            who: None,
            text: format!("Task {task}"),
            mark: PanelMark::Due,
            link: ducklink::path(::task::PROGRAM, &[&task.to_string()]),
            line: Later::default(),
            at: Later::default(),
            more: Later::default(),
            press: Later::default(),
            clears: Later::default(),
        };
        (::task::PROGRAM.to_owned(), abi::open::Open::from(row))
    };
    notifications_trait::Reply::Asks(tasks.into_iter().map(row).collect())
}

fn standings(net: &Net, program: &str, paths: Vec<Vec<String>>) -> ::store::standings::Standings {
    use ::store::standings::{On, Stage, Standing};
    let stands = |path: Vec<String>| {
        let number = path.last().map_or("", String::as_str);
        let waits = (net.owed)(program, number).map(|account| Stage::Waiting {
            on: On::Account(account),
        });
        let stage = (net.stages)(program, number).or(waits);
        let standing = stage.map(|stage| Standing { stage, since: NOW });
        (path, standing)
    };
    page(paths.into_iter().map(stands).collect())
}

fn labels_and_glances(cx: &TestAppContext, net: &Shared) {
    cx.host().handle::<BlobSection>(|ask| {
        let interface = match ask.id.contains(&abi::hex(&PROVIDER_CODE)) {
            true => program::schema::interface::<harness::Harness>(),
            false => program::schema::interface::<forge::Forge>(),
        };
        Ok(Some(Sectioned {
            section: Some(abi::encode(&interface)),
        }))
    });
    let net = net.clone();
    cx.host().handle::<NamedQuery>(move |call: Call| {
        if call.target == ASKS_MODELS {
            let Ok(harness::Query::LinkGlances(ask)) = abi::decode(&call.body) else {
                panic!("only the provider's glance");
            };
            assert_eq!(ask.paths, [Vec::<String>::new()]);
            let glance = net.borrow().account_glance.as_ref().map(Open::of);
            return Ok(abi::encode(&harness::Reply::LinkGlances(page(vec![(
                Vec::new(),
                glance,
            )]))));
        }
        let ask = match abi::decode(&call.body).expect("a forge query") {
            forge::Query::LinkPreviews(ask) => ask,
            forge::Query::LinkStandings(ask) => {
                let stand = standings(&net.borrow(), forge::PROGRAM, ask.paths);
                return Ok(abi::encode(&forge::Reply::LinkStandings(stand)));
            }
            other => panic!("forge is asked only of its links: {other:?}"),
        };
        let stands = net.borrow().changes_stand;
        let labelled = |path: Vec<String>| {
            let label = format!("{} #{} · Refund once · {stands}", path[0], path[2]);
            (path, Some(label))
        };
        let labels = ::store::labels::Labels {
            height: 1,
            items: ask.paths.into_iter().map(labelled).collect(),
            next: None,
        };
        Ok(abi::encode(&forge::Reply::LinkPreviews(labels)))
    });
}

fn seated_in(
    mut cx: TestAppContext,
    net: Net,
    me: u64,
    open: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Shared) {
    let net = Rc::new(RefCell::new(net));
    // every config goes up as one chunk and the first team's pictures beside theirs, each held as
    // its bytes' stand-in id
    cx.host().ends::<OpPut>(|ask| {
        Ok(Putting::Held(
            ask.blobs
                .iter()
                .map(|blob| match &blob.body {
                    BlobBody::Bytes(bytes)
                        if [files_trait::BLOB_KIND, starting_team::PICTURE]
                            .contains(&blob.kind.as_str()) =>
                    {
                        held_as(bytes)
                    }
                    _ => panic!("a config goes up as chunk bytes: {blob:?}"),
                })
                .collect(),
        ))
    });
    // an id or a link copied, which `requests` then lists
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    // each card's picture, as the node holds it: a PNG's first bytes
    cx.host()
        .handle::<view::methods::BlobGet>(|_| Ok(Some(b"\x89PNG\r\n\x1a\nface".to_vec())));
    let shared = net.clone();
    let answers = move |query: harness::Query| {
        let net = shared.borrow();
        if net.refuses.is_some_and(|refuses| refuses(&query)) {
            return Err(Error::new("unavailable", "the node is catching up"));
        }
        Ok(match query {
            harness::Query::Agent { agent } => harness::Reply::Agent(
                net.setups
                    .iter()
                    .find(|setup| setup.agent == agent)
                    .cloned(),
            ),
            harness::Query::Card { agent } => harness::Reply::Agent(
                net.setups
                    .iter()
                    .find(|setup| setup.agent == agent)
                    .cloned()
                    .map(card),
            ),
            harness::Query::Threads { agent, .. } => {
                let mut threads: Vec<ThreadRow> = net
                    .threads
                    .iter()
                    .filter(|thread| thread.agent == agent)
                    .cloned()
                    .collect();
                threads.sort_by_key(|thread| u64::MAX - thread.id);
                harness::Reply::Threads(page(threads))
            }
            harness::Query::Thread { thread } => {
                harness::Reply::Thread(net.threads.iter().find(|row| row.id == thread).cloned())
            }
            harness::Query::Frames { thread, .. } => harness::Reply::Frames(page(
                net.frames
                    .iter()
                    .filter(|(id, _)| *id == thread)
                    .map(|(_, frame)| frame.clone())
                    .collect(),
            )),
            harness::Query::Calls { thread, .. } => harness::Reply::Calls(page(
                net.calls
                    .iter()
                    .filter(|call| call.thread == thread)
                    .cloned()
                    .collect(),
            )),
            harness::Query::HeldInputs {
                thread,
                page: asked,
            } => harness::Reply::HeldInputs(rows(
                net.held
                    .iter()
                    .filter(|(id, _)| *id == thread)
                    .map(|(_, body)| body.clone())
                    .take(asked.limit() as usize)
                    .collect(),
            )),
            harness::Query::ThreadAt { agent, place } => harness::Reply::Thread(
                net.threads
                    .iter()
                    .filter(|row| row.agent == agent && row.place == place)
                    .max_by_key(|row| row.id)
                    .cloned(),
            ),
            harness::Query::WithheldFrames { thread, .. } => harness::Reply::WithheldFrames(rows(
                net.withheld
                    .iter()
                    .filter(|(id, _)| *id == thread)
                    .map(|(_, withheld)| *withheld)
                    .collect(),
            )),
            harness::Query::Context { thread, .. } => harness::Reply::Context(
                net.contexts
                    .iter()
                    .find(|(id, _)| *id == thread)
                    .map(|(_, report)| report.clone()),
            ),
            harness::Query::ReplyForming { thread } => {
                let mut forming = net.partials.iter().filter(|(id, _)| *id == thread);
                harness::Reply::ReplyForming(forming.next().map(|_| net.reply))
            }
            harness::Query::PartialSince { .. } if net.is_for_others => {
                harness::Reply::PartialSince(None)
            }
            harness::Query::PartialSince { thread, after, .. } => {
                let fresh = |piece: &&harness::Piece| {
                    (after.as_ref()).is_none_or(|after| piece.seq > after.seq)
                };
                let pieces: Vec<_> = net.pieces.iter().filter(fresh).cloned().collect();
                harness::Reply::PartialSince(net.partials.iter().find(|(id, _)| *id == thread).map(
                    |(_, partial)| harness::PartialDelta {
                        reply: net.reply,
                        head: partial.clone(),
                        pieces: harness::PageResponse {
                            height: 0,
                            items: pieces,
                            next: None,
                        },
                    },
                ))
            }
            harness::Query::LiveFeeds { conversations } => {
                let mut heard = net.heard.clone();
                heard.retain(|feed| conversations.contains(&feed.conversation));
                harness::Reply::LiveFeeds(heard.iter().map(abi::open::Open::of).collect())
            }
            harness::Query::Partial { thread } => harness::Reply::Partial(
                net.partials
                    .iter()
                    .find(|(id, _)| *id == thread)
                    .map(|(_, partial)| partial.clone()),
            ),
            harness::Query::Topic { thread } => harness::Reply::Topic(
                net.topics
                    .iter()
                    .find(|(id, _)| *id == thread)
                    .map(|(_, topic)| topic.clone()),
            ),
            harness::Query::Usage {
                agent, from, to, ..
            } => harness::Reply::Usage(harness::UsagePage {
                records: page(
                    net.usage
                        .iter()
                        .filter(|r| r.agent == agent)
                        .filter(|r| r.time >= from)
                        .filter(|r| r.time < to)
                        .cloned()
                        .collect(),
                ),
                history_complete: true,
            }),
            harness::Query::UsageHours { from, to, .. } => {
                harness::Reply::UsageHours(page(tokens::hours(&net.usage, from, to)))
            }
            harness::Query::UsageStretches { from, to, step, .. } => {
                let summed = tokens::stretches(&net.usage, (from, to), step);
                harness::Reply::UsageStretches(rows(summed))
            }
            harness::Query::UsageThreadHours {
                agent, from, to, ..
            } => {
                harness::Reply::UsageThreadHours(page(tokens::threads(&net.usage, agent, from, to)))
            }
            harness::Query::UsageStats {
                agent,
                from,
                to,
                facets,
                step,
                page: asked,
                ..
            } => {
                let mut rows = usage_stats(&net.usage, agent, from, to, facets, step);
                let limit = asked.limit.map_or(HARNESS_LISTED, |limit| limit as usize);
                let next = (rows.len() > limit).then(|| vec![1]);
                rows.truncate(limit);
                harness::Reply::UsageStats(harness::UsageStats {
                    rows: harness::PageResponse {
                        height: 1,
                        items: rows,
                        next,
                    },
                    complete: true,
                })
            }
            harness::Query::UsageNames {
                agent,
                from,
                to,
                facets,
                ..
            } => {
                let rows = usage_stats(&net.usage, agent, from, to, facets, None);
                let named: std::collections::BTreeSet<harness::UsageFacet> =
                    rows.into_iter().map(|row| row.facet).collect();
                harness::Reply::UsageNames(harness::UsageNames {
                    facets: named.into_iter().collect(),
                    next: None,
                })
            }
            harness::Query::UsageSums { sums, .. } => {
                let rows = sums.into_iter().map(|sum| usage_sum(&net.usage, sum));
                harness::Reply::UsageStats(harness::UsageStats {
                    rows: page(rows.collect()),
                    complete: true,
                })
            }
            harness::Query::UsageCalls {
                agent,
                from,
                to,
                facet,
                ..
            } => {
                let mut records: Vec<harness::UsageRecord> = net
                    .usage
                    .iter()
                    .filter(|r| r.agent == agent && r.time >= from && r.time < to)
                    .filter(|r| {
                        facet
                            .as_ref()
                            .is_none_or(|facet| harness::UsageFacet::of(r).contains(facet))
                    })
                    .cloned()
                    .collect();
                records.sort_by_key(|record| {
                    std::cmp::Reverse((record.time, record.conversation, record.event))
                });
                harness::Reply::UsageCalls(harness::UsagePage {
                    records: page(records),
                    history_complete: true,
                })
            }
            harness::Query::Tally { thread } => {
                let mut tally = harness::Tally::default();
                for (_, frame) in net.frames.iter().filter(|(id, _)| *id == thread) {
                    tally.count(&frame.body);
                }
                harness::Reply::Tally(tally)
            }
            harness::Query::FramesFrom {
                thread,
                from,
                page: asked,
            } => {
                let read = asked.after.as_ref().map_or(0, |seq| seq[0].into());
                let mut span: Vec<Frame> = net
                    .frames
                    .iter()
                    .filter(|(id, frame)| *id == thread && frame.seq >= from.max(read + 1))
                    .map(|(_, frame)| frame.clone())
                    .take(asked.limit.map_or(usize::MAX, |limit| limit as usize))
                    .collect();
                let is_cut_short = net.frames_a_page.is_some_and(|most| span.len() > most);
                span.truncate(net.frames_a_page.unwrap_or(usize::MAX));
                let last = span.last().filter(|_| is_cut_short);
                let next = last.map(|frame| vec![frame.seq as u8]);
                harness::Reply::Frames(harness::PageResponse { next, ..page(span) })
            }
            harness::Query::Gists {
                thread,
                from,
                page: asked,
            } => {
                let after = net.frames.iter();
                let after = after.filter(|(id, frame)| *id == thread && frame.seq >= from);
                let gists = after.map(|(_, frame)| gist(&net, thread, frame));
                harness::Reply::Gists(page(gists.take(asked.limit() as usize).collect()))
            }
            harness::Query::Call { thread, call } => harness::Reply::Call(
                net.calls
                    .iter()
                    .find(|row| row.thread == thread && row.id == call)
                    .cloned(),
            ),
            harness::Query::Bookings { .. } => harness::Reply::Bookings(page(Vec::new())),
            harness::Query::Booking { .. } => harness::Reply::Booking(None),
            harness::Query::ThreadCard { thread } => {
                let row = net.threads.iter().find(|row| row.id == thread);
                let setup =
                    row.and_then(|row| net.setups.iter().find(|setup| setup.agent == row.agent));
                let card = setup.cloned().map(card);
                harness::Reply::Agent(card.map(|setup| kept_card(&net, thread, setup)))
            }
            harness::Query::SessionNumbers {
                agent,
                status,
                page: asked,
            } => {
                let listed = sessions_of(&net, agent, status, &asked);
                harness::Reply::SessionNumbers(harness::PageRows {
                    items: (listed.items.iter())
                        .map(|session| session.row.id)
                        .collect(),
                    next: listed.next,
                })
            }
            harness::Query::SessionRows {
                of: harness::SessionsOf::Named { conversations },
                ..
            } => {
                let rows = conversations.iter().filter_map(|named| {
                    let row = net.threads.iter().find(|row| row.id == *named)?;
                    let error = net.failing.iter().find(|error| error.thread == row.id);
                    Some(harness::SessionRow {
                        session: session_of(&net, row),
                        bound: net.bound.contains(&row.id),
                        error: error.cloned(),
                    })
                });
                harness::Reply::SessionRows(page(rows.collect()))
            }
            harness::Query::AgentNow { agent } => {
                harness::Reply::AgentNow(abi::open::Open::of(&now_of(&net, agent)))
            }
            harness::Query::UnderWay { thread, .. } => harness::Reply::UnderWay(page(
                net.under_way
                    .iter()
                    .filter(|row| row.conversation == Some(thread))
                    .cloned()
                    .collect(),
            )),
            harness::Query::LastTurn { .. } => harness::Reply::LastTurn(None),
            harness::Query::ModelChange { .. } => harness::Reply::ModelChange(None),
            harness::Query::Holds { thread, .. } => {
                let held = net.holdings.iter().filter(|(of, _)| *of == thread);
                harness::Reply::Holds(rows(
                    held.map(|(_, item)| abi::open::Open::of(item)).collect(),
                ))
            }
            harness::Query::BoundPlaces { conversation, .. } => {
                let opened = net
                    .threads
                    .iter()
                    .find(|row| row.id == conversation)
                    .and_then(channel_of);
                harness::Reply::BoundPlaces(Some(harness::BoundPlaces {
                    opened: opened.and_then(|room| harness::Place::at(&room, None).ok()),
                    added: page(Vec::new()),
                }))
            }
            harness::Query::WokenBy { thread, .. } => {
                let wakes = net.wakes.iter().filter(|(woken, _)| *woken == thread);
                harness::Reply::WokenBy(rows(wakes.map(|(_, wake)| wake.clone()).collect()))
            }
            harness::Query::AtWork { .. } => {
                let goes_on = |row: &ThreadRow| {
                    let turns = net.turns.iter().map(|turn| turn.conversation);
                    let mut going = turns.chain(net.between_asks.iter().copied());
                    going.any(|id| id == row.id)
                };
                let works = net.threads.iter().filter(|row| !row.closed);
                let works = works.filter(|row| row.asking != Asking::Idle || goes_on(row));
                let works = works.map(|row| {
                    let topic = net.topics.iter().find(|(id, _)| *id == row.id);
                    abi::open::Open::of(&harness::WorkNow {
                        conversation: row.id,
                        agent: row.agent,
                        place: channel_of(row)
                            .and_then(|room| harness::Place::at(&room, None).ok()),
                        topic: topic.map(|(_, topic)| topic.clone()),
                        asked: None,
                    })
                });
                harness::Reply::AtWork(rows(works.collect()))
            }
            harness::Query::Route { .. } => harness::Reply::Route(None),
            harness::Query::Routes { .. } => harness::Reply::Routes(page(Vec::new())),
            harness::Query::Answerers { .. } => harness::Reply::Answerers(page(Vec::new())),
            harness::Query::MayStart { agent, account } => harness::Reply::MayStart(
                net.starters.contains(&account)
                    || (net.setups.iter())
                        .any(|setup| (setup.agent, setup.manager) == (agent, account)),
            ),
            harness::Query::Setups { .. } => {
                let cards = cards_of(&net);
                let setups = cards.into_iter().map(|card| {
                    let listed: harness::ListedSetup = card.setup.into();
                    abi::open::Open::of(&listed)
                });
                harness::Reply::Setups(rows(setups.collect()))
            }
            harness::Query::FinalError { thread } => harness::Reply::FinalError(
                (net.failing.iter())
                    .find(|error| error.thread == thread)
                    .cloned(),
            ),
            harness::Query::AllFinalErrors { .. } => {
                harness::Reply::FinalErrors(page(net.failing.clone()))
            }
            harness::Query::OpenedAt { conversations, .. } => {
                let places = net
                    .threads
                    .iter()
                    .filter(|row| conversations.contains(&row.id))
                    .map(|row| harness::ThreadPlace {
                        conversation: row.id,
                        agent: row.agent,
                        channel: channel_of(row),
                    });
                harness::Reply::OpenedAt(rows(places.collect()))
            }
            harness::Query::StandingOf { conversations, .. } => {
                let open = net
                    .threads
                    .iter()
                    .filter(|row| conversations.contains(&row.id) && !row.closed);
                let standing = open.map(|row| stands(&net, row));
                harness::Reply::BoundHere(page(standing.collect()))
            }
            harness::Query::StandingAt { links, .. } => {
                let open = net.threads.iter().filter(|row| !row.closed);
                let there = open.filter_map(|row| {
                    let link = task_link(row).filter(|link| links.contains(link))?;
                    Some((link, stands(&net, row)))
                });
                harness::Reply::StandingAt(page(there.collect()))
            }
            harness::Query::LinksOf { conversations, .. } => {
                let of = net.threads.iter().filter(|_| net.runs_task);
                let of = of.filter(|row| conversations.contains(&row.id));
                let links = of.filter_map(|row| Some((row.id, task_link(row)?)));
                harness::Reply::LinksOf(rows(links.collect()))
            }
            harness::Query::Moments {
                thread,
                kinds,
                page: asked,
            } => {
                let moments = kept::moments(&net, thread, &kinds, &asked);
                harness::Reply::Moments(kept::when_noted(&net, thread, moments))
            }
            harness::Query::StepsAt { thread, times } => {
                let steps = kept::steps_at(&net, thread, &times);
                harness::Reply::StepsAt(kept::when_noted(&net, thread, steps))
            }
            harness::Query::CallEnd { thread, call } => {
                let end = kept::call_end(&net, thread, &call);
                harness::Reply::CallEnd(kept::when_noted(&net, thread, end))
            }
            harness::Query::WaitsOnProvider { conversations } => {
                let unanswered = net
                    .unanswered
                    .iter()
                    .filter(|id| conversations.contains(id));
                let waits = unanswered.map(|id| harness::ProviderWait {
                    conversation: *id,
                    provider: ANTHROPIC.into(),
                });
                let waits = waits.map(|wait| abi::open::Open::of(&wait));
                harness::Reply::WaitsOnProvider(waits.collect())
            }
            harness::Query::Serving { of } => {
                harness::Reply::Serving(serving(&net, of).as_ref().map(Open::of))
            }
            harness::Query::AccountsOf { provider } => {
                let is_answered = provider != TAKES_TURNS;
                harness::Reply::AccountsOf(is_answered.then(|| word_of(provider)))
            }
            harness::Query::TurnsNow { conversations } => {
                let turns = net.turns.iter();
                let asked = turns.filter(|turn| conversations.contains(&turn.conversation));
                harness::Reply::TurnsNow(asked.map(abi::open::Open::of).collect())
            }
            harness::Query::UsageByAgent { from, to, .. } => {
                let agents: std::collections::BTreeSet<u64> =
                    net.usage.iter().map(|record| record.agent).collect();
                let whole = harness::UsageFacets::Whole;
                let rows = agents.into_iter().filter_map(|agent| {
                    let row = usage_stats(&net.usage, agent, from, to, whole, None).pop()?;
                    Some(harness::AgentUsageStat {
                        agent,
                        stat: row.stat,
                    })
                });
                harness::Reply::UsageByAgent(harness::UsageByAgent {
                    rows: page(rows.collect()),
                    complete: true,
                })
            }
            harness::Query::ToolKinds { agent: SCOUT } => {
                let tools = [
                    ("forge_log", ToolKind::Looks),
                    ("chat_post", ToolKind::Writes),
                    ("bash", ToolKind::Runs),
                ];
                let tools = tools.map(|(name, kind)| {
                    abi::open::Open::of(&ToolOf {
                        name: name.into(),
                        kind: Some(kind),
                    })
                });
                harness::Reply::ToolKinds(tools.to_vec())
            }
            harness::Query::ToolKinds { .. } => harness::Reply::ToolKinds(Vec::new()),
            harness::Query::ProviderModels { provider, .. } => {
                let provider = word_of(provider);
                let listed = net.listed.iter().filter(|(of, ..)| *of == provider);
                let listed = listed.map(|(_, id, name)| harness::ProviderModel {
                    provider: provider.clone(),
                    id: (*id).into(),
                    name: (*name).into(),
                });
                harness::Reply::ProviderModels(page(listed.collect()))
            }
            harness::Query::Prices { .. } => harness::Reply::Prices(rows(net.prices.clone())),
            harness::Query::ConversationModels { agent, .. } => {
                let theirs = |kept: &&harness::ConversationModel| {
                    let row = net.threads.iter().find(|row| row.id == kept.thread);
                    row.is_some_and(|row| row.agent == agent)
                };
                let kept = net.kept.iter().filter(theirs).cloned();
                harness::Reply::ConversationModels(page(kept.collect()))
            }
            other => panic!("unexpected harness query: {other:?}"),
        })
    };
    let shared = net.clone();
    let answers = Rc::new(move |query: harness::Query| {
        let holds = shared.borrow().holds;
        let is_held = holds.is_some_and(|holds| holds(&query));
        (!is_held).then(|| answers(query))
    });
    let its_own = answers.clone();
    cx.host()
        .handle_or_hold::<Query<harness::Harness>>(move |query| its_own(query));
    cx.host().fills(agents_trait::NAME, Some(harness::PROGRAM));
    cx.host().fills(abi::role::PROGRAMS, Some("acme/settings"));
    let keeps_rooms = harness_contract::rooms::ROWS;
    cx.host().fills(rooms_trait::NAME, Some(keeps_rooms));
    cx.host()
        .handle_or_hold::<Query<agents_trait::Asked>>(move |asked| {
            by_trait::answers(asked, |query| answers(query))
        });
    let shared = net.clone();
    cx.host()
        .handle::<Query<notifications_trait::Asked>>(move |query| match query {
            notifications_trait::Query::Asks { .. } => {
                Ok(waiting_on_the_reader(shared.borrow().due.clone()))
            }
            query => panic!("unexpected question of the notices: {query:?}"),
        });
    let shared = net.clone();
    cx.host().handle::<Query<Identity>>(move |query| {
        let net = shared.borrow();
        let managed = matches!(
            &query,
            identity_role::Query::Find {
                which: identity_role::Which::ManagedBy(_),
                ..
            }
        );
        let refused = net.refuses_managed && managed;
        if refused {
            return Err(view::host::Error::new(
                "unavailable",
                "could not read the managed accounts",
            ));
        }
        let accounts: Vec<identity_role::Known> = (net.accounts.iter())
            .map(|account| known(&net, account))
            .collect();
        Ok(identity_role::mock::found(&accounts, &query)
            .or_else(|| identity_role::mock::held(&net.accounts, &query))
            .unwrap_or_else(|| panic!("unexpected query: {query:?}")))
    });
    cx.host()
        .handle::<Submit<access_role::Contract>>(|_| Ok(applied(Vec::new())));
    cx.host()
        .handle::<Submit<harness::Harness>>(|_| Ok(applied(Vec::new())));
    let shared = net.clone();
    cx.host()
        .handle::<Query<ownership_role::Contract>>(move |query| {
            let net = shared.borrow();
            Ok(match query {
                ownership_role::Query::Rule {
                    of: ownership_role::Of::Item { program, key },
                    ..
                } => {
                    let mut guarded = net.setups.iter().filter(|_| !net.files_are_open);
                    let managed = guarded.find(|setup| {
                        program == files_trait::NAME && key == files_trait::item(&setup.path)
                    });
                    let rule = managed.map(|setup| Open::of(&managers_alone(setup.manager)));
                    ownership_role::Reply::Rule(rule)
                }
                ownership_role::Query::Policies { .. } => {
                    ownership_role::Reply::Policies(page(Vec::new()))
                }
                query => panic!("unexpected ownership query: {query:?}"),
            })
        });
    cx.host()
        .handle::<Submit<ownership_role::Contract>>(|_| Ok(applied(Vec::new())));
    let shared = net.clone();
    cx.host()
        .handle::<Query<programs_role::Contract>>(move |query| {
            let net = shared.borrow();
            Ok(match query {
                programs_role::Query::Roles => programs_role::Reply::Roles(abi::Roles::from_iter(
                    [(abi::role::ACCESS, "access")],
                )),
                programs_role::Query::Program(name)
                    if name == harness::PROGRAM || name == net.harness_runs_as =>
                {
                    programs_role::Reply::Program {
                        height: 1,
                        entry: Some(programs_role::Entry {
                            code: abi::BlobId::Sha256([8; 32]),
                            program: net.harness_runs_as.to_owned(),
                            params: Vec::new(),
                        }),
                    }
                }
                programs_role::Query::Program(name) => programs_role::Reply::Program {
                    height: 1,
                    entry: match name.as_str() {
                        ASKS_MODELS if net.account_glance.is_some() => Some(PROVIDER_CODE),
                        forge::PROGRAM => Some(FORGE_CODE),
                        task::PROGRAM if net.runs_task => Some(TASK_CODE),
                        TAKES_TURNS => Some(ADAPTER_CODE),
                        _ => None,
                    }
                    .map(|code| programs_role::Entry {
                        code: abi::BlobId::Sha256(code),
                        program: name,
                        params: Vec::new(),
                    }),
                },
                programs_role::Query::Names { .. } => programs_role::Reply::Names(Vec::new()),
                programs_role::Query::Renames(_) => programs_role::Reply::Renames(Vec::new()),
                query => panic!("unexpected programs query: {query:?}"),
            })
        });
    let shared = net.clone();
    let asks_models = (!net.borrow().runs_no_model).then_some(ASKS_MODELS);
    cx.host().fills(harness_provider_trait::NAME, asks_models);
    cx.host()
        .handle::<Query<harness_provider_trait::Asked>>(move |query| {
            let net = shared.borrow();
            Ok(match query {
                harness_provider_trait::Query::Providers { .. } => {
                    let held: BTreeSet<&String> = net.models.iter().collect();
                    let known = held.into_iter().filter_map(|held| known_of(&net, held));
                    harness_provider_trait::Reply::Providers(known.collect())
                }
                harness_provider_trait::Query::Through => {
                    harness_provider_trait::Reply::Through(Some(WORKS_THROUGH.into()))
                }
                harness_provider_trait::Query::Of { asker: Some(_), .. } if net.fails_at_plans => {
                    return Err(Error::new("trap", "acp stopped"));
                }
                harness_provider_trait::Query::Of { provider, asker } => {
                    let known = match provider == TAKES_TURNS {
                        true => Some(takes_turns(&net, asker)),
                        false => known_of(&net, &provider),
                    };
                    harness_provider_trait::Reply::Provider(known)
                }
                other => panic!("unexpected model query: {other:?}"),
            })
        });
    let shared = net.clone();
    cx.host().handle::<Query<rooms_trait::Asked>>(move |query| {
        let net = shared.borrow();
        Ok(match query {
            rooms_trait::Query::Named {
                starts,
                by: rooms_trait::By::Name,
                page: asked,
            } => {
                let starts = starts.to_lowercase();
                let found = net.rooms.iter().filter(|(_, name)| {
                    let name = name.to_lowercase();
                    name.split(' ').any(|word| word.starts_with(&starts))
                });
                let after = asked.after.clone().unwrap_or_default();
                let limit = asked.limit() as usize;
                let rows: Vec<_> = found
                    .filter(|(id, _)| id.as_bytes() > &after[..])
                    .take(limit + 1)
                    .map(|(id, name)| rooms_trait::RoomName {
                        id: id.clone(),
                        name: name.clone(),
                    })
                    .collect();
                let last = rows.get(limit.wrapping_sub(1));
                let next = last.filter(|_| rows.len() > limit);
                rooms_trait::Reply::Rooms(::store::PageRows {
                    next: next.map(|room| room.id.clone().into_bytes()),
                    items: rows.into_iter().take(limit).collect(),
                })
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<Query<chat_contract::Contract>>(|query| match query {
            chat_contract::Query::Channel { .. } => Ok(chat_contract::Reply::Channel(None)),
            other => panic!("unexpected query: {other:?}"),
        });
    let shared = net.clone();
    cx.host().handle::<Query<files_trait::Asked>>(move |query| {
        let net = shared.borrow();
        Ok(match query {
            files_trait::Query::Stat { path, .. } if !path.starts_with('/') => {
                return Err(view::host::Error::new(
                    program::code::INVALID_INPUT,
                    format!("{path:?} is not absolute: a path starts with /"),
                ));
            }
            files_trait::Query::Held { file, .. } => files_trait::Reply::Held(
                paths_of(&net)
                    .find(|path| object_of(path) == file)
                    .and_then(|path| {
                        let len = text_at(&net, path)?.len() as u64;
                        Some(files_trait::Held {
                            size: len,
                            meta: Default::default(),
                            sealed: false,
                            pieces: vec![files_trait::Piece {
                                blob: chunk_of(path),
                                len,
                            }],
                        })
                    }),
            ),
            files_trait::Query::Read { path, offset, .. } => {
                let Some(text) = text_at(&net, &path) else {
                    return Err(view::host::Error::new(
                        program::code::NOT_FOUND,
                        format!("no file at {path}"),
                    ));
                };
                files_trait::Reply::Contents(files_trait::Contents {
                    snapshot: Snapshot::named(SNAPSHOT),
                    bytes: text.as_bytes()[offset as usize..].to_vec(),
                    ends: true,
                })
            }
            files_trait::Query::Stat { path, .. } => {
                files_trait::Reply::Stood(files_trait::Stood {
                    snapshot: Some(Snapshot::named(SNAPSHOT)),
                    entry: text_at(&net, &path)
                        .is_some()
                        .then(|| files_trait::EntryInfo {
                            path: path.clone(),
                            node: files_trait::Node::File {
                                file: object_of(&path),
                                size: 0,
                                exec: net.files_stand_with.0,
                            },
                            meta: net.files_stand_with.1.clone(),
                        }),
                })
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
    let shared = net.clone();
    cx.host().handle::<view::methods::BlobGet>(move |id| {
        let net = shared.borrow();
        let held = paths_of(&net).find_map(|path| {
            let text = text_at(&net, path)?;
            let named = |blob: BlobId| view::pictures::blob_get_id(&blob) == id;
            match () {
                () if named(chunk_of(path)) => Some(text.into_bytes()),
                () => None,
            }
        });
        Ok(held.or_else(|| Some(b"\x89PNG\r\n\x1a\nface".to_vec())))
    });
    let shared = net.clone();
    cx.host()
        .handle::<Query<resource_trait::Asked>>(move |query| {
            Ok(is_called(&shared.borrow(), query))
        });
    match net.borrow().runs_task {
        true => conversation::task_answers(&cx, &net),
        false => labels_and_glances(&cx, &net),
    }
    let status = NodeStatus {
        height: TIP.height,
        block_time_ms: TIP.block_ms,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, TIP.time);
    open(&mut cx);
    cx.host().stream::<HostSession>().send(Session {
        account: Some(me),
        chain_id: "garage#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    (cx, net)
}

fn written(cx: &TestAppContext, key: &str) -> Vec<String> {
    written_in(cx.node(key))
}

fn written_in(node: &view::wire::Node) -> Vec<String> {
    fn gather(node: &view::wire::Node, said: &mut Vec<String>) {
        match node.text() {
            Some(text) => said.push(text.to_owned()),
            None => (node.children().iter()).for_each(|child| gather(child, said)),
        }
    }
    let mut said = Vec::new();
    gather(node, &mut said);
    said
}

fn presses(cx: &mut TestAppContext, keys: &[&str]) {
    for key in keys {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
}

fn opens_the_conversation(cx: &mut TestAppContext) {
    presses(cx, &["agent-12", "agent-tab-conversations", "thread-7"]);
}

fn opens_its_usage(cx: &mut TestAppContext) {
    match cx.find("thread-actions").is_some() {
        true => presses(cx, &["thread-actions", "thread-sheet-usage"]),
        false => presses(cx, &["conversation-usage"]),
    }
}

#[test]
fn the_list_shows_each_agent_with_its_state() {
    let (cx, _) = seated(Net::default(), EDDY);
    for text in [
        "My agents",
        "Scout",
        "Working",
        &format!("in #general · waiting for the model {}", since()),
        // the newest block came five minutes after the threads last moved
        "5m ago",
        "Other agents",
        "Atlas",
        "Idle",
        "last in #deploys",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(cx.has_text("Pager"));
    assert!(cx.has_text("Runs elsewhere"));
    for gone in ["Not run here", "Continue"] {
        assert!(!cx.has_text(gone), "{gone}: {:?}", cx.texts());
    }
}

#[test]
fn a_name_in_the_list_of_agents_has_its_line_to_itself() {
    use view::wire::Node;
    fn says(node: &Node, words: &str) -> bool {
        let is_said = matches!(node, Node::Text(_)) && format!("{node:?}").contains(words);
        is_said || node.children().iter().any(|child| says(child, words))
    }
    fn is_named_beside(node: &Node, words: [&str; 2], name: &str) -> Option<bool> {
        if !words.iter().all(|words| says(node, words)) {
            return None;
        }
        let mut within = node.children().iter();
        let within = within.find_map(|child| is_named_beside(child, words, name));
        within.or_else(|| Some(says(node, name)))
    }
    let (cx, _) = seated(Net::default(), EDDY);
    let row = cx.node(&format!("agent-{SCOUT}"));
    let is_named_there = is_named_beside(row, ["Working", "in #general"], "Scout");
    assert_eq!(is_named_there, Some(false));
}

#[test]
fn a_busy_thread_with_held_input_is_working_and_shows_what_waits() {
    let mut net = Net::default();
    net.threads[0].held = 2;
    net.held = vec![
        (
            7,
            Body::Post {
                author: Principal::Account(ADA),
                text: "Is the rollback done?\nmore".into(),
            },
        ),
        (
            7,
            Body::Post {
                author: Principal::Account(EDDY),
                text: "Still there?".into(),
            },
        ),
    ];
    let (mut cx, _) = seated(net, EDDY);
    assert!(cx.has_text("Working"), "{:?}", cx.texts());
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    for text in [
        "Working",
        "Waiting for the model · 2 messages waiting",
        "Waiting · they follow when the turn ends",
        "Is the rollback done?",
        "Still there?",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text("Stuck"), "{:?}", cx.texts());
}

fn streaming() -> Partial {
    Partial {
        wire: Wire::AnthropicMessages,
        model: "claude-sonnet-5-5".into(),
        said: vec![
            Said::Thinking {
                text: "The log names the deploy".into(),
                signature: "sig".into(),
            },
            Said::Text("The slowdown began with".into()),
            Said::ToolUse {
                id: "toolu_02".into(),
                name: "forge_log".into(),
                input: r#"{"repo":"pay"#.into(),
            },
        ],
        forming: Forming::Kept { index: 2 },
        stop: None,
        usage: Usage::default(),
        next_seq: 14,
        flow: Flow::Open,
    }
}

#[test]
fn a_window_not_learned_yet_shows_the_tokens_alone() {
    let mut net = Net::default();
    net.setups[0] = setup(SCOUT, "Scout", EDDY, Window::Unasked);
    let (mut cx, _) = seated(net, EDDY);
    presses(&mut cx, &["agent-12", "agent-tab-setup"]);
    assert!(cx.has_text("not asked yet"), "{:?}", cx.texts());
    presses(&mut cx, &["agent-tab-conversations", "thread-7"]);
    opens_its_usage(&mut cx);
    assert!(cx.has_text("72,140 tokens"), "{:?}", cx.texts());
    assert!(cx.has_text("0 summaries"), "{:?}", cx.texts());
}

#[test]
fn the_agent_tabs_move_with_the_arrows_as_a_click_moves_them() {
    let mut net = Net::default();
    net.setups[0] = setup(SCOUT, "Scout", EDDY, Window::Unasked);
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(!cx.interactivity("agent-tab-setup").aria.active_descendant);
    cx.simulate_focus("agent-tabs");
    cx.simulate_key_down("agent-tabs", "end");
    cx.run_until_parked();
    assert!(cx.interactivity("agent-tab-setup").aria.active_descendant);
    assert!(cx.has_text("not asked yet"), "{:?}", cx.texts());
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(
        cx.interactivity("agent-tab-conversations")
            .aria
            .active_descendant
    );
}

#[test]
fn close_and_take_back_are_the_managers_alone() {
    let (mut cx, _) = seated(Net::default(), ADA);
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    assert!(cx.has_text("Scout"), "{:?}", cx.texts());
    assert!(cx.find("agent-more").is_none());
    assert!(cx.find("agent-edit").is_none());
    presses(&mut cx, &["thread-7"]);
    opens_its_usage(&mut cx);
    assert!(cx.has_text("#general · 7"), "{:?}", cx.texts());
    assert!(cx.find("thread-close").is_none());

    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host()
        .handle::<Submit<harness::Harness>>(|_| Ok(applied(Vec::new())));
    identity_takes(&cx);
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    presses(&mut cx, &["thread-close"]);
    assert!(
        cx.has_text("Close this conversation? It is the agent's current one, so the next message to the agent opens a new conversation with fresh context."),
        "{:?}",
        cx.texts()
    );
    presses(&mut cx, &["thread-close-confirm", "used-back", "agent-12"]);
    from_menu(&mut cx, "remove");
    assert_eq!(
        cx.host().requests::<Submit<harness::Harness>>(),
        [harness::Op::Close { thread: 7 }]
    );
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [taken_back(SCOUT)]
    );
    assert!(cx.has_text("My agents"), "{:?}", cx.texts());
}

/// The node's answer to a write it predicts applies, carrying the program's `output`.
fn applied(output: Vec<u8>) -> Submitted {
    Submitted::Applied {
        frame: [0; 32],
        until: 0,
        output,
    }
}

fn runs(path: &str) -> identity_role::Change {
    identity_role::Change::Script(Some(identity_role::Script {
        calls: harness::PROGRAM.into(),
        config: path.into(),
    }))
}

fn made_agent(name: &str, changes: Vec<identity_role::Change>) -> identity_role::Op {
    identity_role::Op::MakeAgent {
        name: name.into(),
        manager: None,
        changes,
    }
}

fn set(account: u64, changes: Vec<identity_role::Change>) -> identity_role::Op {
    identity_role::Op::SetAccount { account, changes }
}

fn taken_back(account: u64) -> identity_role::Op {
    set(account, vec![identity_role::Change::Script(None)])
}

/// Answers identity's ops as identity would: `MakeAgent` with the new account's number.
fn identity_takes(cx: &TestAppContext) {
    cx.host().handle::<Submit<Identity>>(|op| match op {
        identity_role::Op::MakeAgent { .. } => Ok(applied(view::methods::encode(&ROVER))),
        _ => Ok(applied(Vec::new())),
    });
}

fn from_menu(cx: &mut TestAppContext, item: &str) {
    open_menu(cx);
    cx.simulate_click(&format!("agent-menu/{item}"));
    cx.run_until_parked();
}

fn open_menu(cx: &mut TestAppContext) {
    cx.simulate_click("agent-more");
    cx.run_until_parked();
    cx.simulate_bounds("agent-menu-anchor", (20., 100.), (80., 32.));
    cx.run_until_parked();
    cx.assert_anchored("agent-menu", view::wire::Anchor::TopLeft, [20., 136.]);
}

fn files_take(cx: &TestAppContext) {
    cx.host()
        .handle::<Submit<files_trait::Asked>>(|_| Ok(applied(Vec::new())));
}

/// The id the fake host answers a put chunk with: its bytes folded into
/// 32, so a commit names the bytes that were put, not just any chunk.
fn held_as(bytes: &[u8]) -> [u8; 32] {
    let mut id = [0; 32];
    for (at, byte) in bytes.iter().enumerate() {
        id[at % 32] ^= byte;
    }
    id
}

fn edit_of(path: &str, config: &Config, base: Option<BlobId>, message: String) -> files_trait::Op {
    put_of(path, &config.write(&provided()), base, message)
}

/// The commit that makes an agent's file and keeps it to whoever puts it.
fn new_of(path: &str, config: &Config) -> files_trait::Op {
    let text = config.write(&adapted());
    let put = put_of(path, &text, Some(SNAPSHOT), "Configure agent Rover".into());
    kept_as(put, path)
}

/// The same commit, which keeps the file to whoever puts it as well.
fn kept_as(op: files_trait::Op, path: &str) -> files_trait::Op {
    let files_trait::Op::Commit(mut commit) = op;
    let path = path.to_owned();
    commit.changes.push(files_trait::Change::Keep { path });
    files_trait::Op::Commit(commit)
}

fn put_of(path: &str, text: &str, base: Option<BlobId>, message: String) -> files_trait::Op {
    files_trait::Op::Commit(files_trait::Commit {
        base: base.map(Snapshot::named),
        message,
        changes: vec![files_trait::Change::Put {
            path: path.into(),
            exec: false,
            meta: Default::default(),
            size: text.len() as u64,
            blobs: vec![BlobId::Sha256(held_as(text.as_bytes()))],
        }],
    })
}

fn managers_alone(manager: u64) -> ownership_role::Owned {
    let manager = ownership_role::Party::Account(manager);
    ownership_role::Owned {
        owner: manager.clone(),
        policy: 1,
        policy_owner: manager,
        name: "Only me".into(),
        write: ownership_role::Writers::Owner,
        retired: false,
        revision: 0,
        lets: Vec::new(),
    }
}

fn commits(cx: &TestAppContext) -> Vec<files_trait::Op> {
    cx.host().requests::<Submit<files_trait::Asked>>()
}

fn listed_as(path: &str, list: identity_role::Ownership) -> access_role::Op {
    access_role::Op::SetList {
        program: files_trait::NAME.into(),
        key: path.into(),
        to: access_role::Letting::Whole(Some(list)),
    }
}

fn kept(path: &str) -> access_role::Op {
    listed_as(path, identity_role::Ownership::Owner)
}

fn written_by(path: &str, to: ownership_role::Letting) -> ownership_role::Op {
    ownership_role::Op::LetWrite {
        program: files_trait::NAME.into(),
        key: files_trait::item(path),
        name: path.into(),
        to,
        like: None,
    }
}

fn answering(ownership: identity_role::Ownership) -> identity_role::Change {
    identity_role::Change::Answers(identity_role::Answering::Whole(ownership))
}

fn fill(cx: &mut TestAppContext) {
    cx.simulate_input("create-system", "Answer about deploys.");
    cx.simulate_input("create-model", SONNET);
    cx.simulate_click("create-provider-anthropic");
    cx.simulate_input("create-max-tokens", "8192");
}

fn rover() -> Config {
    Config {
        model: SONNET.into(),
        max_tokens: 8192,
        wait: None,
        thinking: None,
        server_tools: Vec::new(),
        listen: Vec::new(),
        compact_at: None,
        single_conversation: false,
        system: "Answer about deploys.".into(),
    }
}

#[test]
fn a_configuration_already_written_whole_is_not_written_again() {
    let net = Net {
        files: vec![(
            "/shared/agents/rover/agent.md".into(),
            rover().write(&adapted()),
        )],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    cx.simulate_click("create-answers-0");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let keep = files_trait::Change::Keep {
        path: "/shared/agents/rover/agent.md".into(),
    };
    let changes = commits(&cx)
        .into_iter()
        .map(|files_trait::Op::Commit(commit)| commit.changes);
    assert!(changes.eq([vec![keep]]), "{:?}", commits(&cx));
    let answers = answering(identity_role::Ownership::Owner);
    let changes = vec![runs("/shared/agents/rover/agent.md"), answers];
    let sent = cx.host().requests::<Submit<Identity>>();
    assert_eq!(sent, [made_agent("Rover", changes)]);
}

#[test]
fn the_create_flow_sends_its_ops_in_order() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    assert!(cx.has_text("1 account ready"), "{:?}", cx.texts());
    assert!(cx.has_text("1 account"), "{:?}", cx.texts());
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    cx.simulate_click("create-answers-0");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(
        commits(&cx),
        [new_of("/shared/agents/rover/agent.md", &rover())]
    );
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [made_agent(
            "Rover",
            vec![
                runs("/shared/agents/rover/agent.md"),
                answering(identity_role::Ownership::Owner),
            ]
        )]
    );
    assert_eq!(
        cx.host().requests::<Submit<access_role::Contract>>(),
        [kept("/shared/agents/rover/agent.md")]
    );
    let alone = ownership_role::Letting::Whole(ownership_role::Writers::Owner);
    assert_eq!(
        cx.host().requests::<Submit<ownership_role::Contract>>(),
        [written_by("/shared/agents/rover/agent.md", alone)]
    );
    assert_eq!(
        cx.host().requests::<Submit<harness::Harness>>(),
        [harness::Op::ListModels {
            provider: adapter_of(ANTHROPIC)
        }]
    );
    let steps = cx.host().requests::<view::methods::HostNavigate>();
    let Some(view::methods::Navigation::Replace(place)) = steps.last() else {
        panic!("Back leads past the form that was sent: {steps:?}");
    };
    assert!(place.starts_with(ROVER.to_string().as_bytes()));
}

#[test]
fn the_create_flow_lists_accounts_and_programs_it_answers() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    cx.simulate_click("create-answers-2");
    cx.simulate_input("create-accounts", "7, forge");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let listed = identity_role::Ownership::Listed(vec![
        identity_role::Party::Account(7),
        identity_role::Party::Program("forge".into()),
    ]);
    let changes = vec![runs("/shared/agents/rover/agent.md"), answering(listed)];
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [made_agent("Rover", changes)]
    );
}

#[test]
fn a_path_typed_in_the_form_is_the_one_committed_and_scripted() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    cx.simulate_input("create-path", "/home/Eddy/rover.md");
    fill(&mut cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(commits(&cx), [new_of("/home/Eddy/rover.md", &rover())]);
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [made_agent("Rover", vec![runs("/home/Eddy/rover.md")])]
    );
    assert_eq!(
        cx.host().requests::<Submit<access_role::Contract>>(),
        [kept("/home/Eddy/rover.md")]
    );
}

#[test]
fn a_refused_step_keeps_nothing_and_the_next_press_sends_the_whole_create_again() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    cx.host()
        .refuse::<Submit<files_trait::Asked>>("stale", "the file changed since the base snapshot");
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert!(
        cx.has_text("That didn’t go through: the file changed since the base snapshot"),
        "{:?}",
        cx.texts()
    );
    files_take(&cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(commits(&cx).len(), 2);
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [made_agent(
            "Rover",
            vec![runs("/shared/agents/rover/agent.md")]
        )],
        "the first press ended at the file"
    );
}

#[test]
fn a_create_on_a_network_that_runs_no_bulk_yet_says_so_and_makes_no_account() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    let why = cx.host().runs_no_bulk();
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let texts = cx.texts();
    assert!(texts.iter().any(|text| text.contains(&why)), "{texts:?}");
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
}

#[test]
fn a_prompt_alone_is_saved_on_a_network_that_runs_no_bulk_yet() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    files_take(&cx);
    cx.host().runs_no_bulk();
    editing_scout(&mut cx);
    cx.simulate_input("create-system", "You are Scout, on call.");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(commits(&cx).len(), 1);
    assert!(cx.find("create-next").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_create_with_no_answer_says_the_account_may_exist() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    files_take(&cx);
    cx.host().handle::<Submit<Identity>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [0; 32],
            until: 0,
        })
    });
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert!(
        cx.has_text(
            "This may have gone through: no answer came back. What you see is read again from the node. Look for the account before you create another."
        ),
        "{:?}",
        cx.texts()
    );
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
}

#[test]
fn a_create_link_continues_an_agent_at_its_configuration() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.host()
        .stream::<HostRoute>()
        .send(format!("create/{PAGER}"));
    cx.run_until_parked();
    assert!(cx.has_text("Run Pager here"), "{:?}", cx.texts());
    assert!(!cx.has_text("Create the account"), "{:?}", cx.texts());
    fill(&mut cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(commits(&cx).len(), 1);
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [set(PAGER, vec![runs("/shared/agents/pager/agent.md")])]
    );
}

#[test]
fn edit_commits_a_new_version_of_the_file_and_scripts_only_a_moved_path() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-edit");
    cx.run_until_parked();
    cx.simulate_input("create-system", "You are Scout, on call.");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let smaller = Config {
        system: "You are Scout, on call.".into(),
        ..config_of("Scout")
    };
    assert_eq!(
        commits(&cx),
        [edit_of(
            "/home/Eddy/agents/scout.md",
            &smaller,
            Some(SNAPSHOT),
            "Configure agent Scout (account 12)".into()
        )]
    );
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    assert!(
        cx.host()
            .requests::<Submit<access_role::Contract>>()
            .is_empty()
    );
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    assert!(
        cx.has_text("/home/Eddy/agents/scout.md"),
        "{:?}",
        cx.texts()
    );

    cx.simulate_click("agent-edit");
    cx.run_until_parked();
    cx.simulate_input("create-path", "/home/Eddy/scout.md");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(
        commits(&cx).last(),
        Some(&kept_as(
            edit_of(
                "/home/Eddy/scout.md",
                &config_of("Scout"),
                Some(SNAPSHOT),
                "Configure agent Scout (account 12)".into()
            ),
            "/home/Eddy/scout.md"
        )),
    );
    assert_eq!(
        cx.host().requests::<Submit<access_role::Contract>>(),
        [kept("/home/Eddy/scout.md")],
        "a moved file gets its own list"
    );
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [set(SCOUT, vec![runs("/home/Eddy/scout.md")])]
    );
}

fn editing_scout(cx: &mut TestAppContext) {
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-edit");
    cx.run_until_parked();
}

fn scout_told(system: &str) -> Net {
    let mut net = Net::default();
    if let Configured::Provided { config, .. } = &mut net.setups[0].configured {
        config.system = system.into();
    }
    net
}

#[test]
fn back_leads_to_a_form_only_while_it_is_the_one_that_was_left() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let limit = || Some(starting_team::ONBOARDING.max_tokens.to_string());
    let (mut cx, _) = seated(Net::default(), EDDY);
    let returns = cx.host().stream::<HostReturn>();
    let back_to = |cx: &mut TestAppContext, place: &str| {
        returns.send(place.into());
        cx.run_until_parked();
    };
    let leaves = |cx: &mut TestAppContext| {
        cx.host().stream::<HostRoute>().send("stats".to_owned());
        cx.run_until_parked();
        assert!(cx.find("create-system").is_none(), "{:?}", cx.texts());
    };
    let named = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    back_to(&mut cx, "create");
    assert_eq!(
        cx.field_text("create-max-tokens"),
        limit(),
        "none was begun"
    );
    leaves(&mut cx);
    editing_scout(&mut cx);
    assert_eq!(named(&cx), Some(Navigation::Visit("edit/12".into())));
    cx.simulate_input("create-system", "You are Scout, on call.");
    leaves(&mut cx);
    back_to(&mut cx, "edit/12");
    let system = cx.field_text("create-system");
    assert_eq!(system.as_deref(), Some("You are Scout, on call."));
    leaves(&mut cx);
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    assert_eq!(named(&cx), Some(Navigation::Visit("create".into())));
    cx.simulate_input("create-name", "Rover");
    leaves(&mut cx);
    back_to(&mut cx, "edit/12");
    assert!(cx.find("create-system").is_none(), "{:?}", cx.texts());
    assert!(cx.find("agent-name").is_some(), "{:?}", cx.texts());
    back_to(&mut cx, "create");
    assert_eq!(cx.field_text("create-name").as_deref(), Some("Rover"));
}

#[test]
fn a_prompt_being_edited_outlives_its_form_and_the_app_until_it_is_saved() {
    let written = "You are Scout, on call.";
    let (mut cx, _) = seated(Net::default(), EDDY);
    editing_scout(&mut cx);
    cx.simulate_input("create-system", written);
    cx.simulate_click("create-back");
    cx.run_until_parked();
    cx.simulate_click("agent-edit");
    cx.run_until_parked();
    assert_eq!(cx.field_text("create-system").as_deref(), Some(written));

    let mut cx = seated_after(&cx, scout_told("You are Scout, asleep."), EDDY);
    editing_scout(&mut cx);
    assert_eq!(cx.field_text("create-system").as_deref(), Some(written));
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let both = Config {
        system: "You are Scout, asleep. on call.".into(),
        ..config_of("Scout")
    };
    let message = "Configure agent Scout (account 12)".into();
    let saved = edit_of(&path_of(EDDY, "Scout"), &both, Some(SNAPSHOT), message);
    assert_eq!(commits(&cx), [saved], "both prompts stand in the file");

    let mut cx = seated_after(&cx, scout_told("You are Scout, awake."), EDDY);
    editing_scout(&mut cx);
    let stands = cx.field_text("create-system");
    assert_eq!(stands.as_deref(), Some("You are Scout, awake."));
}

#[test]
fn a_prompt_an_older_view_left_outlives_the_pane_it_was_opened_in_once() {
    let written = "You are Scout, on call.";
    let (mut older, _) = seated(Net::default(), EDDY);
    editing_scout(&mut older);
    older.simulate_input("create-system", written);
    older.run_until_parked();
    let left = older.snapshot().expect("the view is saved");
    let (once, _) = seated_in(TestAppContext::new(), Net::default(), EDDY, |cx| {
        cx.restore_dressed::<Agents>(&left, |agents| agents.prompts = Default::default())
            .expect("the view is back");
    });
    let mut cx = seated_after(&once, Net::default(), EDDY);
    editing_scout(&mut cx);
    assert_eq!(cx.field_text("create-system").as_deref(), Some(written));
}

#[test]
fn a_new_agents_prompt_is_kept_under_its_writer_until_the_form_is_cancelled() {
    let creating = |cx: &mut TestAppContext| {
        cx.simulate_click("agents-create");
        cx.run_until_parked();
    };
    let (mut cx, _) = seated(Net::default(), EDDY);
    creating(&mut cx);
    cx.simulate_input("create-system", "Answer about deploys.");
    cx.run_until_parked();

    let mut others = seated_after(&cx, Net::default(), ADA);
    creating(&mut others);
    assert_eq!(others.field_text("create-system").as_deref(), Some(""));

    let mut cx = seated_after(&cx, Net::default(), EDDY);
    creating(&mut cx);
    let kept = cx.field_text("create-system");
    assert_eq!(kept.as_deref(), Some("Answer about deploys."));
    cx.simulate_click("create-cancel");
    cx.run_until_parked();

    let mut cx = seated_after(&cx, Net::default(), EDDY);
    creating(&mut cx);
    assert_eq!(cx.field_text("create-system").as_deref(), Some(""));
}

#[test]
fn an_edit_sends_who_may_change_the_file_and_whom_it_answers_only_when_they_change() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-edit");
    cx.run_until_parked();
    // the form opens at the lists the agent has: its manager alone for both
    cx.simulate_click("create-changers-0");
    cx.simulate_click("create-answers-0");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<access_role::Contract>>()
            .is_empty()
    );

    cx.simulate_click("agent-edit");
    cx.run_until_parked();
    cx.simulate_click("create-changers-1");
    cx.simulate_input("create-changers-listed", "8");
    cx.simulate_click("create-answers-1");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<access_role::Contract>>(),
        [listed_as(
            "/home/Eddy/agents/scout.md",
            identity_role::Ownership::Listed(vec![identity_role::Party::Account(ADA)])
        )]
    );
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [set(
            SCOUT,
            vec![answering(identity_role::Ownership::Anyone)]
        )]
    );
}

#[test]
fn an_edit_says_who_may_change_the_file_as_it_stands() {
    let said_where = |files_are_open: bool| {
        let net = Net {
            files_are_open,
            ..Net::default()
        };
        let (mut cx, _) = seated(net, EDDY);
        editing_scout(&mut cx);
        cx
    };
    const OPEN: &str = "Now anyone may change it.";
    let mut open = said_where(true);
    assert!(open.has_text(OPEN), "{:?}", open.texts());
    presses(&mut open, &["create-changers-0"]);
    assert!(!open.has_text(OPEN), "{:?}", open.texts());
    let kept = said_where(false);
    assert!(!kept.has_text(OPEN), "{:?}", kept.texts());
}

#[test]
fn an_edit_of_the_people_an_agent_answers_sends_only_who_came_and_who_went() {
    let of = |number| identity_role::Party::Account(number);
    let step = |party, answered| identity_role::Answering::One { party, answered };
    let sent = |steps: Vec<identity_role::Answering>| {
        let changes = steps.into_iter().map(identity_role::Change::Answers);
        [set(SCOUT, changes.collect())]
    };
    let forge = || identity_role::Party::Program("forge".into());
    let answered = |before: identity_role::Ownership, typed: &str| {
        let net = Net {
            answers: vec![(SCOUT, before)],
            ..Net::default()
        };
        let (mut cx, _) = seated(net, EDDY);
        identity_takes(&cx);
        files_take(&cx);
        editing_scout(&mut cx);
        cx.simulate_click("create-answers-2");
        cx.simulate_input("create-accounts", typed);
        cx.simulate_click("create-next");
        cx.run_until_parked();
        cx.host().requests::<Submit<Identity>>()
    };
    let listed = || identity_role::Ownership::Listed(vec![of(ADA), of(9)]);
    assert_eq!(
        answered(listed(), "9, forge"),
        sent(vec![step(forge(), true), step(of(ADA), false)])
    );
    assert_eq!(answered(listed(), "9 8"), []);
    assert_eq!(
        answered(identity_role::Ownership::Owner, "9"),
        sent(vec![step(of(9), true)])
    );
    let narrowed = identity_role::Answering::NarrowedTo;
    assert_eq!(
        answered(identity_role::Ownership::Anyone, "9, forge"),
        sent(vec![narrowed(of(9)), narrowed(forge())])
    );
}

#[test]
fn an_empty_network_says_so_and_offers_create() {
    let net = Net {
        accounts: vec![person(EDDY, "Eddy")],
        setups: Vec::new(),
        threads: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    assert!(cx.has_text("No agents yet"), "{:?}", cx.texts());
    cx.simulate_click("agents-empty-create");
    cx.run_until_parked();
    assert!(cx.find("create-name").is_some(), "{:?}", cx.texts());
}

#[test]
fn editing_a_configuration_in_another_accounts_home_shows_the_refusal_files_returns() {
    let mut net = Net::default();
    net.setups[0].path = path_of(ADA, "Scout");
    let (mut cx, _) = seated(net, EDDY);
    let refusal = "/home/Ada/agents/scout.md is in /home/Ada/, the home of the account named Ada: account 7 is named Eddy and writes under /home/Eddy/ and /shared/";
    cx.host()
        .refuse::<Submit<files_trait::Asked>>("unauthorized", refusal);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-edit");
    cx.run_until_parked();
    cx.simulate_input("create-system", "You are Scout, on call.");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let smaller = Config {
        system: "You are Scout, on call.".into(),
        ..config_of("Scout")
    };
    assert_eq!(
        commits(&cx),
        [edit_of(
            "/home/Ada/agents/scout.md",
            &smaller,
            Some(SNAPSHOT),
            "Configure agent Scout (account 12)".into()
        )]
    );
    assert!(
        cx.has_text(&format!("That didn’t go through: {refusal}")),
        "{:?}",
        cx.texts()
    );
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
}

#[test]
fn the_proposed_configuration_is_the_agents_own_shared_folder() {
    assert_eq!(
        crate::create::proposed_path(" Big Scout "),
        "/shared/agents/big-scout/agent.md"
    );
    assert_eq!(
        crate::create::proposed_path(""),
        "/shared/agents/<name>/agent.md"
    );
}

#[test]
fn the_agent_shows_its_configuration_model_threads_and_usage() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    for text in [
        "agent · account 12 · managed by Eddy · claude-sonnet-5-5 · 3 tools",
        "#general · 7",
        "Working now",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    presses(&mut cx, &["agent-tab-setup"]);
    for text in [
        "read at each model call · snapshot abababababab",
        "claude-sonnet-5-5",
        "Anthropic · 1 account ready",
        "200,000 tokens",
        "4,096 tokens",
        "Its manager only",
        "/home/Eddy/agents/scout.md",
        "Only Eddy may change it",
        "3 · 1 write as Scout",
        "1 line · “You are Scout.”",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(
        !cx.has_text("#release · 3"),
        "a closed one waits behind Closed"
    );
    presses(
        &mut cx,
        &["agent-tab-conversations", "agent-sessions-closed"],
    );
    assert!(cx.has_text("#release · 3"), "{:?}", cx.texts());
    assert!(written(&cx, "thread-3").contains(&"Closed".to_owned()));
    assert!(!cx.has_text("#general · 7"), "{:?}", cx.texts());
    // the prompt is folded until a press opens it
    assert!(!cx.has_text("You are Scout."));
    presses(&mut cx, &["agent-tab-setup", "system"]);
    assert!(cx.has_text("You are Scout."), "{:?}", cx.texts());
    // what it can call is counted until a press names each
    assert!(!cx.has_text("forge_log"), "{:?}", cx.texts());
    presses(&mut cx, &["tools"]);
    let named = [
        "forge_log",
        "chat_post",
        "writes as Scout",
        "bash",
        "runs on a computer",
    ];
    for text in named {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn an_agent_that_answers_more_than_its_manager_names_whom() {
    let net = Net {
        answers: vec![(
            SCOUT,
            identity_role::Ownership::Listed(vec![
                identity_role::Party::Account(ADA),
                identity_role::Party::Program("forge".into()),
            ]),
        )],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    assert!(
        cx.has_text("Its manager, Ada, the forge program"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_agent_whose_configuration_harness_cannot_run_says_what_is_wrong() {
    let mut net = Net::default();
    net.setups[0].configured = Configured::Malformed {
        snapshot: SNAPSHOT,
        malformed: harness::Malformed::NoClosingFence,
    };
    let (mut cx, _) = seated(net, EDDY);
    let problem = "the agent's configuration /home/Eddy/agents/scout.md is malformed: its front matter has no closing +++ line";
    assert!(cx.has_text("Not configured"), "{:?}", cx.texts());
    assert!(cx.has_text(problem), "{:?}", cx.texts());
    presses(
        &mut cx,
        &["agent-12", "agent-tab-conversations", "agent-tab-setup"],
    );
    assert!(cx.has_text(problem), "{:?}", cx.texts());
    assert!(
        cx.has_text("No system prompt is read until the file is fixed."),
        "{:?}",
        cx.texts()
    );
    presses(&mut cx, &["agent-tab-conversations", "thread-7"]);
    opens_its_usage(&mut cx);
    assert!(cx.has_text(problem), "{:?}", cx.texts());
    let opened = format!(
        "Scout · opened {} · asks no model until its configuration is fixed",
        view::design::day(post(1, "").time)
    );
    assert!(cx.has_text(&opened), "{opened}: {:?}", cx.texts());
}

#[test]
fn a_create_link_to_an_agent_harness_runs_opens_the_agent() {
    let mut cx = seated(Net::default(), EDDY).0;
    cx.host()
        .stream::<HostRoute>()
        .send(format!("create/{SCOUT}"));
    cx.run_until_parked();
    assert!(cx.find("create-next").is_none(), "{:?}", cx.texts());
    assert!(cx.find("agent-head").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_create_link_to_an_agent_harness_runs_under_its_new_name_opens_the_agent() {
    const RENAMED: &str = "ducktape-industries/harness";
    let mut net = Net {
        harness_runs_as: RENAMED,
        ..Net::default()
    };
    for account in &mut net.accounts {
        if let identity_role::Control::Program {
            script: Some(script),
            ..
        } = &mut account.control
        {
            script.calls = RENAMED.into();
        }
    }
    let mut cx = seated(net, EDDY).0;
    cx.host()
        .stream::<HostRoute>()
        .send(format!("create/{SCOUT}"));
    cx.run_until_parked();
    assert!(cx.find("create-next").is_none(), "{:?}", cx.texts());
    assert!(cx.find("agent-head").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_link_to_an_agent_s_tab_opens_the_agent_on_it() {
    let mut cx = seated(Net::default(), EDDY).0;
    cx.host()
        .stream::<HostRoute>()
        .send(format!("{SCOUT}/calls/24h"));
    cx.run_until_parked();
    assert!(cx.find("agent-head").is_some(), "{:?}", cx.texts());
    assert!(
        cx.has_text("Every call in the last 24 hours, newest first"),
        "{:?}",
        cx.texts()
    );
    cx.host()
        .stream::<HostRoute>()
        .send(format!("{SCOUT}/metrics/7d"));
    cx.run_until_parked();
    assert!(cx.has_text("Tokens"), "{:?}", cx.texts());
    assert!(
        !cx.has_text("Every call in the last 7 days, newest first"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_link_that_lands_before_the_first_head_reads_its_range_at_the_head() {
    let route = format!("{SCOUT}/metrics/7d");
    let mut late = seated(Net::default(), EDDY).0;
    late.host().stream::<HostRoute>().send(route.clone());
    late.run_until_parked();
    let (mut early, _) = seated_before_a_head(Net::default(), EDDY);
    early.host().stream::<HostRoute>().send(route);
    early.run_until_parked();
    early.host().stream::<ChainHeads>().send(Head {
        height: 9010,
        time: NOW,
        ..Head::default()
    });
    early.run_until_parked();
    assert_eq!(early.texts(), late.texts());
}

#[test]
fn the_route_shown_is_the_link_that_opened_it() {
    let mut cx = seated(Net::default(), EDDY).0;
    for route in [
        format!("{SCOUT}/calls/24h"),
        format!("{SCOUT}/metrics/7d"),
        format!("{SCOUT}/setup/30d"),
    ] {
        cx.host().stream::<HostRoute>().send(route.clone());
        cx.run_until_parked();
        let shown = cx.host().requests::<HostShowing>();
        assert_eq!(shown.last(), Some(&route), "{shown:?}");
    }
}

#[test]
fn an_agent_its_tabs_and_their_ranges_are_asked_as_one_item() {
    let mut cx = seated(Net::default(), EDDY).0;
    let asks = cx.host().stream::<view::methods::WatchItemAsks>();
    let agent = SCOUT.to_string();
    let its = ["", "/metrics", "/metrics/7d", "/calls/24h"].map(|tail| format!("{SCOUT}{tail}"));
    let others = [format!("{SCOUT}/chat/general"), "stats".to_owned()];
    for (ask, route) in (0u64..).zip(its.iter().chain(&others)) {
        let route = route.clone();
        asks.send(view::methods::ItemAsk { ask, route });
    }
    cx.run_until_parked();
    let items: Vec<String> = (cx.host().requests::<view::methods::AnswerItem>())
        .into_iter()
        .map(|answer| answer.item)
        .collect();
    let expected: Vec<String> = (its.iter().map(|_| agent.clone())).chain(others).collect();
    assert_eq!(items, expected);
}

#[test]
fn a_create_link_continues_only_the_readers_own_scriptless_agent() {
    let mut net = Net::default();
    net.accounts.push(agent(40, "Echo", ADA, false));
    let mut cx = seated(net, EDDY).0;
    for (number, name) in [(ADA, "Ada"), (40, "Echo")] {
        cx.host()
            .stream::<HostRoute>()
            .send(format!("create/{number}"));
        cx.run_until_parked();
        assert!(
            cx.find("create-next").is_none(),
            "{number}: {:?}",
            cx.texts()
        );
        let refused = format!("{name} isn't an agent of yours waiting to run here.");
        assert!(cx.has_text(&refused), "{refused}: {:?}", cx.texts());
    }
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
}

#[test]
fn a_manager_renames_suspends_and_revokes_its_agent_on_its_page() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-rename");
    cx.run_until_parked();
    assert!(cx.has_text("Rename Scout"), "{:?}", cx.texts());
    cx.simulate_input("agent-rename-name", "  ");
    cx.simulate_click("agent-rename-save");
    cx.run_until_parked();
    assert!(cx.has_text("Name the agent."), "{:?}", cx.texts());
    cx.simulate_input("agent-rename-name", "Scout II");
    cx.simulate_click("agent-rename-save");
    cx.run_until_parked();
    assert!(cx.find("agent-renaming").is_none(), "{:?}", cx.texts());
    from_menu(&mut cx, "suspend");
    from_menu(&mut cx, "revoke");
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [
            identity_role::Op::SetName {
                account: SCOUT,
                name: "Scout II".into()
            },
            identity_role::Op::Pause {
                account: SCOUT,
                paused: true
            },
            identity_role::Op::RevokeMany {
                accounts: vec![SCOUT]
            },
        ]
    );
}

#[test]
fn a_suspended_agent_resumes_and_a_revoked_one_takes_no_standing_action() {
    let mut net = Net::default();
    net.setups[0].standing = Standing::Suspended;
    let (mut cx, shared) = seated(net, EDDY);
    identity_takes(&cx);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    open_menu(&mut cx);
    assert!(cx.find("agent-menu/suspend").is_none(), "{:?}", cx.texts());
    cx.simulate_click("agent-menu/resume");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<Identity>>(),
        [identity_role::Op::Pause {
            account: SCOUT,
            paused: false
        }]
    );
    shared.borrow_mut().setups[0].standing = Standing::Revoked;
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert!(cx.find("agent-rename").is_none(), "{:?}", cx.texts());
    open_menu(&mut cx);
    assert!(cx.find("agent-menu/remove").is_some(), "{:?}", cx.texts());
    for gone in [
        "agent-menu/suspend",
        "agent-menu/resume",
        "agent-menu/revoke",
    ] {
        assert!(cx.find(gone).is_none(), "{gone}: {:?}", cx.texts());
    }
    assert!(cx.find("agent-edit").is_none(), "{:?}", cx.texts());

    let (mut cx, _) = seated(Net::default(), ADA);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    for gone in ["agent-rename", "agent-more"] {
        assert!(cx.find(gone).is_none(), "{gone}: {:?}", cx.texts());
    }
}

#[test]
fn a_work_link_opens_its_thread() {
    let mut cx = seated(Net::default(), EDDY).0;
    cx.host()
        .stream::<HostRoute>()
        .send("12/chat/general".into());
    cx.run_until_parked();
    assert!(
        cx.has_text("Reading the deploy log first."),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.host()
            .requests::<Query<harness::Harness>>()
            .contains(&harness::Query::ThreadAt {
                agent: SCOUT,
                place: "chat/general".into()
            })
    );
    cx.host()
        .stream::<HostRoute>()
        .send("12/chat/nowhere".into());
    cx.run_until_parked();
    // the line names the agent and the room as people read them, over the agent's page
    let nowhere = "Scout has no conversation in a chat room yet.";
    assert!(cx.has_text(nowhere), "{:?}", cx.texts());
    presses(&mut cx, &["agent-tab-setup"]);
    assert!(cx.has_text("1 line · “You are Scout.”"), "{:?}", cx.texts());
}

/// A conversation that answered: its burst of calls done, then the model's words.
fn answered() -> Net {
    let mut net = Net::default();
    net.threads[0].asking = Asking::Idle;
    net.threads[0].last_stop = Some(Stop::EndTurn);
    net.threads[0].frames = 4;
    net.frames.push((
        7,
        frame(
            4,
            Body::Turn {
                model: "claude-sonnet-5-5".into(),
                config: SNAPSHOT,
                said: vec![Said::Text(
                    "The slowdown began with c41a90e2, which cut the payments timeout from 3 s to 0.8 s. Rolling it back restores the old limit.".into(),
                )],
                stop: Stop::EndTurn,
                usage: Usage {
                    input: 2210,
                    output: 96,
                    cache_read: 39_614,
                    cache_write: 0,
                },
            },
        ),
    ));
    net
}

/// How wide and tall a screen is drawn: the desktop's view beside the app's sidebar, a phone.
const DESK: (u32, u32) = (1044, 760);
const PHONE: (u32, u32) = (390, 844);

/// Each screen of the boards, on the fake network, the desktop's then the phone's: the stuck,
/// no-node and answered cases change it.
fn screens() -> Vec<(&'static str, TestAppContext, (u32, u32))> {
    let open = |net: Net, phone: bool, clicks: &[&str]| {
        let (mut cx, _) = seated(net, EDDY);
        identity_takes(&cx);
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(PHONE.0 as f32, PHONE.1 as f32);
            cx.run_until_parked();
        }
        for click in clicks {
            cx.simulate_click(click);
            cx.run_until_parked();
        }
        cx
    };
    let stuck = || {
        let mut stuck = Net::default();
        stuck.threads[0].held = 1;
        stuck.failing = vec![harness::FinalError {
            thread: 7,
            text: "overloaded_error: Overloaded".into(),
            frame: 4,
            height: 9010,
            time: 0,
            since: 9001,
            count: 3,
        }];
        stuck.held = vec![(
            7,
            Body::Post {
                author: Principal::Account(ADA),
                text: "Is the rollback done?".into(),
            },
        )];
        stuck
    };
    let unserved = || Net {
        serving: Vec::new(),
        ..Net::default()
    };
    let withheld = || Net {
        withheld: vec![(
            7,
            WithheldFrame {
                seq: 3,
                size: 48_200,
            },
        )],
        ..Net::default()
    };
    let create = |phone: bool| {
        let mut create = open(Net::default(), phone, &["agents-create"]);
        create.simulate_input("create-name", "Rover");
        fill(&mut create);
        create.run_until_parked();
        create
    };
    let edit = open(Net::default(), false, &["agent-12", "agent-edit"]);
    let stopped = |phone: bool| {
        let net = failing::at_rest(vec![failing::failing(7, 2)]);
        let (mut cx, _) = seated_wearing(net, EDDY, work::by_work);
        let (width, height) = if phone { PHONE } else { DESK };
        cx.simulate_touch(phone);
        cx.simulate_resize(width as f32, height as f32);
        cx.run_until_parked();
        if phone {
            cx.simulate_turn("agents-tab-stats");
        }
        presses(&mut cx, &["stats-failing-7"]);
        opens_its_usage(&mut cx);
        cx
    };
    let refused_on_a_phone = {
        let mut cx = open(Net::default(), true, &["agent-12", "agent-actions"]);
        cx.host().refuse::<Submit<Identity>>(
            program::code::UNAUTHORIZED,
            "account 7 may not write here",
        );
        presses(&mut cx, &["agent-sheet-suspend"]);
        cx
    };
    let visitor = {
        let (mut cx, _) = seated(Net::default(), ADA);
        cx.run_until_parked();
        cx
    };
    let wide = |width: u32, clicks: &[&str]| {
        let mut cx = open(Net::default(), false, &[]);
        cx.simulate_resize(width as f32, DESK.1 as f32);
        cx.run_until_parked();
        for click in clicks {
            cx.simulate_click(click);
            cx.run_until_parked();
        }
        cx
    };
    let busy = || Net {
        usage: busy::busy(),
        ..Net::default()
    };
    let docked = |width: u32, clicks: &[&str]| {
        let mut cx = open(
            Net {
                usage: busy::busy(),
                ..Net::default()
            },
            false,
            &[],
        );
        cx.simulate_resize(width as f32, DESK.1 as f32);
        cx.run_until_parked();
        for click in clicks {
            cx.simulate_click(click);
            cx.run_until_parked();
        }
        cx
    };
    let tall = |mut cx: TestAppContext, (width, height): (u32, u32)| {
        cx.simulate_resize(width as f32, height as f32);
        cx.run_until_parked();
        cx
    };
    vec![
        (
            "D2-dashboard",
            tall(open(busy(), false, &["agent-12"]), (1440, 1760)),
            (1440, 1760),
        ),
        (
            "D2-dashboard-calls",
            open(busy(), false, &["agent-12", "usage-tools-0"]),
            DESK,
        ),
        (
            "D2-dashboard-1200",
            tall(docked(1200, &["agent-12"]), (1200, 1760)),
            (1200, 1760),
        ),
        (
            "P2-dashboard",
            tall(open(busy(), true, &["agent-12"]), (PHONE.0, 2700)),
            (PHONE.0, 2700),
        ),
        ("D1-list", open(Net::default(), false, &[]), DESK),
        ("D1-visitor", visitor, DESK),
        ("D1-list-2400", wide(2400, &[]), (2400, DESK.1)),
        ("D1-agent-2400", wide(2400, &["agent-12"]), (2400, DESK.1)),
        ("D2-agent", open(Net::default(), false, &["agent-12"]), DESK),
        (
            "D3-working",
            open(
                withheld(),
                false,
                &[
                    "agent-12",
                    "agent-tab-conversations",
                    "thread-7",
                    "step-2-1-press",
                ],
            ),
            DESK,
        ),
        (
            "D3-done",
            open(
                answered(),
                false,
                &["agent-12", "agent-tab-conversations", "thread-7"],
            ),
            DESK,
        ),
        (
            "D3-stuck",
            open(
                stuck(),
                false,
                &["agent-12", "agent-tab-conversations", "thread-7"],
            ),
            DESK,
        ),
        ("D2-no-node", open(unserved(), false, &["agent-12"]), DESK),
        (
            "D2-setup-edit",
            open(
                Net::default(),
                false,
                &["agent-12", "agent-tab-setup", "setup-edit"],
            ),
            DESK,
        ),
        (
            "D2-tools",
            open(
                Net::default(),
                false,
                &["agent-12", "agent-tab-setup", "tools"],
            ),
            DESK,
        ),
        ("D1-stopped", stopped(false), DESK),
        ("D5-create", create(false), DESK),
        ("D5-edit", edit, DESK),
        (
            "D3-streaming",
            open(
                Net {
                    partials: vec![(7, streaming())],
                    ..Net::default()
                },
                false,
                &["agent-12", "agent-tab-conversations", "thread-7"],
            ),
            DESK,
        ),
        ("P1-list", open(Net::default(), true, &[]), PHONE),
        ("P2-agent", open(Net::default(), true, &["agent-12"]), PHONE),
        (
            "P2-setup-edit",
            open(
                Net::default(),
                true,
                &[
                    "agent-12",
                    "agent-tab-setup",
                    "agent-part-model",
                    "setup-edit",
                ],
            ),
            PHONE,
        ),
        (
            "P2-agent-sheet",
            open(Net::default(), true, &["agent-12", "agent-actions"]),
            PHONE,
        ),
        (
            "P3-working",
            open(
                withheld(),
                true,
                &[
                    "agent-12",
                    "agent-tab-conversations",
                    "thread-7",
                    "step-2-1-press",
                ],
            ),
            PHONE,
        ),
        (
            "P3-sheet",
            open(
                Net::default(),
                true,
                &[
                    "agent-12",
                    "agent-tab-conversations",
                    "thread-7",
                    "thread-actions",
                ],
            ),
            PHONE,
        ),
        (
            "P3-done",
            open(
                answered(),
                true,
                &["agent-12", "agent-tab-conversations", "thread-7"],
            ),
            PHONE,
        ),
        ("P5-create", create(true), PHONE),
        (
            "P6-stuck",
            open(
                stuck(),
                true,
                &["agent-12", "agent-tab-conversations", "thread-7"],
            ),
            PHONE,
        ),
        ("P6-no-node", open(unserved(), true, &["agent-12"]), PHONE),
        ("P1-stopped", stopped(true), PHONE),
        ("P2-refused", refused_on_a_phone, PHONE),
    ]
}

/// `HARNESS_SCREEN_EXPORT=1` writes each screen's frame for the app's node-less renderer
/// (`ducktape-app --render-tree <json>`), light and dark, and a manifest of their sizes.
#[test]
fn export_harness_screens() {
    let Some(out) = ::view::testing::screens("HARNESS_SCREEN_EXPORT", "harness-screens") else {
        return;
    };
    let mut manifest = Vec::new();
    for (screen, mut cx, (width, height)) in screens() {
        for dark in [false, true] {
            if dark {
                cx.set_global(view::Theme::dark());
            }
            let theme = if dark { "dark" } else { "light" };
            let name = format!("{screen}-{theme}");
            std::fs::write(
                out.join(format!("{name}.json")),
                serde_json::to_vec(&cx.whole_frame()).unwrap(),
            )
            .unwrap();
            manifest.push(serde_json::json!({
                "name": name,
                "theme": theme,
                "width": width,
                "height": height,
            }));
        }
    }
    std::fs::write(
        out.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

// an agent with no list on its key answers anyone, and a new agent's form starts there: it sets no
// list unless the manager narrows it
#[test]
fn an_agent_with_no_list_answers_anyone_and_a_new_one_starts_open() {
    let net = Net {
        answers: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    assert!(!cx.has_text("Its manager only"), "{:?}", cx.texts());
    assert!(cx.has_text("Anyone"), "{:?}", cx.texts());

    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    cx.simulate_click("agents-create");
    cx.run_until_parked();
    cx.simulate_input("create-name", "Rover");
    fill(&mut cx);
    cx.simulate_click("create-next");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<access_role::Contract>>(),
        [kept("/shared/agents/rover/agent.md")]
    );
}

#[test]
fn a_conversation_shows_the_model_it_keeps_and_not_its_agents_new_front() {
    let mut net = Net::default();
    if let Configured::Provided { config, window, .. } = &mut net.setups[0].configured {
        config.model = "gpt-next".into();
        *window = Window::Tokens(400_000);
    }
    net.kept.push(harness::ConversationModel {
        thread: 7,
        kept: Some(harness::ModelKept {
            model: SONNET.into(),
            max_tokens: 4096,
            thinking: None,
            compact_at: None,
            provider: ANTHROPIC.into(),
            service: None,
        }),
        window: Window::Tokens(200_000),
    });
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    opens_its_usage(&mut cx);
    let opened = format!(
        "Scout · opened {} · {SONNET}",
        view::design::day(post(1, "").time)
    );
    assert!(cx.has_text(&opened), "{opened}: {:?}", cx.texts());
    assert!(
        cx.has_text("72,140 / 200,000 tokens · 36%"),
        "against the window it keeps: {:?}",
        cx.texts()
    );
}

const STATS_HOUR: u64 = 3_600_000;

fn usage_stats(
    records: &[harness::UsageRecord],
    agent: u64,
    from: u64,
    to: u64,
    facets: harness::UsageFacets,
    step: Option<u64>,
) -> Vec<harness::UsageStatRow> {
    let first = from / STATS_HOUR * STATS_HOUR;
    let end = to.div_ceil(STATS_HOUR) * STATS_HOUR;
    let mut rows: Vec<harness::UsageStatRow> = Vec::new();
    let counted = records
        .iter()
        .filter(|record| record.agent == agent && record.time >= first && record.time < end);
    for record in counted {
        let hour = record.time / STATS_HOUR * STATS_HOUR;
        let start = step.map_or(first, |step| first + (hour - first) / step * step);
        let kept = harness::UsageFacet::of(record)
            .into_iter()
            .filter(|facet| facet.is_in(facets));
        for facet in kept {
            let found = rows
                .iter_mut()
                .find(|row| row.start == start && row.facet == facet);
            match found {
                Some(row) => row.stat.add(record),
                None => {
                    let mut stat = harness::UsageStat::default();
                    stat.add(record);
                    rows.push(harness::UsageStatRow { start, facet, stat });
                }
            }
        }
    }
    if step.is_none() {
        rows.sort_by(|a, b| {
            (b.stat.tokens(), b.stat.calls())
                .cmp(&(a.stat.tokens(), a.stat.calls()))
                .then_with(|| a.facet.cmp(&b.facet))
        });
    }
    rows
}

fn usage_sum(records: &[harness::UsageRecord], sum: harness::UsageSum) -> harness::UsageStatRow {
    let kinds = [
        harness::UsageFacets::Whole,
        harness::UsageFacets::Models,
        harness::UsageFacets::Tools,
        harness::UsageFacets::Egress,
        harness::UsageFacets::Reasons,
        harness::UsageFacets::Conversations,
    ];
    let kind = kinds.into_iter().find(|kind| sum.facet.is_in(*kind));
    let rows = usage_stats(records, sum.agent, sum.from, sum.to, kind.unwrap(), None);
    let held = rows.into_iter().find(|row| row.facet == sum.facet);
    harness::UsageStatRow {
        start: sum.from / STATS_HOUR * STATS_HOUR,
        stat: held.map(|row| row.stat).unwrap_or_default(),
        facet: sum.facet,
    }
}

#[test]
fn a_conversation_link_opens_that_conversation_by_its_number() {
    let net = Net::default();
    let thread = (net.threads.iter())
        .find(|row| row.agent == SCOUT && row.place == "chat/general")
        .map(|row| row.id)
        .unwrap();
    let mut cx = seated(net, EDDY).0;
    let route = harness::conversation_path(SCOUT, thread).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    assert!(
        cx.has_text("Reading the deploy log first."),
        "{:?}",
        cx.texts()
    );
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let by_place = |query: &harness::Query| matches!(query, harness::Query::ThreadAt { .. });
    assert!(!asked.iter().any(by_place), "{asked:?}");
}

#[test]
fn a_conversation_a_link_opened_is_a_place_the_host_returns_to() {
    let net = Net::default();
    let thread = (net.threads.iter())
        .find(|row| row.agent == SCOUT && row.place == "chat/general")
        .map(|row| row.id)
        .unwrap();
    let mut cx = seated(net, EDDY).0;
    let last = |cx: &TestAppContext| cx.host().requests::<view::methods::HostNavigate>().pop();
    let route = harness::conversation_path(SCOUT, thread).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    let place = format!("thread/{thread}").into_bytes();
    let named = view::methods::Navigation::Visit(place.clone());
    assert_eq!(last(&cx), Some(named));
    cx.host().stream::<HostRoute>().send("stats".to_owned());
    cx.run_until_parked();
    let returns = cx.host().stream::<view::methods::HostReturn>();
    returns.send(place.clone());
    cx.run_until_parked();
    assert!(
        cx.has_text("Reading the deploy log first."),
        "{:?}",
        cx.texts()
    );
    let stands = view::methods::Navigation::Replace(place);
    assert_eq!(last(&cx), Some(stands));
}

#[test]
fn a_head_that_moves_no_shown_age_draws_nothing() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    let head = |cx: &mut TestAppContext, height: u64, time: u64| {
        cx.host().stream::<ChainHeads>().send(Head {
            height,
            time,
            ..Head::default()
        });
        cx.run_until_parked();
    };
    let renders = cx.renders();
    for second in 1..=30 {
        head(&mut cx, 9010 + second, NOW + second * 1000);
    }
    assert_eq!(cx.renders(), renders, "every card still moved 5m ago");
    head(&mut cx, 9100, NOW + 60_000);
    assert!(
        cx.renders() > renders,
        "a minute on, every card moved 6m ago"
    );
}

fn is_aged_in_words(heard: &str) -> bool {
    let before = heard.split_once(" ago").map(|(before, _)| before);
    let unit = before.and_then(|before| before.rsplit(' ').next());
    let unit = unit.map(|unit| unit.trim_end_matches('s'));
    unit.is_some_and(|unit| ["minute", "hour", "day"].contains(&unit))
}

fn used_an_hour_ago_in_ten_seconds() -> Net {
    let used = NOW - 3_600_000 + 10_000;
    Net {
        usage: vec![harness::UsageRecord {
            time: used,
            started: Some(used - 40),
            finished: Some(used),
            ..interval_usage::sample()
        }],
        ..Net::default()
    }
}

#[test]
fn a_head_that_moves_a_last_use_behind_another_tab_draws_nothing() {
    let (mut cx, _) = seated(used_an_hour_ago_in_ten_seconds(), EDDY);
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    cx.simulate_click("agent-tab-setup");
    cx.run_until_parked();
    let renders = cx.renders();
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9011,
        time: NOW + 10_000,
        ..Head::default()
    });
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders, "{:?}", cx.texts());
}

#[test]
fn a_head_redraws_the_usage_screen_when_a_last_use_reads_otherwise() {
    let (mut cx, _) = seated(used_an_hour_ago_in_ten_seconds(), EDDY);
    cx.simulate_resize(2400., 900.);
    cx.run_until_parked();
    cx.simulate_click("agent-12");
    cx.run_until_parked();
    assert!(cx.has_text("59m"), "{:?}", cx.texts());
    cx.host().stream::<ChainHeads>().send(Head {
        height: 9011,
        time: NOW + 10_000,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(
        cx.has_text("1h"),
        "the last use is an hour ago now: {:?}",
        cx.texts()
    );
    let row = cx.interactivity("usage-conversations-0");
    let heard = row.aria.label.as_deref().unwrap_or_default();
    assert!(heard.contains("Last 1 hour ago"), "{heard}");
    assert!(!cx.has_text("59m"), "{:?}", cx.texts());
}

const MODELS: &str = "duck://garage-0a1b2c3d/@ducktape-industries/harness/accounts";
/// A program whose agents' turns are taken on a person's own computer, and the one that takes them there.
const TAKES_TURNS: &str = "ducktape-industries/acp-adapter-antigravity";
const WORKS_THROUGH: &str = "ducktape-industries/acp";

fn takes_turns(net: &Net, asker: Option<u64>) -> Open<harness_provider_trait::Provider> {
    let plans = net.plans.iter().filter(|_| asker.is_some());
    Open::of(&harness_provider_trait::Provider {
        word: TAKES_TURNS.into(),
        remembers: None,
        name: Later(None),
        naming: Later(None),
        adapter: Later(None),
        plans: Later(plans.map(Open::of).collect()),
        reads: Later::default(),
        accounts: Later(None),
        standstill: Later(None),
        hides_steps: Later(net.hides_steps.filter(|_| asker.is_some())),
        takes: Later(None),
        closing_ends: Later(net.closing_ends),
    })
}

#[test]
fn a_provider_with_no_account_shows_on_the_agent_and_over_the_conversation() {
    let net = Net {
        serving: Vec::new(),
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    assert!(cx.has_text("Can't answer"), "{:?}", cx.texts());
    assert!(
        cx.has_text("No node holds a ready Anthropic account"),
        "{:?}",
        cx.texts()
    );
    presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
    let missing = "No node holds a ready Anthropic account. The model is not asked, and the agent stays silent in chat.";
    assert!(cx.has_text(missing), "{:?}", cx.texts());
    cx.simulate_click("agent-unserved-models");
    presses(&mut cx, &["agent-tab-conversations", "thread-7"]);
    opens_its_usage(&mut cx);
    assert!(cx.has_text(missing), "{:?}", cx.texts());
    assert!(cx.has_text("Can't answer"), "{:?}", cx.texts());
    cx.simulate_click("thread-unserved-models");
    assert_eq!(cx.host().visited(LinkPlace::Here), [MODELS, MODELS]);
}

#[test]
fn a_conversation_shows_its_record_and_what_it_used() {
    let mut net = Net::default();
    net.threads[0].frames = 5;
    net.frames.push((
        7,
        frame(
            4,
            Body::Notice {
                text: "the model answered 529, overloaded_error: Overloaded".into(),
            },
        ),
    ));
    net.frames.push((
        7,
        frame(
            5,
            Body::Compaction {
                wire: Wire::AnthropicMessages,
                block: r#"{"type":"compaction","content":"Ada asked about payments."}"#.into(),
            },
        ),
    ));
    net.withheld = vec![(
        7,
        WithheldFrame {
            seq: 3,
            size: 48_200,
        },
    )];
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    presses(&mut cx, &["work-1"]);
    conversation::tells(
        &cx,
        "conversation-record",
        &[
            "Why is payments slow?",
            "Reading the deploy log first.",
            "Forge log",
            "20 payments",
            "Note · the model answered 529, overloaded_error: Overloaded",
            "Earlier steps summarized",
        ],
    );
    let result = "c41a90e2 payments: timeout 3s -> 0.8s";
    assert!(!cx.has_text(result), "{:?}", cx.texts());
    presses(&mut cx, &["step-2-1-press"]);
    for text in [
        result,
        "48,200 bytes, more than the agent reads at once: it reads this in parts",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    opens_its_usage(&mut cx);
    for text in [
        "#general · 7",
        "Waiting for the model",
        "input 1,204 · output 312 · cache read 38,410 · cache write 0 · all 39,926",
        "1 summary",
        "72,140 / 200,000 tokens · 36%",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    cx.simulate_click("thread-open");
    assert_eq!(
        cx.host().visited(LinkPlace::Here),
        ["duck://garage-0a1b2c3d/@ducktape-industries/chat/general"]
    );
}

#[test]
fn the_reply_the_model_is_streaming_grows_under_the_record() {
    let net = Net {
        partials: vec![(7, streaming())],
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    opens_the_conversation(&mut cx);
    assert!(cx.find("record-forming").is_some());
    for text in [
        "The log names the deploy",
        "The slowdown began with",
        "Forge log",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    let broken = Partial {
        flow: Flow::Broken {
            reason: "event 15 arrived where event 14 was due".into(),
        },
        ..streaming()
    };
    shared.borrow_mut().partials = vec![(7, broken)];
    changes.moved();
    cx.run_until_parked();
    assert!(
        cx.has_text("the reply broke: event 15 arrived where event 14 was due"),
        "{:?}",
        cx.texts()
    );
    shared.borrow_mut().partials.clear();
    changes.moved();
    cx.run_until_parked();
    assert!(!cx.has_text("The slowdown began with"), "{:?}", cx.texts());
}
