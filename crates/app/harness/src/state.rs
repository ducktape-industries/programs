//! Everything harness keeps: provider windows and models, threads by agent, current and bound threads, each place's
//! last thread, frames, held input, sealed parts, tool and live calls, withheld frames, streaming
//! replies, each thread's topic and tally, booked runs, watched streams, what a written key names.
use ::program::{BlobId, EntryId, ProgramId};
use abi::role::halo::http::Head;
pub(crate) use harness_contract::{CONVERSATIONS, Conversations};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use identity_role::AccountNumber;
use model_wire::pace::Pace;
use notifier_trait::Source;
use pending_trait::Delivery;
use store::{Counted, Item, Map, Set, Shrunk};

use crate::pictures::{Hidden, Picture, PictureWords, ShownPicture};
use crate::threads::{Lives, ModelAsk, Part, Threads, part};

use crate::{
    Body, Booking, CallRow, Extension, FinalError, Gateway, ModelPrice, Partial, Place,
    ProviderModel, Sealed, SealedAnswer, Tally, Window,
};

pub(crate) const POST_ORIGINS: Map<String, (u64, String)> = Map::new("post-origin/");
pub(crate) const POST_TURNS: Map<(u64, String), crate::post_facts::PostTurn> =
    Map::packed("post-turn/", "post-turns/").brought_by("turns of posts in packs");
pub(crate) const POST_THINKING: Map<(u64, String), crate::Thinking> =
    Map::packed("post-thinking/", "posts-thinking/").brought_by("thinking of posts in packs");
pub(crate) const ASKED_THINKING: Part<crate::Thinking> = part!(thinking);

pub(crate) const ACTIVITY_POSTS: Map<(u64, String), String> = Map::new("activity-post/");
pub(crate) const ACTIVITY_INPUTS: Part<(u64, Place)> = part!(input);
pub(crate) const ACTIVITY_ORIGINS: Part<Place> = part!(origin);
pub(crate) const ACTIVITY_PLACES: Map<(String, u64), Place> = Map::new("activity-place/");
pub(crate) const ACTIVITY_CALLS: Set<(u64, String)> = Set::new("activity-call/");
pub(crate) const ACTIVITY_CHANNELS: Set<(u64, String)> = Set::new("activity-channel/");
pub(crate) const ACTIVITY_PARTS: Set<(String, String, u64)> = Set::new("activity-part/");
pub const PROVIDER_WINDOWS: Map<(String, String), Window> = Map::new("provider-window/");
pub const PROVIDER_MODELS: Map<(String, String), ProviderModel> = Map::new("provider-model/");
pub const PRICES: Map<(String, String, u64), ModelPrice> = Map::new("price/");
pub const GATEWAYS: Map<String, Gateway> = Map::new("gateway/");
pub const EXTENSIONS: Item<Vec<Extension>> = Item::new("extensions");
pub const OWNERS: Item<ownership_role::GroupId> = Item::new("owners");
pub const SEALED_ANSWERS: Map<u64, SealedAnswer> = Map::new("sealed-answer/");
pub const LAST: Map<AccountNumber, (Source, u64)> = Map::new("last/");
pub const THREADS: Threads = Threads;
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
pub const LANES: Map<(u64, u64), Lane> =
    Map::packed("lane/", "lanes/").brought_by("lanes in packs");
pub const ASKED: Part<Lane> = part!(lane);
pub(crate) const CALL_POSITIONS: Map<(u64, String), (u64, u64)> =
    Map::packed("call-position/", "call-positions/").brought_by("places of calls in packs");
// the frame that says how each call ended, which may come long after the one that made it
pub(crate) const CALL_ENDS: Map<(u64, String), u64> = Map::packed("call-end/", "call-ends/");
pub(crate) const POST_PLACES: Map<(u64, String), Option<Place>> = Map::new("post-place/");
pub(crate) const REPLIES: Part<u64> = part!(replies);
pub const CALLS: Map<(u64, String), CallRow> =
    Map::packed("call/", "calls/").brought_by("calls in packs");
