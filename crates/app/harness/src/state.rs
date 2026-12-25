//! Everything harness keeps: provider windows and models, threads by agent, current and bound threads, each place's
//! last thread, frames, held input, sealed parts, tool and live calls, withheld frames, streaming
//! replies, each thread's topic and tally, booked runs, watched streams, what a written key names.
use ::program::{BlobId, EntryId};
pub(crate) use harness_contract::{CONVERSATIONS, Conversations};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use identity_contract::AccountNumber;
use notifications_contract::Source;
use store::{Counted, Item, Map, Set, Shrunk};

use crate::pictures::{Hidden, Picture, PicturePart, PictureWords};
use crate::threads::Threads;

use crate::{
    Body, Booking, CallRow, Extension, FinalError, Gateway, ModelPrice, Partial, Place,
    ProviderModel, Sealed, SealedAnswer, Tally, Window,
};

pub(crate) const POST_ORIGINS: Map<String, (u64, String)> = Map::new("post-origin/");
pub(crate) const POST_TURNS: Map<(u64, String), crate::post_facts::PostTurn> =
    Map::packed("post-turn/", "post-turns/").brought_by("turns of posts in packs");
pub(crate) const POST_THINKING: Map<(u64, String), crate::Thinking> =
    Map::packed("post-thinking/", "posts-thinking/").brought_by("thinking of posts in packs");
pub(crate) const ASKED_THINKING: Map<u64, crate::Thinking> = Map::new("asked-thinking/");

pub(crate) const ACTIVITY_POSTS: Map<(u64, String), String> = Map::new("activity-post/");
pub(crate) const ACTIVITY_INPUTS: Map<u64, (u64, Place)> = Map::new("activity-input/");
pub(crate) const ACTIVITY_ORIGINS: Map<u64, Place> = Map::new("activity-origin/");
pub(crate) const ACTIVITY_PLACES: Map<(String, u64), Place> = Map::new("activity-place/");
pub(crate) const ACTIVITY_CALLS: Set<(u64, String)> = Set::new("activity-call/");
pub(crate) const ACTIVITY_TURNS: Map<u64, crate::public_activity::TurnSoFar> =
    Map::new("activity-turn/");
pub(crate) const ACTIVITY_KINDS: Map<u64, crate::ToolKind> = Map::new("activity-kind/");
pub(crate) const ACTIVITY_ICONS: Map<u64, String> = Map::new("activity-icon/");
// what each call that streams does, by its conversation and watch, for as long as it streams
pub(crate) const ACTIVITY_STREAMS: Map<(u64, u64), crate::public_activity::Does> =
    Map::new("activity-stream/");
pub(crate) const ACTIVITY_CHANNELS: Set<(u64, String)> = Set::new("activity-channel/");
pub(crate) const ACTIVITY_PARTS: Set<(String, String, u64)> = Set::new("activity-part/");
pub const PROVIDER_WINDOWS: Map<(String, String), Window> = Map::new("provider-window/");
pub const PROVIDER_MODELS: Map<(String, String), ProviderModel> = Map::new("provider-model/");
pub const PRICES: Map<(String, String, u64), ModelPrice> = Map::new("price/");
pub const GATEWAYS: Map<String, Gateway> = Map::new("gateway/");
pub const EXTENSIONS: Item<Vec<Extension>> = Item::new("extensions");
pub const OWNERS: Item<ownership_contract::GroupId> = Item::new("owners");
pub const SEALED_ANSWERS: Map<u64, SealedAnswer> = Map::new("sealed-answer/");
pub const LAST: Map<AccountNumber, (Source, u64)> = Map::new("last/");
pub const THREADS: Threads = Threads::new("thread/");
pub const BY_AGENT: Set<(AccountNumber, u64)> = Set::new("by-agent/");
pub const OPEN_BY_AGENT: Counted<AccountNumber, u64> =
    Counted::new("open-by-agent/", "open-count/");
