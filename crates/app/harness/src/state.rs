//! Everything harness keeps: provider windows and models, threads by agent, current and bound threads, each place's
//! last thread, frames, held input, sealed parts, tool and live calls, withheld frames, streaming
//! replies, each thread's topic and tally, booked runs, watched streams, what a written key names.
use ::program::{BlobId, EntryId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use notifications_contract::Source;
use store::{Item, KeyCodec, Kind, Map, Owned, Set, Shrunk};

use crate::pictures::{Hidden, Picture, PicturePart, PictureWords};
use crate::usage::{RECORDS, stats};
use crate::{
    Body, Booking, CallRow, Extension, FinalError, Frame, Gateway, Partial, Place, ProviderModel,
    Sealed, SealedAnswer, Tally, ThreadRow, UsageFacet, WaitRow, Window,
};

pub(crate) const POST_ORIGINS: Map<String, (u64, String)> = Map::new("post-origin/");
pub(crate) const POST_TURNS: Map<(u64, String), crate::post_facts::PostTurn> =
    Map::new("post-turn/");
pub(crate) const POST_THINKING: Map<(u64, String), crate::Thinking> = Map::new("post-thinking/");
pub(crate) const ASKED_THINKING: Map<u64, crate::Thinking> = Map::new("asked-thinking/");

pub(crate) const ACTIVITY_POSTS: Map<(u64, String), String> = Map::new("activity-post/");
pub(crate) const ACTIVITY_INPUTS: Map<u64, (u64, Place)> = Map::new("activity-input/");
pub(crate) const ACTIVITY_ORIGINS: Map<u64, Place> = Map::new("activity-origin/");
pub(crate) const ACTIVITY_PLACES: Map<(String, u64), Place> = Map::new("activity-place/");
pub(crate) const ACTIVITY_CALLS: Set<(u64, String)> = Set::new("activity-call/");
pub(crate) const ACTIVITY_TURNS: Map<u64, crate::public_activity::TurnSoFar> =
    Map::new("activity-turn/");
pub(crate) const ACTIVITY_CHANNELS: Set<(u64, String)> = Set::new("activity-channel/");
pub(crate) const ACTIVITY_PARTS: Set<(String, String, u64)> = Set::new("activity-part/");

pub const CONVERSATIONS: Map<AccountNumber, Owned<Conversations>> = Map::new("conversations/");
// the context window a turn learned for a provider's model: any agent's turn writes it
pub const PROVIDER_WINDOWS: Map<(String, String), Window> = Map::new("provider-window/");
// the models a provider listed when last asked: anyone may ask
pub const PROVIDER_MODELS: Map<(String, String), ProviderModel> = Map::new("provider-model/");
pub const GATEWAYS: Map<String, Gateway> = Map::new("gateway/");
pub const EXTENSIONS: Item<Vec<Extension>> = Item::new("extensions");
pub const OWNERS: Item<u64> = Item::new("owners");
pub const SEALED_ANSWERS: Map<u64, SealedAnswer> = Map::new("sealed-answer/");
pub const LAST: Map<AccountNumber, (Source, u64)> = Map::new("last/");
pub const THREADS: Map<u64, ThreadRow> = Map::new("thread/");
pub const BY_AGENT: Set<(AccountNumber, u64)> = Set::new("by-agent/");
pub const OPEN_BY_AGENT: Set<(AccountNumber, u64)> = Set::new("open-by-agent/");
pub const PLACES: Map<(AccountNumber, String), u64> = Map::new("place/");
pub const BOUND: Map<(AccountNumber, String), Binding> = Map::new("bound/");
pub const CURRENT: Map<AccountNumber, u64> = Map::new("current/");
pub const HEIRS: Map<u64, u64> = Map::new("heir/");
// each work conversation (`OpenWork`) and the conversation it tells when it closes
pub const WORK: Map<u64, u64> = Map::new("work/");
pub const VACATED: Map<(AccountNumber, String), u64> = Map::new("vacated/");
pub const ALSO: Map<(u64, String), Place> = Map::new("also/");
pub const FRAMES: crate::payloads::Payloads<Frame> =
    crate::payloads::Payloads::new("frame-blob/", "frame/");
pub const HELD: crate::payloads::Payloads<Body> =
    crate::payloads::Payloads::new("held-blob/", "held/");
pub(crate) const HELD_CONTINUATIONS: Set<(u64, u64)> = Set::new("held-continuation/");
pub(crate) const HELD_ACTIVITY: Map<(u64, u64), String> = Map::new("held-activity/");
pub(crate) const HELD_MARKS: Map<(String, u64, String), Place> = Map::new("held-mark/");
pub(crate) const HELD_PARTS: Map<(String, String, u64, String), Place> = Map::new("held-part/");
pub(crate) const HELD_ROOMS: Set<(u64, String)> = Set::new("held-room/");
pub const SEALED: Map<(u64, u64), Sealed> = Map::new("sealed/");
pub const SEALED_PARTS: Map<(u64, u64), Vec<BlobId>> = Map::new("sealed-parts/");
pub const RELINED: Item<u64> = Item::new("relined/next");
pub const LANES: Map<(u64, u64), Lane> = Map::new("lane/");
pub const ASKED: Map<u64, Lane> = Map::new("asked-lane/");
pub(crate) const CALL_POSITIONS: Map<(u64, String), (u64, u64)> = Map::new("call-position/");
pub(crate) const POST_PLACES: Map<(u64, String), Option<Place>> = Map::new("post-place/");
pub(crate) const REPLIES: Map<u64, u64> = Map::new("reply-number/");
pub const CALLS: Map<(u64, String), CallRow> = Map::new("call/");
pub const WITHHELD: Set<(u64, u64)> = Set::new("withheld/");
pub const PARTIALS: Map<u64, Partial> = Map::new("partial/");
pub const PASSES: Map<u64, u64> = Map::new("last-pass/");
pub(crate) const COMPACTION_NOTED: Set<u64> = Set::new("compaction-noted/");
// a streaming reply's text as each event added it (`replies.rs`): by thread, block and event
pub const PIECES: Map<(u64, u64, u64), String> = Map::new("piece/");
pub const LIVE: crate::payloads::Payloads<Live> =
    crate::payloads::Payloads::new("live-blob/", "live/");
pub const SHOWN: Map<(u64, String), String> = Map::new("shown/");
// the pictures each frame came with (`pictures.rs`), where files holds each; a held input's
// until it is appended, a tool call's until its result is; and how far the model refused them
pub const PICTURES: Map<(u64, u64), Vec<Picture>> = Map::new("pictured/");
pub const HELD_PICTURES: Map<(u64, u64), Vec<Picture>> = Map::new("held-pictured/");
pub const CALL_PICTURES: Map<(u64, String), Vec<Picture>> = Map::new("call-pictured/");
pub const PICTURE_PARTS: Map<(u64, u64), Vec<PicturePart>> = Map::new("picture-part/");
pub const PICTURE_WORDS: Map<(u64, u64), Vec<PictureWords>> = Map::new("picture-words/");
pub const LOOKING: Map<u64, u64> = Map::new("looking/");
pub const HIDDEN: Map<u64, Hidden> = Map::new("hidden/");
/// a thread's topic: the one line its agent last set with `thread_topic`
pub const TOPICS: Map<u64, String> = Map::new("topic/");
pub const LAST_TURNS: Map<u64, u64> = Map::new("last-turn/");
pub const TALLIES: Map<u64, Tally> = Map::new("tally/");
pub const BOOKINGS: Map<u64, Booking> = Map::new("booking/");
pub const BOOKED: Set<(AccountNumber, u64)> = Set::new("booked/");
pub const WAIT_WAKES: Map<u64, u64> = Map::new("wait-wake/");
pub const WAKE_WAITS: Map<u64, u64> = Map::new("wake-wait/");
pub const FLIGHTS: Map<u64, Flight> = Map::new("flight/");
pub const MODEL_ASKS: Map<u64, ModelAsk> = Map::new("model_ask/");
pub const RETRIES: Map<u64, Retry> = Map::new("retry/");
pub const MODEL_FAILURES: Map<u64, u32> = Map::new("model-failures/");
pub(crate) const COMPACTION_GAVE_UP: Set<u64> = Set::new("compaction-gave-up/");
pub const RETRY_SINCE: Map<u64, u64> = Map::new("retry-since/");
pub const SWEEP_AT: Item<u64> = Item::new("sweep-at");
pub const REPORTS: Map<(AccountNumber, u64), String> = Map::new("report/");
pub const REPORTING: Set<AccountNumber> = Set::new("reporting/");
pub const DROPPED: Map<(AccountNumber, AccountNumber, u64), String> = Map::new("report-dropped/");
// a thread whose general input waits out its agent's `settle`, and the wake-up that ends it
pub const COUNT: Item<u64> = Item::new("count");
pub const WATCHES: crate::recode::Watches = crate::recode::Watches::new("watched/");
pub const CUT_WATCHES: Map<u64, Shrunk<WatchHead>> = Map::new("watch/");
pub const WATCH_COUNT: Item<u64> = Item::new("watch-count");
pub const HEARTBEATS: Map<u64, Heartbeat> = Map::new("watch-heartbeat/");
pub const CLOCK: Item<Clock> = Item::new("clock");
pub const WAITS: Map<u64, WaitRow> = Map::new("wait/");
pub const WAITING: Set<(AccountNumber, u64)> = Set::new("waiting/");
// each conversation's waits not over yet
pub const ARMED: Set<(u64, u64)> = Set::new("armed/");
// each agent's waits not over yet, and how far `FillWaitsNotOver` has walked `waiting/`
pub const NOT_OVER: Set<(AccountNumber, u64)> = Set::new("not-over/");
pub const NOT_OVER_FILLED: Item<Vec<u8>> = Item::new("not-over-filled");
pub const NOT_OVER_FILL_DONE: Item<bool> = Item::new("not-over-fill-done");
pub const PAIRED_WITH_SETTLED_RECEIPTS: Set<u64> = Set::new("paired-with-settled-receipts/");
pub const SPLICES_CHECKED: Set<u64> = Set::new("splices-checked/");
pub const WAIT_COUNT: Item<u64> = Item::new("wait-count");
// each agent's open message waits, by channel
pub const MESSAGE_WAITS: Set<(AccountNumber, (String, u64))> = Set::new("wait-message/");
pub const MESSAGE_WAITS_AT: Set<(String, AccountNumber, u64)> = Set::new("wait-message-at/");
// each tool call whose write awaits its answer, and each stream a watch listens to, by thread:
// what tells a later run that the frame awaiting it is gone
pub const AWAITED: Map<(u64, String), Awaited> = Map::new("awaited/");
pub const STREAMING: Map<(u64, u64), Flight> = Map::new("streaming/");
// the harness code that runs, and the block harness first ran it at (`resume::switched`)
pub const RUNNING: Item<(BlobId, u64)> = Item::new("running");
pub const EVERY_THREAD_SWEPT: Item<bool> = Item::new("every-thread-swept");
pub const WITH_OPEN_CALLS: Set<u64> = Set::new("with-open-calls/");
pub const ROUTES: Map<u64, crate::Route> = Map::new("route/");
// the account each thread's latest model call went to, and who answered it
pub const PICKS: Map<u64, Pick> = Map::new("picked/");
// the services a thread's failed calls passed over, until it is answered (`routes::pass_over`)
// the service and account that last answered each thread: its next call there names it first
pub const PREFERRED: Map<u64, (String, String)> = Map::new("preferred-account/");
// who answered each of a thread's turns and summaries, by frame
pub const ANSWERED: Map<(u64, u64), crate::Answerer> = Map::new("answered/");
// the rooms harness seeded from an agent's `listen` (`listening::seed`): chat's choice stands after
pub const SEEDED: Set<(AccountNumber, String)> = Set::new("seeded/");
// message waits that watch their room (`Op::Watch`); one armed before that listened instead
pub const WATCHED: Set<u64> = Set::new("wait-watched/");
// what each conversation was last told of each chat room's rules (`room_rules.rs`)
pub const RULES_TOLD: Map<(u64, String), crate::room_rules::Told> = Map::new("rules-told/");
pub const SEALED_FOR: Map<u64, (String, Option<String>)> = Map::new("sealed-for/");
pub const FINAL_ERRORS: Map<(AccountNumber, u64), FinalError> = Map::new("final-error/");
pub const MODEL_KEPT: Map<u64, crate::ModelKept> = Map::new("model-kept/");

pub const SECTIONS: Map<(String, String), SectionRow> = Map::new("code-section/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SectionRow {
    pub code: BlobId,
    pub section: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lane {
    pub provider: String,
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Live {
    pub call: String,
    pub outcome: Option<Body>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Binding {
    pub thread: u64,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Conversations {
    pub manager: AccountNumber,
    // how many conversations were started or forked since it was claimed
    pub rev: u64,
}

impl Kind for Conversations {
    const KIND: &'static str = "harness.agent-conversation";
}

// a watched egress stream in flight: egress answers it by its deadline, and `watch` is the run
// harness scheduled past that; flight/ holds the model asks made before they had no deadline
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Flight {
    pub made: u64,
    pub moved: u64,
    pub wait: u64,
    pub config: Option<BlobId>,
    pub watch: Option<EntryId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ModelAsk {
    pub made: u64,
    pub config: BlobId,
}

// a tool call's write awaiting its answer since block `height`: harness's code then, as a code
// change cancels the frame that awaits it, and the block egress answers by when each write asks
// egress for an answer whole
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Awaited {
    pub height: u64,
    pub code: Option<BlobId>,
    pub deadline: Option<u64>,
}

// a failed model call asked again: not before block `at`, nor before time `until` when the model
// named one, paced from block `since` at `since_time`
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Retry {
    pub attempt: u32,
    pub at: u64,
    pub until: Option<u64>,
    pub since: u64,
    pub since_time: u64,
    pub entry: Option<EntryId>,
}

// what a watched call streams from: an egress request, a workspace tool call routed by
// the labels it wants of a machine, or a compute run with its beat once paced
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Streamed {
    Egress(egress_contract::Request),
    Compute {
        body: Vec<u8>,
        want: compute::Want,
        keep: String,
        every: Option<u64>,
    },
    Routed {
        want: workspace::Want,
        call: workspace::Call,
    },
}

impl Streamed {
    pub fn place(&self) -> String {
        match self {
            Streamed::Egress(request) => request.service().to_owned(),
            Streamed::Routed { want, .. } => {
                format!("workspace wanting [{}]", want.labels.join(", "))
            }
            Streamed::Compute { .. } => compute::PROGRAM.to_owned(),
        }
    }
}

// a tool call whose stream harness opens and hears for its agent: what it streams from, and
// the call and conversation it wakes once the stream says its end
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Watching {
    pub thread: u64,
    pub agent: AccountNumber,
    pub call: String,
    pub tool: String,
    pub about: String,
    pub request: Streamed,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WatchHead {
    pub thread: u64,
    pub agent: AccountNumber,
    pub call: String,
    pub tool: String,
    pub about: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Heartbeat {
    pub height: u64,
    pub time: u64,
    pub body: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Clock {
    pub older: Tick,
    pub newer: Tick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tick {
    pub height: u64,
    pub time: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pick {
    pub service: String,
    pub account: Option<String>,
    pub summary: Option<u64>,
    pub label: Option<String>,
    pub organization: Option<String>,
}

pub(crate) fn newest_first(id: u64) -> u64 {
    u64::MAX - id
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Written {
    Thread(u64),
    Frame {
        thread: u64,
        seq: u64,
    },
    Call {
        thread: u64,
        call: String,
    },
    Held(u64),
    Withheld(u64),
    Partial(u64),
    Topic(u64),
    Tally(u64),
    /// the conversation an agent is current in, or that it keeps its own
    Agent(AccountNumber),
    /// what an agent last heard, and the conversation a place goes to
    Heard(AccountNumber),
    /// an agent's conversations, all or open
    Listed(AccountNumber),
    /// the conversations bound to an agent's places
    Bound(AccountNumber),
    /// the model a conversation keeps
    Kept(u64),
    /// one hour's sum of an agent's usage under one facet
    Usage {
        agent: AccountNumber,
        facet: UsageFacet,
        hour: u64,
    },
    /// one usage record, by the time it is kept at
    Record {
        agent: AccountNumber,
        time: u64,
    },
    Route,
    Armed(u64),
    FinalError {
        agent: AccountNumber,
        thread: u64,
    },
}

impl Written {
    pub fn thread(&self) -> Option<u64> {
        match self {
            Written::Thread(thread)
            | Written::Held(thread)
            | Written::Withheld(thread)
            | Written::Partial(thread)
            | Written::Topic(thread)
            | Written::Tally(thread)
            | Written::Armed(thread)
            | Written::Kept(thread)
            | Written::Frame { thread, .. }
            | Written::Call { thread, .. }
            | Written::FinalError { thread, .. } => Some(*thread),
            Written::Agent(_)
            | Written::Heard(_)
            | Written::Listed(_)
            | Written::Bound(_)
            | Written::Usage { .. }
            | Written::Record { .. }
            | Written::Route => None,
        }
    }

    // a key that `written` names so: what a block writing it lists
    pub fn key(&self) -> Vec<u8> {
        match self {
            Written::Thread(thread) => THREADS.key(thread),
            Written::Frame { thread, seq } => FRAMES.key(&(*thread, *seq)),
            Written::Call { thread, call } => CALLS.key(&(*thread, call.clone())),
            Written::Held(thread) => HELD.key(thread),
            Written::Withheld(thread) => WITHHELD.key(thread),
            Written::Partial(thread) => PARTIALS.key(thread),
            Written::Topic(thread) => TOPICS.key(thread),
            Written::Tally(thread) => TALLIES.key(thread),
            Written::Agent(agent) => CURRENT.key(agent),
            Written::Heard(agent) => LAST.key(agent),
            Written::Listed(agent) => OPEN_BY_AGENT.key(agent),
            Written::Bound(agent) => BOUND.key(agent),
            Written::Kept(thread) => MODEL_KEPT.key(thread),
            Written::Usage { agent, facet, hour } => stats::hour_key(*agent, facet, *hour),
            Written::Record { agent, time } => RECORDS.key(&(*agent, *time)),
            Written::Route => PROVIDER_WINDOWS.key(&()),
            Written::Armed(thread) => ARMED.key(thread),
            Written::FinalError { agent, thread } => FINAL_ERRORS.key(&(*agent, *thread)),
        }
    }
}

fn under<K: KeyCodec>(prefix: &[u8], key: &[u8]) -> Option<K> {
    let mut rest = key.strip_prefix(prefix)?;
    K::decode_key(&mut rest)
}

// what a key of a table keyed by thread names
type OfThread = fn(u64) -> Written;
// what a key of a table keyed by agent names
type OfAgent = fn(AccountNumber) -> Written;

pub fn written(key: &[u8]) -> Option<Written> {
    if let Some((thread, seq)) = under::<(u64, u64)>(b"frame/", key) {
        return Some(Written::Frame { thread, seq });
    }
    if let Some((thread, _)) = under::<(u64, u64)>(b"held/", key) {
        return Some(Written::Held(thread));
    }
    if let Some((thread, seq)) = under::<(u64, u64)>(&FRAMES.key(&()), key) {
        return Some(Written::Frame { thread, seq });
    }
    if let Some((thread, call)) = under::<(u64, String)>(&CALLS.key(&()), key) {
        return Some(Written::Call { thread, call });
    }
    if let Some((agent, thread)) = under::<(AccountNumber, u64)>(&FINAL_ERRORS.key(&()), key) {
        return Some(Written::FinalError { agent, thread });
    }
    if let Some((agent, facet, hour)) = stats::hour_of(key) {
        return Some(Written::Usage { agent, facet, hour });
    }
    if let Some((agent, time)) = under::<(AccountNumber, u64)>(&RECORDS.key(&()), key) {
        return Some(Written::Record { agent, time });
    }
    let threads: [(Vec<u8>, OfThread); 12] = [
        (THREADS.key(&()), Written::Thread),
        (crate::external::EXTERNAL.key(&()), Written::Thread),
        (HELD.key(&()), Written::Held),
        (WITHHELD.key(&()), Written::Withheld),
        (PARTIALS.key(&()), Written::Partial),
        (PIECES.key(&()), Written::Partial),
        (TOPICS.key(&()), Written::Topic),
        (LAST_TURNS.key(&()), Written::Thread),
        (TALLIES.key(&()), Written::Tally),
        (ARMED.key(&()), Written::Armed),
        (SEALED_ANSWERS.key(&()), Written::Thread),
        (MODEL_KEPT.key(&()), Written::Kept),
    ];
    for (prefix, wrote) in threads {
        if let Some(thread) = under::<u64>(&prefix, key) {
            return Some(wrote(thread));
        }
    }
    let agents: [(Vec<u8>, OfAgent); 7] = [
        (CURRENT.key(&()), Written::Agent),
        (crate::external::EXTERNAL_AGENTS.key(&()), Written::Agent),
        (LAST.key(&()), Written::Heard),
        (PLACES.key(&()), Written::Heard),
        (BY_AGENT.key(&()), Written::Listed),
        (OPEN_BY_AGENT.key(&()), Written::Listed),
        (BOUND.key(&()), Written::Bound),
    ];
    for (prefix, wrote) in agents {
        if let Some(agent) = under::<AccountNumber>(&prefix, key) {
            return Some(wrote(agent));
        }
    }
    let routes = [
        PROVIDER_WINDOWS.key(&()),
        PROVIDER_MODELS.key(&()),
        GATEWAYS.key(&()),
    ];
    let route = routes.iter().any(|prefix| key.starts_with(prefix));
    route.then_some(Written::Route)
}

pub(crate) const INHERITED_THROUGH: Map<u64, u64> = Map::new("inherited-through/");

pub(crate) const CARRIED: Map<(u64, String, u64), crate::CarriedOp> = Map::new("carried/");
pub(crate) const CARRIED_COUNT: Map<(u64, String), u64> = Map::new("carried-count/");
pub(crate) const CARRIED_ASKS: Map<(u64, String, String), u64> = Map::new("carried-asks/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CARRIED.table(),
    CARRIED_COUNT.table(),
    CARRIED_ASKS.table(),
    POST_ORIGINS.table(),
    POST_TURNS.table(),
    POST_THINKING.table(),
    ASKED_THINKING.table(),
    ACTIVITY_POSTS.table(),
    ACTIVITY_INPUTS.table(),
    ACTIVITY_ORIGINS.table(),
    ACTIVITY_PLACES.table(),
    ACTIVITY_PARTS.table(),
    ACTIVITY_TURNS.table(),
    CONVERSATIONS.table(),
    crate::retired::PROVIDER_ROUTES.table(),
    crate::retired::PREFERRED_SERVICES.table(),
    PROVIDER_WINDOWS.table(),
    PROVIDER_MODELS.table(),
    GATEWAYS.table(),
    EXTENSIONS.table(),
    OWNERS.table(),
    SEALED_ANSWERS.table(),
    LAST.table(),
    THREADS.table(),
    PLACES.table(),
    BOUND.table(),
    CURRENT.table(),
    HEIRS.table(),
    WORK.table(),
    VACATED.table(),
    ALSO.table(),
    crate::covers::COVERS.table(),
    crate::covers::COVERED.table(),
    crate::covers::ONCE.table(),
    FRAMES.blob_ids_table(),
    FRAMES.inline_table(),
    HELD.blob_ids_table(),
    HELD.inline_table(),
    HELD_ACTIVITY.table(),
    HELD_MARKS.table(),
    HELD_PARTS.table(),
    HELD_ROOMS.table(),
    SEALED.table(),
    SEALED_PARTS.table(),
    RELINED.table(),
    LANES.table(),
    ASKED.table(),
    CALL_POSITIONS.table(),
    POST_PLACES.table(),
    CALLS.table(),
    PARTIALS.table(),
    PASSES.table(),
    PIECES.table(),
    REPLIES.table(),
    LIVE.blob_ids_table(),
    LIVE.inline_table(),
    SHOWN.table(),
    PICTURES.table(),
    HELD_PICTURES.table(),
    CALL_PICTURES.table(),
    crate::moved_pictures::FILE_PICTURES.table(),
    crate::moved_pictures::HELD_FILE_PICTURES.table(),
    crate::moved_pictures::CALL_FILE_PICTURES.table(),
    PICTURE_PARTS.table(),
    PICTURE_WORDS.table(),
    LOOKING.table(),
    HIDDEN.table(),
    TOPICS.table(),
    LAST_TURNS.table(),
    TALLIES.table(),
    BOOKINGS.table(),
    WAIT_WAKES.table(),
    WAKE_WAITS.table(),
    FLIGHTS.table(),
    MODEL_ASKS.table(),
    RETRIES.table(),
    MODEL_FAILURES.table(),
    COMPACTION_GAVE_UP.table(),
    RETRY_SINCE.table(),
    SWEEP_AT.table(),
    REPORTS.table(),
    DROPPED.table(),
    crate::retired::BUDGET_FACTS.table(),
    crate::retired::PACES.table(),
    COUNT.table(),
    WATCHES.table(),
    CUT_WATCHES.table(),
    WATCH_COUNT.table(),
    HEARTBEATS.table(),
    CLOCK.table(),
    WAITS.table(),
    WAIT_COUNT.table(),
    NOT_OVER_FILLED.table(),
    NOT_OVER_FILL_DONE.table(),
    AWAITED.table(),
    STREAMING.table(),
    RUNNING.table(),
    EVERY_THREAD_SWEPT.table(),
    ROUTES.table(),
    PICKS.table(),
    crate::retired::PASSED.table(),
    PREFERRED.table(),
    ANSWERED.table(),
    RULES_TOLD.table(),
    SEALED_FOR.table(),
    FINAL_ERRORS.table(),
    crate::retired::UNANSWERED.table(),
    crate::retired::UNANSWERED_CLOSED.table(),
    crate::retired::QUEUED.table(),
    MODEL_KEPT.table(),
    SECTIONS.table(),
    crate::tools::file::FOLDERS.table(),
    crate::network_list::LIST.table(),
    crate::network_context::NETWORK_CONTEXT.table(),
    crate::network_context::CONTEXT_KEPT.table(),
    crate::network_context::CONTEXT_TOLD.table(),
    INHERITED_THROUGH.table(),
    crate::gather::GROUPS_TABLE,
    crate::gather::CUT_GROUPS_TABLE,
    crate::gather::PARENTS_TABLE,
    crate::model_change::CHANGES.table(),
    crate::idle_compaction::CHECKS.table(),
    crate::kept_system::KEPT.table(),
    crate::promises::PROMISES.table(),
    crate::promises::ENTRIES.table(),
    crate::promises::COUNT.table(),
    crate::summaries::STREAMS_TABLE,
    crate::optional_compaction::OPTIONAL.table(),
    crate::usage::RECORDS.table(),
    crate::usage::COMPLETE.table(),
    crate::usage::ENDS.table(),
    crate::usage::STARTS.table(),
    crate::usage::CURSOR.table(),
    crate::usage::ATTEMPTS.table(),
    crate::refusals::STOP_DETAILS.table(),
    crate::usage::EXECUTIONS.table(),
    crate::usage::PURPOSE.table(),
    crate::usage::FRAME_KEYS.table(),
    crate::usage::EVENTS.table(),
    crate::usage::SUMMARIES.table(),
    crate::usage::egress::REQUESTS.table(),
    crate::usage::egress::COUNTS.table(),
    crate::usage::tools::KEYS.table(),
    crate::meter::HOURS.table(),
    crate::usage::hours::BY_MODEL.table(),
    crate::usage::hours::BY_THREAD.table(),
    crate::usage::hours::PROVIDERS.table(),
    crate::usage::hours::SINCE.table(),
    crate::usage::hours::FILLED.table(),
    crate::usage::hours::FILL_DONE.table(),
    crate::usage::stats::STATS.table(),
    crate::usage::stats::SINCE.table(),
    crate::usage::stats::FILLED.table(),
    crate::usage::stats::FILL_DONE.table(),
    crate::channels::INDEXED.table(),
    crate::channels::INDEX_DONE.table(),
    crate::channels::INHERITED.table(),
    crate::channels::INHERITING.table(),
    crate::channels::OPEN_FILLED.table(),
    crate::channels::OPEN_FILL_DONE.table(),
    crate::retired::TAKEN_OVER.table(),
    crate::owed::RECORDS.table(),
    crate::owed::RECORD_COUNT.table(),
    crate::answering::ANSWERS.table(),
    crate::posted::LAST_ANSWERED.table(),
    crate::posted::HANDED.table(),
    crate::posted::HANDED_BY.table(),
    crate::given::GIVEN.table(),
    crate::given::GIVEN_AT.table(),
    crate::given::TOLD.table(),
    crate::respelled::RESPELLING.table(),
    crate::resumed_lines::WITHDRAWN.table(),
    crate::resumed_lines::WITHDRAW_DONE.table(),
    crate::quiet::QUIETING.table(),
];