pub const WITHHELD: Set<(u64, u64)> = Set::new("withheld/");
pub(crate) const READ_LATER: Set<(u64, u64)> = Set::new("read-later/");
pub const PARTIALS: Map<u64, Partial> = Map::new("partial/");
pub const PASSES: Map<u64, u64> = Map::new("last-pass/");
pub(crate) const COMPACTION_NOTED: Set<u64> = Set::new("compaction-noted/");
pub const PIECES: Map<(u64, u64, u64), String> = Map::new("piece/");
pub(crate) const LIVE: Lives = Lives::new("live-blob/", "live/");
pub const SHOWN: Map<(u64, String), String> = Map::new("shown/");
// the pictures each frame came with (`pictures.rs`), where files holds each; a held input's
// until it is appended, a tool call's until its result is; and how far the model refused them
pub const PICTURES: Map<(u64, u64), Vec<Picture>> = Map::new("pictured/");
pub const HELD_PICTURES: Map<(u64, u64), Vec<Picture>> = Map::new("held-pictured/");
pub const CALL_PICTURES: Map<(u64, String), Vec<Picture>> = Map::new("call-pictured/");
pub const PICTURES_SHOWN: Map<(u64, u64), Vec<ShownPicture>> = Map::new("picture-shown/");
pub const PICTURE_WORDS: Map<(u64, u64), Vec<PictureWords>> = Map::new("picture-words/");
pub const LOOKING: Map<u64, u64> = Map::new("looking/");
pub const HEARING: Map<(u64, u64), crate::voices::Hearing> = Map::new("hearing/");
pub const HIDDEN: Map<u64, Hidden> = Map::new("hidden/");
/// a thread's topic: the one line its agent last set with `thread_topic`
pub const TOPICS: Map<u64, String> = Map::new("topic/");
pub(crate) const ASKED_IN: Map<u64, crate::AskedIn> = Map::new("asked-in/");
pub const LAST_TURNS: Part<u64> = part!(last_turn);
pub const TALLIES: Part<Tally> = part!(tally);
pub const BOOKINGS: Map<u64, Booking> = Map::new("booking/");
pub const BOOKED: Set<(AccountNumber, u64)> = Set::new("booked/");
pub const AHEAD: Set<(AccountNumber, u64)> = Set::new("booked-ahead/");
pub const AHEAD_KEPT: Set<AccountNumber> = Set::new("booked-ahead-kept/");
pub const BOOKED_FOR: Map<u64, u64> = Map::new("booked-for/");
pub(crate) const UNDER_WAY: Set<u64> = Set::new("booked-under-way/");
pub const WAIT_WAKES: Map<u64, u64> = Map::new("wait-wake/");
pub const WAKE_WAITS: Map<u64, u64> = Map::new("wake-wait/");
pub const MODEL_ASKS: Part<ModelAsk> = part!(ask);
/// The run of harness that asked a conversation's model and waits for the answer (`own_runs.rs`).
pub(crate) const ASKED_BY: Map<u64, u64> = Map::new("asked-by/");
pub const RETRIES: Map<u64, Retry> = Map::new("retry/");
pub const MODEL_FAILURES: Map<u64, u32> = Map::new("model-failures/");
pub(crate) const COMPACTION_GAVE_UP: Set<u64> = Set::new("compaction-gave-up/");
pub const RETRY_SINCE: Map<u64, u64> = Map::new("retry-since/");
pub const REPORTS: Map<(AccountNumber, u64), String> = Map::new("report/");
pub const REPORTING: Set<AccountNumber> = Set::new("reporting/");
/// The messages an agent dropped that its manager is still to be told of: by manager, agent and turn.
pub const DROPPED: Map<(AccountNumber, AccountNumber, u64), String> = Map::new("report-dropped/");
/// Where each of those messages was said.
pub(crate) const DROPPED_AT: Map<(AccountNumber, AccountNumber, u64), messaging_trait::Resource> =
    Map::new("report-dropped-at/");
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
// each tool call whose write awaits its answer: what tells a later run that the frame awaiting it is
// gone
pub const AWAITED: Map<(u64, String), Awaited> = Map::new("awaited/");
pub const EVERY_THREAD_SWEPT: Item<bool> = Item::new("every-thread-swept");
pub const ROUTES: Part<crate::Route> = part!(route);
// the account each thread's latest model call went to, and who answered it
pub const PICKS: Part<Pick> = part!(pick);
/// How long the newest answer took where it was received, until it is counted (`usage::totals`).
pub(crate) const PACES: Part<Pace> = Part::new(|now| &now.pace.0, |now| &mut now.pace.0);
// the services a thread's failed calls passed over, until it is answered (`routes::pass_over`)
// the service and account that last answered each thread: its next call there names it first
pub const PREFERRED: Part<(String, String)> = part!(preferred);
pub const ANSWERED: Map<(u64, u64), crate::Answerer> =
    Map::packed("answered/", "answerers/").brought_by("answerers in packs");