pub const OPENED: Map<AccountNumber, u64> = Map::new("opened-by-agent/");
pub const PLACES: Map<(AccountNumber, String), u64> = Map::new("place/");
pub const BOUND: Map<(AccountNumber, String), Binding> = Map::new("bound/");
pub const CURRENT: Map<AccountNumber, u64> = Map::new("current/");
pub const HEIRS: Map<u64, u64> = Map::new("heir/");
// each work conversation (`OpenWork`) and the conversation it tells when it closes
pub const WORK: Map<u64, u64> = Map::new("work/");
pub const VACATED: Map<(AccountNumber, String), u64> = Map::new("vacated/");
pub const ALSO: Map<(u64, String), Place> = Map::new("also/");
pub(crate) const FRAMES: crate::transcript::Transcript =
    crate::transcript::Transcript::new("frame-blob/", "frame/", "frame-run/", "frame-read/");
pub(crate) const HELD: crate::payloads::Payloads<(u64, u64), Body> =
    crate::payloads::Payloads::new("held-blob/", "held/");
pub(crate) const HELD_CONTINUATIONS: Set<(u64, u64)> = Set::new("held-continuation/");
pub(crate) const HELD_ACTIVITY: Map<(u64, u64), String> = Map::new("held-activity/");
pub(crate) const HELD_MARKS: Map<(String, u64, String), Place> = Map::new("held-mark/");
pub(crate) const HELD_PARTS: Map<(String, String, u64, String), Place> = Map::new("held-part/");
pub(crate) const HELD_ROOMS: Set<(u64, String)> = Set::new("held-room/");
pub const SEALED: Map<(u64, u64), Sealed> = Map::new("sealed/");
pub const SEALED_PARTS: Map<(u64, u64), Vec<BlobId>> = Map::new("sealed-parts/");
pub const RELINED: Item<u64> = Item::new("relined/next");
pub const LANES: Map<(u64, u64), Lane> =
    Map::packed("lane/", "lanes/").brought_by("lanes in packs");
pub const ASKED: Map<u64, Lane> = Map::new("asked-lane/");
pub(crate) const CALL_POSITIONS: Map<(u64, String), (u64, u64)> =
    Map::packed("call-position/", "call-positions/").brought_by("places of calls in packs");
// the frame that says how each call ended, which may come long after the one that made it
pub(crate) const CALL_ENDS: Map<(u64, String), u64> = Map::packed("call-end/", "call-ends/");
pub(crate) const POST_PLACES: Map<(u64, String), Option<Place>> = Map::new("post-place/");
pub(crate) const REPLIES: Map<u64, u64> = Map::new("reply-number/");
pub const CALLS: Map<(u64, String), CallRow> =
    Map::packed("call/", "calls/").brought_by("calls in packs");
