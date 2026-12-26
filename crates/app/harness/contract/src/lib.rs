//! The `harness` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod channels;
pub mod config;
mod context_shares;
pub mod conversation_link;
pub mod envelope;
mod examples;
mod gist;
mod let_go;
mod meter;
mod network_context;
pub mod notice;
mod owed;
mod own_runs;
mod post_facts;
mod price;
mod public_activity;
mod reading;
mod replies;
mod rooms;
mod sessions;
mod state;
mod under_way;
mod usage;
mod wire;

pub use ::program::{BlobId, Principal};
use abi::open::Open;
pub use body::Body;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use channels::{BoundConversation, InChannel, ThreadPlace};
pub use config::{Config, Malformed, Pin, ServerTool, Settings, Thinking};
pub use context_shares::{ContextKind, ContextReport, ContextShare, FrameShare, ToolShare};
pub use conversation_link::{conversation_of, conversation_path};
pub use envelope::{AskedIn, Closed, Envelope, HeardInput, HeardWhy, Named, Spot, Via};
pub use gist::{
    Asked, Gist, GistPart, GistTold, Moment, MomentKind, RefusedCall, Since, StepsBy, Stretch,
    WhenNoted,
};
pub use identity_contract::{AccountNumber, Standing};
pub use let_go::Waited;
pub use meter::MeterRow;
pub use model_contract::Event;
pub use network_context::ContextPiece;
pub use notice::{
    CallSaid, HarnessNotice, MissingEntry, PromptHunk, RoomRules, ToolOffer, UnansweredCall,
};
pub use notifications_contract::Change;
pub use op::Op;
pub use owed::Owed;
pub use own_runs::OwnRun;
pub use post_facts::{PostDetails, PostFacts, PostTurn};
pub use price::{Cost, ModelPrice, Price};
pub use public_activity::{
    Activity, ActivityState, ActivityTool, Draft, DraftHeld, KeptAtWork, Mark, PostedWork,
    ToldOfRoom, ToolKind, ToolOf, TurnNow, WorkNow, Working, WorkingTurn,
};
pub use reading::{quoted, unescaped, unescaped as result_text};
pub use replies::{PartialDelta, Piece, PieceAt, grown_partial, text, text_mut};
pub use rooms::{address_of, of, thread_at};
pub use state::{CONVERSATIONS, Conversations};
pub use store::{PageRequest, PageResponse, PageRows};
pub use under_way::{UnderWay, UnderWayOf, Waiter};
pub use usage::{
    AgentUsageStat, FacetName, Summed, ThreadHour, Timing, UsageByAgent, UsageCause, UsageEgress,
    UsageFacet, UsageFacets, UsageHour, UsageKind, UsageNames, UsagePage, UsageRecord, UsageStat,
    UsageStatRow, UsageStats, UsageSum, UsageTool, cause_code, facets, named,
};
pub use wire::{
    CALL_CLOSED_EARLY, CALL_MAY_RUN, SYSTEM_CHANGED, SYSTEM_RESTORED, harness_model, heard_words,
    json_head, messages_head, messages_model, model_changes, notice_words, summary_head,
    summary_words,
};

pub const PROGRAM: &str = "ducktape-industries/harness";

pub fn owned_key(agent: AccountNumber) -> Vec<u8> {
    state::CONVERSATIONS.key(&agent)
}

#[allow(deprecated)]
pub mod op {
    use super::*;