// the rooms harness seeded from an agent's `listen` (`listening::seed`): chat's choice stands after
pub const SEEDED: Set<(AccountNumber, String)> = Set::new("seeded/");
// what each agent's `listen` names beyond the rooms there were as its turn last began: `help-*`, or a room
// not there yet (`listening::unsettled`)
pub const LISTENS_LATER: Set<(AccountNumber, String)> = Set::new("listens-later/");
// message waits that watch their room (`Op::Watch`); one armed before that listened instead
pub const WATCHED: Set<u64> = Set::new("wait-watched/");
// what each conversation was last told of each chat room's rules (`room_rules.rs`)
pub const RULES_TOLD: Map<(u64, String), crate::room_rules::Told> = Map::new("rules-told/");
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

/// An HTTP request to the outside, whole but for how it is answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requested {
    pub service: String,
    pub head: Head,
    pub body: Vec<BlobId>,
}

impl Requested {
    pub fn delivered(self, delivery: Delivery) -> egress_trait::Request {
        egress_trait::Request {
            service: self.service,
            head: self.head,
            body: self.body,
            delivery,
        }
    }
}

/// A tool used on a computer: its name and its arguments, as JSON, are the words of whichever program
/// fills the role `workspace`, and the computer is the one named or any that carries the labels.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolAsked {
    pub tool: String,
    pub input: Vec<u8>,
    pub labels: Vec<String>,
    pub node: Option<Vec<u8>>,
}

impl ToolAsked {
    pub fn delivered(self, delivery: Delivery) -> workspace_trait::Call {
        workspace_trait::Call {
            tool: self.tool,
            input: self.input,
            labels: self.labels,
            node: self.node,
            delivery,
            as_agent: None,
            longest: None,
        }
    }
}

// what a watched call streams from: an HTTP request, a tool used on a computer, or a run of the
// network's runner
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Streamed {
    Egress(Requested),
    Run {
        job: Vec<u8>,
        labels: Vec<String>,
        keep: String,
    },
    Tool(ToolAsked),
}

impl Streamed {
    pub fn place(&self, program: &str) -> String {
        match self {
            Streamed::Egress(request) => request.service.clone(),
            Streamed::Tool(ToolAsked {
                node: Some(node), ..
            }) => format!("workspace on node {}", abi::hex(node)),
            Streamed::Tool(ToolAsked { labels, .. }) => {
                format!("workspace wanting [{}]", labels.join(", "))
            }
            Streamed::Run { .. } => program.to_owned(),
        }
    }
}

/// The program each watch streams from, as it was asked: the role it was asked by may since be
/// another's.
pub(crate) const STREAMS_FROM: Map<u64, ProgramId> = Map::new("streams-from/");

