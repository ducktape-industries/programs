use crate::usage::{RECORDS, stats};
use crate::{
    Body, Booking, CallRow, Extension, FinalError, Frame, Gateway, Partial, Place, ProviderModel,
    SealedAnswer, Tally, ThreadRow, UsageFacet, WaitRow, Window,
};
use ::program::{BlobId, EntryId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use notifications_contract::Source;
use store::{Item, KeyCodec, Kind, Map, Owned, Set};

pub const POST_ORIGINS: Map<String, (u64, String)> = Map::new("post-origin/");
pub const POST_TURNS: Map<(u64, String), crate::post_facts::PostTurn> = Map::new("post-turn/");
pub const POST_THINKING: Map<(u64, String), crate::Thinking> = Map::new("post-thinking/");

pub const ACTIVITY_POSTS: Map<(u64, String), String> = Map::new("activity-post/");
pub const ACTIVITY_ORIGINS: Map<u64, Place> = Map::new("activity-origin/");
pub const ACTIVITY_PLACES: Map<(String, u64), Place> = Map::new("activity-place/");
pub const ACTIVITY_CALLS: Set<(u64, String)> = Set::new("activity-call/");
pub const ACTIVITY_TURNS: Map<u64, crate::public_activity::TurnSoFar> = Map::new("activity-turn/");
pub const ACTIVITY_PARTS: Set<(String, String, u64)> = Set::new("activity-part/");

pub const CONVERSATIONS: Map<AccountNumber, Owned<Conversations>> = Map::new("conversations/");
pub const PROVIDER_WINDOWS: Map<(String, String), Window> = Map::new("provider-window/");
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
pub const ALSO: Map<(u64, String), Place> = Map::new("also/");
pub const FRAMES: crate::payloads::Payloads<Frame> =
    crate::payloads::Payloads::new("frame-blob/", "frame/");
pub const HELD: crate::payloads::Payloads<Body> =
    crate::payloads::Payloads::new("held-blob/", "held/");
pub const HELD_PARTS: Map<(String, String, u64, String), Place> = Map::new("held-part/");
pub const HELD_ROOMS: Set<(u64, String)> = Set::new("held-room/");
pub const CALL_POSITIONS: Map<(u64, String), (u64, u64)> = Map::new("call-position/");
pub const POST_PLACES: Map<(u64, String), Option<Place>> = Map::new("post-place/");
pub const REPLIES: Map<u64, u64> = Map::new("reply-number/");
pub const CALLS: Map<(u64, String), CallRow> = Map::new("call/");
pub const WITHHELD: Set<(u64, u64)> = Set::new("withheld/");
pub const PARTIALS: Map<u64, Partial> = Map::new("partial/");
pub const PIECES: Map<(u64, u64, u64), String> = Map::new("piece/");
/// a thread's topic: the one line its agent last set with `thread_topic`
pub const TOPICS: Map<u64, String> = Map::new("topic/");
pub const LAST_TURNS: Map<u64, u64> = Map::new("last-turn/");
pub const TALLIES: Map<u64, Tally> = Map::new("tally/");
pub const BOOKINGS: Map<u64, Booking> = Map::new("booking/");
pub const BOOKED: Set<(AccountNumber, u64)> = Set::new("booked/");
pub const FLIGHTS: Map<u64, Flight> = Map::new("flight/");
pub const MODEL_ASKS: Map<u64, ModelAsk> = Map::new("model_ask/");
pub const RETRIES: Map<u64, Retry> = Map::new("retry/");
pub const WAITS: Map<u64, WaitRow> = Map::new("wait/");
pub const WAITING: Set<(AccountNumber, u64)> = Set::new("waiting/");
pub const ARMED: Set<(u64, u64)> = Set::new("armed/");
pub const NOT_OVER: Set<(AccountNumber, u64)> = Set::new("not-over/");
pub const STREAMING: Map<(u64, u64), Flight> = Map::new("streaming/");
pub const ROUTES: Map<u64, crate::Route> = Map::new("route/");
pub const ANSWERED: Map<(u64, u64), crate::Answerer> = Map::new("answered/");
pub const FINAL_ERRORS: Map<(AccountNumber, u64), FinalError> = Map::new("final-error/");
pub const MODEL_KEPT: Map<u64, crate::ModelKept> = Map::new("model-kept/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Binding {
    pub thread: u64,
    pub place: Place,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Conversations {
    pub manager: AccountNumber,
    pub rev: u64,
}

impl Kind for Conversations {
    const KIND: &'static str = "harness.agent-conversation";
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Retry {
    pub attempt: u32,
    pub at: u64,
    pub until: Option<u64>,
    pub since: u64,
    pub since_time: u64,
    pub entry: Option<EntryId>,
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

type OfThread = fn(u64) -> Written;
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

pub const INHERITED_THROUGH: Map<u64, u64> = Map::new("inherited-through/");

pub const CARRIED: Map<(u64, String, u64), crate::CarriedOp> = Map::new("carried/");