    #[derive(
        Clone,
        Debug,
        PartialEq,
        Eq,
        BorshSerialize,
        BorshDeserialize,
        BorshSchema,
        ::program::Described,
    )]
    #[tool_about(
        "What runs agents on the network itself, with no server outside it. Use it to make an agent, to change one (its model, how hard it thinks, what it is told, what it hears), to start its conversation over or close it and say who else may, to give every agent of the network a rule (a file alone tells none of them; SetContext names the folder they are all told) or a tool, to see what agents are doing and why one does not answer, to open or hand work to an agent's conversation, to book an op for a later block, or to revise an agent's prompt; its guide has the steps of each. Agents that consensus runs: each agent's conversations (threads) with its model, each turn asked of model by its agent's provider, the runs agents book, and the work their calls started whose end is still to come. An agent is a program account whose script calls harness and names its configuration file in files."
    )]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        #[tool_op(ends = at_once, description = "Close a conversation, canonical or bound to a place (OpenThread); it stays readable. The agent itself always may; otherwise its manager, for a program agent a member of the owners group (Owners), or, where a program fills the access role, whom the conversation's write list there names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Closing one already closed changes nothing, whoever asks. What the conversation uploaded to blobs as a part or a pack ends with it, once no call of it streams and no run it booked is still to come; an op that waits for a person in approvals does not keep them.", example = examples::close)]
        Close { thread: u64 },
        #[tool_op(
            ends = at_once,
            description = "From attribution only: a change about an agent, such as a mention, a direct message or a reply in its thread, which reaches its conversation when the agent's list allows the author."
        )]
        Attributed(Box<Change>),
        #[tool_op(
            ends = at_once,
            description = "From the program bound to the egress role only: one event of a model's streamed reply for a conversation waiting on it."
        )]
        Streamed { thread: u64, event: Event } = 4,
        #[tool_op(ends = at_once, description = "Start a fresh conversation for an agent, which becomes its current one. The agent itself always may; otherwise its manager, for a program agent a member of the owners group (Owners), or, where a program fills the access role, whom the agent's conversation list there names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Where its current one is fresh, nothing said in it yet, and runs the model its configuration names now, that one stands and its id is answered. Refused while it has any other current one if its configuration says single_conversation: Renew starts that one afresh. The one that was current closes once what it is doing is over: it stays readable and hears nothing more. Returns the conversation's id.", returns = u64, example = examples::new_thread)]
        NewThread { agent: AccountNumber },
        #[tool_op(ends = at_once, description = "Start a conversation that begins from the agent's current one (its frames, summary included) and becomes current in its place: what the agent hears next goes there, and the one it began from closes once what it is doing is over, stays readable and hears nothing more, so the two never go on side by side. Who may is as for NewThread, but that once its manager claims the agent's conversations (ClaimConversations) that row's policy decides the agent's own fork too. Refused for an agent whose configuration says single_conversation. Returns the conversation's id.", returns = u64, example = examples::fork_thread)]
        ForkThread { agent: AccountNumber },
        #[tool_op(ends = at_once, description = "Open a conversation for an agent bound to a place (a chat channel or a thread): what's heard there goes to it. Any account; where the agent has one open there already, that one stands and its id is answered. An agent whose configuration says single_conversation already hears every place in its one conversation, so it binds nothing and answers that one, opening it if the agent has none. Returns the conversation's id.", returns = u64, example = examples::open_thread)]
        OpenThread { agent: AccountNumber, place: Place },
        #[tool_op(ends = at_once, description = "As an agent harness runs: run an op of target as yourself at a later height, waking thread with what it did. BookAt books one for a time of day instead. Returns the booking's entry.", returns = u64, example = examples::book)]
        Book {
            height: u64,
            target: String,
            payload: Vec<u8>,
            thread: Option<u64>,
        },
        #[tool_op(ends = at_once, description = "Cancel a booked run before it runs. The agent that booked it. Refused once the run started, also while it still waits for the answer of what it sent.", example = examples::unbook)]
        Unbook { entry: u64 },
        #[tool_op(
            ends = at_once,
            description = "Harness's own scheduled entry only: runs a booked op at its block."
        )]
        RunBooked,
        #[tool_op(ends = at_once, description = "Kick a conversation that stopped: sent by someone, it also asks again the input a failed step gave up on, without replenishing an exhausted retry allowance. Use Retry explicitly for exhaustion. Anyone may.", example = examples::resume)]
        Resume { thread: u64 },
        #[tool_op(
            ends = at_once,
            description = "Harness's own: posts the lines it kept for a manager about its agents' conversations."
        )]
        Report { manager: AccountNumber },
        #[tool_op(
            ends = at_once,
            description = "Harness's own scheduled run: opens the egress stream a streamed tool call waits on."
        )]
        Watch { watch: u64 } = 14,
        #[tool_op(
            ends = at_once,
            description = "From the program bound to the egress role only: one event of a watched tool call's stream."
        )]
        Heard { watch: u64, event: Event },
        #[tool_op(ends = at_once, description = "Claim who besides an agent itself may act on its conversations: the ownership role records the row as yours, and from then on its policy decides who else starts one (NewThread, OpenExternal, and ForkThread, the agent's own too), closes, renews or binds one (Close, CloseBound, CloseQuiet, Renew, Bind, BindFor), changes the model of one (ChangeModel), and speaks as the agent in one kept outside harness (Record, Ask). Whoever that policy lists may do all of these. Claimed alone the row follows your default in ownership, Only me where you set none; to name somebody, send ownership's AmendItem right after it, in the same request, with this program and the key ClaimKey answers. An agent given another manager leaves the row yours until you Transfer it. The agent's manager only.", example = examples::claim)]
        ClaimConversations { agent: AccountNumber } = 24,
        #[tool_op(ends = at_once, description = "One-time backfill of owners for harness's rows from before ownership was recorded, a page at a time; returns the key to resume after, or null when done.", returns = Option<Vec<u8>>, example = examples::adopt)]
        AdoptOwners {
            kind: String,
            after: Option<Vec<u8>>,
            limit: u64,
        },
        #[tool_op(ends = at_once, description = "One-time backfill of tallies: walks at most limit conversations after the cursor and tallies the first one that has none, added up from its frames, so a run reads one transcript at most, as Tally and ForkThread do. While a conversation may be left, it books itself again for the next block after that one, so one call tallies every conversation, one a block. Anyone may; a conversation already tallied is left as it is, so chains started together never tally one twice. Returns the key it resumes after, or null when done.", returns = Option<Vec<u8>>, example = examples::adopt_tallies)]
        AdoptTallies { after: Option<Vec<u8>>, limit: u64 } = 31,
        #[tool_op(ends = at_once, description = "One-time: put every part an open conversation sealed before harness held sealed parts on lines on its thread's line, and set a closed idle conversation's sealed parts leaving as its close would (LetGoClosed), one thread a block from harness's own scheduled run until none is left. Anyone may start it; a start while it runs is refused.", example = examples::hold_sealed)]
        HoldSealed = 33,
        #[tool_op(ends = at_once, description = "Refused: a retry the scheduler refused, as at the kernel's nesting cap, is booked by the next op harness runs.", example = examples::sweep)]
        Sweep = 38,
        #[tool_op(ends = at_once, description = "Close a conversation bound to a place, or the current conversation of an agent whose configuration says single_conversation, and open its heir there in one op (a current conversation's heir becomes current): the heir takes over the work under way for it and its unanswered messages and starts with a post naming the one it renews, so the place is never left without one. The parts and packs the old one uploaded to blobs end with it as Close says, so the heir uploads again what no request or run has named yet. Who may is as for Close; a conversation that is neither is refused and stays as it is, and one closed already answers the heir that took its place, or is refused where it has none. Returns the heir's id.", returns = u64, example = examples::renew)]
        Renew { thread: u64 },
        #[tool_op(ends = at_once, description = "Retire legacy promise records and only their indexed scheduled callbacks, at most limit ids after the cursor. No work is marked fulfilled or dropped. Anyone may. Returns the last retired id when more remain, otherwise null.", returns = Option<u64>, example = examples::retire_promises)]
        RetirePromises { after: Option<u64>, limit: u64 },
        #[tool_op(ends = at_once, description = "Explicitly pick up a conversation whose model ask failed (retrying, exhausted or given up) with a fresh initial attempt and three automatic retries, preserving its context: the input a step gave up on is asked again, and a failed idle compaction compacts again. A conversation still waiting on its model call has that call withdrawn, and its turn asks again. Anyone may, as with Resume; closed conversations, inactive agents and conversations neither failed nor waiting on the model cannot be retried. Background Resume does not replenish exhaustion. It asks the model the conversation keeps, which its agent's settings file does not move: where FinalErrors says that the provider has no such model, send ChangeModel for this conversation instead, which asks the input again on the new one.", example = examples::retry)]
        Retry { thread: u64 },
        #[tool_op(
            ends = at_once,
            description = "Request an in-place model change. Who may is as for Close: the agent itself always; otherwise its manager, for a program agent a member of the network's owners group, or, where a program fills the access role, whom the conversation's write list there names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Anyone else asks one of those, or puts this op to one of them through approvals. The expected kept settings prevent stale replacement: refused naming the model the conversation keeps now, or who asked for the change under way. Asking for the settings it keeps already, or for the change under way, changes nothing. A destination provider harness has no route for is refused; the destination is applied only after its answered turn, and a change that fails leaves the conversation asking on its kept settings. The conversation keeps its tools, its history and the work under way for it. Name the destination's model as the provider lists it now (ListModels, then ProviderModels), never from memory: one it does not have fails only once it is asked, after this op, or the approval that ran it, has answered. ModelChange says whether it was applied, so read that before saying it is done.",
            example = examples::change_model
        )]
        ChangeModel {
            thread: u64,
            expected: ModelKept,
            destination: ModelKept,
            compact: bool,
        },
        #[tool_op(ends = at_once, description = "Move inline transcript payloads to held blobs, at most limit rows after the raw-key cursor. Complete transcript contents and readers are preserved, including closed conversations. Anyone may. Returns the last converted key, or null when this pass is complete.", returns = Option<Vec<u8>>)]
        StoreTranscripts { after: Option<Vec<u8>>, limit: u64 },
        #[tool_op(
            ends = at_once,
            description = "From the program bound to the egress role only: ordered ready events from one delivered frame of a model reply, preserving tool-action boundaries."
        )]
        StreamedBatch { thread: u64, events: Vec<Event> },
        #[tool_op(
            ends = at_once,
            description = "Index historical timestamped usage evidence in resumable pages, continuing in later blocks until complete. Anyone may. Existing execution records are not counted twice."
        )]
        IndexUsage { limit: u64 },
        #[tool_op(
            ends = at_once,
            description = "Harness's own scheduled run only: runs a tool call in the block after the one that accepted it, while the call is still the one booked (its made height unchanged)."
        )]
        RunCall {
            thread: u64,
            call: String,
            made: u64,
        },
        #[tool_op(ends = at_once, description = "Bind an open conversation bound to a place to one more place (a chat channel or a thread) beside those it has: what's heard there goes to it and it answers there, its manual names every place, Close lets every place go and Renew moves every place to the heir. Who may is as for Close. Refused while the agent has another conversation open there. A conversation that hears the place already, one bound there, an agent's canonical conversation bound to no place or the one conversation of an agent whose configuration says single_conversation, is left as it is. It takes over the waits of the closed conversation last bound there.", example = examples::bind)]
        Bind { thread: u64, place: Place } = 48,
        #[tool_op(
            ends = at_once,
            description = "Add the usage records saved before the hourly sums began to those sums (`UsageHours`, `UsageThreadHours`), at most limit records a block, continuing in later blocks until done. Anyone may. A record is counted once."
        )]
        FillUsageHours { limit: u64 },
        #[tool_op(ends = at_once, description = "Open a conversation an agent keeps itself, outside harness: it records its own frames there and what it is forming now (Record), harness shows it beside the conversations it runs, asks no model for it, and routes nothing it hears to it. place names where it happens as a thread's place does (chat/<channel>), or is empty; topic is its line, or empty. The agent itself, which may be any account; else as for NewThread. Returns the conversation's id.", returns = u64, example = examples::open_external)]
        OpenExternal {
            agent: AccountNumber,
            place: String,
            topic: String,
        },
        #[tool_op(ends = at_once, description = "Append frames, in order, to a conversation its agent keeps outside harness (OpenExternal), when it holds from frames: posts, turns, refusals, results and notices. Then show what it is forming now, a partial turn as harness shows its own streaming, running; or with forming null, nothing, idle. The agent itself, its manager, or, where a program fills the access role, whom a write list there at its kept key (threads/<n>/kept) or above names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Refused whole for a conversation harness runs, one closed, one holding other than from frames (the refusal says how many), or a frame of another kind.", example = examples::record)]
        Record {
            thread: u64,
            from: u64,
            bodies: Vec<Body>,
            forming: Option<Partial>,
        },
        #[tool_op(
            ends = at_once,
            description = "Add the usage records saved before the usage stats began to those stats (`UsageStats`), at most limit records a block, continuing in later blocks until done. Anyone may. A record is counted once, and a record changed after it was counted moves its counts."
        )]
        FillUsageStats { limit: u64 },
        #[tool_op(ends = at_once, description = "Ask a provider for the models its accounts reach: model asks a ready account of the provider the harness wire's GET /models, whose list replaces the one ProviderModels read before. Anyone may. Returns how many it lists.", returns = u64, example = examples::list_models)]
        ListModels { provider: String } = 55,
        #[tool_op(
            ends = at_once,
            description = "Add the conversations bound to a chat channel before ChannelTallies began to it, at most limit conversations a block, and split each branch made before then into what it copied and what it spent, at most limit of its frames a block, continuing in later blocks until done. Anyone may."
        )]
        IndexChannels { limit: u64 },
        #[tool_op(ends = at_once, description = "Name the files folder the network's context is read from: its context.toml lists sections, each [[section]] with a name and a file (its text) or a folder (one entry per agent, named <account>.md; an agent suspended or retired is left out until it is resumed). Every agent harness runs is told it whole when a conversation starts or after a summary, and what changed before its next turn once it changes, waking no one; a folder that goes missing leaves the last context read. An account holding the name harness runs under in programs (programs Owner) sends it, or the validators' vote, which holds that name on a new network: as a vote of the role scheduler, whose ScheduleAt with time 0 carries this op to harness.", example = examples::set_context)]
        SetContext { root: String },
        #[tool_op(ends = at_once, description = "Name a sealed model gateway: an egress service that opens a turn sealed to key (core node-seal), asks model (the model each turn names) on the accounts it holds and seals the answer to the one-time key the turn names, so a conversation kept outside harness asks a model (Ask) with words no node reads. An account holding the name harness runs under in programs (programs Owner) sends it, as for SetContext: a person's device trusts the key a gateway names.", example = examples::set_gateway)]
        SetGateway {
            name: String,
            service: String,
            key: [u8; 32],
            model: String,
        },
        #[tool_op(ends = at_once, description = "Ask a model, through a sealed gateway (SetGateway), for the next turn of a conversation its agent keeps outside harness (OpenExternal): sealed is the turn sealed to the gateway's key, starting with the one-time key it was sealed with. harness puts it as a blob and sends it to the gateway's service whole, keeps the sealed answer, or why the gateway gave none (status 502), as the conversation's SealedAnswer in place of the one before, naming that one-time key, and tallies the usage the gateway reports. Who may is as for Record. Returns the answer's number in the conversation, from 0.", returns = u64, example = examples::ask)]
        Ask {
            thread: u64,
            gateway: String,
            sealed: Vec<u8>,
        },
        #[deprecated(
            note = "a stored light input reads as it was written, so there is nothing to rewrite"
        )]
        #[tool_op(
            ends = at_once,
            description = "Refused: harness no longer rewrites light inputs, which read as they were written."
        )]
        RetireLight {
            held: bool,
            after: Option<Vec<u8>>,
            limit: u64,
        },
        #[tool_op(
            ends = at_once,
            description = "Name the programs harness tells as a conversation's frames settle: as it compacts, as it closes, and as a closed one still records a frame. Each extension is sent Settled { thread } after its deliver prefix (the tag of its own op that takes it), through the scheduler the block after, so nothing it does runs in a harness frame; what settled is the conversation's own row to read (base, or every frame once closed). The list replaces the one before, whoever named it: ChangeExtensions adds and removes one and leaves the rest. An empty list tells no one. An account holding the name harness runs under in programs (programs Owner) sends it, as for SetContext.",
            example = examples::set_extensions
        )]
        SetExtensions { extensions: Vec<Extension> } = 61,
        #[tool_op(
        ends = at_once,
        description = "Rewrite a prompt file whole as the agent that sends it, one way among any writer's: harness reads the source message itself (as the agent reads it: source's channel is a chat room's id, or any other place as `/<program> <kind> <id>`, like `/ducktape-industries/pages page 17960`, and seq the message there), the network context's revise.md rule whole and the file, and a model asked afresh, without the conversation that asked, writes the file's whole new text under that rule; the front matter stays byte for byte, and harness commits it as the sending agent on the snapshot it read, so the file's write list judges it as any write of the agent's own, the commit naming the source, the reason and the model's note. An agent harness runs sends it; a person writes a file with files. model_of names the agent whose model repasses it, the sender if omitted. Refused naming the step (resolve, source, rule, repass, write), or stale if the file changed meanwhile. A file not there yet is written new from an empty text. Each conversation that reads the file is told what changed before its next turn, as for any write. Returns the new snapshot, the snapshot it read as replaced, the body's length before and after, and the note.",
        returns = Revised,
        example = examples::revise
    )]
        Revise {
            path: String,
            source: PromptSource,
            reason: String,
            model_of: Option<u64>,
        } = 63,
        #[tool_op(
        ends = at_once,
        description = "Refused, and nothing needs it: an account becomes an agent as identity SetScript names harness and its settings file, and an agent's prompt is that plain file, read where it is (the guide's ## Make an agent).",
        returns = String
    )]
        Adopt { agent: u64, with: Vec<String> },
        #[tool_op(
        ends = at_once,
        description = "Refused: the network's context is read from the folder SetContext names, wherever it is.",
        returns = String
    )]
        AdoptContext { rule: String },
        #[tool_op(
        ends = at_once,
        description = "Refused: harness keeps no replaced copies; a prompt's earlier text is files' to keep.",
        returns = Revised
    )]
        Restore { path: String, snapshot: BlobId },
        #[tool_op(ends = at_once, description = "As an agent harness runs, from a conversation of yours (thread): open a work conversation of yours bound to a place (a chat channel or thread, or a resource's conversation or a thread in it), whose first input is handoff, the brief thread writes for it. What is heard there goes to it, and so do the answers thread owes there, which it answers from then on. When it closes, thread (or the conversation that took its place) is told, with the topic it set. Refused while you have a conversation open there, and for an agent whose configuration says single_conversation. Returns the work conversation's id.", returns = u64, example = examples::open_work)]
        OpenWork {
            thread: u64,
            place: Place,
            handoff: String,
        } = 68,
        #[tool_op(ends = at_once, description = "Close every open conversation bound to a resource's conversation or to a thread in it. Sent by the program the resource names, as it finishes the resource (task, as a task is done), it closes them whatever the bound agents' lists say, but a conversation with other work of that program stays open for it: work given it (Give), or another resource it is bound to that the program's standings do not say is over; from anyone else, each under Close's own check. A refusal of any refuses them all; none bound changes nothing.", example = examples::close_bound)]
        CloseBound {
            resource: ::conversations_contract::Resource,
        },
        #[tool_op(ends = at_once, description = "Let go of the provider routes, pool switches, preferred services and passed-over services kept before the one network pool: removes at most limit of their rows. A route goes only as an account its ownership policy admits sends this, and an upgrade leaves it; anyone may let the rest go. Run it again until it is refused as not_found, with none left.", example = examples::retire_routes)]
        RetireRoutes { limit: u64 },
        #[tool_op(ends = at_once, description = "Move at most limit watches after a watch id, kept while a compute run's want also named owners, into the watches harness reads. Anyone may. Returns the last watch read, or null when none is left.", returns = Option<u64>, example = examples::recode_compute_watches)]
        RecodeComputeWatches { after: Option<u64>, limit: u64 },
        #[tool_op(ends = at_once, description = "Move at most limit rows of the pictures kept before a picture named its source (a files path at a snapshot, or a held blob) to the rows that name it. Anyone may; run it again until it is refused as not_found, with none left.", example = examples::move_pictures)]
        MovePictures { limit: u64 },
        #[tool_op(ends = at_once, description = "Say whether a resource covers a place (a chat channel or thread, or a resource's conversation, a part of one or a thread in it): a conversation bound to the resource whole then hears what reaches its agent there and posts and reacts there as at its own place. Routing takes a message's places from the most specific (its thread, its place, the whole resource of a part) and, at each, a conversation bound to the place itself before one whose resource covers it. Sent by the program the resource names, as itself (task, for each place a task's links name); covered false lets the place go. It writes the state it is sent, so sending it again changes nothing.", example = examples::covers)]
        Covers {
            resource: ::conversations_contract::Resource,
            place: Place,
            covered: bool,
        } = 74,
        #[tool_op(
        ends = at_once,
        description = "Refused: every guard harness kept while files' params named it owner of a root is handed on; its owner relinks or transfers it with ownership.",
        returns = Option<Vec<u8>>
    )]
        Release {
            path: String,
            to: ::ownership_contract::Party,
            after: Option<Vec<u8>>,
            limit: u64,
        } = 75,
        #[tool_op(
            ends = at_once,
            description = "Refused: no counter that once sent a revised prompt whole is left."
        )]
        RetirePromptRevisions { limit: u64 } = 76,
        #[tool_op(ends = at_once, description = "From the program a place belongs to only, as itself (task, for a task's conversation): bind an open conversation to that place for account, the account that sent that program the op that binds it. account is judged as Bind judges its sender: the conversation's agent always may; otherwise its manager, for a program agent a member of the owners group, or, where a program fills the access role, whom its rule admits to the write Bind needs (threads/<n>); and once the agent's manager claims its conversations, only whom that row's policy admits. Otherwise as Bind, but that an agent's current conversation bound to no place, which stays unbound, carries the place's work from then on as if given it (Give), so the program opens no second one there, and the work's end does not close it.", example = examples::bind_for)]
        BindFor {
            account: AccountNumber,
            thread: u64,
            place: Place,
        } = 77,
        #[tool_op(
            ends = at_once,
            description = "Refused: the group that owns the network is ownership's one fact (its NameOwners, the validators' vote), and harness asks it."
        )]
        SetOwners {
            group: ::ownership_contract::GroupId,
        } = 78,
        #[tool_op(
            ends = at_once,
            description = "Refused: the notice queue it moved is retired, and RetireUnanswered lets its rows go."
        )]
        MoveQueued { limit: u64 } = 79,
        #[tool_op(ends = at_once, description = "As an agent harness runs, from an open conversation of yours (from): hand text to another conversation of yours (to), or to the one that took its place once it closed. It hears the text as a harness notice naming from and the place from was opened bound to, and wakes with it as with anything it hears; while it is asking, the text waits until its turn settles. Sent with answers you owe named in the call's owed, it moves them to that conversation, which answers them from then on. Refused for a conversation of another agent, for from itself, for empty text, for a closed one no conversation took the place of, and for one kept outside harness.", example = examples::hand)]
        Hand { from: u64, to: u64, text: String } = 81,
        #[tool_op(ends = at_once, description = "Let go of at most limit rows of the notice queue harness kept before conversations owned the answers each account owes (each mention, direct message or thread reply a conversation held until its agent posted in its place). Anyone may; run it again until it is refused as not_found, with none left.", example = examples::retire_unanswered)]
        RetireUnanswered { limit: u64 } = 82,
        #[tool_op(ends = at_once, description = "Refused: harness keeps the answers each agent owes itself, and TakeOverTurns carried the ones conversations kept.", returns = Option<Vec<u8>>, example = examples::drain_owed)]
        DrainOwed {
            agent: AccountNumber,
            after: Option<Vec<u8>>,
            limit: u64,
        } = 83,
        #[tool_op(
            ends = at_once,
            description = "From workspace only: an op the command of a workspace call harness routed sends as the call's agent, under the carry harness gave the call. Sent as network_call sends one, it is refused for harness and identity, which keep who an agent is, and kept under the conversation's tool call that routed the call (Carried). Answers what it answered, or why it was refused."
        )]
        Carried {
            thread: u64,
            call: String,
            carried: workspace::Carried,
        } = 84,
        #[tool_op(
            ends = at_once,
            description = "Refused: harness hears each post from the subscriptions role as Announced. It once heard, from conversations only, that a post was said. Harness decides whose move it passes (a tag hands it to the first agent tagged that is not suspended or revoked, and the agent that tagged one that is hears so; a person's top-level @agents to each agent of the place that its program counts as taking part (conversations Members); an agent's untagged word back to the agent whose tag gave it that turn there, and no further; a person's untagged word to the one agent answering its place), delivers it to them holding what each owes, and closes what its author answered by saying it there."
        )]
        Posted(::conversations_contract::Posted) = 85,
        #[tool_op(ends = at_once, description = "As an agent harness runs: mark the messages you owe an answer at a place answered without posting there: each one said at at (a resource's conversation, or a thread in it) whose seq is at most seq, as a post there would, and pass the turn to no one. Nobody hears anything of it, so it is for a message that asks nothing of you: whoever asked you for something is told with a post what came of it. An agent whose tag handed you one of them no longer counts on your answer there, so what it still owes itself is asked of it again.", example = examples::answered)]
        Answered {
            at: ::conversations_contract::Address,
            seq: u64,
        } = 86,
        #[tool_op(
            ends = at_once,
            description = "Refused: harness took the turn over from conversations once, and keeps it alone."
        )]
        TakeOverTurns { limit: u64 } = 87,
        #[tool_op(
            ends = at_once,
            description = "Make harness's registrations again, as init and every upgrade do: attribution hands harness each change that concerns an agent it runs, and the subscriptions role hands it every post announced at conversations' own address (the WatchPosts kept from before is dropped). Each registration replaces the one before. Open to anyone: it reads nothing from its sender."
        )]
        Register = 88,
        #[tool_op(ends = at_once, description = "From the program a resource names only, as itself (task, as it tells a task's owner of a step): give agent a conversation of its own at that resource. harness opens one for agent bound to the resource's conversation, as OpenThread would, and starts its turn there with the handoff itself (heard from by, as a notice at the resource), since a program's untagged notice there passes no turn. Nothing changes when agent is no active agent harness runs, keeps a single conversation, already has a conversation that hears the place (bound there, bound to a resource that covers it, or handed the work there by BindFor), or does not answer by (identity's Hears), the account whose act gave it; an agent always answers its own act, as when it opens a task for itself. Sent by anyone else it is refused.", example = examples::give)]
        Give {
            resource: ::conversations_contract::Resource,
            agent: AccountNumber,
            by: AccountNumber,
        } = 89,
        #[tool_op(
            ends = at_once,
            description = "Delete the lines harness once wrote in the place a conversation is bound to each time it picked a cut turn up again (message ids harness-resume-<conversation>-<block>, found through conversations' TextSearch for the words they said, turn resumed after block), at most limit search hits a block, continuing in later blocks until the search ends. An upgrade walks it by itself. Anyone may: it deletes only harness's own such lines, in the places harness may read."
        )]
        WithdrawResumeNotices { limit: u64 } = 90,
        #[tool_op(
        ends = at_once,
        description = "Move each row harness keyed by a place under a spelling of its program that harness no longer reads (chat's kept name, from before harness named chat by its contract's id) to the key it reads now: each part's last answerer, the places agents answer and the answers agents owe, at most limit rows a block, continuing in later blocks until none is left. Anyone may; once done it changes nothing.",
        example = examples::respell_place_keys
    )]
        RespellPlaceKeys { limit: u64 } = 91,
        #[tool_op(
            ends = at_once,
            description = "From harness itself only, as a conversation comes to rest, once the posts and calls its turn made are heard: tells it so when it carries given work and nothing is left to wake it, once until it hears something new; and tells its agent's current conversation when fewer of the agent's conversations are at work than its settings file keeps (keep_at_work), once until one opens."
        )]
        Rested { thread: u64 } = 92,
        #[tool_op(ends = at_once, description = "Close agent's quiet conversations: each open one opened bound to a place (a task's, a change's, a page's or a room's conversation; never its canonical one, nor one kept outside harness) whose turn is idle, with no tool call out and no input unseen, and that has not moved since block before (its newest frame, or its opening when it has none, is below before). Each one the sender may close as Close judges it (the agent, its manager, a member of the owners group or, where a program fills the access role, whom the conversation's write list there names, and once claimed only whom the claimed row's policy admits) closes as Close would, its uploaded parts and packs with it; the rest stay open. It reads at most limit of the agent's open conversations a block, newest first, closes at most one of them a block, and books itself for the next block until it has read them all. Refused with a zero limit, and while a close of the same agent's quiet conversations has a booked run still to come; once its booked run has passed without going on, anyone may start afresh.", example = examples::close_quiet)]
        CloseQuiet {
            agent: AccountNumber,
            before: u64,
            limit: u64,
        } = 93,
        #[tool_op(
            ends = at_once,
            description = "Add the open conversations bound to each place before BoundHere began to keep them apart, at most limit conversations a block, continuing in later blocks until every conversation is read. Anyone may."
        )]
        FillOpenPlaces { limit: u64 },
        #[tool_op(ends = at_once, description = "Stop waiting for what one of an agent's calls sent, which a machine that sleeps or is gone may never answer: a stream by its watch, as the call answered it; a tool call still running, by its conversation and id as Calls lists them (a gather ends each of its calls that waits); or a booked run that has started, by its entry. The program that holds it (egress, model, rank or workspace) withdraws it, workspace's machine stops the command it still runs, what that command sent is withdrawn too, and the conversation hears that it broke off. A compute run goes on unheard until compute's Cancel ends it. A call that waits for any other answer is told at once that harness waits no more, and what it sent may still run. Who may is as for Close. Refused as not_found for what waits for nothing.", example = examples::let_go)]
        LetGo { of: Waited } = 97,
        #[tool_op(
            ends = at_once,
            description = "From the subscriptions role only: an activity announced at an address harness subscribed to. Register subscribes to conversations' own address, so every post on the network reaches harness here: an activity of kind posted from conversations carries its borsh Posted as event, and harness decides from it whose move the post passes, delivers it and ends the message waits it matches. Any other activity changes nothing."
        )]
        Announced(::subscriptions_contract::Announcement),
        #[tool_op(ends = at_once, description = "From the program a resource names only, as itself (task, as something linked to a task ends what its owner waits on or asks its owner to look): tell agent what happened there. text is heard from by as a notice at the resource, in agent's conversation that hears the resource's conversation, or in one opened there as Give opens one, which then carries the place as given work, and that conversation wakes. Refused when agent is no active agent harness runs, when it neither hears the place nor gets a conversation there as Give would open one (it keeps a single conversation, or does not answer by), when that conversation is kept outside harness, when text is empty, and from anyone else, so the sender hears that no one was told.", example = examples::tell)]
        Tell {
            resource: ::conversations_contract::Resource,
            agent: AccountNumber,
            by: AccountNumber,
            text: String,
        },
        #[tool_op(ends = at_once, description = "From the program a resource names only, as itself (task, as a task's owner changes): take back the work it gave agent at that resource (Give). The conversation of agent's that carries it there carries it no longer, and hears once that it is no longer its own, unless agent itself gave it up (by, the account whose act took it back); it stays open and bound there. Nothing changes when no conversation of agent's carries it. Sent by anyone else it is refused.", example = examples::take_back)]
        TakeBack {
            resource: ::conversations_contract::Resource,
            agent: AccountNumber,
            by: AccountNumber,
        },
        #[tool_op(ends = at_once, description = "From the scheduler only, right after it ran one of harness's own runs that was refused whole (it trapped, or ran out of fuel, so it kept nothing): ends what waited on that run with why. A tool call fails, a stream breaks off, a conversation's turn gives up as FinalErrors lists it, a manager's report can be booked again, and a run an agent booked ends as failed and wakes its conversation.", example = examples::unran)]
        Unran {
            run: OwnRun,
            refused: scheduler_contract::RunRefused,
        },
        #[tool_op(
            ends = at_once,
            description = "End the custody blobs still keeps for harness of the reads it was answered, in harness's own bundles numbered from up to to: a page of them a block, booking itself for the next block until the last. The kernel now ends each answered read's custody itself, so this is for the bundles put before it did; name as to a bundle no later than that, since a read still being answered loses the bytes it waits for. Refused until harness's walk \"reads held by their frames\" has ended, as an older conversation's read has only that bundle until then. An account holding the name harness runs under in programs (programs Owner) sends it, as for SetContext."
        )]
        EndReadCustody { from: u64, to: u64 },
        #[tool_op(
            ends = at_once,
            description = "The next page of what harness' rows from earlier builds need. An upgrade starts it and harness books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
        )]
        CarryOn,
        #[tool_op(ends = at_once, description = "From harness's own scheduled run only, which new harness code books at its first run, at block since: wakes the next page of the conversations whose turn, tool call or stream the old code left under way, and books the page after it a block later until every one is woken.", example = examples::pick_up)]
        PickUp { since: u64 },
        #[tool_op(ends = at_once, description = "Let go of the next page of what closed conversations held. A closed conversation's frames stay readable; its requests' parts, what its calls held and its sealed pictures are let go, and the bundles its agent put in blobs ended as the agent, 64 rows a block across every conversation that closed, by harness's own run, which books the next until none is left. So what a close costs a block does not grow with how long the conversation was. Anyone may, though nobody needs to: it goes on by itself, and a call by hand does one more page and books the next where a booked run was refused.", example = examples::let_go_closed)]
        LetGoClosed,
        #[tool_op(
            ends = at_once,
            description = "From the program bound to the awaits role only: what came of a call harness sent for an agent, as the start harness gave awaits before the call ran says. An end becomes one message in the conversation that made the call, or in the one that took its work over, else in its agent's main conversation; a first answer that came once new harness code had cut off the run that sent the call closes that call with it."
        )]
        Brought {
            waiter: Waiter,
            agent: AccountNumber,
            brought: awaits_contract::CallBrought,
        },
        #[tool_op(ends = at_once, description = "Change which programs harness tells as a conversation's frames settle (SetExtensions says when and how), one by one: each of add joins the list, or takes the place of the deliver prefix kept for its program, and each program of remove leaves it, there or not. Every other program stays as it is. An account holding the name harness runs under in programs (programs Owner) sends it, as for SetContext.", example = examples::change_extensions)]
        ChangeExtensions {
            add: Vec<Extension>,
            remove: Vec<String>,
        },
        #[tool_op(
            ends = at_once,
            description = "From harness itself only: hears what it kept at block height, place in that block, for an agent (a post, a change, work it was given, that it has room for more) while it read the files that agent runs by. One heard already is nothing to hear."
        )]
        HearKept { height: u64, place: u64 },
        #[tool_op(ends = at_once, description = "Set what a provider charges for one of its models from a time on, in milliseconds since Unix epoch (0 where it was never another): price is in millionths of a US dollar for a million tokens, input the tokens no cache held, output, cache_read those a cache held and cache_write those put in one for as long as harness's requests ask (an hour at anthropic). source is where the price was read, the provider's own page. The row at that model and time is replaced, and price null takes it off. An hour costs what the newest row from no later than it says, so set a change of price as a row of its own and leave the one before. The row keeps who set it and when. Anyone may.", example = examples::set_price)]
        SetPrice {
            provider: String,
            model: String,
            from: u64,
            price: Option<Price>,
            source: String,
        },
        #[tool_op(ends = at_once, description = "As an agent harness runs: run an op of target as yourself in the first block at or past time (milliseconds since 1970), waking thread with what it did. It holds however fast or slow blocks come. Until it ran, its row in Bookings has the block it was booked in as its height, and BookedFor says its time. Returns the booking's entry.", returns = u64, example = examples::book_at)]
        BookAt {
            time: u64,
            target: String,
            payload: Vec<u8>,
            thread: Option<u64>,
        },
        #[tool_op(ends = at_once, description = "Answer text back to whoever sends it, and do nothing else: it is posted nowhere and notifies nobody, so it reminds you and no one else (to remind a person, book the post that reaches them), but anyone can read it on chain (Bookings, Frames), so put no secret in it. Booked for later (schedule_run, Book, BookAt), it is how an agent wakes itself with words of its own, such as what to look up and post then. Empty text is refused. Anyone may.", returns = String, example = examples::note_to_self)]
        NoteToSelf { text: String },
    }

    impl Op {
        /// The program and op a booking sends when it runs.
        pub fn books(&self) -> Option<(&String, &Vec<u8>)> {
            match self {
                Op::Book {
                    target, payload, ..
                }
                | Op::BookAt {
                    target, payload, ..
                } => Some((target, payload)),
                _ => None,
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Place {
    Channel {
        channel: String,
    },
    Thread {
        channel: String,
        root: u64,
    },
    Resource {
        resource: ::conversations_contract::Resource,
        root: Option<u64>,
    },
    Part {
        at: ::conversations_contract::Address,
        root: Option<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BoundPlaces {
    pub opened: Option<Place>,
    pub added: PageResponse<Place>,
}

const THREAD_ROOT: char = '\u{1f}';
const CHAT_PLACES: &str = "chat";

impl Place {
    pub fn of(at: ::conversations_contract::Address, root: Option<u64>) -> Place {
        let anchor = at.timeline().to_vec();
        let channel = (anchor.is_empty())
            .then(|| chat_contract::room_of(&at.resource.key()))
            .flatten();
        match (channel, root) {
            (Some(channel), Some(root)) => Place::Thread { channel, root },
            (Some(channel), None) => Place::Channel { channel },
            (None, root) if anchor.is_empty() => Place::Resource {
                resource: at.resource,
                root,
            },
            (None, root) => Place::Part {
                at: ::conversations_contract::Address::at(at.resource, anchor),
                root,
            },
        }
    }

    pub fn at(room: &str, root: Option<u64>) -> Result<Place, ::program::Error> {
        Ok(Place::of(crate::rooms::address_of(room)?, root))
    }

    pub fn of_key(key: &str) -> Option<Place> {
        let in_chat = key
            .strip_prefix(CHAT_PLACES)
            .and_then(|rest| rest.strip_prefix('/'));
        if let Some(rest) = in_chat {
            let in_a_thread = rest
                .rsplit_once('/')
                .and_then(|(channel, root)| Some((channel, root.parse::<u64>().ok()?)));
            return Some(match in_a_thread {
                Some((channel, root)) => Place::Thread {
                    channel: channel.into(),
                    root,
                },
                None => Place::Channel {
                    channel: rest.into(),
                },
            });
        }
        let (at, root) = match key.rsplit_once(THREAD_ROOT) {
            Some((at, root)) if root.parse::<u64>().is_ok() => (at, root.parse().ok()),
            _ => (key, None),
        };
        Some(Place::of(
            ::conversations_contract::Address::of_root_key(at)?,
            root,
        ))
    }

    pub fn key(&self) -> String {
        match &self.settled() {
            Place::Channel { channel } => format!("{CHAT_PLACES}/{channel}"),
            Place::Thread { channel, root } => format!("{CHAT_PLACES}/{channel}/{root}"),
            Place::Resource {
                resource,
                root: None,
            } => resource.key(),
            Place::Resource {
                resource,
                root: Some(root),
            } => format!("{}{THREAD_ROOT}{root}", resource.key()),
            Place::Part { at, root: None } => at.root_key(),
            Place::Part {
                at,
                root: Some(root),
            } => format!("{}{THREAD_ROOT}{root}", at.root_key()),
        }
    }

    pub fn room(&self) -> String {
        match self {
            Place::Channel { channel } | Place::Thread { channel, .. } => channel.clone(),
            Place::Resource { resource, .. } => {
                crate::rooms::of(&::conversations_contract::Address::of(resource.clone()))
            }
            Place::Part { at, .. } => crate::rooms::of(at),
        }
    }

    pub fn settled(&self) -> Place {
        let (at, root) = match self {
            Place::Channel { .. } | Place::Thread { .. } => return self.clone(),
            Place::Resource { resource, root } => (
                ::conversations_contract::Address::of(resource.clone()),
                *root,
            ),
            Place::Part { at, root } => (at.clone(), *root),
        };
        match Place::of(at, root) {
            in_chat @ (Place::Channel { .. } | Place::Thread { .. }) => in_chat,
            _ => self.clone(),
        }
    }

    pub fn whole(&self) -> Place {
        match self {
            Place::Channel { .. } => self.clone(),
            Place::Thread { channel, .. } => Place::Channel {
                channel: channel.clone(),
            },
            Place::Resource { resource, .. } => Place::Resource {
                resource: resource.clone(),
                root: None,
            },
            Place::Part { at, .. } => Place::Resource {
                resource: at.resource.clone(),
                root: None,
            },
        }
    }

    pub fn root(&self) -> Option<u64> {
        match self {
            Place::Channel { .. } => None,
            Place::Thread { root, .. } => Some(*root),
            Place::Resource { root, .. } | Place::Part { root, .. } => *root,
        }
    }

    pub fn resource(&self) -> ::conversations_contract::Resource {
        match self {
            Place::Channel { channel } | Place::Thread { channel, .. } => {
                chat_contract::room(channel)
            }
            Place::Resource { resource, .. } => resource.clone(),
            Place::Part { at, .. } => at.resource.clone(),
        }
    }

    pub fn address(&self) -> ::conversations_contract::Address {
        match self {
            Place::Part { at, .. } => at.clone(),
            _ => ::conversations_contract::Address::of(self.resource()),
        }
    }

    pub fn thread_address(&self, thread: Option<u64>) -> ::conversations_contract::Address {
        crate::rooms::thread_at(self.address(), thread)
    }

    pub fn words(&self) -> String {
        match self {
            Place::Channel { channel } => format!("chat channel {channel}"),
            Place::Thread { channel, root } => {
                format!("the thread of message {root} in chat channel {channel}")
            }
            Place::Resource { resource, root } => {
                let whole = format!(
                    "the conversation of {}'s {} {}",
                    resource.program, resource.kind, resource.id
                );
                match root {
                    Some(root) => format!("the thread of message {root} in {whole}"),
                    None => whole,
                }
            }
            Place::Part { at, root } => {
                let parts: Vec<String> = (at.anchor.iter())
                    .map(|part| format!("{} {}", part.kind, part.id))
                    .collect();
                let resource = &at.resource;
                let whole = format!(
                    "the conversation at {} of {}'s {} {}",
                    parts.join(", "),
                    resource.program,
                    resource.kind,
                    resource.id
                );
                match root {
                    Some(root) => format!("the thread of message {root} in {whole}"),
                    None => whole,
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Wire {
    AnthropicMessages,
    Harness,
    Adapted,
}

impl Wire {
    pub const ALL: &'static [Wire] = &[Wire::Harness];

    pub fn label(self) -> &'static str {
        match self {
            Wire::AnthropicMessages => "Anthropic Messages",
            Wire::Harness => "Harness",
            Wire::Adapted => "Adapted",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Window {
    Unasked,
    Unreported,
    Tokens(u64),
}

impl Window {
    pub fn tokens(self) -> Option<u64> {
        match self {
            Window::Tokens(tokens) => Some(tokens),
            Window::Unasked | Window::Unreported => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Gateway {
    pub name: String,
    pub service: String,
    pub key: [u8; 32],
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PromptSource {
    pub channel: String,
    pub seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Revised {
    pub snapshot: BlobId,
    pub replaced: BlobId,
    pub before: u64,
    pub after: u64,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Extension {
    pub program: ::program::ProgramId,
    pub deliver: Vec<u8>,
}

/// A conversation whose frames settled, as harness tells each extension: it compacted or closed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Settled {
    pub thread: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedAnswer {
    pub ask: u64,
    pub turn: [u8; 32],
    pub status: u16,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProviderModel {
    pub provider: String,
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reached<'a> {
    pub name: &'a str,
    pub provider: &'a str,
    pub window: Window,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AgentSetup {
    pub agent: AccountNumber,
    pub manager: AccountNumber,
    pub standing: Standing,
    pub path: String,
    pub configured: Configured,
    pub current: Option<u64>,
}

/// How an agent is set up and nothing it does: `AgentSetup` without its current conversation.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ListedSetup {
    pub agent: AccountNumber,
    pub manager: AccountNumber,
    pub standing: Standing,
    pub path: String,
    pub configured: Configured,
}

impl From<AgentSetup> for ListedSetup {
    fn from(setup: AgentSetup) -> ListedSetup {
        ListedSetup {
            agent: setup.agent,
            manager: setup.manager,
            standing: setup.standing,
            path: setup.path,
            configured: setup.configured,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AgentCard {
    pub setup: AgentSetup,
    pub open: u64,
    pub closed: u64,
    pub last_time: u64,
    pub newest: Option<Spoken>,
    pub asking: Vec<Spoken>,
    pub serving: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskableAgent {
    pub agent: AccountNumber,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spoken {
    pub thread: ThreadRow,
    pub topic: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Configured {
    Unreadable {
        reason: String,
    },
    Malformed {
        snapshot: BlobId,
        malformed: Malformed,
    },
    Provided {
        snapshot: BlobId,
        config: Config,
        provider: String,
        window: Window,
    } = 4,
    Unprovided {
        snapshot: BlobId,
        config: Config,
    } = 6,
    External = 7,
}

impl Configured {
    pub fn problem(&self, path: &str) -> Option<String> {
        match self {
            Configured::Unreadable { reason } => Some(format!(
                "the agent's configuration {path} could not be read: {reason}"
            )),
            Configured::Malformed { malformed, .. } => Some(format!(
                "the agent's configuration {path} is malformed: {malformed}"
            )),
            Configured::Unprovided { .. } => Some(format!(
                "the agent's configuration {path} names no provider: add a line like provider = \"anthropic\""
            )),
            Configured::Provided { .. } | Configured::External => None,
        }
    }

    pub fn config(&self) -> Option<(BlobId, &Config)> {
        match self {
            Configured::Provided {
                snapshot, config, ..
            }
            | Configured::Unprovided { snapshot, config } => Some((*snapshot, config)),
            Configured::Unreadable { .. } | Configured::Malformed { .. } | Configured::External => {
                None
            }
        }
    }

    pub fn compact_at(&self) -> Option<u64> {
        self.config()?.1.compact_at
    }

    pub fn reached(&self) -> Option<Reached<'_>> {
        let Configured::Provided {
            config,
            provider,
            window,
            ..
        } = self
        else {
            return None;
        };
        Some(Reached {
            name: &config.model,
            provider,
            window: *window,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Frame {
    pub seq: u64,
    pub height: u64,
    pub time: u64,
    pub body: Body,
}

#[allow(deprecated)]
pub mod body {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
    pub enum Body {
        Post {
            author: Principal,
            text: String,
        },
        Turn {
            model: String,
            config: BlobId,
            said: Vec<Said>,
            stop: Stop,
            usage: Usage,
        },
        Refused {
            call: String,
            tool: String,
            problem: String,
        },
        Result {
            call: String,
            tool: String,
            text: String,
            failed: bool,
        },
        Notice {
            text: String,
        },
        Compaction {
            wire: Wire,
            block: String,
        },
        #[deprecated(
            note = "harness takes no light input; a stored one still reads as it was written"
        )]
        Light {
            author: Principal,
            text: String,
        },
        Receipt {
            call: String,
            tool: String,
        },
        Arrived {
            call: String,
            tool: String,
            text: String,
            failed: bool,
        },
        Read {
            call: String,
            tool: String,
            blob: BlobId,
            len: u64,
            at: u64,
        },
        Heard {
            items: Vec<HeardInput>,
        },
        Harness {
            notice: HarnessNotice,
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Role {
    User,
    Assistant,
}

impl Body {
    pub fn role(&self) -> Option<Role> {
        match self {
            #[allow(deprecated)]
            Body::Post { .. }
            | Body::Light { .. }
            | Body::Refused { .. }
            | Body::Result { .. }
            | Body::Read { .. }
            | Body::Receipt { .. }
            | Body::Arrived { .. }
            | Body::Heard { .. }
            | Body::Harness { .. } => Some(Role::User),
            Body::Turn { .. } => Some(Role::Assistant),
            Body::Notice { .. } | Body::Compaction { .. } => None,
        }
    }

    pub fn input(&self) -> bool {
        match self {
            #[allow(deprecated)]
            Body::Light { .. } | Body::Receipt { .. } => false,
            _ => self.role() == Some(Role::User),
        }
    }

    /// The call whose end this says.
    pub fn ends(&self) -> Option<&str> {
        match self {
            Body::Result { call, .. }
            | Body::Read { call, .. }
            | Body::Refused { call, .. }
            | Body::Arrived { call, .. } => Some(call),
            #[allow(deprecated)]
            Body::Post { .. }
            | Body::Light { .. }
            | Body::Turn { .. }
            | Body::Receipt { .. }
            | Body::Notice { .. }
            | Body::Heard { .. }
            | Body::Harness { .. }
            | Body::Compaction { .. } => None,
        }
    }

    pub fn heard_input(&self) -> bool {
        match self {
            Body::Post { .. } | Body::Heard { .. } | Body::Harness { .. } => true,
            #[allow(deprecated)]
            Body::Light { .. }
            | Body::Turn { .. }
            | Body::Refused { .. }
            | Body::Result { .. }
            | Body::Notice { .. }
            | Body::Compaction { .. }
            | Body::Receipt { .. }
            | Body::Arrived { .. }
            | Body::Read { .. } => false,
        }
    }

    pub fn owes_an_answer(&self) -> bool {
        match self {
            Body::Heard { items } => items
                .iter()
                .any(|item| matches!(item.via, Via::Owed { .. })),
            _ => false,
        }
    }

    pub fn text(&self) -> String {
        match self {
            #[allow(deprecated)]
            Body::Post { text, .. }
            | Body::Light { text, .. }
            | Body::Result { text, .. }
            | Body::Arrived { text, .. }
            | Body::Notice { text } => text.clone(),
            Body::Heard { items } => wire::heard::heard_words(items),
            Body::Harness { notice } => wire::notice::notice_words(notice),
            Body::Refused { problem, .. } => problem.clone(),
            Body::Receipt { .. } => Body::RECEIPT.to_owned(),
            Body::Turn { said, .. } => said
                .iter()
                .filter_map(Said::text)
                .collect::<Vec<_>>()
                .join("\n"),
            Body::Compaction { wire, block } => wire::summary_words(*wire, block),
            Body::Read { blob, len, at, .. } => format!(
                "read at h{at}: {len} bytes, kept as blob {}",
                abi::hex(blob.digest())
            ),
        }
    }

    pub fn size(&self) -> u64 {
        match self {
            Body::Read { len, .. } => *len,
            _ => self.text().len() as u64,
        }
    }

    pub const RECEIPT: &str =
        "sent and under way: its result arrives by itself, and calling again would do it twice";

    pub fn arrived(call: &str, tool: &str, asked: &str, text: &str, failed: bool) -> String {
        let verdict = match failed {
            true => " (failed)",
            false => "",
        };
        let asked = match asked.is_empty() {
            true => String::new(),
            false => format!(", which asked {asked}"),
        };
        format!("Result of tool call {call} ({tool}){verdict}{asked}:\n{text}")
    }
}

impl Said {
    pub fn text(&self) -> Option<String> {
        match self {
            Said::Text(text) | Said::Thinking { text, .. } | Said::Cited { text, .. } => {
                Some(text.clone())
            }
            Said::ToolUse { name, input, .. } | Said::ServerToolUse { name, input, .. } => {
                Some(format!("{name} {input}"))
            }
            Said::ServerToolResult(block) => Some(block.clone()),
            Said::RedactedThinking(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Said {
    Text(String),
    Thinking {
        text: String,
        signature: String,
    },
    RedactedThinking(String),
    ToolUse {
        id: String,
        name: String,
        input: String,
    },
    ServerToolUse {
        id: String,
        name: String,
        input: String,
    },
    ServerToolResult(String),
    Cited {
        text: String,
        citations: Vec<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Stop {
    EndTurn,
    ToolUse,
    MaxTokens,
    StopSequence,
    Pause,
    Refusal,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Tally {
    pub usage: Usage,
    pub summaries: u64,
}

impl Tally {
    pub fn add(&mut self, usage: &Usage, summaries: u64) {
        self.usage.input += usage.input;
        self.usage.output += usage.output;
        self.usage.cache_read += usage.cache_read;
        self.usage.cache_write += usage.cache_write;
        self.summaries += summaries;
    }

    pub fn count(&mut self, body: &Body) {
        match body {
            Body::Turn { usage, .. } => self.add(usage, 0),
            Body::Compaction { .. } => self.add(&Usage::default(), 1),
            #[allow(deprecated)]
            Body::Post { .. }
            | Body::Light { .. }
            | Body::Refused { .. }
            | Body::Result { .. }
            | Body::Receipt { .. }
            | Body::Arrived { .. }
            | Body::Read { .. }
            | Body::Heard { .. }
            | Body::Harness { .. }
            | Body::Notice { .. } => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Partial {
    pub wire: Wire,
    pub model: String,
    pub said: Vec<Said>,
    pub forming: Forming,
    pub stop: Option<Stop>,
    pub usage: Usage,
    pub next_seq: u64,
    pub flow: Flow,
}

impl Partial {
    pub fn new(wire: Wire) -> Partial {
        Partial {
            wire,
            model: String::new(),
            said: Vec::new(),
            forming: Forming::Nothing,
            stop: None,
            usage: Usage::default(),
            next_seq: 0,
            flow: Flow::Open,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Forming {
    Nothing,
    Kept { index: u64 },
    Skipped { index: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Flow {
    Open,
    Ended,
    Overflowed,
    Broken { reason: String },
    Failed { text: String },
    Pictures { text: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Asking {
    Idle,
    Learning,
    Compacting { through: u64 },
    Asked { upto: u64 },
    Running,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ThreadRow {
    pub id: u64,
    pub agent: AccountNumber,
    pub manager: AccountNumber,
    pub place: String,
    pub title: String,
    pub opened: u64,
    pub closed: bool,
    pub frames: u64,
    pub last_input: u64,
    pub seen: u64,
    pub last_stop: Option<Stop>,
    pub asking: Asking,
    pub open_calls: u32,
    pub held: u64,
    pub sealed: u64,
    pub base: u64,
    pub tail_from: u64,
    pub summary: Option<u64>,
    pub context: Context,
    pub compact_before: Option<u64>,
    pub last_height: u64,
    pub last_time: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Conversation {
    pub row: ThreadRow,
    pub topic: Option<String>,
    pub tally: Option<Tally>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ModelKept {
    pub model: String,
    pub max_tokens: u32,
    pub thinking: Option<config::Thinking>,
    pub compact_at: Option<u64>,
    pub provider: String,
    pub service: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ModelChange {
    pub expected: ModelKept,
    pub destination: ModelKept,
    pub requested_by: Principal,
    pub requested_at: u64,
    pub compact: bool,
    pub state: ModelChangeState,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ModelChangeState {
    Pending,
    Prepared,
    Applied { frame: u64 },
    Failed { reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ConversationModel {
    pub thread: u64,
    pub kept: Option<ModelKept>,
    pub window: Window,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum SessionStatus {
    Live,
    Running,
    Stuck,
    Idle,
    Closed,
    All,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Session {
    pub row: ThreadRow,
    pub topic: Option<String>,
    pub tally: Option<Tally>,
    pub kept: Option<ModelKept>,
    pub window: Window,
}

/// What an agent's conversations are doing now, as numbers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Conversing {
    pub open: u64,
    pub asking: Vec<u64>,
    pub newest: Option<u64>,
    pub last_time: Option<u64>,
}

/// What an agent does now, as a list of agents says it: when a conversation of it last moved, its
/// newest and each open one asking with their topics, and the work its calls started that goes on.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AgentNow {
    pub last_time: Option<u64>,
    pub newest: Option<Spoken>,
    pub asking: Vec<Spoken>,
    pub under_way: UnderWayOf,
}

/// Which conversations `SessionRows` answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum SessionsOf {
    /// an agent's of one status, newest first
    Listed {
        agent: AccountNumber,
        status: SessionStatus,
    },
    /// those named by number, in the order named
    Named { conversations: Vec<u64> },
}

/// A conversation as a list draws it: its session, whether it is bound to a place, and the error
/// its model asks go unanswered with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SessionRow {
    pub session: Session,
    pub bound: bool,
    pub error: Option<FinalError>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FinalError {
    pub thread: u64,
    pub text: String,
    pub frame: u64,
    pub height: u64,
    pub time: u64,
    pub since: u64,
    pub count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Context {
    Measured(u64),
    Overflowed,
}

impl ThreadRow {
    pub fn due(&self) -> bool {
        let unseen_input = self.last_input > self.seen;
        unseen_input || self.paused()
    }

    pub fn rests(&self) -> bool {
        self.asking == Asking::Idle && self.open_calls == 0 && !self.due()
    }

    pub fn paused(&self) -> bool {
        self.last_stop == Some(Stop::Pause)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WithheldFrame {
    pub seq: u64,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CallState {
    Relaying,
    Writing,
    Done { height: u64, failed: bool },
    Showing,
    Voided { height: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CallRow {
    pub thread: u64,
    pub id: String,
    pub tool: String,
    pub input: String,
    pub made: u64,
    pub state: CallState,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    pub schema: String,
    pub writes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ToolSource {
    Native,
    File { path: String, snapshot: BlobId },
    Program { program: String, code: BlobId },
}

impl ToolSource {
    pub fn words(&self) -> String {
        match self {
            ToolSource::Native => "harness's own".to_owned(),
            ToolSource::File { path, .. } => format!("tool file {path}"),
            ToolSource::Program { program, .. } => format!("from {program}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AgentTool {
    pub name: String,
    pub source: ToolSource,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AgentTools {
    pub tools: Vec<AgentTool>,
    pub shadowed: Vec<String>,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Route {
    pub service: String,
    pub account: Option<String>,
    pub summary: Option<u64>,
    pub height: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Routed {
    pub thread: u64,
    pub route: Route,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answerer {
    pub seq: u64,
    pub service: String,
    pub account: Option<String>,
    pub organization: Option<String>,
    pub moved: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Booking {
    pub entry: u64,
    pub agent: AccountNumber,
    pub thread: Option<u64>,
    pub booked: u64,
    pub height: u64,
    pub target: String,
    pub payload: Vec<u8>,
    pub ran: Option<Ran>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ran {
    pub height: u64,
    pub failed: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum WaitFor {
    Height {
        height: u64,
    },
    Pod {
        name: String,
    },
    Message {
        channel: String,
        from: Option<AccountNumber>,
        mentions_me: bool,
    },
    Change {
        repo: String,
        n: u64,
    },
    Ref {
        repo: String,
        reference: String,
    },
    File {
        path: String,
    },
    Settled {
        repo: String,
        n: u64,
        until: Until,
    },
    Status {
        repo: String,
        commit: String,
        context: Option<String>,
    },
    /// The end of work one of its calls started: the program that says it, and the work's own
    /// address where that program named one.
    Work {
        program: String,
        about: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Until {
    Merged,
    Closed,
    Either,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Wake {
    Unseen,
    Turn,
    Calls {
        open: u32,
    },
    Flight,
    Retry {
        at: u64,
    },
    Stream {
        watch: u64,
    } = 7,
    Booking {
        entry: u64,
    },
    RetryAfter {
        at: u64,
        until: u64,
    },
    Handed {
        taker: AccountNumber,
        place: String,
        thread: Option<u64>,
    },
    UnderWay {
        ticket: u64,
        program: String,
        about: Option<String>,
        since: u64,
    },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Agent(Option<AgentSetup>))]
    #[tool_query(description = "What harness resolves for an agent: its manager, standing, config path, the config and its model or what is wrong with them, and its current conversation. It says that harness can run the agent, not that its model answers: for one that stays silent, FinalErrors has what its provider said; Retry asks the same model again, and ChangeModel moves an open conversation to another, since a new model in the settings file is for new conversations alone. The config holds the keys harness routes on; Settings answers every key the configuration file sets.", example = examples::agent)]
    Agent { agent: AccountNumber },
    #[ask(Reply::Thread(Option<ThreadRow>))]
    #[tool_query(description = "One conversation's row: its agent, manager, place, whether it's asking or idle, and its frame count. An idle one may have ended in an error with its message unanswered: FinalError says so.", example = examples::thread)]
    Thread { thread: u64 },
    #[ask(Reply::Threads(PageResponse<ThreadRow>))]
    #[tool_query(description = "An agent's conversations, newest first.", example = examples::threads)]
    Threads {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Frames(PageResponse<Frame>))]
    #[tool_query(description = "A conversation's frames in order: posts heard, turns with what the model said and its tool calls, results, notices.", example = examples::frames)]
    Frames { thread: u64, page: PageRequest },
    #[ask(Reply::Held(Vec<Body>))]
    #[tool_query(description = "The inputs a conversation holds behind its running loop.", example = examples::held)]
    Held { thread: u64 },
    #[ask(Reply::Calls(PageResponse<CallRow>))]
    #[tool_query(description = "A conversation's tool calls with their state.", example = examples::calls)]
    Calls { thread: u64, page: PageRequest },
    #[ask(Reply::Tools(Vec<ToolInfo>))]
    #[tool_query(description = "Every tool harness offers its models: name, description, input schema and whether it writes.", example = examples::tools)]
    Tools,
    #[ask(Reply::Thread(Option<ThreadRow>))]
    #[tool_query(description = "The conversation an agent's input from a place (chat/<channel> or chat/<channel>/<root>) last reached.", example = examples::thread_at)]
    ThreadAt { agent: AccountNumber, place: String },
    #[ask(Reply::Withheld(Vec<WithheldFrame>))]
    #[tool_query(description = "The inputs left out of a conversation's model view because the request was too long, by frame.", example = examples::withheld)]
    Withheld { thread: u64 } = 10,
    #[ask(Reply::Partial(Option<Partial>))]
    #[tool_query(description = "The reply a model is streaming into a conversation now, or null.", example = examples::partial)]
    Partial { thread: u64 },
    /// the line the thread's agent last set with `thread_topic`, if it set one
    #[ask(Reply::Topic(Option<String>))]
    #[tool_query(description = "The line a conversation's agent last set with thread_topic, or null.", example = examples::topic)]
    Topic { thread: u64 },
    #[ask(Reply::Threads(PageResponse<ThreadRow>))]
    #[tool_query(description = "An agent's conversations bound to a place, by place: one bound to several comes once for each, whole. BoundPlaces names the places of one, and Sessions lists each conversation once.", example = examples::bound)]
    Bound {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Tally(Tally))]
    #[tool_query(description = "A conversation's token and cost tally so far.", example = examples::tally)]
    Tally { thread: u64 },
    #[ask(Reply::Frames(PageResponse<Frame>))]
    #[tool_query(description = "A conversation's frames from seq from on.", example = examples::frames_from)]
    FramesFrom {
        thread: u64,
        from: u64,
        page: PageRequest,
    },
    #[ask(Reply::Call(Option<CallRow>))]
    #[tool_query(description = "One tool call of a conversation, by its id, or null.", example = examples::call)]
    Call { thread: u64, call: String },
    #[ask(Reply::Bookings(PageResponse<Booking>))]
    #[tool_query(description = "The runs an agent booked. One booked for a time (BookAt) that waits still has the block it was booked in as its height: BookedFor says its time.", example = examples::bookings)]
    Bookings {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Booking(Option<Booking>))]
    #[tool_query(description = "One booked run by entry, and what it did once it ran, or null.", example = examples::booking)]
    Booking { entry: u64 },
    #[ask(Reply::Agent(Option<AgentSetup>))]
    #[tool_query(description = "Agent, with the system prompt left out: what a list of agents needs of each.", example = examples::card)]
    Card { agent: AccountNumber } = 25,
    #[ask(Reply::Route(Option<Route>))]
    #[tool_query(description = "The service and account a conversation's model calls go to, or null.", example = examples::route)]
    Route { thread: u64 } = 27,
    #[ask(Reply::Routes(PageResponse<Routed>))]
    #[tool_query(description = "Every conversation's route.", example = examples::routes)]
    Routes { page: PageRequest },
    #[ask(Reply::Answerers(PageResponse<Answerer>))]
    #[tool_query(description = "Which service and account answered each turn and summary of a conversation, newest first, and whether it moved there.", example = examples::answerers)]
    Answerers { thread: u64, page: PageRequest },
    #[ask(Reply::Wakes(Vec<Wake>))]
    #[tool_query(description = "What will wake a conversation again (an unseen input harness will ask the model with, a turn, open calls, a call in flight, a retry, a settle window, work of its calls that goes on, a stream, a booking, an agent it handed the turn to by a tag, whose answer hands it back, until that agent answered or stopped acting); none means nothing will.", example = examples::wakes)]
    Wakes { thread: u64 },
    #[ask(Reply::AgentTools(AgentTools))]
    #[tool_query(description = "Every tool an agent gets on its next model call, each with where it comes from (harness's own, a tool file's path and the snapshot it was read at, or a program that runs and the code it brings the tool with), the tool files another of the same name takes the place of (the agent's own first, then a shared one, then a program's), and why each tool file left out does not load.", example = examples::agent_tools)]
    AgentTools { agent: AccountNumber },
    #[ask(Reply::Cards(PageResponse<AgentCard>))]
    #[tool_query(description = "Every agent harness runs, as a list of agents draws each: its setup without the system prompt, how many conversations it has open and closed, when one last moved, its newest and each open one asking with their topics, and how many accounts model holds ready for its provider.", example = examples::cards)]
    Cards { page: PageRequest },
    #[ask(Reply::FinalErrors(PageResponse<FinalError>))]
    #[tool_query(description = "An agent's conversations whose model asks go unanswered: each input that ends in a final error, and each busy retry once its backoff reaches egress's wait for one request, with its newest error, that error's notice frame, the block the run of them began, and how many came in a row; a conversation leaves the list at its next answered turn or once it is closed. For every agent at once: AllFinalErrors.", example = examples::final_errors)]
    FinalErrors {
        agent: AccountNumber,
        page: PageRequest,
    } = 35,
    #[ask(Reply::Conversations(PageResponse<Conversation>))]
    #[tool_query(description = "An agent's conversations, newest first, each with its topic and its token and cost tally as harness keeps it, in one read; a conversation not tallied yet answers null, and AdoptTallies tallies those.", example = examples::conversations)]
    Conversations {
        agent: AccountNumber,
        page: PageRequest,
    } = 37,
    #[ask(Reply::Agent(Option<AgentSetup>))]
    #[tool_query(description = "Card, as one conversation runs it: its agent's setup without the system prompt, with the model, max_tokens, thinking, compact_at, provider and service the conversation keeps from when it started laid over the agent's front matter, and that model's route and window; null for no such conversation.", example = examples::thread_card)]
    ThreadCard { thread: u64 } = 42,
    #[ask(Reply::ConversationModels(PageResponse<ConversationModel>))]
    #[tool_query(description = "An agent's conversations, newest first, each with the model settings it keeps from when it started (model, max_tokens, thinking, compact_at, provider, service) and the window harness learned for that model; kept is null for one that keeps none yet, which runs on its agent's front matter.", example = examples::conversation_models)]
    ConversationModels {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::LastTurn(Option<u64>))]
    #[tool_query(description = "The block of a conversation's newest turn, its model's own output: a heard post, a tool result, a notice or a summary never moves it; null for one with no turn since harness began keeping it.", example = examples::last_turn)]
    LastTurn { thread: u64 },
    #[ask(Reply::Sessions(PageResponse<Session>))]
    #[tool_query(description = "An agent's conversations of one status, newest first, each with its topic, its tally, the model it keeps and that model's window: live (the default: running, stuck or idle), running (asking, no input held), stuck (asking with input held), idle (open and not asking), closed or all. Every page holds only conversations of that status, 20 unless the page names a limit; live, running, stuck and idle read only the open ones, so no closed history fills their pages.", example = examples::sessions)]
    Sessions {
        agent: AccountNumber,
        status: Option<SessionStatus>,
        page: PageRequest,
    },
    #[ask(Reply::ModelChange(Option<ModelChange>))]
    #[tool_query(
        description = "The latest in-place model change request and its pending, prepared, applied or failed outcome.", example = examples::model_change
    )]
    ModelChange { thread: u64 },
    #[ask(Reply::Activity(PageResponse<Activity>))]
    #[tool_query(description = "Public activity of conversations in a chat channel: preparation, outgoing public answer, tool outcomes and what is waited for, without model reasoning, tool inputs or results. Page and tool_limit bound the returned slice; continuations retrieve more.", example = examples::activity)]
    Activity {
        channel: String,
        page: PageRequest,
        tool_limit: Option<u64>,
    },
    #[ask(Reply::ActivityTools(PageResponse<ActivityTool>))]
    #[tool_query(description = "A page of public tool identities and outcomes for one conversation's current activity, without tool inputs or results; follow its continuation for more.", example = examples::activity_tools)]
    ActivityTools {
        conversation: u64,
        page: PageRequest,
    },
    #[ask(Reply::Activity(PageResponse<Activity>))]
    #[tool_query(description = "Current public work in one chat place: thinking or the current running tool and public answer text. Only active conversations in this channel and optional thread are selected before paging; no private model text, tool inputs or results.", example = examples::current_work)]
    CurrentWork {
        channel: String,
        thread: Option<u64>,
        page: PageRequest,
    },
    #[ask(Reply::PostedWork(PageResponse<PostedWork>))]
    #[tool_query(description = "Current public work and its latest successful post identity in one chat place: thinking or the current running tool and public answer text. Only active conversations in this channel and optional thread are selected before paging; no private model text, tool inputs or results.", example = examples::posted_work)]
    PostedWork {
        channel: String,
        thread: Option<u64>,
        page: PageRequest,
    },
    #[ask(Reply::PostFacts(PageResponse<PostFacts>))]
    #[tool_query(description = "Recorded origin and answering-turn model, usage and context for the requested successful chat message ids, a page at a time, each with the place its conversation is bound to (null for an unbound one), whether that conversation is its agent's current one, and its topic. Unknown posts are omitted; a streamed post whose turn has not recorded yet has no turn facts. Anyone may read. No transcript or tool payloads.", example = examples::post_facts)]
    PostFacts {
        messages: Vec<String>,
        page: PageRequest,
    },
    #[ask(bytes)]
    #[tool_query(description = "One read tool call of a conversation, run as a read: harness asks `$reads` for it, so the member the epoch assigns runs the tool off the block path. It answers the call's result text JSON-escaped (what goes between the quotes of a JSON string) as plain UTF-8 bytes, not as a Reply, so the blob the member puts of it is a request part as it stands; a read the tool refuses answers that refusal.", example = examples::tool)]
    Tool { thread: u64, call: String },
    #[ask(Reply::Usage(UsagePage))]
    #[tool_query(
        description = "Timestamped model and execution evidence for an agent in [from,to), in milliseconds since Unix epoch (2027-01-01T00:00Z is 1798761600000, a day is 86400000). Pages contain records, not lifetime totals. Model tokens belong to the response, never to each tool it produced. Unknown summary usage and duration remain unavailable. Anyone may.", example = examples::usage
    )]
    Usage {
        agent: u64,
        from: u64,
        to: u64,
        page: PageRequest,
    },
    #[ask(Reply::UsageEgress(PageResponse<UsageEgress>))]
    #[tool_query(
        description = "A page of actual HTTP egress requests for the usage record execution identity. No request bodies or response payloads. Answer time measures the request round trip, not completion of work accepted by a streaming service. Unknown status/outcome stays unavailable. Anyone may.", example = examples::usage_egress
    )]
    UsageEgress {
        conversation: u64,
        call: String,
        page: PageRequest,
    },
    #[ask(Reply::Meter(PageResponse<MeterRow>))]
    #[tool_query(
        description = "Tokens each conversation spent in one UTC hour (hours since the Unix epoch: a time in milliseconds divided by 3600000), as input, output, cache read and cache write; every agent's, or one agent's. Attributed model answers and reported summary usage, added as harness records them. Anyone may.", example = examples::meter
    )]
    Meter {
        hour: u64,
        agent: Option<u64>,
        page: PageRequest,
    },
    #[ask(Reply::UsageHours(PageResponse<UsageHour>))]
    #[tool_query(
        description = "Reported model tokens summed per hour, per agent and model, over the hours that meet [from,to) in milliseconds since Unix epoch (2027-01-01T00:00Z is 1798761600000, a day is 86400000), oldest hour first: each with its call count and the model's provider once a conversation's kept model named it. Summaries count under their model. Anyone may.", example = examples::usage_hours
    )]
    UsageHours {
        from: u64,
        to: u64,
        page: PageRequest,
    } = 57,
    #[ask(Reply::UsageThreadHours(PageResponse<ThreadHour>))]
    #[tool_query(
        description = "One agent's reported model tokens summed per hour and conversation over the hours that meet [from,to) in milliseconds since Unix epoch (2027-01-01T00:00Z is 1798761600000, a day is 86400000), oldest hour first, each with its call count. Anyone may.", example = examples::usage_thread_hours
    )]
    UsageThreadHours {
        agent: u64,
        from: u64,
        to: u64,
        page: PageRequest,
    },
    #[ask(Reply::UsageStats(UsageStats))]
    #[tool_query(
        description = "One agent's usage summed over the UTC hours that meet [from,to) in milliseconds since Unix epoch (2027-01-01T00:00Z is 1798761600000, a day is 86400000): overall, or per model, tool, egress service and method, failure reason or conversation (facets). Each sum counts responses and their tokens, summaries, tool runs, refusals, retries, model failures and egress requests with their outcomes, statuses and durations (count, total and a spread of slots for percentiles). With step (a whole number of hours) the sums are split into buckets of step from the hour of from, oldest first, a page holding at most limit buckets, fewer where they hold many sums (whole days of a bucket read from day sums); without it, one sum per facet over the range, the most tokens then the most calls first. complete says every record saved before the stats began is in them. spreads true keeps each timing's spread of slots; left out or false, every spread comes back empty and its count and total stand. A page at a time. Anyone may.", example = examples::usage_stats
    )]
    UsageStats {
        agent: u64,
        from: u64,
        to: u64,
        facets: UsageFacets,
        step: Option<u64>,
        spreads: Option<bool>,
        page: PageRequest,
    },
    #[ask(Reply::UsageCalls(UsagePage))]
    #[tool_query(
        description = "One agent's usage records in [from,to) in milliseconds since Unix epoch (2027-01-01T00:00Z is 1798761600000, a day is 86400000), newest first, those of one facet (a model, tool, egress service and method, failure reason or conversation) or all. A page walks at most limit records, so it may hold fewer, or none, and still have next. Anyone may.", example = examples::usage_calls
    )]
    UsageCalls {
        agent: u64,
        from: u64,
        to: u64,
        facet: Option<UsageFacet>,
        page: PageRequest,
    },
    #[ask(Reply::Context(Option<ContextReport>))]
    #[tool_query(description = "What fills a conversation's context now, in tokens, from its frames since its last summary: each measured call's prompt grew over the one before by the turn before it (its output tokens) and the frames between them (the rest, split by size), and the conversation's own measure (measured) closes the last growth. A reply that took several passes (server tools) is no measuring point: its frames join the next growth; a prompt that fell starts the measuring again. start is the prompt measuring starts from less the frames it carried (the system prompt and tool list); frames after the last call (unsent) and those before measuring starts are estimated at the tokens per byte measured on the others; other is what no frame accounts for. Answers the tokens by kind and by tool, and the largest frames, at most largest of them; null for no such conversation. Anyone may.", example = examples::context)]
    Context { thread: u64, largest: u32 },
    #[ask(bytes)]
    #[tool_query(description = "One network_query call of a conversation read back from its program's reply: harness asks `$reads` to query that program itself, so harness is not on that query's stack and the program may ask harness in turn, then asks this of `$reads` with the reply's blob. It answers the reply read back to JSON, JSON-escaped as plain UTF-8 bytes as Tool does; a call that asks no other program, or a reply not held, is refused.", example = examples::replied)]
    Replied {
        thread: u64,
        call: String,
        reply: BlobId,
    },
    #[ask(Reply::ProviderModels(PageResponse<ProviderModel>))]
    #[tool_query(description = "The models a provider listed when ListModels last asked it, by id, each with the name it gives; empty until one asks. A provider never says when it takes a new model, so send ListModels first to choose from what it lists now; a configuration may name a model off the list.", example = examples::provider_models)]
    ProviderModels { provider: String, page: PageRequest } = 64,
    #[ask(Reply::ChannelTallies(PageResponse<InChannel>))]
    #[tool_query(description = "Every conversation, of any agent, bound to each of the chat channels named, by channel then conversation, each with its agent and its token and cost tally: what it spent itself, the frames a branch copied left out (null for one not tallied yet, or a branch IndexChannels has not split yet), a page at a time. Anyone may.", example = examples::channel_tallies)]
    ChannelTallies {
        channels: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::ThreadPlaces(PageResponse<ThreadPlace>))]
    #[tool_query(description = "For each conversation named, its agent and the chat channel it was opened bound to (null for one opened unbound, such as an agent's canonical conversation), a page at a time; a conversation that does not exist is left out. Anyone may.", example = examples::thread_places)]
    ThreadPlaces {
        conversations: Vec<u64>,
        page: PageRequest,
    },
    #[ask(bytes)]
    #[tool_query(description = "One picture a conversation keeps, read and scaled for `wire` off the block path: harness asks `$reads` for it before the first request that shows the picture, and keeps the image as the part blob each later request splices. It answers the borsh of what the model is shown (the image's label, media type and base64 data, or the words said in its place), not as a Reply.", example = examples::look)]
    Look {
        thread: u64,
        seq: u64,
        index: u64,
        wire: Wire,
    },
    #[ask(Reply::Gateway(Option<Gateway>))]
    #[tool_query(description = "A sealed model gateway (SetGateway): its egress service, the key a turn is sealed to, and the model it asks; or null.", example = examples::gateway)]
    Gateway { name: String },
    #[ask(Reply::Gateways(PageResponse<Gateway>))]
    #[tool_query(description = "Every sealed model gateway, by name.", example = examples::gateways)]
    Gateways { page: PageRequest },
    #[ask(Reply::SealedAnswer(Option<SealedAnswer>))]
    #[tool_query(description = "The last answer a sealed gateway gave a conversation kept outside harness (Ask): its number in the conversation, the one-time key of the turn it answers, the gateway's status, and its body as the gateway sealed it, or why the gateway gave none (status 502); or null.", example = examples::sealed_answer)]
    SealedAnswer { thread: u64 },
    #[ask(Reply::UsageByAgent(UsageByAgent))]
    #[tool_query(
        description = "Every agent's usage summed over the UTC hours that meet [from,to) in milliseconds since Unix epoch (2027-01-01T00:00Z is 1798761600000, a day is 86400000), one row per agent by account number: the overall sum UsageStats answers for one agent, its timings without their spread of slots. A page walks at most limit agents, so it may hold fewer rows (an agent with nothing in the range is left out) and still have next. complete says every record saved before the stats began is in them. Anyone may.", example = examples::usage_by_agent
    )]
    UsageByAgent {
        from: u64,
        to: u64,
        page: PageRequest,
    },
    #[ask(Reply::FinalErrors(PageResponse<FinalError>))]
    #[tool_query(
        description = "Every agent's conversations whose model asks go unanswered, by agent then conversation: the rows FinalErrors answers for one agent, a page at a time. Anyone may.", example = examples::all_final_errors
    )]
    AllFinalErrors { page: PageRequest },
    #[ask(Reply::Extensions(Vec<Extension>))]
    #[tool_query(
        description = "The programs harness tells as a conversation's frames settle (SetExtensions), each with its deliver prefix."
    )]
    Extensions,
    #[ask(Reply::Inherited(u64))]
    #[tool_query(
        description = "The last frame a conversation inherited from the one it forked (ForkThread): its own frames come after it. 0 for one that inherited none. Anyone may.", example = examples::inherited
    )]
    Inherited { thread: u64 },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(
        description = "The plain-text label of each harness link path a reader shows, a page at a time: an agent's name, or its conversation's topic at a place or by its number (`<agent>/~<conversation>`). Anyone may.",
        example = examples::link_previews
    )]
    LinkPreviews(::store::labels::LinkPreviews) = 77,
    #[ask(Reply::Working(PageResponse<Working>))]
    #[tool_query(description = "Who is working now at one conversation, in it or in any thread under it: each active conversation's agent, the place it answers (its root is the message it answers; none answers the conversation itself), whether it is preparing, running a tool or writing a post, and that post's text so far. Waiting, retrying and stopped conversations are left out before paging; no private model text, tool inputs or results.", example = examples::working)]
    Working {
        at: ::conversations_contract::Address,
        page: PageRequest,
    },
    #[ask(Reply::Working(PageResponse<Working>))]
    #[tool_query(description = "Who is working now at the parts of one resource (a page's blocks, say), every part at once: the rows Working answers at each part of it, in part order. The resource's own conversation is Working's to answer.", example = examples::working_in_parts)]
    WorkingInParts {
        resource: ::conversations_contract::Resource,
        page: PageRequest,
    },
    #[ask(Reply::Owners(Option<::ownership_contract::GroupId>))]
    #[tool_query(
        description = "The ownership group whose members, as ownership's InGroup answers at each op, close, renew, bind and start a program agent's conversations (Close, Renew, Bind, BindFor's account, NewThread, ForkThread, OpenExternal) as its manager does, whatever a list at its keys says; a kept conversation's Record and Ask stay its owner's. It is the network's owners (ownership's Owners); null while ownership names none. Anyone may."
    )]
    Owners,
    #[ask(Reply::AgentCard(Option<Box<AgentCard>>))]
    #[tool_query(description = "One agent as a list of agents draws it, the card `Cards` pages through: its setup without the system prompt, how many conversations it has open and closed, when one last moved, its newest and each open one asking with their topics, and how many accounts model holds ready for its provider; null for an account that is no agent harness runs.", example = examples::agent_card)]
    AgentCard { agent: AccountNumber },
    #[ask(Reply::WorkingOf(Vec<Working>))]
    #[tool_query(description = "Working for the conversations asked alone, in conversation order: each one placed at the conversation at that is working there now, as Working shows it. A reader holding Working puts these in place of the rows it holds of them, and drops the ones asked that are not answered.", example = examples::working_of)]
    WorkingOf {
        at: ::conversations_contract::Address,
        conversations: Vec<u64>,
    },
    #[ask(Reply::BoundPlaces(Option<BoundPlaces>))]
    #[tool_query(description = "Every place a conversation is bound to: the place it was opened bound to (null for one opened unbound, such as an agent's canonical conversation) and a page of the places Bind and BindFor added since, each keyed as harness hears it. null for a conversation that does not exist. Anyone may.", example = examples::bound_places)]
    BoundPlaces {
        conversation: u64,
        page: PageRequest,
    },
    #[ask(Reply::WorkingTurns(Vec<WorkingTurn>))]
    #[tool_query(description = "How far each conversation asked has got in its current turn, in conversation order: how many tools it has called and what the last one does, in the words its tool gives itself (a tool file's `doing`, or what its workspace or compute step does), or its name when it gives none. A conversation that has called no tool this turn is left out. Anyone may.", example = examples::working_turns)]
    WorkingTurns { conversations: Vec<u64> },
    #[ask(Reply::Marks(PageResponse<Mark>))]
    #[tool_query(description = "Working's rows without the post's text: who is working now at one conversation, in it or in any thread under it, each active conversation's agent, the place it answers and whether it is preparing, running a tool or writing a post. A block that only grows a post's text moves none of them.", example = examples::marks)]
    Marks {
        at: ::conversations_contract::Address,
        page: PageRequest,
    },
    #[ask(Reply::MarksOf(Vec<Mark>))]
    #[tool_query(description = "WorkingOf's rows without the post's text: the conversations asked alone, in conversation order, each placed at the conversation at that is working there now.", example = examples::marks_of)]
    MarksOf {
        at: ::conversations_contract::Address,
        conversations: Vec<u64>,
    },
    #[ask(Reply::Marks(PageResponse<Mark>))]
    #[tool_query(description = "WorkingInParts's rows without the post's text: who is working now at the parts of one resource, every part at once, in part order.", example = examples::marks_in_parts)]
    MarksInParts {
        resource: ::conversations_contract::Resource,
        page: PageRequest,
    },
    #[ask(Reply::PartialSince(Option<PartialDelta>))]
    #[tool_query(description = "The reply a model is streaming into a conversation after what a reader holds: the reply's number, its head without text and a page of the text pieces after after, each block's first piece marked starts; every piece when after is null or names an earlier reply. grown_partial folds an answer onto what the reader holds. null when no reply streams.", example = examples::partial_since)]
    PartialSince {
        thread: u64,
        after: Option<PieceAt>,
        page: PageRequest,
    },
    #[ask(Reply::Askable(PageResponse<AskableAgent>))]
    #[tool_query(description = "The agents harness runs that an account may ask, in account order, a page at a time: each active agent whose script calls harness and that identity says hears the account (Hears, the rule harness delivers by), with its name. What a person chooses whom to ask from, such as a quickchat's agent. Anyone may.", example = examples::askable)]
    Askable {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Carried(PageResponse<CarriedOp>))]
    #[tool_query(
        description = "The ops the command of a workspace call sent as its agent, under the conversation's tool call that routed the call (thread and call), oldest first, a page at a time: each one's block, the workspace call, its program and op, and what it answered or why it was refused. Anyone may.", example = examples::carried
    )]
    Carried {
        thread: u64,
        call: String,
        page: PageRequest,
    },
    #[ask(Reply::Owed(PageResponse<Owed>))]
    #[tool_query(description = "The answers an agent owes, a page at a time in the order the messages were said at each place: each message that gave it the turn and that it has not answered where it was said, by its record number (the owed=<n> its heard input names), with the address it was said at, its seq, its message_id and who said it. What it asks is in the message itself: chat_messages or chat_thread reads it by its seq, conversations' MessageById by its message_id. Anyone may.", example = examples::owed)]
    Owed {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::PostDetails(PageResponse<PostDetails>))]
    #[tool_query(description = "The public PostFacts for the requested message ids plus the thinking effort requested for each recorded answer, a page at a time. Off is explicit; null means no recorded setting, including older or unfinished answers. Unknown posts are omitted. Anyone may read.", example = examples::post_details)]
    PostDetails {
        messages: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::Settings(Option<Settings>))]
    #[tool_query(description = "Every key an agent's settings file (its configuration's TOML front matter) sets but keep_at_work, which KeptAtWork answers, as the file reads at the head, each key it leaves out at its default. The guide's section The settings file says what each key does and takes. null for an account harness runs no agent for, or a file that does not read as settings (Agent says why). Anyone may.", example = examples::settings)]
    Settings { agent: AccountNumber },
    #[ask(Reply::BoundHere(PageResponse<BoundConversation>))]
    #[tool_query(description = "Every open conversation, of any agent, bound to one place (a chat room, or any resource's conversation such as a task's), by conversation, each with its agent, what it is asking, the block it opened at, the time of its last activity, the model it keeps (null until a turn keeps one) and what it waits for (the newest work of its calls that goes on, else its model where that is asked again later, or null): what works there and what rests, a page at a time. asking is idle only where the conversation is not at work, as AtWork says it: one whose model is asked nothing while its calls run, or while a command or build of a turn that is over still streams, answers running. A conversation leaves the list as it closes. Anyone may.", example = examples::bound_here)]
    BoundHere {
        at: ::conversations_contract::Address,
        page: PageRequest,
    },
    #[ask(Reply::BoundHere(PageResponse<BoundConversation>))]
    #[tool_query(description = "How each open conversation named stands, as BoundHere answers it, wherever it is bound: its agent, what it is asking (idle only where it is not at work), the block it opened at, its last activity's time, the model it keeps and what it waits for, a page at a time; a conversation that is closed or does not exist is left out. For a reader that holds conversations by their links rather than by a place. Anyone may.", example = examples::standing_of)]
    StandingOf {
        conversations: Vec<u64>,
        page: PageRequest,
    },
    #[ask(Reply::StandingAt(PageResponse<(String, BoundConversation)>))]
    #[tool_query(description = "Every open conversation bound to what each duck:// link names, as conversations' LinkedAt says (a task, a page, a change, or a part of one), beside that link: BoundHere's rows for many places in one read, by link then conversation, a page at a time. A link to a chat room answers none, since a room is where agents talk, not a thing one works on (BoundHere answers it); nor does a link to a message or to nothing. Anyone may.", example = examples::standing_at)]
    StandingAt {
        links: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::MayStart(bool))]
    #[tool_query(description = "Whether account may start a fresh conversation for agent (NewThread), as harness judges that op: the agent itself always may; otherwise its manager, for a program agent a member of the owners group, or, where a program fills the access role, whom the agent's conversation list there names; and once its manager claims the conversations, only whom that row's policy admits. For anyone but the agent itself the same answer holds for ForkThread; an agent's own fork, once its conversations are claimed, is that policy's to decide, which this does not say. It says who may, not whether the agent has one to start from. Anyone may.", example = examples::may_start)]
    MayStart {
        agent: AccountNumber,
        account: AccountNumber,
    },
    #[ask(Reply::SessionRows(PageResponse<SessionRow>))]
    #[tool_query(description = "Conversations as a list draws them: each row Sessions answers, with whether the conversation is bound to a place and the error its model asks go unanswered with, null while they are answered. Listed answers an agent's conversations of one status, newest first, 20 a page unless the page names a limit. Named answers the ones named by number, of any agent, in the order named, a page at a time; one that does not exist is left out. A reader that holds a list reads by number only the conversations a block wrote. Anyone may.", example = examples::session_rows)]
    SessionRows { of: SessionsOf, page: PageRequest },
    #[ask(Reply::UsageStats(UsageStats))]
    #[tool_query(description = "Usage sums named one by one: for each, an agent, one facet (all its records, or those of one model, tool, egress service and method, failure reason or conversation) and the milliseconds since Unix epoch [from,to) whose UTC hours it is summed over. Answers one row for each sum in the order asked, equal to the row UsageStats answers for that facet over those hours; a facet with no records there answers a stat of zeros. spreads and complete read as UsageStats reads them, a page at a time. A reader that holds usage sums reads again only the ones a block wrote. Anyone may.", example = examples::usage_sums)]
    UsageSums {
        sums: Vec<UsageSum>,
        spreads: Option<bool>,
        page: PageRequest,
    },
    #[ask(Reply::Agents(PageRows<AccountNumber>))]
    #[tool_query(description = "Which accounts are agents: each one whose script calls harness, and each one harness keeps an external agent's conversations for, by number alone, a page at a time. AgentCard draws one of them and Cards draws them all; this moves only when an agent is made or taken back. Setups answers how each is set up beside it, and AgentNow what one does now. To find one by its name, ask identity's Named (network_accounts). Anyone may.", example = examples::agents)]
    Agents { page: PageRequest },
    #[ask(Reply::Conversing(Conversing))]
    #[tool_query(description = "What an agent's conversations are doing now, as numbers: how many are open, which of those wait on a model (newest first), its newest conversation, open or closed, and when one of the open ones or the newest last moved. SessionRows with Named draws the ones named, and ConversationsOpened counts them all: a reader that keeps this current is told no conversation it does not draw. An agent with none answers zeros and nulls. Anyone may.", example = examples::conversing)]
    Conversing { agent: AccountNumber },
    #[ask(Reply::ConversationsOpened(u64))]
    #[tool_query(description = "How many conversations an agent has opened, open and closed ones: it moves only when it opens one. Anyone may.", example = examples::conversations_opened)]
    ConversationsOpened { agent: AccountNumber },
    #[ask(Reply::SessionNumbers(PageRows<u64>))]
    #[tool_query(description = "The numbers of an agent's conversations of one status, newest first, as Sessions orders and pages them, 20 a page unless the page names a limit. For Live, Closed and All it moves only when one opens or closes, so a reader that keeps a list current follows it and SessionRows with Named for each one it draws. Anyone may.", example = examples::session_numbers)]
    SessionNumbers {
        agent: AccountNumber,
        status: SessionStatus,
        page: PageRequest,
    },
    #[ask(Reply::UsageNames(UsageNames))]
    #[tool_query(description = "Which facets of one kind (models, tools, egress services and methods, failure reasons, conversations) an agent has usage under in the UTC hours that meet [from,to), milliseconds since Unix epoch, by name in the order UsageFacet sorts, a page at a time: after names the last one read. UsageSums sums the ones named. It names no height, so it moves only when a new one is used. Anyone may.", example = examples::usage_names)]
    UsageNames {
        agent: u64,
        from: u64,
        to: u64,
        facets: UsageFacets,
        after: Option<UsageFacet>,
        limit: Option<u64>,
    },
    #[ask(Reply::TurnsNow(Vec<Open<TurnNow>>))]
    #[tool_query(description = "What each conversation asked is doing in its current turn, in conversation order: WorkingTurns's count and words of the tool it called last, with the kind of act that tool's call is, read off what the tool sends: looks (it only reads), writes (it changes something) or runs (it runs work on a computer), and null for a tool that is none of them, such as gather, and the name of the icon its tool says for itself, null for one that says none. One whose turn is over while a call it made still streams answers what that call does, with tools 0. A conversation that has called no tool this turn and has none streaming is left out. Anyone may.", example = examples::turns_now)]
    TurnsNow { conversations: Vec<u64> },
    #[ask(Reply::Drafts(Vec<Open<Draft>>))]
    #[tool_query(description = "The post each conversation asked is writing, as Working shows it, without the part of its text the reader holds: in conversation order, the place it answers, the id of the message it becomes once posted, and its text from byte from on. Name the message and how many bytes of its text are held: from is that many when the post is still the one held, and 0 when it is another or nothing is held. A conversation writing no post is left out. Anyone may.", example = examples::drafts)]
    Drafts { held: Vec<DraftHeld> },
    #[ask(Reply::HeldInputs(PageRows<Body>))]
    #[tool_query(description = "The inputs a conversation holds behind its running loop, in the order they came, a page at a time.", example = examples::held_inputs)]
    HeldInputs { thread: u64, page: PageRequest },
    #[ask(Reply::WithheldFrames(PageRows<WithheldFrame>))]
    #[tool_query(description = "The inputs left out of a conversation's model view because the request was too long, by frame, a page at a time.", example = examples::withheld_frames)]
    WithheldFrames { thread: u64, page: PageRequest },
    #[ask(Reply::WokenBy(PageRows<Wake>))]
    #[tool_query(description = "What will wake a conversation again, as Wakes says it, a page at a time: an empty first page says nothing will.", example = examples::woken_by)]
    WokenBy { thread: u64, page: PageRequest },
    #[ask(Reply::FinalError(Option<FinalError>))]
    #[tool_query(description = "One conversation's row of FinalErrors: why its model asks go unanswered, and null while they are answered.", example = examples::final_error)]
    FinalError { thread: u64 },
    #[ask(Reply::Gists(PageResponse<Open<Gist>>))]
    #[tool_query(description = "A conversation's frames from seq from on as a person follows its work, a page at a time: who said what to it, and at which places a post answers it (one posted at any of them answers it, and none is named where no answer is owed), each call it made in the words its tool gives itself with the kind of act it is, what it posted and where, where a turn ended with nothing it called left to answer and the words it ended on, which calls came back or were refused, and the duck:// links a call that writes answered. No tool input, no result and no private model text; what it does for its own affairs (its topic and bookings) is left out, so a frame may tell nothing. FramesFrom answers the same frames whole. Anyone may.", example = examples::gists)]
    Gists {
        thread: u64,
        from: u64,
        page: PageRequest,
    },
    #[ask(bytes)]
    #[tool_query(description = "What a program answers a query the command of a bash call asks while it runs, read as the agent whose call it is: call is workspace's open call, and query is written as network_query writes one. harness gives workspace the prefix of this query as the call's reads, and answers it with the bytes of workspace's CarriedAnswer, not with a Reply. Only the node that call runs on may ask, by its own key, and only until the call ends; that key signs for every program placed on the node, so each of them may.", example = examples::command_reads)]
    CommandReads { read: workspace::CarriedQuery },
    #[ask(Reply::GistsBetween(PageRows<(u32, Open<Gist>)>))]
    #[tool_query(description = "What led to each post named, as Gists tells a frame: for each stretch in the order asked, its number from 0 with the gists of its conversation's frames, newest first, from the frame that made the post to (or from where the conversation stands now, when to is null) back to where since begins it: the frame of the earlier post it names (the time that post was made, where another conversation made it), or the first frame at or after a time in ms, a page at a time. A frame that makes calls also tells how each ended, as far as that is known now, where the frame that says so came after the stretch. A stretch whose post is not one of that conversation's answers nothing. Anyone may.", example = examples::gists_between)]
    GistsBetween {
        stretches: Vec<Stretch>,
        page: PageRequest,
    },
    #[ask(Reply::AtWork(PageRows<Open<WorkNow>>))]
    #[tool_query(description = "Who works now, of every agent: each open conversation whose model is being asked or whose calls run, and each whose turn is over while a call it made still streams (a command, a build), by agent and newest first, a page at a time, with the place it is bound to, the topic its agent set and the message that last asked its agent for something (who wrote it, where it stands and its thread), so a reader names work that is bound to nothing with a name by the words that gave it. TurnsNow says what each is doing. A conversation whose calls only wait for the end of work they started, or for a time at which its model is asked again, is not at work. It names no step of a turn, so it moves only as work begins, ends, is asked for or is named anew: a reader that shows who works keeps this one answer current instead of Conversing for each agent. Anyone may.", example = examples::at_work)]
    AtWork { page: PageRequest },
    #[ask(Reply::KeptAtWork(Option<Open<KeptAtWork>>))]
    #[tool_query(description = "How many of its conversations an agent keeps at work: the number its settings file sets (keep_at_work, null for none, the one key Settings leaves out), how many have work in hand now, and, once its current conversation was told that fewer have, which one was told and at what block, until a conversation of the agent opens. One has work in hand while its model is asked or is to be asked again, its calls run or a call it made still streams; one that only waits for an event has none. null for an account that is no agent harness runs. Anyone may.", example = examples::kept_at_work)]
    KeptAtWork { agent: AccountNumber },
    #[ask(Reply::UnderWay(PageResponse<UnderWay>))]
    #[tool_query(description = "The calls of a conversation whose work goes on after their first answer, such as a merge in line, oldest first, a page at a time: the program that owes the end, the work's own duck:// address where that program named one, the tool that made the call and the block it was answered at. Each one's end comes to the conversation as one message and takes it off this list, so a call that stays here long names the program that never said how its work ended.", example = examples::under_way)]
    UnderWay { thread: u64, page: PageRequest },
    #[ask(Reply::UnderWayOf(UnderWayOf))]
    #[tool_query(description = "The work an agent's calls started, on any of its conversations, that goes on after their first answer: how much there is, and the newest of it. Anyone may.", example = examples::under_way_of)]
    UnderWayOf { agent: AccountNumber },
    #[ask(Reply::OpenedAt(PageRows<ThreadPlace>))]
    #[tool_query(description = "What ThreadPlaces answers, for a reader that keeps the answer current: for each conversation named, its agent and the chat channel it was opened bound to (null for one opened unbound, such as an agent's canonical conversation), a page at a time; a conversation that does not exist is left out. None of it changes once a conversation is opened and the answer says no block, so it reads the same however much is said in them. Anyone may.", example = examples::opened_at)]
    OpenedAt {
        conversations: Vec<u64>,
        page: PageRequest,
    },
    #[ask(Reply::LinksOf(PageRows<(u64, String)>))]
    #[tool_query(description = "The duck:// link of what each conversation named works on, beside that conversation: the task, page, change or other thing it was opened at, or at a part of, by the path that thing's own program gives it (conversations' Label). StandingAt read the other way, a page at a time, for a reader that holds many conversations and asks programs how what they are about stands. The answer says no block, so it reads the same however much is said in them. Left out are a conversation that does not exist, one opened in a chat room or nowhere, and one at a thing its program does not name to you. Anyone may.", example = examples::links_of)]
    LinksOf {
        conversations: Vec<u64>,
        page: PageRequest,
    },
    #[ask(Reply::Prices(PageRows<ModelPrice>))]
    #[tool_query(description = "What providers charge for their models, as SetPrice was told it, by provider, model and the time each price holds from, a page at a time: with the hours UsageHours answers it says what the tokens would cost at the providers' public prices, which an account on a subscription is not charged. A model no row names has no price known here. Anyone may.", example = examples::prices)]
    Prices { page: PageRequest },
    #[ask(Reply::BookedFor(Option<u64>))]
    #[tool_query(description = "When a run booked for a time (BookAt) that waits still is to run, in milliseconds since 1970; null for one booked for a height, and for one that ran.", example = examples::booked_for)]
    BookedFor { entry: u64 },
    #[ask(Reply::Setups(PageRows<Open<ListedSetup>>))]
    #[tool_query(description = "How every agent is set up, in the order of Agents, a page at a time: what Card answers of one but for its current conversation, which is what it does and not how it is set up. It moves when an agent is made, taken back or set up otherwise and never as one works, so a reader that keeps a list of agents current stands this one question for all of them and AgentNow for each. Anyone may.", example = examples::setups)]
    Setups { page: PageRequest },
    #[ask(Reply::AgentNow(Open<AgentNow>))]
    #[tool_query(description = "What an agent does now, in the one answer that moves as it works: when a conversation of it last moved, its newest and each open one that waits on a model with their topics (newest first), and the work its calls started that goes on, counted, with the newest of it. An agent with none answers nulls and none under way. Anyone may.", example = examples::agent_now)]
    AgentNow { agent: AccountNumber },
    #[ask(Reply::Askable(PageResponse<AskableAgent>))]
    #[tool_query(description = "The agents Askable answers for an account whose name starts with starts, or has a word that does, whatever its case, by that word a page at a time. A choice of whom to ask shows the first page of Askable, and where that has a next page finds the others here as a person types. Anyone may.", example = examples::askable_named)]
    AskableNamed {
        account: AccountNumber,
        starts: String,
        page: PageRequest,
    },
    #[ask(Reply::Askable(PageResponse<AskableAgent>))]
    #[tool_query(description = "Of agents, in the order asked, those Askable answers for an account, all on one page. What a reader asks who holds accounts already, such as the agent it picked before or the ones it has a direct room with, however many agents the network has. Anyone may.", example = examples::askable_of)]
    AskableOf {
        account: AccountNumber,
        agents: Vec<AccountNumber>,
    },
    #[ask(Reply::Moments(WhenNoted<PageRows<Open<Moment>>>))]
    #[tool_query(description = "What a person follows a conversation by, newest first and a page at a time: the frames in which somebody said something to it (asked), it posted (posted), a call of it that writes answered duck:// links (made), a call of it was refused (refused, with what each did and why) or its turn ended on words it said nowhere else (ended), each told as Gists tells it, with its time; StepsAt says how many steps it had taken by one. kinds names the kinds wanted, every one where it names none. A post that was refused is told as refused alone, so a page may hold fewer than asked for and still have next. Read this in place of Gists for what a long conversation comes to: it reads those frames and no others. not_yet, never an empty page, for a conversation whose older frames harness has still to note, which it does by itself after an upgrade; Gists reads those meanwhile. Anyone may.", example = examples::moments)]
    Moments {
        thread: u64,
        kinds: Vec<MomentKind>,
        page: PageRequest,
    },
    #[ask(Reply::StepsAt(WhenNoted<Vec<Open<StepsBy>>>))]
    #[tool_query(description = "How far a conversation had come by each of these times in ms, in the order asked: how many steps it had taken and the last frame by then that took one (0 before its first): one call it made is a step, a refused one too, each call of a gather by itself, and what it does for its own affairs (its topic and bookings) is none. The steps between two times are the difference of their two counts, and lie in the frames after the one's and up to the other's, which Gists reads. not_yet, never a count that leaves some out, for a conversation whose older frames harness has still to note, which it does by itself after an upgrade. Anyone may.", example = examples::steps_at)]
    StepsAt { thread: u64, times: Vec<u64> },
    #[ask(Reply::CallEnd(WhenNoted<Option<Frame>>))]
    #[tool_query(description = "The frame that says how one tool call of a conversation ended, by the call's id: what came back, or why it was refused. A call that streams or was answered late ends many frames after the one that made it, and this finds that frame at once. Null for a call that has not ended or is not there, and for a good end harness kept quiet, which Call's state tells; not_yet where the frame may be among older ones harness has still to note, which it does by itself after an upgrade. Anyone may.", example = examples::call_end)]
    CallEnd { thread: u64, call: String },
    #[ask(Reply::LinkGlances(::store::glance::Glances))]
    #[tool_query(description = "What stands now, for whoever reads it, at what a reader's links name, a page at a time: with an empty path, the agents at work, as AtWork says who works, as the few words that fit beside this program's name, whether a person's hand is wanted (due), something goes on (works) or neither (rests), and the accounts the words count; null for every other path and when there is nothing to say. An omitted limit returns one reference.", example = examples::link_glances)]
    LinkGlances(::store::glance::LinkGlances),
    #[ask(Reply::ClaimKey(Vec<u8>))]
    #[tool_query(description = "The key ownership knows an agent's conversations by once its manager claims them (ClaimConversations): ownership's AmendItem lets somebody act on them or stops letting them, and its Effective says whom it lets. It is the same before the claim and after, so one request can hold both. Anyone may.", example = examples::claim_key)]
    ClaimKey { agent: AccountNumber },
    #[ask(Reply::ToolKinds(Vec<Open<ToolOf>>))]
    #[tool_query(description = "What an agent can do: every tool it gets on its next model call, by name and in the order of AgentTools, each with the kind of act a call of it is: looks (it only reads), writes (it changes something, as the agent) or runs (it runs work on a computer), and null for a tool that is none of them, such as gather. A tool file's or a program's tool is of the strongest kind among its steps. AgentTools says where each comes from, and why a tool file left out does not load. Anyone may.", example = examples::tool_kinds)]
    ToolKinds { agent: AccountNumber },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Agent(Option<AgentSetup>),
    Thread(Option<ThreadRow>),
    Threads(PageResponse<ThreadRow>),
    Frames(PageResponse<Frame>),
    Held(Vec<Body>),
    Calls(PageResponse<CallRow>),
    Tools(Vec<ToolInfo>),
    Withheld(Vec<WithheldFrame>) = 9,
    Partial(Option<Partial>),
    Topic(Option<String>),
    Tally(Tally),
    Call(Option<CallRow>),
    Bookings(PageResponse<Booking>),
    Booking(Option<Booking>),
    Route(Option<Route>) = 22,
    Routes(PageResponse<Routed>),
    Answerers(PageResponse<Answerer>),
    Wakes(Vec<Wake>),
    AgentTools(AgentTools),
    Cards(PageResponse<AgentCard>),
    FinalErrors(PageResponse<FinalError>) = 30,
    Conversations(PageResponse<Conversation>) = 32,
    ConversationModels(PageResponse<ConversationModel>) = 36,
    LastTurn(Option<u64>),
    Sessions(PageResponse<Session>),
    ModelChange(Option<ModelChange>),
    Activity(PageResponse<Activity>),
    ActivityTools(PageResponse<ActivityTool>),
    PostedWork(PageResponse<PostedWork>),
    PostFacts(PageResponse<PostFacts>),
    Usage(UsagePage),
    UsageEgress(PageResponse<UsageEgress>),
    Meter(PageResponse<MeterRow>),
    UsageHours(PageResponse<UsageHour>) = 48,
    UsageThreadHours(PageResponse<ThreadHour>),
    UsageStats(UsageStats),
    UsageCalls(UsagePage),
    Context(Option<ContextReport>),
    ProviderModels(PageResponse<ProviderModel>) = 54,
    ChannelTallies(PageResponse<InChannel>),
    ThreadPlaces(PageResponse<ThreadPlace>),
    Gateway(Option<Gateway>),
    Gateways(PageResponse<Gateway>),
    SealedAnswer(Option<SealedAnswer>),
    UsageByAgent(UsageByAgent),
    Extensions(Vec<Extension>),
    Inherited(u64),
    LinkPreviews(::store::labels::Labels) = 65,
    Working(PageResponse<Working>),
    Owners(Option<::ownership_contract::GroupId>),
    AgentCard(Option<Box<AgentCard>>),
    WorkingOf(Vec<Working>),
    BoundPlaces(Option<BoundPlaces>),
    WorkingTurns(Vec<WorkingTurn>),
    Marks(PageResponse<Mark>),
    MarksOf(Vec<Mark>),
    PartialSince(Option<PartialDelta>),
    Askable(PageResponse<AskableAgent>),
    Carried(PageResponse<CarriedOp>),
    Owed(PageResponse<Owed>),
    PostDetails(PageResponse<PostDetails>),
    Settings(Option<Settings>),
    BoundHere(PageResponse<BoundConversation>),
    StandingAt(PageResponse<(String, BoundConversation)>),
    MayStart(bool),
    SessionRows(PageResponse<SessionRow>),
    Agents(PageRows<AccountNumber>),
    Conversing(Conversing),
    ConversationsOpened(u64),
    SessionNumbers(PageRows<u64>),
    UsageNames(UsageNames),
    TurnsNow(Vec<Open<TurnNow>>),
    Drafts(Vec<Open<Draft>>),
    HeldInputs(PageRows<Body>),
    WithheldFrames(PageRows<WithheldFrame>),
    WokenBy(PageRows<Wake>),
    FinalError(Option<FinalError>),
    Gists(PageResponse<Open<Gist>>),
    GistsBetween(PageRows<(u32, Open<Gist>)>),
    AtWork(PageRows<Open<WorkNow>>),
    KeptAtWork(Option<Open<KeptAtWork>>),
    UnderWay(PageResponse<UnderWay>),
    UnderWayOf(UnderWayOf),
    OpenedAt(PageRows<ThreadPlace>),
    LinksOf(PageRows<(u64, String)>),
    Prices(PageRows<ModelPrice>),
    BookedFor(Option<u64>),
    Setups(PageRows<Open<ListedSetup>>),
    AgentNow(Open<AgentNow>),
    Moments(WhenNoted<PageRows<Open<Moment>>>),
    StepsAt(WhenNoted<Vec<Open<StepsBy>>>),
    CallEnd(WhenNoted<Option<Frame>>),
    LinkGlances(::store::glance::Glances),
    ClaimKey(Vec<u8>),
    ToolKinds(Vec<Open<ToolOf>>),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CarriedOp {
    pub height: u64,
    pub call: u64,
    pub program: String,
    pub op: String,
    pub answer: Option<workspace::CarriedAnswer>,
}

pub fn moved_at(last_time: u64) -> Option<u64> {
    (last_time > 0).then_some(last_time)
}

pub fn streamed_batch_as(thread: u64) -> Vec<u8> {
    let mut deliver = abi::encode(&Op::StreamedBatch {
        thread,
        events: Vec::new(),
    });
    deliver.truncate(deliver.len() - 4);
    deliver
}

pub fn streamed_as(thread: u64) -> Vec<u8> {
    let mut deliver = vec![4];
    deliver.extend(thread.to_le_bytes());
    deliver
}

pub fn deliveries(thread: u64) -> [model_contract::Delivery; 2] {
    use model_contract::Delivery;
    [
        Delivery::Events {
            deliver: streamed_as(thread),
        },
        Delivery::Batches {
            deliver: streamed_batch_as(thread),
        },
    ]
}

pub fn metadata_as(thread: u64) -> model_contract::Delivery {
    let name = abi::encode(&("metadata", thread));
    model_contract::Delivery::Named { name }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Close",
            "Attributed",
            "-",
            "-",
            "Streamed",
            "NewThread",
            "ForkThread",
            "OpenThread",
            "Book",
            "Unbook",
            "RunBooked",
            "Resume",
            "Report",
            "-",
            "Watch",
            "Heard",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "ClaimConversations",
            "AdoptOwners",
            "-",
            "-",
            "-",
            "-",
            "-",
            "AdoptTallies",
            "-",
            "HoldSealed",
            "-",
            "-",
            "-",
            "-",
            "Sweep",
            "Renew",
            "RetirePromises",
            "Retry",
            "ChangeModel",
            "StoreTranscripts",
            "StreamedBatch",
            "IndexUsage",
            "RunCall",
            "-",
            "Bind",
            "FillUsageHours",
            "OpenExternal",
            "Record",
            "FillUsageStats",
            "-",
            "-",
            "ListModels",
            "IndexChannels",
            "SetContext",
            "SetGateway",
            "Ask",
            "RetireLight",
            "SetExtensions",
            "-",
            "Revise",
            "Adopt",
            "AdoptContext",
            "Restore",
            "-",
            "OpenWork",
            "CloseBound",
            "RetireRoutes",
            "RecodeComputeWatches",
            "MovePictures",
            "-",
            "Covers",
            "Release",
            "RetirePromptRevisions",
            "BindFor",
            "SetOwners",
            "MoveQueued",
            "-",
            "Hand",
            "RetireUnanswered",
            "DrainOwed",
            "Carried",
            "Posted",
            "Answered",
            "TakeOverTurns",
            "Register",
            "Give",
            "WithdrawResumeNotices",
            "RespellPlaceKeys",
            "Rested",
            "CloseQuiet",
            "FillOpenPlaces",
            "-",
            "-",
            "LetGo",
            "Announced",
            "Tell",
            "TakeBack",
            "Unran",
            "EndReadCustody",
            "CarryOn",
            "PickUp",
            "LetGoClosed",
            "Brought",
            "ChangeExtensions",
            "HearKept",
            "SetPrice",
            "BookAt",
            "NoteToSelf",
        ]
    );
}

#[test]
fn query_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Agent",
            "Thread",
            "Threads",
            "Frames",
            "Held",
            "Calls",
            "Tools",
            "ThreadAt",
            "-",
            "-",
            "Withheld",
            "Partial",
            "Topic",
            "Bound",
            "Tally",
            "FramesFrom",
            "Call",
            "Bookings",
            "Booking",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "Card",
            "-",
            "Route",
            "Routes",
            "Answerers",
            "Wakes",
            "AgentTools",
            "Cards",
            "-",
            "-",
            "FinalErrors",
            "-",
            "Conversations",
            "-",
            "-",
            "-",
            "-",
            "ThreadCard",
            "ConversationModels",
            "LastTurn",
            "Sessions",
            "ModelChange",
            "Activity",
            "ActivityTools",
            "CurrentWork",
            "PostedWork",
            "PostFacts",
            "Tool",
            "Usage",
            "UsageEgress",
            "Meter",
            "-",
            "UsageHours",
            "UsageThreadHours",
            "UsageStats",
            "UsageCalls",
            "Context",
            "Replied",
            "-",
            "ProviderModels",
            "ChannelTallies",
            "ThreadPlaces",
            "Look",
            "Gateway",
            "Gateways",
            "SealedAnswer",
            "UsageByAgent",
            "AllFinalErrors",
            "Extensions",
            "Inherited",
            "-",
            "-",
            "LinkPreviews",
            "Working",
            "WorkingInParts",
            "Owners",
            "AgentCard",
            "WorkingOf",
            "BoundPlaces",
            "WorkingTurns",
            "Marks",
            "MarksOf",
            "MarksInParts",
            "PartialSince",
            "Askable",
            "Carried",
            "Owed",
            "PostDetails",
            "Settings",
            "BoundHere",
            "StandingOf",
            "StandingAt",
            "MayStart",
            "SessionRows",
            "UsageSums",
            "Agents",
            "Conversing",
            "ConversationsOpened",
            "SessionNumbers",
            "UsageNames",
            "TurnsNow",
            "Drafts",
            "HeldInputs",
            "WithheldFrames",
            "WokenBy",
            "FinalError",
            "Gists",
            "CommandReads",
            "GistsBetween",
            "AtWork",
            "KeptAtWork",
            "UnderWay",
            "UnderWayOf",
            "OpenedAt",
            "LinksOf",
            "Prices",
            "BookedFor",
            "Setups",
            "AgentNow",
            "AskableNamed",
            "AskableOf",
            "Moments",
            "StepsAt",
            "CallEnd",
            "LinkGlances",
            "ClaimKey",
            "ToolKinds",
        ]
    );
}

#[test]
fn session_status_variants_only_append() {
    assert_eq!(
        describe::variants::<SessionStatus>(),
        ["Live", "Running", "Stuck", "Idle", "Closed", "All"]
    );
}

#[test]
fn wait_for_variants_only_append() {
    assert_eq!(
        describe::variants::<WaitFor>(),
        [
            "Height", "Pod", "Message", "Change", "Ref", "File", "Settled", "Status", "Work"
        ]
    );
}

#[test]
fn the_stream_prefix_decodes_as_streamed() {
    let event = Event {
        id: 3,
        seq: 2,
        data: b"data: {}".to_vec(),
    };
    assert_eq!(
        abi::decode::<Op>(&[streamed_as(9), abi::encode(&event)].concat()).unwrap(),
        Op::Streamed { thread: 9, event }
    );
}

#[test]
fn call_replies_keep_legacy_row_bytes() {
    type LegacyCallRow = (u64, String, String, String, u64, CallState);
    let row = CallRow {
        thread: 1,
        id: "call".into(),
        tool: "tool".into(),
        input: "{}".into(),
        made: 1,
        state: CallState::Showing,
    };
    let legacy = (
        1_u64,
        "call".to_owned(),
        "tool".to_owned(),
        "{}".to_owned(),
        1_u64,
        CallState::Showing,
    );
    assert_eq!(abi::encode(&row), abi::encode(&legacy));
    let reply = Reply::Call(Some(row.clone()));
    let decoded: (u8, Option<LegacyCallRow>) = abi::decode(&abi::encode(&reply)).unwrap();
    assert_eq!(decoded, (13, Some(legacy.clone())));
    let reply = Reply::Calls(PageResponse {
        height: 2,
        items: vec![row.clone(), row],
        next: None,
    });
    let decoded: (u8, PageResponse<LegacyCallRow>) = abi::decode(&abi::encode(&reply)).unwrap();
    assert_eq!(decoded.0, 5);
    assert_eq!(decoded.1.items, vec![legacy.clone(), legacy]);
    assert_eq!(decoded.1.height, 2);
    assert_eq!(decoded.1.next, None);
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