// a tool call whose stream harness opens and hears for its agent: what it streams from, and
// the call and conversation it wakes once the stream says its end
#[derive(Clone, Debug, PartialEq, Eq)]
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
    crate::speaks::SPEAKS.table(),
    crate::asked::WROTE_TO.table(),
    crate::asked::OWN_PLACES.table(),
    POST_TURNS.table(),
    POST_TURNS.packs_table(),
    POST_THINKING.table(),
    POST_THINKING.packs_table(),
    ACTIVITY_POSTS.table(),
    ACTIVITY_PLACES.table(),
    ACTIVITY_PARTS.table(),
    CONVERSATIONS.table(),
    PROVIDER_WINDOWS.table(),
    PROVIDER_MODELS.table(),
    PRICES.table(),
    GATEWAYS.table(),
    OWNERS.table(),
    EXTENSIONS.table(),
    SEALED_ANSWERS.table(),
    LAST.table(),
    crate::threads::LASTING.table(),
    crate::threads::NOW.table(),
    crate::threads::TURNS.table(),
    crate::apart::TABLES[0],
    crate::apart::TABLES[1],
    crate::apart::TABLES[2],
    crate::apart::TABLES[3],
    crate::apart::TABLES[4],
    crate::apart::TABLES[5],
    crate::apart::TABLES[6],
    crate::apart::TABLES[7],
    crate::apart::TABLES[8],
    crate::apart::TABLES[9],
    crate::apart::TABLES[10],
    crate::apart::TABLES[11],
    crate::apart::TABLES[12],
    crate::apart::TABLES[13],
    crate::apart::TABLES[14],
    crate::apart::TABLES[15],
    crate::apart::TABLES[16],
    crate::apart::TABLES[17],
    crate::apart::TABLES[18],
    crate::apart::TABLES[19],
    crate::apart::TABLES[20],
    crate::apart::TABLES[21],
    crate::apart::TABLES[22],
    crate::apart::TABLES[23],
    crate::apart::TABLES[24],
    crate::apart::TABLES[25],
    crate::apart::TABLES[26],
    crate::apart::TABLES[27],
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
    crate::covers::GIVERS.table(),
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
    LANES.table(),
    LANES.packs_table(),
    CALL_POSITIONS.table(),
    CALL_POSITIONS.packs_table(),
    CALL_ENDS.table(),
    CALL_ENDS.packs_table(),
    crate::moments::MOMENTS.table(),
    crate::moments::MOMENTS.packs_table(),
    crate::moments::STEPS.table(),
    crate::moments::STEPS.packs_table(),
    crate::stood::STOOD.table(),
    crate::stood::STOOD.packs_table(),
    crate::stood::STANDS.table(),
    crate::stream_ends::ENDS.table(),
    crate::private_work::PRIVATE_FROM.table(),
    crate::private_work::PRIVATE_WORK.table(),
    crate::private_work::TOPIC_SET.table(),
    crate::private_work::HANDOFF_FROM.table(),
    crate::private_work::NOTED_AGAIN.table(),
    crate::private_work::MADE_IN.table(),
    POST_PLACES.table(),
    CALLS.table(),
    CALLS.packs_table(),
    PARTIALS.table(),
    PASSES.table(),
    PIECES.table(),
    LIVE.tables()[0],
    LIVE.tables()[1],
    SHOWN.table(),
    PICTURES.table(),
    HELD_PICTURES.table(),
    CALL_PICTURES.table(),
    crate::moved_pictures::FILE_PICTURES.table(),
    crate::moved_pictures::HELD_FILE_PICTURES.table(),
    crate::moved_pictures::CALL_FILE_PICTURES.table(),
    crate::moved_pictures::PICTURE_PARTS.table(),
    PICTURES_SHOWN.table(),
    PICTURE_WORDS.table(),
    LOOKING.table(),
    HEARING.table(),
    crate::copies::COPIES.table(),
    crate::unheard::UNHEARD.table(),
    HIDDEN.table(),
    TOPICS.table(),
    ASKED_IN.table(),
    BOOKINGS.table(),
    WAIT_WAKES.table(),
    WAKE_WAITS.table(),
    RETRIES.table(),
    crate::model_program::ELSEWHERE.table(),
    MODEL_FAILURES.table(),
    COMPACTION_GAVE_UP.table(),
    RETRY_SINCE.table(),
    crate::unbooked::WAKES.table(),
    crate::talks::TALKS.table(),
    crate::talks::OFFERED.table(),
    crate::unbooked::REPORTS.table(),
    REPORTS.table(),
    DROPPED.table(),
    DROPPED_AT.table(),
    COUNT.table(),
    WATCHES.table(),
    STREAMS_FROM.table(),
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
    crate::let_go::CALLS_HELD.table(),
    crate::let_go::RUNS_HELD.table(),
    crate::under_way::SENT.table(),
    crate::under_way::UNDER_WAY.table(),
    crate::under_way::RUNS.table(),
    crate::cut_off::SINCE.table(),
    EVERY_THREAD_SWEPT.table(),
    crate::cut_off::PICKING_UP.table(),
    ANSWERED.table(),
    ANSWERED.packs_table(),
    RULES_TOLD.table(),
    FINAL_ERRORS.table(),
    MODEL_KEPT.table(),
    SECTIONS.table(),
    crate::tools::file::FOLDERS.table(),
    crate::tools::file::FILES.table(),
    crate::tools::file::BROUGHT.table(),
    crate::tools::file::TEXTS.table(),
    crate::settings::READ.table(),
    crate::light::ASKED.table(),
    crate::light::ANSWERING_AT.table(),
    crate::light::CALLED_AT.table(),
    crate::light::BOOKED_AT.table(),
    crate::light::NAMED.table(),
    crate::light::WRITES_AGAIN.table(),
    crate::unsettled::UNSETTLED.table(),
    crate::whole_turns::TOLD.table(),
    crate::whole_turns::TALKS.table(),
    crate::whole_turns::HAD.table(),
    crate::whole_turns::ASKED_ON.table(),
    crate::whole_turns::FITS.table(),
    crate::turn_pages::BEFORE.table(),
    crate::prepared::PREPARED.table(),
    crate::prepared::PREPARED_READS.table(),
    crate::prepared::PREPARED_CONTEXT.table(),
    crate::prepared::PREPARED_MANAGED.table(),
    crate::asked_with::ASKED_WITH.table(),
    crate::network_list::LIST.table(),
    crate::network_list::FINDERS.table(),
    crate::network_context::NETWORK_CONTEXT.table(),
    crate::network_context::CONTEXT_KEPT.table(),
    crate::context_told_before::TOLD.table(),
    crate::network_context::CONTEXT_READ.table(),
    INHERITED_THROUGH.table(),
    crate::gather::GROUPS_TABLE,
    crate::gather::CUT_GROUPS_TABLE,
    crate::gather::PARENTS_TABLE,
    crate::model_change::CHANGES.table(),
    crate::sizes::SIZED.table(),
    crate::sizes::BY_HAND.table(),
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
    crate::usage::CURSOR.table(),
    crate::refusals::STOP_DETAILS.table(),
    crate::refusals::FRESH_STARTS.table(),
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
    crate::usage::unsummed::UNSUMMED.table(),
    crate::usage::totals::TOTALS.table(),
    crate::usage::totals::PACED.table(),
    crate::usage::totals::TOOLS.table(),
    crate::channels::INDEXED.table(),
    crate::channels::INDEX_DONE.table(),
    crate::channels::OPEN_FILLED.table(),
    crate::channels::OPEN_FILL_DONE.table(),
    crate::owed::RECORDS.table(),
    crate::owed::SETTLED.table(),
    crate::owed::RECORD_COUNT.table(),
    crate::answering::ANSWERS.table(),
    crate::posted::LAST_ANSWERED.table(),
    crate::posted::WENT_TO.table(),
    crate::posted::THE_ONE_HANDER_KEPT_BEFORE.table(),
    crate::posted::HANDERS.table(),
    crate::posted::HANDED_BY.table(),
    crate::posted::STATUS_TOLD.table(),
    crate::given::GIVEN.table(),
    crate::given::GIVEN_AT.table(),
    crate::given::TOLD.table(),
    crate::given::CANONICAL_BOUND.table(),
    crate::at_work::TOLD.table(),
    crate::respelled::RESPELLING.table(),
    crate::place_names::NAMES.table(),
    crate::place_names::TAKEN.table(),
    crate::quiet::QUIETING.table(),
    crate::idle_compaction::DUE.table(),
    crate::promises::PROMISING.table(),
    crate::promises::ASKING.table(),
    crate::calls::QUIET.table(),
    crate::calls::RESTS.table(),
    crate::channels::OPEN_ROOMS.table(),
    crate::refusals::REFUSED_ONCE.table(),
    crate::refusals::REFUSED.table(),
    ACTIVITY_CHANNELS.table(),
    HELD_CONTINUATIONS.table(),
    COMPACTION_NOTED.table(),
    REPORTING.table(),
    PAIRED_WITH_SETTLED_RECEIPTS.table(),
    SPLICES_CHECKED.table(),
    MESSAGE_WAITS.table(),
    MESSAGE_WAITS_AT.table(),
    SEEDED.table(),
    LISTENS_LATER.table(),
    WATCHED.table(),
    crate::under_way::UNDER_WAY_IN.table(),
    crate::under_way::UNDER_WAY_OF.pairs_table(),
    crate::under_way::UNDER_WAY_OF.counts_table(),
    crate::owed::RECORDS_AT.table(),
    crate::owed::RECORDS_BY.table(),
    crate::owed::RECORDS_UNHEARD.table(),
    crate::owed::ON_THEIR_WAY.table(),
    crate::owed::UNANNOUNCED.table(),
    crate::own_runs::BEGUN.table(),
    ASKED_BY.table(),
    crate::network_list::LINES.table(),
    crate::channels::BY_CHANNEL.table(),
    crate::channels::OPEN_AT.table(),
    crate::external::EXTERNAL.table(),
    crate::external::EXTERNAL_AGENTS.table(),
    ACTIVITY_CALLS.table(),
    BY_AGENT.table(),
    OPEN_BY_AGENT.pairs_table(),
    OPEN_BY_AGENT.counts_table(),
    WITHHELD.table(),
    READ_LATER.table(),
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