pub const WITHHELD: Set<(u64, u64)> = Set::new("withheld/");
pub const PARTIALS: Map<u64, Partial> = Map::new("partial/");
pub const PASSES: Map<u64, u64> = Map::new("last-pass/");
pub(crate) const COMPACTION_NOTED: Set<u64> = Set::new("compaction-noted/");
pub const PIECES: Map<(u64, u64, u64), String> = Map::new("piece/");
pub(crate) const LIVE: crate::payloads::Payloads<(u64, u64), Live> =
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
pub const HEARING: Map<(u64, u64), crate::voices::Hearing> = Map::new("hearing/");
pub const HIDDEN: Map<u64, Hidden> = Map::new("hidden/");
/// a thread's topic: the one line its agent last set with `thread_topic`
pub const TOPICS: Map<u64, String> = Map::new("topic/");
pub(crate) const ASKED_IN: Map<u64, crate::AskedIn> = Map::new("asked-in/");
pub const LAST_TURNS: Map<u64, u64> = Map::new("last-turn/");
pub const TALLIES: Map<u64, Tally> = Map::new("tally/");
pub const BOOKINGS: Map<u64, Booking> = Map::new("booking/");
pub const BOOKED: Set<(AccountNumber, u64)> = Set::new("booked/");
pub const AHEAD: Set<(AccountNumber, u64)> = Set::new("booked-ahead/");
pub const AHEAD_KEPT: Set<AccountNumber> = Set::new("booked-ahead-kept/");
pub const BOOKED_FOR: Map<u64, u64> = Map::new("booked-for/");
pub(crate) const UNDER_WAY: Set<u64> = Set::new("booked-under-way/");
pub const WAIT_WAKES: Map<u64, u64> = Map::new("wait-wake/");
pub const WAKE_WAITS: Map<u64, u64> = Map::new("wake-wait/");
pub const FLIGHTS: Map<u64, Flight> = Map::new("flight/");
pub const MODEL_ASKS: Map<u64, ModelAsk> = Map::new("model_ask/");
pub const RETRIES: Map<u64, Retry> = Map::new("retry/");
pub const MODEL_FAILURES: Map<u64, u32> = Map::new("model-failures/");
pub(crate) const COMPACTION_GAVE_UP: Set<u64> = Set::new("compaction-gave-up/");
pub const RETRY_SINCE: Map<u64, u64> = Map::new("retry-since/");
pub const REPORTS: Map<(AccountNumber, u64), String> = Map::new("report/");
pub const REPORTING: Set<AccountNumber> = Set::new("reporting/");
pub const DROPPED: Map<(AccountNumber, AccountNumber, u64), String> = Map::new("report-dropped/");
// a thread whose general input waits out its agent's `settle`, and the wake-up that ends it
pub const COUNT: Item<u64> = Item::new("count");
pub const WATCHES: crate::recode::Watches = crate::recode::Watches::new("watched/");
pub const CUT_WATCHES: Map<u64, Shrunk<WatchHead>> = Map::new("watch/");
pub const WATCH_COUNT: Item<u64> = Item::new("watch-count");
pub const WAITS: Map<u64, crate::waits::WaitRow> = Map::new("wait/");
pub const WAITING: Set<(AccountNumber, u64)> = Set::new("waiting/");
pub const ARMED: Set<(u64, u64)> = Set::new("armed/");
pub const NOT_OVER: Counted<AccountNumber, u64> = Counted::new("not-over/", "not-over-count/");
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
pub const RELAYING: Map<u64, Vec<String>> = Map::new("relaying/");
pub const ROUTES: Map<u64, crate::Route> = Map::new("route/");
// the account each thread's latest model call went to, and who answered it
pub const PICKS: Map<u64, Pick> = Map::new("picked/");
// the services a thread's failed calls passed over, until it is answered (`routes::pass_over`)
// the service and account that last answered each thread: its next call there names it first
pub const PREFERRED: Map<u64, (String, String)> = Map::new("preferred-account/");
pub const ANSWERED: Map<(u64, u64), crate::Answerer> =
    Map::packed("answered/", "answerers/").brought_by("answerers in packs");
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
// change cancels the frame that awaits it; `deadline` held the block egress answered by
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Awaited {
    pub height: u64,
    pub code: Option<BlobId>,
    pub deadline: Option<u64>,
}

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
// the labels it wants of a machine or to the node it names, or a compute run, whose `every` held a beat compute no longer reads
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
        call: workspace::ToolCall,
    },
    RoutedTo {
        node: Option<Vec<u8>>,
        want: workspace::Want,
        call: workspace::ToolCall,
    },
}

impl Streamed {
    pub fn place(&self) -> String {
        match self {
            Streamed::Egress(request) => request.service().to_owned(),
            Streamed::RoutedTo {
                node: Some(node), ..
            } => format!("workspace on node {}", abi::hex(node)),
            Streamed::Routed { want, .. } | Streamed::RoutedTo { want, .. } => {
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

pub(crate) const INHERITED_THROUGH: Map<u64, u64> = Map::new("inherited-through/");

pub(crate) const CARRIED: Map<(u64, String, u64), crate::CarriedOp> =
    Map::packed("carried/", "carried-ops/").brought_by("carried ops in packs");
pub(crate) const CARRIED_COUNT: Map<(u64, String), u64> = Map::new("carried-count/");
pub(crate) const CARRIED_ASKS: Map<(u64, String, String), u64> = Map::new("carried-asks/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
    CARRIED.table(),
    CARRIED.packs_table(),
    CARRIED_COUNT.table(),
    CARRIED_ASKS.table(),
    POST_ORIGINS.table(),
    crate::spoke_last::SPOKE_LAST.table(),
    POST_TURNS.table(),
    POST_TURNS.packs_table(),
    POST_THINKING.table(),
    POST_THINKING.packs_table(),
    ASKED_THINKING.table(),
    ACTIVITY_POSTS.table(),
    ACTIVITY_INPUTS.table(),
    ACTIVITY_ORIGINS.table(),
    ACTIVITY_PLACES.table(),
    ACTIVITY_PARTS.table(),
    ACTIVITY_TURNS.table(),
    ACTIVITY_KINDS.table(),
    ACTIVITY_ICONS.table(),
    ACTIVITY_STREAMS.table(),
    CONVERSATIONS.table(),
    crate::retired::PROVIDER_ROUTES.table(),
    crate::retired::PREFERRED_SERVICES.table(),
    PROVIDER_WINDOWS.table(),
    PROVIDER_MODELS.table(),
    PRICES.table(),
    GATEWAYS.table(),
    OWNERS.table(),
    EXTENSIONS.table(),
    SEALED_ANSWERS.table(),
    LAST.table(),
    THREADS.table(),
    crate::threads::ASKING.table(),
    crate::threads::ASKING_KEPT.table(),
    crate::threads::MOVED.table(),
    OPENED.table(),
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
    FRAMES.tables()[0],
    FRAMES.tables()[1],
    FRAMES.tables()[2],
    HELD.blob_ids_table(),
    HELD.inline_table(),
    HELD_ACTIVITY.table(),
    HELD_MARKS.table(),
    HELD_PARTS.table(),
    HELD_ROOMS.table(),
    SEALED.table(),
    SEALED_PARTS.table(),
    crate::leaving::LEAVING.table(),
    crate::leaving::BOOKED_FOR.table(),
    crate::uploads::UPLOADS.table(),
    RELINED.table(),
    LANES.table(),
    LANES.packs_table(),
    ASKED.table(),
    CALL_POSITIONS.table(),
    CALL_POSITIONS.packs_table(),
    CALL_ENDS.table(),
    CALL_ENDS.packs_table(),
    crate::moments::MOMENTS.table(),
    crate::moments::MOMENTS.packs_table(),
    crate::moments::STEPS.table(),
    crate::moments::STEPS.packs_table(),
    crate::moments::NOTED.table(),
    POST_PLACES.table(),
    CALLS.table(),
    CALLS.packs_table(),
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
    HEARING.table(),
    crate::copies::COPIES.table(),
    crate::unheard::UNHEARD.table(),
    HIDDEN.table(),
    TOPICS.table(),
    ASKED_IN.table(),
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
    crate::unbooked::WAKES.table(),
    crate::unbooked::REPORTS.table(),
    REPORTS.table(),
    DROPPED.table(),
    crate::retired::BUDGET_FACTS.table(),
    crate::retired::PACES.table(),
    COUNT.table(),
    WATCHES.table(),
    CUT_WATCHES.table(),
    WATCH_COUNT.table(),
    crate::retired::HEARTBEATS.table(),
    WAITS.table(),
    WAIT_COUNT.table(),
    NOT_OVER_FILLED.table(),
    NOT_OVER_FILL_DONE.table(),
    AWAITED.table(),
    crate::let_go::CALL_ASKS.table(),
    crate::let_go::RUN_ASKS.table(),
    crate::under_way::SENT.table(),
    crate::under_way::UNDER_WAY.table(),
    STREAMING.table(),
    RUNNING.table(),
    EVERY_THREAD_SWEPT.table(),
    crate::cut_off::PICKING_UP.table(),
    ROUTES.table(),
    PICKS.table(),
    crate::retired::PASSED.table(),
    PREFERRED.table(),
    ANSWERED.table(),
    ANSWERED.packs_table(),
    RULES_TOLD.table(),
    SEALED_FOR.table(),
    FINAL_ERRORS.table(),
    crate::retired::UNANSWERED.table(),
    crate::retired::UNANSWERED_CLOSED.table(),
    crate::retired::QUEUED.table(),
    MODEL_KEPT.table(),
    SECTIONS.table(),
    crate::tools::file::FOLDERS.table(),
    crate::tools::file::BROUGHT.table(),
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
    crate::kept_system::KEPT.blob_ids_table(),
    crate::kept_system::KEPT.inline_table(),
    crate::kept_tools::KEPT.table(),
    crate::kept_tools::SENT.blob_ids_table(),
    crate::kept_tools::SENT.inline_table(),
    crate::kept_tools::TOLD.blob_ids_table(),
    crate::kept_tools::TOLD.inline_table(),
    crate::promises::PROMISES.table(),
    crate::promises::ENTRIES.table(),
    crate::promises::COUNT.table(),
    crate::summaries::STREAMS_TABLE,
    crate::optional_compaction::OPTIONAL.table(),
    crate::unsummarized::LEFT_OUT.table(),
    crate::usage::RECORDS.table(),
    crate::usage::RECORDS.packs_table(),
    crate::usage::COMPLETE.table(),
    crate::usage::ENDS.table(),
    crate::usage::STARTS.table(),
    crate::usage::CURSOR.table(),
    crate::usage::ATTEMPTS.table(),
    crate::refusals::STOP_DETAILS.table(),
    crate::refusals::FRESH_STARTS.table(),
    crate::usage::EXECUTIONS.table(),
    crate::usage::PURPOSE.table(),
    crate::usage::FRAME_KEYS.table(),
    crate::usage::FRAME_KEYS.packs_table(),
    crate::usage::EVENTS.table(),
    crate::usage::SUMMARIES.table(),
    crate::usage::egress::REQUESTS.table(),
    crate::usage::egress::REQUESTS.packs_table(),
    crate::usage::egress::COUNTS.table(),
    crate::usage::egress::COUNTS.packs_table(),
    crate::usage::tools::KEYS.table(),
    crate::usage::tools::KEYS.packs_table(),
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
    crate::at_work::TOLD.table(),
    crate::respelled::RESPELLING.table(),
    crate::resumed_lines::WITHDRAWN.table(),
    crate::resumed_lines::WITHDRAW_DONE.table(),
    crate::quiet::QUIETING.table(),
    crate::idle_compaction::DUE.table(),
    crate::promises::PROMISING.table(),
    crate::promises::ASKING.table(),
    crate::retired::MANAGED_SERVICES.table(),
    crate::retired::SHARED_SERVICES.table(),
    crate::retired::UNANSWERED_HELD.table(),
    crate::retired::UNANSWERED_UNHEARD.table(),
    crate::calls::QUIET.table(),
    crate::calls::WAITED.table(),
    crate::calls::STARTED.table(),
    crate::channels::OPEN_ROOMS.table(),
    crate::refusals::REFUSED_ONCE.table(),
    ACTIVITY_CHANNELS.table(),
    HELD_CONTINUATIONS.table(),
    COMPACTION_NOTED.table(),
    REPORTING.table(),
    PAIRED_WITH_SETTLED_RECEIPTS.table(),
    SPLICES_CHECKED.table(),
    MESSAGE_WAITS.table(),
    MESSAGE_WAITS_AT.table(),
    WITH_OPEN_CALLS.table(),
    RELAYING.table(),
    SEEDED.table(),
    WATCHED.table(),
    crate::under_way::UNDER_WAY_IN.table(),
    crate::under_way::UNDER_WAY_OF.pairs_table(),
    crate::under_way::UNDER_WAY_OF.counts_table(),
    crate::owed::RECORDS_AT.table(),
    crate::owed::RECORDS_BY.table(),
    crate::owed::RECORDS_UNHEARD.table(),
    crate::channels::BY_CHANNEL.table(),
    crate::channels::OPEN_AT.table(),
    crate::external::EXTERNAL.table(),
    crate::external::EXTERNAL_AGENTS.table(),
    ACTIVITY_CALLS.table(),
    BY_AGENT.table(),
    OPEN_BY_AGENT.pairs_table(),
    OPEN_BY_AGENT.counts_table(),
    WITHHELD.table(),
    BOOKED.table(),
    AHEAD.table(),
    AHEAD_KEPT.table(),
    BOOKED_FOR.table(),
    UNDER_WAY.table(),
    WAITING.table(),
    ARMED.table(),
    NOT_OVER.pairs_table(),
    NOT_OVER.counts_table(),
];
