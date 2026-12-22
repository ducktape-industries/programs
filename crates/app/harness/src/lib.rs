//! The `harness` program: agents that consensus runs. An agent is a program account whose script
//! calls harness and names its configuration in files (`config.rs`); what it hears reaches harness
//! through `attribution`, its model through the egress role (`wire/`, the account by `routes.rs`).
mod adopt;
mod agents;
mod answering;
mod askable;
mod bookings;
mod calls;
mod cards;
mod carried;
mod channels;
pub use channels::{BoundConversation, InChannel, ThreadPlace};
mod codec;
pub mod config;
mod context_shares;
pub use context_shares::{ContextKind, ContextReport, ContextShare, FrameShare, ToolShare};
mod conversation_link;
mod conversations;
pub use conversation_link::{conversation_of, conversation_path};
mod covers;
mod deploy;
mod envelope;
mod examples;
mod extensions;
mod external;
mod failures;
mod gate;
mod gateways;
mod gather;
mod given;
pub use envelope::{Closed, Envelope, HeardInput, HeardWhy, Named, Spot, Via};
mod heard_text;
mod hearing;
mod idle_compaction;
mod kept;
mod kept_system;
mod labels;
mod listening;
mod meter;
pub use meter::MeterRow;
mod model_change;
mod notice;
pub use notice::{CallSaid, HarnessNotice, MissingEntry, PromptHunk, RoomRules, UnansweredCall};
mod models;
mod moved_pictures;
mod network_context;
pub use network_context::ContextPiece;
mod network_list;
mod optional_compaction;
mod pairing;
mod payloads;
mod pictures;
mod place_names;
mod post_facts;
mod program;
mod promises;
mod prompts;
mod providers;
mod public_activity;
mod recode;
mod retired;
pub use post_facts::{FactsWritten, PostDetails, PostFacts, PostTurn, post_facts_written};
mod queries;
mod quiet;
mod readers;
mod reading;
mod refusals;
mod relined;
mod replies;
mod respelled;
mod resume;
mod resumed_lines;
mod room_rules;
mod rooms;
mod routes;
mod rows;
pub use rows::Rows;
mod schema;
mod sessions;
mod state;
mod streams;
mod summaries;
mod sweep;
mod tallies;
#[cfg(test)]
mod tests;
mod tools;
mod turns;
mod usage;
pub use usage::{
    AgentUsageStat, Summed, ThreadHour, Timing, UsageByAgent, UsageCause, UsageEgress, UsageFacet,
    UsageFacets, UsageHour, UsageKind, UsagePage, UsageRecord, UsageStat, UsageStatRow, UsageStats,
    UsageSum, UsageTool,
};
mod owed;
mod posted;
mod turn;
mod waits;
mod wakes;
mod watches;
mod wire;
mod woken;

pub use ::program::{BlobId, Principal};
pub use config::{Config, Malformed, Pin, ServerTool, Settings, Thinking};
pub use identity_contract::{AccountNumber, Standing};
pub use model::Event;
pub use notifications_contract::Change;
pub use program::Harness;
pub use reading::unescaped as result_text;
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use gate::{agent_key, conversation_key, kept_key, thread_key};
pub use public_activity::{
    Activity, ActivityState, ActivityTool, Mark, MarksWritten, PartsWritten, PostedWork, TurnSoFar,
    Working, WorkingTurn, marks_in_parts_written, marks_written,
};
pub use replies::{PartialDelta, Piece, PieceAt, grown_partial};
pub use state::{Written, written};

// The owned tables: the keys ownership records an agent's conversations under.
pub mod tables {
    pub use crate::state::CONVERSATIONS;
}

pub const PROGRAM: &str = "ducktape-industries/harness";
pub const PART: &str = "part";

#[allow(deprecated)]
mod op {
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
        "What runs agents on the network itself, with no server outside it. Use it to see what agents are doing, open or hand work to an agent's conversation, book an op for a later block, wait on an event, or revise an agent's prompt. Agents that consensus runs: each agent's conversations (threads) with its model, each turn asked of model by its agent's provider, the runs agents book, and the waits that wake them. An agent is a program account whose script calls harness and names its configuration file in files."
    )]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        #[tool_op(description = "Close a conversation, canonical or bound to a place (OpenThread); it stays readable. The agent itself always may; otherwise its manager, for a program agent a member of the owners group SetOwners names, or, where a program fills the access role, whom the conversation's write list there names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Closing one already closed is refused as wrong_state, whoever asks.", example = examples::close)]
        Close { thread: u64 },
        #[tool_op(
            description = "From attribution only: a change about an agent, such as a mention, a direct message or a reply in its thread, which reaches its conversation when the agent's list allows the author."
        )]
        Attributed(Box<Change>),
        #[tool_op(
            description = "From the program bound to the egress role only: one event of a model's streamed reply for a conversation waiting on it."
        )]
        Streamed { thread: u64, event: Event } = 4,
        #[tool_op(description = "Start a fresh conversation for an agent, which becomes its current one. The agent itself always may; otherwise its manager, for a program agent a member of the owners group SetOwners names, or, where a program fills the access role, whom the agent's conversation list there names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Refused while it has a current one if its configuration says single_conversation: Renew starts that one afresh. Returns the conversation's id.", returns = u64, example = examples::new_thread)]
        NewThread { agent: AccountNumber },
        #[tool_op(description = "Start a conversation that begins from the agent's current one (its frames, summary included), which becomes current. Who may is as for NewThread, but that once its manager claims the agent's conversations (ClaimConversations) that row's policy decides the agent's own fork too. Refused for an agent whose configuration says single_conversation. Returns the conversation's id.", returns = u64, example = examples::fork_thread)]
        ForkThread { agent: AccountNumber },
        #[tool_op(description = "Open a conversation for an agent bound to a place (a chat channel or a thread): what's heard there goes to it. Any account; refused while the agent has one open there. An agent whose configuration says single_conversation already hears every place in its one conversation, so it binds nothing and answers that one, opening it if the agent has none. Returns the conversation's id.", returns = u64, example = examples::open_thread)]
        OpenThread { agent: AccountNumber, place: Place },
        #[tool_op(description = "As an agent harness runs: run an op of target as yourself at a later height, waking thread with what it did. Returns the booking's entry.", example = examples::book)]
        Book {
            height: u64,
            target: String,
            payload: Vec<u8>,
            thread: Option<u64>,
        },
        #[tool_op(description = "Cancel a booked run before it runs. The agent that booked it.", example = examples::unbook)]
        Unbook { entry: u64 },
        #[tool_op(
            description = "Harness's own scheduled entry only: runs a booked op at its block."
        )]
        RunBooked,
        #[tool_op(description = "Kick a conversation that stopped: sent by someone, it also asks again the input a failed step gave up on, without replenishing an exhausted retry allowance. Use Retry explicitly for exhaustion. Anyone may.", example = examples::resume)]
        Resume { thread: u64 },
        #[tool_op(
            description = "Harness's own: posts the lines it kept for a manager about its agents' conversations."
        )]
        Report { manager: AccountNumber },
        #[tool_op(
            description = "Harness's own scheduled run: opens the egress stream a streamed tool call waits on."
        )]
        Watch { watch: u64 } = 14,
        #[tool_op(
            description = "From the program bound to the egress role only: one event of a watched tool call's stream."
        )]
        Heard { watch: u64, event: Event },
        #[tool_op(description = "As an agent harness runs: wake thread once when the event happens (a height, a chat message, a forge change or ref, a check on a forge commit ending, a files path); each but a chat message is a wake harness arms as the agent. Returns the wait's id.", returns = u64)]
        Wait { thread: u64, event: WaitFor } = 18,
        #[tool_op(description = "Cancel an open wait. The agent that made it.", example = examples::unwait)]
        Unwait { wait: u64 },
        #[tool_op(description = "Claim who besides an agent itself may act on its conversations: the ownership role records the row as yours, and from then on its policy decides who else starts one (NewThread, OpenExternal, and ForkThread, the agent's own too), closes, renews or binds one (Close, CloseBound, CloseQuiet, Renew, Bind, BindFor), and speaks as the agent in one kept outside harness (Record, Ask). Whoever that policy lists may do all of these. An agent given another manager leaves the row yours until you Transfer it. The agent's manager only.", example = examples::claim)]
        ClaimConversations { agent: AccountNumber } = 24,
        // one-time (J-011 ⑥): records owners for harness's owned rows from before the guard
        #[tool_op(description = "One-time backfill of owners for harness's rows from before ownership was recorded, a page at a time; returns the key to resume after, or null when done.", returns = Option<Vec<u8>>, example = examples::adopt)]
        AdoptOwners {
            kind: String,
            after: Option<Vec<u8>>,
            limit: u64,
        },
        #[tool_op(description = "One-time backfill of tallies: walks at most limit conversations after the cursor and tallies the first one that has none, added up from its frames, so a run reads one transcript at most, as Tally and ForkThread do. While a conversation may be left, it books itself again for the next block after that one, so one call tallies every conversation, one a block. Anyone may; a conversation already tallied is left as it is, so chains started together never tally one twice. Returns the key it resumes after, or null when done.", returns = Option<Vec<u8>>, example = examples::adopt_tallies)]
        AdoptTallies { after: Option<Vec<u8>>, limit: u64 } = 31,
        #[tool_op(description = "One-time: put every part an open conversation sealed before harness held sealed parts on lines on its thread's line, and let a closed idle conversation go of its sealed parts, one thread a block from harness's own scheduled run until none is left. Anyone may start it; a start while it runs is refused.", example = examples::hold_sealed)]
        HoldSealed = 33,
        #[tool_op(description = "Book every model retry no booking holds (the scheduler refused it in a frame at the kernel's nesting cap), each at its block or the next, then book the next Sweep DEFAULT_WAIT (64) blocks on unless one is booked already. Anyone may.", example = examples::sweep)]
        Sweep = 38,
        #[tool_op(description = "Close a conversation bound to a place, or the current conversation of an agent whose configuration says single_conversation, and open its heir there in one op (a current conversation's heir becomes current): the heir takes over its waits and unanswered messages and starts with a post naming the one it renews, so the place is never left without one. Who may is as for Close; a conversation that is neither, or closed already, is refused and stays as it is. Returns the heir's id.", returns = u64, example = examples::renew)]
        Renew { thread: u64 },
        #[tool_op(description = "Retire legacy promise records and only their indexed scheduled callbacks, at most limit ids after the cursor. No work is marked fulfilled or dropped. Anyone may. Returns the last retired id when more remain, otherwise null.", returns = Option<u64>, example = examples::retire_promises)]
        RetirePromises { after: Option<u64>, limit: u64 },
        #[tool_op(description = "Explicitly pick up a conversation whose model ask failed (retrying, exhausted or given up) with a fresh initial attempt and three automatic retries, preserving its context: the input a step gave up on is asked again, and a failed idle compaction compacts again. A conversation still waiting on its model call has that call withdrawn, and its turn asks again. Anyone may, as with Resume; closed conversations, inactive agents and conversations neither failed nor waiting on the model cannot be retried. Background Resume does not replenish exhaustion.", example = examples::retry)]
        Retry { thread: u64 },
        #[tool_op(
            description = "Request an in-place model change. Anyone may. The expected kept settings prevent stale replacement, and a destination provider harness has no route for is refused; the destination is applied only after its answered turn, and a change that fails leaves the conversation asking on its kept settings. Existing tools, history and waits remain in this conversation."
        )]
        ChangeModel {
            thread: u64,
            expected: ModelKept,
            destination: ModelKept,
            compact: bool,
        },
        #[tool_op(description = "Move inline transcript payloads to held blobs, at most limit rows after the raw-key cursor. Complete transcript contents and readers are preserved, including closed conversations. Anyone may. Returns the last converted key, or null when this pass is complete.", returns = Option<Vec<u8>>)]
        StoreTranscripts { after: Option<Vec<u8>>, limit: u64 },
        #[tool_op(
            description = "From the program bound to the egress role only: ordered ready events from one delivered frame of a model reply, preserving tool-action boundaries."
        )]
        StreamedBatch { thread: u64, events: Vec<Event> },
        #[tool_op(
            description = "Index historical timestamped usage evidence in resumable pages, continuing in later blocks until complete. Anyone may. Existing execution records are not counted twice."
        )]
        IndexUsage { limit: u64 },
        #[tool_op(
            description = "Harness's own scheduled run only: runs a tool call in the block after the one that accepted it, while the call is still the one booked (its made height unchanged)."
        )]
        RunCall {
            thread: u64,
            call: String,
            made: u64,
        },
        #[tool_op(description = "Remove each named wait whose stored row this code can no longer read (written with a wait event since dropped), with its agent's, thread's and wake's index entries; a row that still reads stays as it is. Anyone may. Returns the ids removed.", returns = Vec<u64>, example = examples::retire_waits)]
        RetireWaits { ids: Vec<u64> },
        #[tool_op(description = "Bind an open conversation bound to a place to one more place (a chat channel or a thread) beside those it has: what's heard there goes to it and it answers there, its manual names every place, Close lets every place go and Renew moves every place to the heir. Who may is as for Close. Refused while the agent has another conversation open there. A conversation that hears the place already, an agent's canonical conversation bound to no place or the one conversation of an agent whose configuration says single_conversation, is left as it is. It takes over the waits of the closed conversation last bound there.", example = examples::bind)]
        Bind { thread: u64, place: Place },
        #[tool_op(
            description = "Add the usage records saved before the hourly sums began to those sums (`UsageHours`, `UsageThreadHours`), at most limit records a block, continuing in later blocks until done. Anyone may. A record is counted once."
        )]
        FillUsageHours { limit: u64 },
        #[tool_op(description = "Open a conversation an agent keeps itself, outside harness: it records its own frames there and what it is forming now (Record), harness shows it beside the conversations it runs, asks no model for it, and routes nothing it hears to it. place names where it happens as a thread's place does (chat/<channel>), or is empty; topic is its line, or empty. The agent itself, which may be any account; else as for NewThread. Returns the conversation's id.", returns = u64, example = examples::open_external)]
        OpenExternal {
            agent: AccountNumber,
            place: String,
            topic: String,
        },
        #[tool_op(description = "Append frames, in order, to a conversation its agent keeps outside harness (OpenExternal), when it holds from frames: posts, turns, refusals, results and notices. Then show what it is forming now, a partial turn as harness shows its own streaming, running; or with forming null, nothing, idle. The agent itself, its manager, or, where a program fills the access role, whom a write list there at its kept key (threads/<n>/kept) or above names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Refused whole for a conversation harness runs, one closed, one holding other than from frames (the refusal says how many), or a frame of another kind.", example = examples::record)]
        Record {
            thread: u64,
            from: u64,
            bodies: Vec<Body>,
            forming: Option<Partial>,
        },
        #[tool_op(
            description = "Add the usage records saved before the usage stats began to those stats (`UsageStats`), at most limit records a block, continuing in later blocks until done. Anyone may. A record is counted once, and a record changed after it was counted moves its counts."
        )]
        FillUsageStats { limit: u64 },
        #[tool_op(description = "Ask a provider for the models its accounts reach: model asks a ready account of the provider the harness wire's GET /models, whose list replaces the one ProviderModels read before. Anyone may. Returns how many it lists.", returns = u64, example = examples::list_models)]
        ListModels { provider: String } = 55,
        #[tool_op(
            description = "Add the conversations bound to a chat channel before ChannelTallies began to it, at most limit conversations a block, and split each branch made before then into what it copied and what it spent, at most limit of its frames a block, continuing in later blocks until done. Anyone may."
        )]
        IndexChannels { limit: u64 },
        #[tool_op(description = "Name the files folder the network's context is read from: its context.toml lists sections, each [[section]] with a name and a file (its text) or a folder (one entry per agent, named <account>.md; an agent suspended or retired is left out until it is resumed). Every agent harness runs is told it whole when a conversation starts or after a summary, and what changed before its next turn once it changes, waking no one; a folder that goes missing leaves the last context read. The validators' vote, or an account holding the name harness runs under in programs (programs Owner).", example = examples::set_context)]
        SetContext { root: String },
        #[tool_op(description = "Name a sealed model gateway: an egress service that opens a turn sealed to key (core node-seal), asks model (the model each turn names) on the accounts it holds and seals the answer to the one-time key the turn names, so a conversation kept outside harness asks a model (Ask) with words no node reads. The validators' vote, or an account holding the name harness runs under in programs (programs Owner): a person's device trusts the key a gateway names.", example = examples::set_gateway)]
        SetGateway {
            name: String,
            service: String,
            key: [u8; 32],
            model: String,
        },
        #[tool_op(description = "Ask a model, through a sealed gateway (SetGateway), for the next turn of a conversation its agent keeps outside harness (OpenExternal): sealed is the turn sealed to the gateway's key, starting with the one-time key it was sealed with. harness puts it as a blob and sends it to the gateway's service whole, keeps the sealed answer, or why the gateway gave none (status 502), as the conversation's SealedAnswer in place of the one before, naming that one-time key, and tallies the usage the gateway reports. Who may is as for Record. Returns the answer's number in the conversation, from 0.", returns = u64, example = examples::ask)]
        Ask {
            thread: u64,
            gateway: String,
            sealed: Vec<u8>,
        },
        #[deprecated(
            note = "a stored light input reads as it was written, so there is nothing to rewrite"
        )]
        #[tool_op(
            description = "Refused: harness no longer rewrites light inputs, which read as they were written."
        )]
        RetireLight {
            held: bool,
            after: Option<Vec<u8>>,
            limit: u64,
        },
        #[tool_op(
            description = "Name the programs harness tells as a conversation's frames settle: as it compacts, as it closes, and as a closed one still records a frame. Each extension is sent Settled { thread } after its deliver prefix (the tag of its own op that takes it), through the scheduler the block after, so nothing it does runs in a harness frame; what settled is the conversation's own row to read (base, or every frame once closed). The list replaces the one before; an empty list tells no one. The validators' vote, or an account holding the name harness runs under in programs (programs Owner)."
        )]
        SetExtensions { extensions: Vec<Extension> } = 61,
        #[tool_op(
            description = "Rewrite a prompt file whole as the agent that sends it, one way among any writer's: harness reads the source chat message itself (as the agent reads it), the network context's revise.md rule whole and the file, and a model asked afresh, without the conversation that asked, writes the file's whole new text under that rule; the front matter stays byte for byte, and harness commits it as the sending agent on the snapshot it read, so the file's write list judges it as any write of the agent's own, the commit naming the source, the reason and the model's note. An agent harness runs sends it; a person writes a file with files. model_of names the agent whose model repasses it, the sender if omitted. Refused naming the step (resolve, source, rule, repass, write), or stale if the file changed meanwhile. A file not there yet is written new from an empty text. Each conversation that reads the file is told what changed before its next turn, as for any write. Returns the new snapshot, the snapshot it read as replaced, the body's length before and after, and the note.",
            returns = Revised
        )]
        Revise {
            path: String,
            source: PromptSource,
            reason: String,
            model_of: Option<u64>,
        } = 63,
        #[tool_op(
            description = "Refused: a prompt is a plain file, read where the agent's script names it, so nothing moves it beneath a folder harness owns.",
            returns = String
        )]
        Adopt { agent: u64, with: Vec<String> },
        #[tool_op(
            description = "Refused: the network's context is read from the folder SetContext names, wherever it is.",
            returns = String
        )]
        AdoptContext { rule: String },
        #[tool_op(
            description = "Refused: harness keeps no replaced copies; a prompt's earlier text is files' to keep.",
            returns = Revised
        )]
        Restore { path: String, snapshot: BlobId },
        #[tool_op(
            description = "Add each wait not over from before harness kept them by agent to the set WaitsNotOver reads, walking at most limit of the agents' waits a block, continuing in later blocks until done. Anyone may. A wait is added once, and an ended one never."
        )]
        FillWaitsNotOver { limit: u64 },
        #[tool_op(description = "As an agent harness runs, from a conversation of yours (thread): open a work conversation of yours bound to a place (a chat channel or thread, or a resource's conversation or a thread in it), whose first input is handoff, the brief thread writes for it. What is heard there goes to it, and so do the answers thread owes there, which it answers from then on. When it closes, thread (or the conversation that took its place) is told, with the topic it set. Refused while you have a conversation open there, and for an agent whose configuration says single_conversation. Returns the work conversation's id.", returns = u64, example = examples::open_work)]
        OpenWork {
            thread: u64,
            place: Place,
            handoff: String,
        },
        #[tool_op(description = "Close every open conversation bound to a resource's conversation or to a thread in it. Sent by the program the resource names, as it finishes the resource (task, as a task is done), it closes them whatever the bound agents' lists say; from anyone else, each under Close's own check. A refusal of any refuses them all; none bound changes nothing.", example = examples::close_bound)]
        CloseBound { resource: ::conversations::Resource },
        #[tool_op(description = "Let go of the provider routes, pool switches, preferred services and passed-over services kept before the one network pool: removes at most limit of their rows. Anyone may; run it again until it is refused as not_found, with none left.", example = examples::retire_routes)]
        RetireRoutes { limit: u64 },
        #[tool_op(description = "Move at most limit watches after a watch id, kept while a compute run's want also named owners, into the watches harness reads. Anyone may. Returns the last watch read, or null when none is left.", returns = Option<u64>, example = examples::recode_compute_watches)]
        RecodeComputeWatches { after: Option<u64>, limit: u64 },
        #[tool_op(description = "Move at most limit rows of the pictures kept before a picture named its source (a files path at a snapshot, or a held blob) to the rows that name it. Anyone may; run it again until it is refused as not_found, with none left.", example = examples::move_pictures)]
        MovePictures { limit: u64 },
        #[tool_op(description = "Say whether a resource covers a place (a chat channel or thread, or a resource's conversation, a part of one or a thread in it): a conversation bound to the resource whole then hears what reaches its agent there and posts, reacts and waits there as at its own place. Routing takes a message's places from the most specific (its thread, its place, the whole resource of a part) and, at each, a conversation bound to the place itself before one whose resource covers it. Sent by the program the resource names, as itself (task, for each place a task's links name); covered false lets the place go. It writes the state it is sent, so sending it again changes nothing.", example = examples::covers)]
        Covers {
            resource: ::conversations::Resource,
            place: Place,
            covered: bool,
        } = 74,
        #[tool_op(
            description = "Refused: every guard harness kept while files' params named it owner of a root is handed on; its owner relinks or transfers it with ownership.",
            returns = Option<Vec<u8>>
        )]
        Release {
            path: String,
            to: ::ownership::Party,
            after: Option<Vec<u8>>,
            limit: u64,
        } = 75,
        #[tool_op(
            description = "Refused: no counter that once sent a revised prompt whole is left."
        )]
        RetirePromptRevisions { limit: u64 } = 76,
        #[tool_op(description = "From the program a place belongs to only, as itself (task, for a task's conversation): bind an open conversation to that place for account, the account that sent that program the op that binds it. account is judged as Bind judges its sender: the conversation's agent always may; otherwise its manager, for a program agent a member of the owners group, or, where a program fills the access role, whom its Judge admits to the write Bind needs (threads/<n>); and once the agent's manager claims its conversations, only whom that row's policy admits. Otherwise as Bind.", example = examples::bind_for)]
        BindFor {
            account: AccountNumber,
            thread: u64,
            place: Place,
        } = 77,
        #[tool_op(
            description = "Name the network's owners group: an ownership group whose members, as ownership's InGroup answers at each op, close, renew, bind and start a program agent's conversations (Close, Renew, Bind, BindFor's account, NewThread, ForkThread, OpenExternal) as its manager does, whatever a list at its keys says; a kept conversation's Record and Ask stay its owner's. Until one is named, no group does. The validators' vote, or an account holding the name harness runs under in programs (programs Owner). Refused as not_found for a group ownership does not hold."
        )]
        SetOwners { group: ::ownership::GroupId } = 78,
        #[tool_op(
            description = "Refused: the notice queue it moved is retired, and RetireUnanswered lets its rows go."
        )]
        MoveQueued { limit: u64 } = 79,
        #[tool_op(description = "As an agent harness runs, from an open conversation of yours (from): hand text to another conversation of yours (to), or to the one that took its place once it closed. It hears the text as a harness notice naming from and the place from was opened bound to, and wakes with it as with anything it hears; while it is asking, the text waits until its turn settles. Sent with answers you owe named in the call's owed, it moves them to that conversation, which answers them from then on. Refused for a conversation of another agent, for from itself, for empty text, for a closed one no conversation took the place of, and for one kept outside harness.", example = examples::hand)]
        Hand { from: u64, to: u64, text: String } = 81,
        #[tool_op(description = "Let go of at most limit rows of the notice queue harness kept before conversations owned the answers each account owes (each mention, direct message or thread reply a conversation held until its agent posted in its place). Anyone may; run it again until it is refused as not_found, with none left.", example = examples::retire_unanswered)]
        RetireUnanswered { limit: u64 } = 82,
        #[tool_op(description = "Refused: harness keeps the answers each agent owes itself, and TakeOverTurns carried the ones conversations kept.", returns = Option<Vec<u8>>, example = examples::drain_owed)]
        DrainOwed {
            agent: AccountNumber,
            after: Option<Vec<u8>>,
            limit: u64,
        } = 83,
        #[tool_op(
            description = "From workspace only: an op the command of a workspace call harness routed sends as the call's agent, under the carry harness gave the call. Sent as network_call sends one, it is refused for harness and identity, which keep who an agent is, and kept under the conversation's tool call that routed the call (Carried). Answers what it answered, or why it was refused."
        )]
        Carried {
            thread: u64,
            call: String,
            carried: workspace::Carried,
        } = 84,
        #[tool_op(
            description = "From conversations only: a post was said. Harness decides whose move it passes (a tag hands it to the first agent tagged; a person's top-level @agents to each agent of the place that its program counts as taking part (conversations Members); an agent's untagged word back to the agent whose tag gave it that turn there, and no further; a person's untagged word to the one agent answering its place), delivers it to them holding what each owes, closes what its author answered by saying it there, and ends each message wait it matches."
        )]
        Posted(::conversations::Posted) = 85,
        #[tool_op(description = "As an agent harness runs: mark the messages you owe an answer at a place answered without posting there: each one said at at (a resource's conversation, or a thread in it) whose seq is at most seq, as a post there would, and pass the turn to no one.", example = examples::answered)]
        Answered {
            at: ::conversations::Address,
            seq: u64,
        } = 86,
        #[tool_op(
            description = "Refused: harness took the turn over from conversations once, and keeps it alone."
        )]
        TakeOverTurns { limit: u64 } = 87,
        #[tool_op(
            description = "Make harness's registrations again, as init did, since a Set runs no init: attribution hands harness each change that concerns an agent it runs, and conversations tells it every post. Each registration replaces the one before. Open to anyone: it reads nothing from its sender."
        )]
        Register = 88,
        #[tool_op(description = "From the program a resource names only, as itself (task, as it tells a task's owner of a step): give agent a conversation of its own at that resource. harness opens one for agent bound to the resource's conversation, as OpenThread would, and starts its turn there with the handoff itself (heard from by, as a notice at the resource), since a program's untagged notice there passes no turn. Nothing changes when agent is no active agent harness runs, keeps a single conversation, already has a conversation that hears the place (bound there, or bound to a resource that covers it), or does not answer by (identity's Hears), the account whose act gave it; an agent always answers its own act, as when it opens a task for itself. Sent by anyone else it is refused.", example = examples::give)]
        Give {
            resource: ::conversations::Resource,
            agent: AccountNumber,
            by: AccountNumber,
        } = 89,
        #[tool_op(
            description = "Delete the lines harness once wrote in the place a conversation is bound to each time it picked a cut turn up again (message ids harness-resume-<conversation>-<block>, found through conversations' TextSearch for the words they said, turn resumed after block), at most limit search hits a block, continuing in later blocks until the search ends. Anyone may: it deletes only harness's own such lines, in the places harness may read."
        )]
        WithdrawResumeNotices { limit: u64 } = 90,
        #[tool_op(
            description = "Move each row harness keyed by a place under a spelling of its program that harness no longer reads (chat's kept name, from before harness named chat by its contract's id) to the key it reads now: each part's last answerer, the places agents answer and the answers agents owe, at most limit rows a block, continuing in later blocks until none is left. Anyone may; once done it changes nothing.",
            example = examples::respell_place_keys
        )]
        RespellPlaceKeys { limit: u64 } = 91,
        #[tool_op(
            description = "From harness itself only, as a turn ends in a conversation carrying given work: once the posts and calls that turn made are heard, tells that conversation it rests when nothing is left to wake it, once until it hears something new."
        )]
        Rested { thread: u64 } = 92,
        #[tool_op(description = "Close agent's quiet conversations: each open one opened bound to a place (a task's, a change's, a page's or a room's conversation; never its canonical one, nor one kept outside harness) whose turn is idle, with no tool call out and no input unseen, and that has not moved since block before (its newest frame, or its opening when it has none, is below before). Each one the sender may close as Close judges it (the agent, its manager, a member of the owners group or, where a program fills the access role, whom the conversation's write list there names, and once claimed only whom the claimed row's policy admits) closes as Close would; the rest stay open. It reads at most limit of the agent's open conversations a block, newest first, closes at most one of them a block (a close lets go of that conversation's whole sealed request), and books itself for the next block until it has read them all. Refused with a zero limit, and while a close of the same agent's quiet conversations has a booked run still to come; once its booked run has passed without going on, anyone may start afresh.", example = examples::close_quiet)]
        CloseQuiet {
            agent: AccountNumber,
            before: u64,
            limit: u64,
        } = 93,
        #[tool_op(
            description = "Add the open conversations bound to each place before BoundHere began to keep them apart, at most limit conversations a block, continuing in later blocks until every conversation is read. Anyone may."
        )]
        FillOpenPlaces { limit: u64 },
        #[tool_op(description = "Wait as Wait does, naming what was last read of the thing waited for, so nothing that happened between that read and this op is missed: if it moved since, the wait ends at once, saying what moved. seen is a Ref's commit, a Change's source commit and the number of the newest review read on it (0 for none), or the files snapshot a File's path was read at, each judged as wake's WakeSince does, or, for a Message, the seq of the newest message read in that channel: the later ones are read a page a block, and the first read that the wait matches ends it, unless a match posted meanwhile ended it before. A seen of another kind than the event is refused. Returns the wait's id.", returns = u64, example = examples::wait_since)]
        WaitSince {
            thread: u64,
            event: WaitFor,
            seen: Seen,
        },
        #[tool_op(
            description = "Harness's own scheduled run only: reads the next page of the messages after seen in the channel a message wait waits in and ends the wait at the first it matches, continuing in later blocks until every one is read or the wait is over."
        )]
        LookBack { wait: u64, seen: u64 },
    }
}
pub use op::Op;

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
        resource: ::conversations::Resource,
        root: Option<u64>,
    },
    Part {
        at: ::conversations::Address,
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
    pub fn of(at: ::conversations::Address, root: Option<u64>) -> Place {
        let anchor = at.timeline().to_vec();
        let channel = (anchor.is_empty())
            .then(|| chat::room_of(&at.resource.key()))
            .flatten();
        match (channel, root) {
            (Some(channel), Some(root)) => Place::Thread { channel, root },
            (Some(channel), None) => Place::Channel { channel },
            (None, root) if anchor.is_empty() => Place::Resource {
                resource: at.resource,
                root,
            },
            (None, root) => Place::Part {
                at: ::conversations::Address::at(at.resource, anchor),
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
        Some(Place::of(::conversations::Address::of_root_key(at)?, root))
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
                crate::rooms::of(&::conversations::Address::of(resource.clone()))
            }
            Place::Part { at, .. } => crate::rooms::of(at),
        }
    }

    fn settled(&self) -> Place {
        let (at, root) = match self {
            Place::Channel { .. } | Place::Thread { .. } => return self.clone(),
            Place::Resource { resource, root } => {
                (::conversations::Address::of(resource.clone()), *root)
            }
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

    pub fn resource(&self) -> ::conversations::Resource {
        match self {
            Place::Channel { channel } | Place::Thread { channel, .. } => chat::room(channel),
            Place::Resource { resource, .. } => resource.clone(),
            Place::Part { at, .. } => at.resource.clone(),
        }
    }

    pub fn address(&self) -> ::conversations::Address {
        match self {
            Place::Part { at, .. } => at.clone(),
            _ => ::conversations::Address::of(self.resource()),
        }
    }

    pub fn thread_address(&self, thread: Option<u64>) -> ::conversations::Address {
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

// how an agent's model is reached: its configuration's model of its provider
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

// An agent an account may ask, as a choice of whom to ask draws it (`Askable`).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskableAgent {
    pub agent: AccountNumber,
    pub name: String,
}

// A conversation a card names, with the line its agent last set with `thread_topic`.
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

    // the tokens of context at which its conversations start compacting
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
mod body {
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
pub use body::Body;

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
            Body::Heard { items } => wire::heard::words(items),
            Body::Harness { notice } => wire::notice::words(notice),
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

    pub const RECEIPT: &str = "async tool requested, result will arrive";

    pub fn arrived(call: &str, tool: &str, text: &str, failed: bool) -> String {
        let verdict = match failed {
            true => " (failed)",
            false => "",
        };
        format!("Result of tool call {call} ({tool}){verdict}:\n{text}")
    }
}

impl Said {
    fn text(&self) -> Option<String> {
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
pub struct Sealed {
    pub end: u64,
    pub role: Role,
    pub wire: Wire,
    pub part: BlobId,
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

    // the model paused its turn (`pause_turn`, mid server tool): the next request goes on from
    // the turn's last block, with nothing after it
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

// where a tool an agent gets comes from: harness's own code, or a tool file read at a snapshot
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ToolSource {
    Native,
    File { path: String, snapshot: BlobId },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AgentTool {
    pub name: String,
    pub source: ToolSource,
}

// every tool an agent gets, the shared tool files one of its own takes the place of, and why
// each tool file left out does not load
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
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Seen {
    Ref { commit: Option<String> },
    Change { source: Option<String>, review: u64 },
    File { snapshot: BlobId },
    Message { seq: u64 },
}

// how a change must end for a `Settled` wait to be over: merged, closed, or either
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Until {
    Merged,
    Closed,
    Either,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WaitRow {
    pub id: u64,
    pub agent: AccountNumber,
    pub thread: u64,
    pub made: u64,
    pub event: WaitFor,
    pub ended: Option<Ended>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ended {
    pub height: u64,
    pub text: String,
}

// an agent's waits not over, on any of its conversations: how many, and the newest of them
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WaitsNotOver {
    pub count: u64,
    pub newest: Option<WaitRow>,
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
    Wait {
        wait: u64,
    } = 6,
    Stream {
        watch: u64,
    },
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
#[ask(Harness)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Agent(Option<AgentSetup>))]
    #[tool_query(description = "What harness resolves for an agent: its manager, standing, config path, the config and its model or what is wrong with them, and its current conversation. The config holds the keys harness routes on; Settings answers every key the configuration file sets.", example = examples::agent)]
    Agent { agent: AccountNumber },
    #[ask(Reply::Thread(Option<ThreadRow>))]
    #[reads(state::THREADS)]
    #[tool_query(description = "One conversation's row: its agent, manager, place, whether it's asking or idle, and its frame count.", example = examples::thread)]
    Thread { thread: u64 },
    #[ask(Reply::Threads(PageResponse<ThreadRow>))]
    #[reads(state::BY_AGENT, state::THREADS)]
    #[tool_query(description = "An agent's conversations, newest first.", example = examples::threads)]
    Threads {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Frames(PageResponse<Frame>))]
    #[reads(state::FRAMES)]
    #[tool_query(description = "A conversation's frames in order: posts heard, turns with what the model said and its tool calls, results, notices.", example = examples::frames)]
    Frames { thread: u64, page: PageRequest },
    #[ask(Reply::Held(Vec<Body>))]
    #[reads(state::HELD)]
    #[tool_query(description = "The inputs a conversation holds behind its running loop.", example = examples::held)]
    Held { thread: u64 },
    #[ask(Reply::Calls(PageResponse<CallRow>))]
    #[reads(state::CALLS)]
    #[tool_query(description = "A conversation's tool calls with their state.", example = examples::calls)]
    Calls { thread: u64, page: PageRequest },
    #[ask(Reply::Tools(Vec<ToolInfo>))]
    #[tool_query(description = "Every tool harness offers its models: name, description, input schema and whether it writes.", example = examples::tools)]
    Tools,
    #[ask(Reply::Thread(Option<ThreadRow>))]
    #[reads(state::PLACES, state::THREADS)]
    #[tool_query(description = "The conversation an agent's input from a place (chat/<channel> or chat/<channel>/<root>) last reached.", example = examples::thread_at)]
    ThreadAt { agent: AccountNumber, place: String },
    #[ask(Reply::Withheld(Vec<WithheldFrame>))]
    #[reads(state::WITHHELD, state::FRAMES)]
    #[tool_query(description = "The inputs left out of a conversation's model view because the request was too long, by frame.", example = examples::withheld)]
    Withheld { thread: u64 } = 10,
    #[ask(Reply::Partial(Option<Partial>))]
    #[reads(state::PARTIALS, state::PIECES)]
    #[tool_query(description = "The reply a model is streaming into a conversation now, or null.", example = examples::partial)]
    Partial { thread: u64 },
    /// the line the thread's agent last set with `thread_topic`, if it set one
    #[ask(Reply::Topic(Option<String>))]
    #[reads(state::TOPICS)]
    #[tool_query(description = "The line a conversation's agent last set with thread_topic, or null.", example = examples::topic)]
    Topic { thread: u64 },
    #[ask(Reply::Threads(PageResponse<ThreadRow>))]
    #[reads(state::BOUND, state::THREADS)]
    #[tool_query(description = "An agent's conversations bound to a place.", example = examples::bound)]
    Bound {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Tally(Tally))]
    #[reads(state::TALLIES, state::FRAMES)]
    #[tool_query(description = "A conversation's token and cost tally so far.", example = examples::tally)]
    Tally { thread: u64 },
    #[ask(Reply::Frames(PageResponse<Frame>))]
    #[reads(state::FRAMES)]
    #[tool_query(description = "A conversation's frames from seq from on.", example = examples::frames_from)]
    FramesFrom {
        thread: u64,
        from: u64,
        page: PageRequest,
    },
    #[ask(Reply::Call(Option<CallRow>))]
    #[reads(state::CALLS)]
    #[tool_query(description = "One tool call of a conversation, by its id, or null.", example = examples::call)]
    Call { thread: u64, call: String },
    #[ask(Reply::Bookings(PageResponse<Booking>))]
    #[reads(state::BOOKED, state::BOOKINGS)]
    #[tool_query(description = "The runs an agent booked.", example = examples::bookings)]
    Bookings {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Booking(Option<Booking>))]
    #[reads(state::BOOKINGS)]
    #[tool_query(description = "One booked run by entry, and what it did once it ran, or null.", example = examples::booking)]
    Booking { entry: u64 },
    #[ask(Reply::Waits(PageResponse<WaitRow>))]
    #[reads(state::WAITING, state::WAITS, state::ARMED)]
    #[tool_query(description = "An agent's waits, open and ended.", example = examples::waits)]
    Waits {
        agent: AccountNumber,
        page: PageRequest,
    } = 22,
    #[ask(Reply::Wait(Option<WaitRow>))]
    #[reads(state::WAITS, state::ARMED)]
    #[tool_query(description = "One wait by id and how it ended, or null.", example = examples::wait)]
    Wait { wait: u64 } = 23,
    #[ask(Reply::Waits(PageResponse<WaitRow>))]
    #[reads(state::ARMED, state::WAITS)]
    #[tool_query(description = "The waits armed on one conversation.", example = examples::armed)]
    Armed { thread: u64, page: PageRequest },
    // `Agent` with the system prompt left out (an empty `system`): what a
    // list of agents, read again on every block, needs of each
    #[ask(Reply::Agent(Option<AgentSetup>))]
    #[tool_query(description = "Agent, with the system prompt left out: what a list of agents needs of each.", example = examples::card)]
    Card { agent: AccountNumber },
    #[ask(Reply::Route(Option<Route>))]
    #[reads(state::ROUTES)]
    #[tool_query(description = "The service and account a conversation's model calls go to, or null.", example = examples::route)]
    Route { thread: u64 } = 27,
    #[ask(Reply::Routes(PageResponse<Routed>))]
    #[reads(state::ROUTES)]
    #[tool_query(description = "Every conversation's route.", example = examples::routes)]
    Routes { page: PageRequest },
    #[ask(Reply::Answerers(PageResponse<Answerer>))]
    #[reads(state::ANSWERED)]
    #[tool_query(description = "Which service and account answered each turn and summary of a conversation, newest first, and whether it moved there.", example = examples::answerers)]
    Answerers { thread: u64, page: PageRequest },
    // what will wake a conversation again; none when nothing will
    #[ask(Reply::Wakes(Vec<Wake>))]
    #[reads(
        state::THREADS,
        state::FLIGHTS,
        state::MODEL_ASKS,
        state::RETRIES,
        state::ARMED,
        state::STREAMING,
        state::BOOKED,
        state::BOOKINGS
    )]
    #[tool_query(description = "What will wake a conversation again (an unseen input harness will ask the model with, not a result of a turn that ended on a wait, a turn, open calls, a call in flight, a retry, a settle window, a wait, a stream, a booking, an agent it handed the turn to by a tag, whose answer hands it back); none means nothing will.", example = examples::wakes)]
    Wakes { thread: u64 },
    #[ask(Reply::AgentTools(AgentTools))]
    #[tool_query(description = "Every tool an agent gets on its next model call, each with where it comes from (harness's own, or a tool file's path and the snapshot it was read at), the shared tool files one of its own takes the place of, and why each tool file left out does not load.", example = examples::agent_tools)]
    AgentTools { agent: AccountNumber },
    // every agent harness runs, as a list of agents draws each, in one read
    #[ask(Reply::Cards(PageResponse<AgentCard>))]
    #[tool_query(description = "Every agent harness runs, as a list of agents draws each: its setup without the system prompt, how many conversations it has open and closed, when one last moved, its newest and each open one asking with their topics, and how many accounts model holds ready for its provider.", example = examples::cards)]
    Cards { page: PageRequest },
    #[ask(Reply::FinalErrors(PageResponse<FinalError>))]
    #[reads(state::FINAL_ERRORS)]
    #[tool_query(description = "An agent's conversations whose model asks go unanswered: each input that ends in a final error, and each busy retry once its backoff reaches egress's wait for one request, with its newest error, that error's notice frame, the block the run of them began, and how many came in a row; a conversation leaves the list at its next answered turn or once it is closed.", example = examples::final_errors)]
    FinalErrors {
        agent: AccountNumber,
        page: PageRequest,
    } = 35,
    #[ask(Reply::Conversations(PageResponse<Conversation>))]
    #[reads(state::BY_AGENT, state::THREADS, state::TOPICS, state::TALLIES)]
    #[tool_query(description = "An agent's conversations, newest first, each with its topic and its token and cost tally as harness keeps it, in one read; a conversation not tallied yet answers null, and AdoptTallies tallies those.", example = examples::conversations)]
    Conversations {
        agent: AccountNumber,
        page: PageRequest,
    } = 37,
    #[ask(Reply::Agent(Option<AgentSetup>))]
    #[tool_query(description = "Card, as one conversation runs it: its agent's setup without the system prompt, with the model, max_tokens, thinking, compact_at, provider and service the conversation keeps from when it started laid over the agent's front matter, and that model's route and window; null for no such conversation.", example = examples::thread_card)]
    ThreadCard { thread: u64 } = 42,
    #[ask(Reply::ConversationModels(PageResponse<ConversationModel>))]
    #[reads(state::BY_AGENT, state::MODEL_KEPT, state::PROVIDER_WINDOWS)]
    #[tool_query(description = "An agent's conversations, newest first, each with the model settings it keeps from when it started (model, max_tokens, thinking, compact_at, provider, service) and the window harness learned for that model; kept is null for one that keeps none yet, which runs on its agent's front matter.", example = examples::conversation_models)]
    ConversationModels {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::LastTurn(Option<u64>))]
    #[reads(state::LAST_TURNS)]
    #[tool_query(description = "The block of a conversation's newest turn, its model's own output: a heard post, a tool result, a notice or a summary never moves it; null for one with no turn since harness began keeping it.", example = examples::last_turn)]
    LastTurn { thread: u64 },
    #[ask(Reply::Sessions(PageResponse<Session>))]
    #[reads(
        state::BY_AGENT,
        state::OPEN_BY_AGENT,
        state::THREADS,
        state::TOPICS,
        state::TALLIES,
        state::MODEL_KEPT,
        state::PROVIDER_WINDOWS
    )]
    #[tool_query(description = "An agent's conversations of one status, newest first, each with its topic, its tally, the model it keeps and that model's window: live (the default: running, stuck or idle), running (asking, no input held), stuck (asking with input held), idle (open and not asking), closed or all. Every page holds only conversations of that status, 20 unless the page names a limit; live, running, stuck and idle read only the open ones, so no closed history fills their pages.", example = examples::sessions)]
    Sessions {
        agent: AccountNumber,
        status: Option<SessionStatus>,
        page: PageRequest,
    },
    #[ask(Reply::ModelChange(Option<ModelChange>))]
    #[reads(model_change::CHANGES)]
    #[tool_query(
        description = "The latest in-place model change request and its pending, prepared, applied or failed outcome."
    )]
    ModelChange { thread: u64 },
    #[ask(Reply::Activity(PageResponse<Activity>))]
    #[reads(
        state::ACTIVITY_PLACES,
        state::ACTIVITY_ORIGINS,
        state::BOUND,
        state::THREADS,
        state::RETRIES,
        state::FINAL_ERRORS,
        state::ARMED,
        state::PARTIALS,
        state::PIECES,
        state::CALLS,
        state::ACTIVITY_CALLS,
        state::CALL_POSITIONS,
        state::POST_PLACES
    )]
    #[tool_query(description = "Public activity of conversations in a chat channel: preparation, outgoing public answer, tool outcomes and actual waits, without model reasoning, tool inputs or results. Page and tool_limit bound the returned slice; continuations retrieve more.", example = examples::activity)]
    Activity {
        channel: String,
        page: PageRequest,
        tool_limit: Option<u64>,
    },
    #[ask(Reply::ActivityTools(PageResponse<ActivityTool>))]
    #[reads(state::CALLS, state::ACTIVITY_CALLS, state::THREADS)]
    #[tool_query(description = "A page of public tool identities and outcomes for one conversation's current activity, without tool inputs or results; follow its continuation for more.", example = examples::activity_tools)]
    ActivityTools {
        conversation: u64,
        page: PageRequest,
    },
    #[ask(Reply::Activity(PageResponse<Activity>))]
    #[reads(
        state::ACTIVITY_PLACES,
        state::ACTIVITY_ORIGINS,
        state::BOUND,
        state::THREADS,
        state::RETRIES,
        state::FINAL_ERRORS,
        state::ARMED,
        state::PARTIALS,
        state::PIECES,
        state::CALLS,
        state::ACTIVITY_CALLS,
        state::CALL_POSITIONS,
        state::POST_PLACES
    )]
    #[tool_query(description = "Current public work in one chat place: thinking or the current running tool and public answer text. Only active conversations in this channel and optional thread are selected before paging; no private model text, tool inputs or results.", example = examples::current_work)]
    CurrentWork {
        channel: String,
        thread: Option<u64>,
        page: PageRequest,
    },
    #[ask(Reply::PostedWork(PageResponse<PostedWork>))]
    #[reads(
        state::ACTIVITY_PLACES,
        state::ACTIVITY_ORIGINS,
        state::BOUND,
        state::THREADS,
        state::RETRIES,
        state::FINAL_ERRORS,
        state::ARMED,
        state::PARTIALS,
        state::PIECES,
        state::CALLS,
        state::ACTIVITY_CALLS,
        state::CALL_POSITIONS,
        state::POST_PLACES,
        state::ACTIVITY_POSTS
    )]
    #[tool_query(description = "Current public work and its latest successful post identity in one chat place: thinking or the current running tool and public answer text. Only active conversations in this channel and optional thread are selected before paging; no private model text, tool inputs or results.", example = examples::posted_work)]
    PostedWork {
        channel: String,
        thread: Option<u64>,
        page: PageRequest,
    },
    #[ask(Reply::PostFacts(PageResponse<PostFacts>))]
    #[reads(
        state::POST_ORIGINS,
        state::POST_TURNS,
        state::THREADS,
        state::CURRENT,
        state::BY_AGENT,
        state::BOUND,
        state::TOPICS,
        external::EXTERNAL
    )]
    #[tool_query(description = "Recorded origin and answering-turn model, usage and context for the requested successful chat message ids, a page at a time, each with the place its conversation is bound to (null for an unbound one), whether that conversation is its agent's current one, and its topic. Unknown posts are omitted; a streamed post whose turn has not recorded yet has no turn facts. Anyone may read. No transcript or tool payloads.", example = examples::post_facts)]
    PostFacts {
        messages: Vec<String>,
        page: PageRequest,
    },
    #[tool_query(description = "One read tool call of a conversation, run as a read: harness asks `$reads` for it, so the member the epoch assigns runs the tool off the block path. It answers the call's result text JSON-escaped (what goes between the quotes of a JSON string) as plain UTF-8 bytes, not as a Reply, so the blob the member puts of it is a request part as it stands; a read the tool refuses answers that refusal.", example = examples::tool)]
    Tool { thread: u64, call: String },
    #[ask(Reply::Usage(UsagePage))]
    #[reads(usage::RECORDS, usage::COMPLETE)]
    #[tool_query(
        description = "Timestamped model and execution evidence for an agent in [from,to), in milliseconds since Unix epoch. Pages contain records, not lifetime totals. Model tokens belong to the response, never to each tool it produced. Unknown summary usage and duration remain unavailable. Anyone may."
    )]
    Usage {
        agent: u64,
        from: u64,
        to: u64,
        page: PageRequest,
    },
    #[ask(Reply::UsageEgress(PageResponse<UsageEgress>))]
    #[reads(usage::egress::REQUESTS, usage::RECORDS)]
    #[tool_query(
        description = "A page of actual HTTP egress requests for the usage record execution identity. No request bodies or response payloads. Answer time measures the request round trip, not completion of work accepted by a streaming service. Unknown status/outcome stays unavailable. Anyone may."
    )]
    UsageEgress {
        conversation: u64,
        call: String,
        page: PageRequest,
    },
    #[ask(Reply::Meter(PageResponse<MeterRow>))]
    #[reads(meter::HOURS)]
    #[tool_query(
        description = "Tokens each conversation spent in one UTC hour (hours since the Unix epoch: a time in milliseconds divided by 3600000), as input, output, cache read and cache write; every agent's, or one agent's. Attributed model answers and reported summary usage, added as harness records them. Anyone may."
    )]
    Meter {
        hour: u64,
        agent: Option<u64>,
        page: PageRequest,
    },
    #[ask(Reply::UsageHours(PageResponse<UsageHour>))]
    #[reads(usage::hours::BY_MODEL, usage::hours::PROVIDERS)]
    #[tool_query(
        description = "Reported model tokens summed per hour, per agent and model, over the hours that meet [from,to) in milliseconds since Unix epoch, oldest hour first: each with its call count and the model's provider once a conversation's kept model named it. Summaries count under their model. Anyone may."
    )]
    UsageHours {
        from: u64,
        to: u64,
        page: PageRequest,
    } = 57,
    #[ask(Reply::UsageThreadHours(PageResponse<ThreadHour>))]
    #[reads(usage::hours::BY_THREAD)]
    #[tool_query(
        description = "One agent's reported model tokens summed per hour and conversation over the hours that meet [from,to) in milliseconds since Unix epoch, oldest hour first, each with its call count. Anyone may."
    )]
    UsageThreadHours {
        agent: u64,
        from: u64,
        to: u64,
        page: PageRequest,
    },
    #[ask(Reply::UsageStats(UsageStats))]
    #[reads(usage::stats::STATS, usage::stats::FILL_DONE, usage::COMPLETE)]
    #[tool_query(
        description = "One agent's usage summed over the UTC hours that meet [from,to) in milliseconds since Unix epoch: overall, or per model, tool, egress service and method, failure reason or conversation (facets). Each sum counts responses and their tokens, summaries, tool runs, refusals, retries, model failures and egress requests with their outcomes, statuses and durations (count, total and a spread of slots for percentiles). With step (a whole number of hours) the sums are split into buckets of step from the hour of from, oldest first, a page holding at most limit buckets (whole days of a bucket read from day sums); without it, one sum per facet over the range, the most tokens then the most calls first. complete says every record saved before the stats began is in them. spreads true keeps each timing's spread of slots; left out or false, every spread comes back empty and its count and total stand. A page at a time. Anyone may."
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
    #[reads(usage::RECORDS, usage::COMPLETE)]
    #[tool_query(
        description = "One agent's usage records in [from,to) in milliseconds since Unix epoch, newest first, those of one facet (a model, tool, egress service and method, failure reason or conversation) or all. A page walks at most limit records, so it may hold fewer, or none, and still have next. Anyone may."
    )]
    UsageCalls {
        agent: u64,
        from: u64,
        to: u64,
        facet: Option<UsageFacet>,
        page: PageRequest,
    },
    #[ask(Reply::Context(Option<ContextReport>))]
    #[reads(state::THREADS, state::FRAMES, state::WITHHELD)]
    #[tool_query(description = "What fills a conversation's context now, in tokens, from its frames since its last summary: each measured call's prompt grew over the one before by the turn before it (its output tokens) and the frames between them (the rest, split by size), and the conversation's own measure (measured) closes the last growth. A reply that took several passes (server tools) is no measuring point: its frames join the next growth; a prompt that fell starts the measuring again. start is the prompt measuring starts from less the frames it carried (the system prompt and tool list); frames after the last call (unsent) and those before measuring starts are estimated at the tokens per byte measured on the others; other is what no frame accounts for. Answers the tokens by kind and by tool, and the largest frames, at most largest of them; null for no such conversation. Anyone may.", example = examples::context)]
    Context { thread: u64, largest: u32 },
    #[tool_query(description = "One network_query call of a conversation read back from its program's reply: harness asks `$reads` to query that program itself, so harness is not on that query's stack and the program may ask harness in turn, then asks this of `$reads` with the reply's blob. It answers the reply read back to JSON, JSON-escaped as plain UTF-8 bytes as Tool does; a call that asks no other program, or a reply not held, is refused.", example = examples::replied)]
    Replied {
        thread: u64,
        call: String,
        reply: BlobId,
    },
    #[ask(Reply::ProviderModels(PageResponse<ProviderModel>))]
    #[reads(state::PROVIDER_MODELS)]
    #[tool_query(description = "The models a provider listed when ListModels last asked it, by id, each with the name it gives; empty until one asks.", example = examples::provider_models)]
    ProviderModels { provider: String, page: PageRequest } = 64,
    #[ask(Reply::ChannelTallies(PageResponse<InChannel>))]
    #[reads(
        channels::BY_CHANNEL,
        state::THREADS,
        state::TALLIES,
        state::INHERITED_THROUGH,
        channels::INHERITED
    )]
    #[tool_query(description = "Every conversation, of any agent, bound to each of the chat channels named, by channel then conversation, each with its agent and its token and cost tally: what it spent itself, the frames a branch copied left out (null for one not tallied yet, or a branch IndexChannels has not split yet), a page at a time. Anyone may.", example = examples::channel_tallies)]
    ChannelTallies {
        channels: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::ThreadPlaces(PageResponse<ThreadPlace>))]
    #[reads(state::THREADS)]
    #[tool_query(description = "For each conversation named, its agent and the chat channel it was opened bound to (null for one opened unbound, such as an agent's canonical conversation), a page at a time; a conversation that does not exist is left out. Anyone may.", example = examples::thread_places)]
    ThreadPlaces {
        conversations: Vec<u64>,
        page: PageRequest,
    },
    #[tool_query(description = "One picture a conversation keeps, read and scaled for `wire` off the block path: harness asks `$reads` for it before the first request that shows the picture, and keeps the image as the part blob each later request splices. It answers the borsh of what the model is shown (the image's label, media type and base64 data, or the words said in its place), not as a Reply.", example = examples::look)]
    Look {
        thread: u64,
        seq: u64,
        index: u64,
        wire: Wire,
    },
    #[ask(Reply::Gateway(Option<Gateway>))]
    #[reads(state::GATEWAYS)]
    #[tool_query(description = "A sealed model gateway (SetGateway): its egress service, the key a turn is sealed to, and the model it asks; or null.", example = examples::gateway)]
    Gateway { name: String },
    #[ask(Reply::Gateways(PageResponse<Gateway>))]
    #[reads(state::GATEWAYS)]
    #[tool_query(description = "Every sealed model gateway, by name.", example = examples::gateways)]
    Gateways { page: PageRequest },
    #[ask(Reply::SealedAnswer(Option<SealedAnswer>))]
    #[reads(state::SEALED_ANSWERS)]
    #[tool_query(description = "The last answer a sealed gateway gave a conversation kept outside harness (Ask): its number in the conversation, the one-time key of the turn it answers, the gateway's status, and its body as the gateway sealed it, or why the gateway gave none (status 502); or null.", example = examples::sealed_answer)]
    SealedAnswer { thread: u64 },
    #[ask(Reply::UsageByAgent(UsageByAgent))]
    #[reads(usage::stats::STATS, usage::stats::FILL_DONE, usage::COMPLETE)]
    #[tool_query(
        description = "Every agent's usage summed over the UTC hours that meet [from,to) in milliseconds since Unix epoch, one row per agent by account number: the overall sum UsageStats answers for one agent, its timings without their spread of slots. A page walks at most limit agents, so it may hold fewer rows (an agent with nothing in the range is left out) and still have next. complete says every record saved before the stats began is in them. Anyone may."
    )]
    UsageByAgent {
        from: u64,
        to: u64,
        page: PageRequest,
    },
    #[ask(Reply::FinalErrors(PageResponse<FinalError>))]
    #[reads(state::FINAL_ERRORS)]
    #[tool_query(
        description = "Every agent's conversations whose model asks go unanswered, by agent then conversation: the rows FinalErrors answers for one agent, a page at a time. Anyone may."
    )]
    AllFinalErrors { page: PageRequest },
    #[ask(Reply::Extensions(Vec<Extension>))]
    #[reads(state::EXTENSIONS)]
    #[tool_query(
        description = "The programs harness tells as a conversation's frames settle (SetExtensions), each with its deliver prefix."
    )]
    Extensions,
    #[ask(Reply::Inherited(u64))]
    #[reads(state::INHERITED_THROUGH)]
    #[tool_query(
        description = "The last frame a conversation inherited from the one it forked (ForkThread): its own frames come after it. 0 for one that inherited none. Anyone may."
    )]
    Inherited { thread: u64 },
    #[ask(Reply::WaitsNotOver(WaitsNotOver))]
    #[reads(state::NOT_OVER, state::WAITS)]
    #[tool_query(
        description = "An agent's waits not over yet, on any of its conversations: how many, and the newest of them. Anyone may."
    )]
    WaitsNotOver { agent: AccountNumber } = 76,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[reads(state::PLACES, state::THREADS, state::TOPICS)]
    #[tool_query(
        description = "The plain-text label of each harness link path a reader shows, a page at a time: an agent's name, or its conversation's topic at a place or by its number (`<agent>/~<conversation>`). Anyone may.",
        example = examples::link_previews
    )]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Working(PageResponse<Working>))]
    #[reads(
        state::ACTIVITY_PLACES,
        state::ACTIVITY_ORIGINS,
        state::BOUND,
        state::ALSO,
        state::THREADS,
        state::RETRIES,
        state::FINAL_ERRORS,
        state::ARMED,
        state::PARTIALS,
        state::PIECES,
        state::CALLS,
        state::ACTIVITY_CALLS,
        state::CALL_POSITIONS,
        state::POST_PLACES
    )]
    #[tool_query(description = "Who is working now at one conversation, in it or in any thread under it: each active conversation's agent, the place it answers (its root is the message it answers; none answers the conversation itself), whether it is preparing, running a tool or writing a post, and that post's text so far. Waiting, retrying and stopped conversations are left out before paging; no private model text, tool inputs or results.", example = examples::working)]
    Working {
        at: ::conversations::Address,
        page: PageRequest,
    },
    #[ask(Reply::Working(PageResponse<Working>))]
    #[reads(
        state::ACTIVITY_PARTS,
        state::ACTIVITY_PLACES,
        state::ACTIVITY_ORIGINS,
        state::BOUND,
        state::ALSO,
        state::THREADS,
        state::RETRIES,
        state::FINAL_ERRORS,
        state::ARMED,
        state::PARTIALS,
        state::PIECES,
        state::CALLS,
        state::ACTIVITY_CALLS,
        state::CALL_POSITIONS,
        state::POST_PLACES
    )]
    #[tool_query(description = "Who is working now at the parts of one resource (a page's blocks, say), every part at once: the rows Working answers at each part of it, in part order. The resource's own conversation is Working's to answer.", example = examples::working_in_parts)]
    WorkingInParts {
        resource: ::conversations::Resource,
        page: PageRequest,
    },
    #[ask(Reply::Owners(Option<::ownership::GroupId>))]
    #[reads(state::OWNERS)]
    #[tool_query(
        description = "The ownership group SetOwners named as the network's owners group, or null while none is. Anyone may."
    )]
    Owners,
    #[ask(Reply::AgentCard(Option<Box<AgentCard>>))]
    #[tool_query(description = "One agent as a list of agents draws it, the card `Cards` pages through: its setup without the system prompt, how many conversations it has open and closed, when one last moved, its newest and each open one asking with their topics, and how many accounts model holds ready for its provider; null for an account that is no agent harness runs.", example = examples::agent_card)]
    AgentCard { agent: AccountNumber },
    #[ask(Reply::WorkingOf(Vec<Working>))]
    #[reads(
        state::ACTIVITY_PLACES,
        state::ACTIVITY_ORIGINS,
        state::BOUND,
        state::ALSO,
        state::THREADS,
        state::RETRIES,
        state::FINAL_ERRORS,
        state::ARMED,
        state::PARTIALS,
        state::PIECES,
        state::CALLS,
        state::ACTIVITY_CALLS,
        state::CALL_POSITIONS,
        state::POST_PLACES
    )]
    #[tool_query(description = "Working for the conversations asked alone, in conversation order: each one placed at the conversation at that is working there now, as Working shows it. A reader holding Working puts these in place of the rows it holds of them, and drops the ones asked that are not answered.", example = examples::working_of)]
    WorkingOf {
        at: ::conversations::Address,
        conversations: Vec<u64>,
    },
    #[ask(Reply::BoundPlaces(Option<BoundPlaces>))]
    #[reads(state::THREADS, state::BOUND, state::ALSO)]
    #[tool_query(description = "Every place a conversation is bound to: the place it was opened bound to (null for one opened unbound, such as an agent's canonical conversation) and a page of the places Bind and BindFor added since, each keyed as harness hears it. null for a conversation that does not exist. Anyone may.", example = examples::bound_places)]
    BoundPlaces {
        conversation: u64,
        page: PageRequest,
    },
    #[ask(Reply::WorkingTurns(Vec<WorkingTurn>))]
    #[reads(state::ACTIVITY_TURNS)]
    #[tool_query(description = "How far each conversation asked has got in its current turn, in conversation order: how many tools it has called and what the last one does, in the words its tool gives itself (a tool file's `doing`), or its name when it gives none. A conversation that has called no tool this turn is left out. Anyone may.", example = examples::working_turns)]
    WorkingTurns { conversations: Vec<u64> },
    #[ask(Reply::Marks(PageResponse<Mark>))]
    #[reads(
        state::ACTIVITY_PLACES,
        state::ACTIVITY_ORIGINS,
        state::BOUND,
        state::ALSO,
        state::THREADS,
        state::RETRIES,
        state::FINAL_ERRORS,
        state::ARMED,
        state::CALLS,
        state::ACTIVITY_CALLS,
        state::CALL_POSITIONS,
        state::POST_PLACES
    )]
    #[tool_query(description = "Working's rows without the post's text: who is working now at one conversation, in it or in any thread under it, each active conversation's agent, the place it answers and whether it is preparing, running a tool or writing a post. marks_written names what a block moved of them; a block that only grows a post's text moves none.", example = examples::marks)]
    Marks {
        at: ::conversations::Address,
        page: PageRequest,
    },
    #[ask(Reply::MarksOf(Vec<Mark>))]
    #[reads(
        state::ACTIVITY_PLACES,
        state::ACTIVITY_ORIGINS,
        state::BOUND,
        state::ALSO,
        state::THREADS,
        state::RETRIES,
        state::FINAL_ERRORS,
        state::ARMED,
        state::CALLS,
        state::ACTIVITY_CALLS,
        state::CALL_POSITIONS,
        state::POST_PLACES
    )]
    #[tool_query(description = "WorkingOf's rows without the post's text: the conversations asked alone, in conversation order, each placed at the conversation at that is working there now.", example = examples::marks_of)]
    MarksOf {
        at: ::conversations::Address,
        conversations: Vec<u64>,
    },
    #[ask(Reply::Marks(PageResponse<Mark>))]
    #[reads(
        state::ACTIVITY_PARTS,
        state::ACTIVITY_PLACES,
        state::ACTIVITY_ORIGINS,
        state::BOUND,
        state::ALSO,
        state::THREADS,
        state::RETRIES,
        state::FINAL_ERRORS,
        state::ARMED,
        state::CALLS,
        state::ACTIVITY_CALLS,
        state::CALL_POSITIONS,
        state::POST_PLACES
    )]
    #[tool_query(description = "WorkingInParts's rows without the post's text: who is working now at the parts of one resource, every part at once, in part order.", example = examples::marks_in_parts)]
    MarksInParts {
        resource: ::conversations::Resource,
        page: PageRequest,
    },
    #[ask(Reply::PartialSince(Option<PartialDelta>))]
    #[reads(state::PARTIALS, state::PIECES, state::REPLIES)]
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
    #[reads(state::CARRIED)]
    #[tool_query(
        description = "The ops the command of a workspace call sent as its agent, under the conversation's tool call that routed the call (thread and call), oldest first, a page at a time: each one's block, the workspace call, its program and op, and what it answered or why it was refused. Anyone may."
    )]
    Carried {
        thread: u64,
        call: String,
        page: PageRequest,
    },
    #[ask(Reply::Owed(PageResponse<Owed>))]
    #[tool_query(description = "The answers an agent owes, a page at a time in the order the messages were said at each place: each message that gave it the turn and that it has not answered where it was said, by its record number (the owed=<n> its heard input names), with the address it was said at, its seq, its message_id and who said it. Anyone may.", example = examples::owed)]
    Owed {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::PostDetails(PageResponse<PostDetails>))]
    #[reads(
        state::POST_ORIGINS,
        state::POST_TURNS,
        state::POST_THINKING,
        state::THREADS,
        state::CURRENT,
        state::BY_AGENT,
        state::BOUND,
        state::TOPICS,
        external::EXTERNAL
    )]
    #[tool_query(description = "The public PostFacts for the requested message ids plus the thinking effort requested for each recorded answer, a page at a time. Off is explicit; null means no recorded setting, including older or unfinished answers. Unknown posts are omitted. Anyone may read.", example = examples::post_details)]
    PostDetails {
        messages: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::Settings(Option<Settings>))]
    #[tool_query(description = "Every key an agent's settings file (its configuration's TOML front matter) sets, as the file reads at the head, each key it leaves out at its default. The guide's section The settings file says what each key does and takes. null for an account harness runs no agent for, or a file that does not read as settings (Agent says why). Anyone may.", example = examples::settings)]
    Settings { agent: AccountNumber },
    #[ask(Reply::BoundHere(PageResponse<BoundConversation>))]
    #[reads(
        channels::OPEN_AT,
        state::THREADS,
        state::MODEL_KEPT,
        state::ARMED,
        state::WAITS
    )]
    #[tool_query(description = "Every open conversation, of any agent, bound to one place (a chat room, or any resource's conversation such as a task's), by conversation, each with its agent, what it is asking, the block it opened at, the time of its last activity, the model it keeps (null until a turn keeps one) and the first wait armed on it (null for none): what works there and what rests, a page at a time. A conversation leaves the list as it closes. Anyone may.", example = examples::bound_here)]
    BoundHere {
        at: ::conversations::Address,
        page: PageRequest,
    },
    #[ask(Reply::BoundHere(PageResponse<BoundConversation>))]
    #[reads(state::THREADS, state::MODEL_KEPT, state::ARMED, state::WAITS)]
    #[tool_query(description = "How each open conversation named stands, as BoundHere answers it, wherever it is bound: its agent, what it is asking, the block it opened at, its last activity's time, the model it keeps and the first wait armed on it, a page at a time; a conversation that is closed or does not exist is left out. For a reader that holds conversations by their links rather than by a place. Anyone may.", example = examples::standing_of)]
    StandingOf {
        conversations: Vec<u64>,
        page: PageRequest,
    },
    #[ask(Reply::StandingAt(PageResponse<(String, BoundConversation)>))]
    #[reads(
        channels::OPEN_AT,
        state::THREADS,
        state::MODEL_KEPT,
        state::ARMED,
        state::WAITS
    )]
    #[tool_query(description = "Every open conversation bound to what each duck:// link names, as its program's link hook says (a task, a page, a change), beside that link: BoundHere's rows for many places in one read, by link then conversation, a page at a time. A link to a chat room answers none, since a room is where agents talk, not a thing one works on (BoundHere answers it); nor does a link to a message or to nothing. Anyone may.", example = examples::standing_at)]
    StandingAt {
        links: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::MayStart(bool))]
    #[reads(state::CONVERSATIONS, state::OWNERS)]
    #[tool_query(description = "Whether account may start a fresh conversation for agent (NewThread), as harness judges that op: the agent itself always may; otherwise its manager, for a program agent a member of the owners group, or, where a program fills the access role, whom the agent's conversation list there names; and once its manager claims the conversations, only whom that row's policy admits. For anyone but the agent itself the same answer holds for ForkThread; an agent's own fork, once its conversations are claimed, is that policy's to decide, which this does not say. It says who may, not whether the agent has one to start from. Anyone may.", example = examples::may_start)]
    MayStart {
        agent: AccountNumber,
        account: AccountNumber,
    },
    #[ask(Reply::SessionRows(PageResponse<SessionRow>))]
    #[reads(
        state::BY_AGENT,
        state::OPEN_BY_AGENT,
        state::THREADS,
        state::TOPICS,
        state::TALLIES,
        state::MODEL_KEPT,
        state::PROVIDER_WINDOWS,
        state::BOUND,
        state::ALSO,
        state::FINAL_ERRORS
    )]
    #[tool_query(description = "Conversations as a list draws them: each row Sessions answers, with whether the conversation is bound to a place and the error its model asks go unanswered with, null while they are answered. Listed answers an agent's conversations of one status, newest first, 20 a page unless the page names a limit. Named answers the ones named by number, of any agent, in the order named, a page at a time; one that does not exist is left out. A reader that holds a list reads by number only the conversations a block wrote. Anyone may.", example = examples::session_rows)]
    SessionRows { of: SessionsOf, page: PageRequest },
    #[ask(Reply::UsageStats(UsageStats))]
    #[reads(usage::stats::STATS, usage::stats::FILL_DONE, usage::COMPLETE)]
    #[tool_query(description = "Usage sums named one by one: for each, an agent, one facet (all its records, or those of one model, tool, egress service and method, failure reason or conversation) and the milliseconds since Unix epoch [from,to) whose UTC hours it is summed over. Answers one row for each sum in the order asked, equal to the row UsageStats answers for that facet over those hours; a facet with no records there answers a stat of zeros. spreads and complete read as UsageStats reads them, a page at a time. A reader that holds usage sums reads again only the ones a block wrote. Anyone may.", example = examples::usage_sums)]
    UsageSums {
        sums: Vec<UsageSum>,
        spreads: Option<bool>,
        page: PageRequest,
    },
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
    Waits(PageResponse<WaitRow>) = 19,
    Wait(Option<WaitRow>),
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
    WaitsNotOver(WaitsNotOver) = 64,
    LinkPreviews(::store::labels::Labels),
    Working(PageResponse<Working>),
    Owners(Option<::ownership::GroupId>),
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
}

pub use owed::Owed;

pub fn attributed_as() -> Vec<u8> {
    vec![1]
}

pub fn posted_as() -> Vec<u8> {
    vec![85]
}

pub fn carried_as(thread: u64, call: &str) -> Vec<u8> {
    let carried = workspace::Carried {
        call: 0,
        agent: 0,
        program: String::new(),
        request: workspace::CarriedRequest::Op(String::new()),
        ask: String::new(),
    };
    let tail = abi::encode(&carried).len();
    let mut carry = abi::encode(&Op::Carried {
        thread,
        call: call.to_owned(),
        carried,
    });
    carry.truncate(carry.len() - tail);
    carry
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CarriedOp {
    pub height: u64,
    pub call: u64,
    pub program: String,
    pub op: String,
    pub answer: Option<workspace::CarriedAnswer>,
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

// the prefix each event of a watched tool call's stream comes back under: `Op::Heard`
pub fn heard_as(watch: u64) -> Vec<u8> {
    let mut deliver = vec![15];
    deliver.extend(watch.to_le_bytes());
    deliver
}

// what one of harness's own model calls waits for, read back from its head and delivery alone: a
// turn's streamed reply, a model's window, a thread's summary
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Awaited {
    Reply { thread: u64 },
    Window { name: String },
    Summary,
}

pub fn awaited(head: &abi::role::halo::http::Head, delivery: &model::Delivery) -> Option<Awaited> {
    use model::Delivery;
    match delivery {
        Delivery::Events { deliver } | Delivery::Batches { deliver } => {
            let bytes: [u8; 8] = deliver.get(1..)?.try_into().ok()?;
            let thread = u64::from_le_bytes(bytes);
            let expected = match delivery {
                Delivery::Batches { .. } => streamed_batch_as(thread),
                _ => streamed_as(thread),
            };
            if expected != *deliver {
                return None;
            }
            wire::harness::awaited(head).or(Some(Awaited::Reply { thread }))
        }
        Delivery::Whole => wire::awaited(head),
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::ChangeModel {
            thread,
            destination,
            ..
        } => (
            format!(
                "Change conversation {thread} to {}/{}",
                destination.provider, destination.model
            ),
            vec![field("thread", Value::count(*thread))],
        ),
        Op::Close { thread } => (format!("Close thread {thread}"), Vec::new()),
        Op::Attributed(change) => (
            format!("Account {} is related to an object", change.recipient),
            vec![field("change", Value::count(change.seq))],
        ),
        Op::NewThread { agent } => (
            format!("Start agent {agent}'s canonical conversation afresh"),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::ForkThread { agent } => (
            format!("Fork agent {agent}'s conversation"),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::StreamedBatch { thread, events } => (
            format!("{} events of thread {thread}'s model reply", events.len()),
            vec![field("events", Value::count(events.len() as u64))],
        ),
        Op::Streamed { thread, event } => (
            format!("Event {} of thread {thread}'s model reply", event.seq),
            vec![field("data", Value::count(event.data.len() as u64))],
        ),
        Op::OpenThread { agent, place } => (
            format!(
                "Open a conversation with agent {agent} in {}",
                place.words()
            ),
            vec![
                field("agent", Value::count(*agent)),
                field("place", Value::text(place.key())),
            ],
        ),
        Op::Book { height, target, .. } => (
            format!("Book a run of {target} at height {height}"),
            vec![
                field("height", Value::count(*height)),
                field("program", Value::text(target)),
            ],
        ),
        Op::Unbook { entry } => (
            format!("Cancel booked run {entry}"),
            vec![field("entry", Value::count(*entry))],
        ),
        Op::RunBooked => ("Run a booked run".to_owned(), Vec::new()),
        Op::Resume { thread } => (
            format!(
                "Resume thread {thread}'s turn and tool calls if a restart or an update cut them off"
            ),
            vec![field("thread", Value::count(*thread))],
        ),
        Op::Report { manager } => (
            format!("Tell account {manager} which turns harness picked up"),
            vec![field("manager", Value::count(*manager))],
        ),
        Op::Watch { watch } => (
            format!("Open the stream of watched call {watch}"),
            vec![field("watch", Value::count(*watch))],
        ),
        Op::Heard { watch, event } => (
            format!("Event {} of watched call {watch}'s stream", event.seq),
            vec![field("data", Value::count(event.data.len() as u64))],
        ),
        Op::Wait { thread, event } | Op::WaitSince { thread, event, .. } => (
            format!(
                "Wake conversation {thread} when it is time for {}",
                waits::what(event)
            ),
            vec![field("thread", Value::count(*thread))],
        ),
        Op::Unwait { wait } => (
            format!("Cancel wait {wait}"),
            vec![field("wait", Value::count(*wait))],
        ),
        Op::ClaimConversations { agent } => (
            format!("Claim who starts agent {agent}'s conversations"),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::AdoptOwners { kind, .. } => (
            format!("Record the owners of {kind} items"),
            vec![field("kind", Value::text(kind))],
        ),
        Op::AdoptTallies { limit, .. } => (
            "Tally the conversations that have no tally yet, one a block".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::HoldSealed => (
            "Hold sealed parts on their threads' lines".to_owned(),
            Vec::new(),
        ),
        Op::Sweep => (
            "Book the model retries no booking holds".to_owned(),
            Vec::new(),
        ),
        Op::IndexUsage { limit } => (
            "Index timestamped usage evidence".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::RunCall { thread, call, .. } => (
            format!("Run tool call {call} of thread {thread}"),
            vec![
                field("thread", Value::count(*thread)),
                field("call", Value::text(call.as_str())),
            ],
        ),
        Op::RetireWaits { ids } => (
            format!("Remove {} wait rows that no longer read", ids.len()),
            vec![field("ids", Value::count(ids.len() as u64))],
        ),
        Op::StoreTranscripts { limit, .. } => (
            format!("Store at most {limit} transcript payloads as blobs"),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::RetirePromises { after, limit } => (
            format!("Retire at most {limit} legacy promise ids after {after:?}"),
            vec![field("limit", Value::count(*limit))],
        ),
        #[allow(deprecated)]
        Op::RetireLight { .. } => (
            "Retire light inputs, which harness refuses".to_owned(),
            Vec::new(),
        ),
        Op::Retry { thread } => (
            format!("Retry conversation {thread} with a fresh allowance"),
            vec![field("thread", Value::count(*thread))],
        ),
        Op::Renew { thread } => (
            format!("Renew conversation {thread} at its place"),
            vec![field("thread", Value::count(*thread))],
        ),
        Op::Bind { thread, place } => (
            format!("Bind conversation {thread} to {} too", place.words()),
            vec![field("thread", Value::count(*thread))],
        ),
        Op::FillUsageHours { limit } => (
            "Fill the hourly usage sums".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::ListModels { provider } => (
            format!("List provider {provider}'s models"),
            vec![field("provider", Value::text(provider))],
        ),
        Op::OpenExternal { agent, place, .. } => (
            format!("Open a conversation agent {agent} keeps outside harness"),
            vec![
                field("agent", Value::count(*agent)),
                field("place", Value::text(place.as_str())),
            ],
        ),
        Op::Record { thread, bodies, .. } => (
            format!("Record {} frames in conversation {thread}", bodies.len()),
            vec![
                field("thread", Value::count(*thread)),
                field("frames", Value::count(bodies.len() as u64)),
            ],
        ),
        Op::FillUsageStats { limit } => (
            "Fill the usage stats".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::Revise { path, source, .. } => (
            format!("Revise {path} on {}/{}", source.channel, source.seq),
            vec![field("path", Value::text(path))],
        ),
        Op::Adopt { agent, with } => (
            format!("Adopt agent {agent}'s prompt beneath harness's root"),
            vec![field("with", Value::count(with.len() as u64))],
        ),
        Op::AdoptContext { rule } => (
            "Adopt the network's context beneath harness's root".to_owned(),
            vec![field("rule", Value::text(rule))],
        ),
        Op::Restore { path, .. } => (
            format!("Restore {path}"),
            vec![field("path", Value::text(path))],
        ),
        Op::RetireRoutes { limit } => (
            "Let go of the routes kept before the one pool".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::RecodeComputeWatches { limit, .. } => (
            format!("Recode at most {limit} compute watches"),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::Covers {
            resource,
            place,
            covered,
        } => (
            match covered {
                true => format!("{} covers {}", resource.key(), place.words()),
                false => format!("{} covers {} no more", resource.key(), place.words()),
            },
            vec![field("place", Value::text(place.key()))],
        ),
        Op::MovePictures { limit } => (
            format!("Move at most {limit} pictures kept before they named their source"),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::Release { path, to, .. } => (
            format!("Hand the guards harness kept at {path} to {to}"),
            vec![field("path", Value::text(path))],
        ),
        Op::RetirePromptRevisions { limit } => (
            "Let go of the prompt revision counters".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::BindFor {
            account,
            thread,
            place,
        } => (
            format!(
                "Bind conversation {thread} to {} for account {account}",
                place.words()
            ),
            vec![
                field("thread", Value::count(*thread)),
                field("account", Value::count(*account)),
            ],
        ),
        Op::SetOwners { group } => (
            format!("Name ownership group {group} the owners group"),
            vec![field("group", Value::count(*group))],
        ),
        Op::MoveQueued { limit } => (
            format!("Move at most {limit} notice queue rows kept as text"),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::OpenWork { thread, place, .. } => (
            format!(
                "Open a work conversation from conversation {thread}, bound to {}",
                place.words()
            ),
            vec![
                field("thread", Value::count(*thread)),
                field("place", Value::text(place.key())),
            ],
        ),
        Op::Hand { from, to, .. } => (
            format!("Hand text from conversation {from} to conversation {to}"),
            vec![
                field("from", Value::count(*from)),
                field("to", Value::count(*to)),
            ],
        ),
        Op::RetireUnanswered { limit } => (
            format!("Let go of at most {limit} rows of the retired notice queue"),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::DrainOwed { agent, limit, .. } => (
            format!("Refused: drain at most {limit} answers agent {agent} owes"),
            vec![
                field("agent", Value::count(*agent)),
                field("limit", Value::count(*limit)),
            ],
        ),
        Op::Posted(posted) => (
            format!("Hear post {} at {}", posted.seq, posted.resource.key()),
            vec![field("seq", Value::count(posted.seq))],
        ),
        Op::Answered { at, seq } => (
            format!(
                "Mark what is owed at {} up to {seq} answered",
                at.root_key()
            ),
            vec![field("seq", Value::count(*seq))],
        ),
        Op::TakeOverTurns { limit } => (
            format!("Refused: take over the turn's facts, at most {limit} rows a block"),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::Register => ("Make harness's registrations again".to_owned(), Vec::new()),
        Op::WithdrawResumeNotices { limit } => (
            "Delete the resumed-turn lines harness wrote in bound places".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::RespellPlaceKeys { limit } => (
            "Move the rows keyed under a place's old spelling to the key harness reads".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::Rested { thread } => (
            format!("Tell conversation {thread} if it rests with given work"),
            vec![field("thread", Value::count(*thread))],
        ),
        Op::CloseQuiet {
            agent,
            before,
            limit,
        } => (
            format!("Close agent {agent}'s bound conversations quiet since block {before}"),
            vec![
                field("agent", Value::count(*agent)),
                field("limit", Value::count(*limit)),
            ],
        ),
        Op::Carried { carried, .. } => (
            format!(
                "Send an op to {} as account {} from workspace call {}",
                carried.program, carried.agent, carried.call
            ),
            vec![
                field("program", Value::text(carried.program.clone())),
                field("call", Value::count(carried.call)),
            ],
        ),
        Op::CloseBound { resource } => (
            format!("Close the conversations bound to {}", resource.key()),
            Vec::new(),
        ),
        Op::Give {
            resource,
            agent,
            by,
        } => (
            format!(
                "Give agent {agent} a conversation at {} for account {by}",
                resource.key()
            ),
            vec![
                field("agent", Value::count(*agent)),
                field("by", Value::count(*by)),
            ],
        ),
        Op::LookBack { wait, seen } => (
            format!("Look back for wait {wait}"),
            vec![field("seen", Value::count(*seen))],
        ),
        Op::FillWaitsNotOver { limit } => (
            "Fill the waits not over".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::SetExtensions { extensions } => (
            format!("Tell {} programs of each recorded frame", extensions.len()),
            vec![field("extensions", Value::count(extensions.len() as u64))],
        ),
        Op::SetContext { root } => (
            format!("Read the network's context from {root}"),
            vec![field("root", Value::text(root))],
        ),
        Op::IndexChannels { limit } => (
            "Index conversations by the channels they are bound to".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::FillOpenPlaces { limit } => (
            "Fill the open conversations of each place".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::SetGateway {
            name,
            service,
            model,
            ..
        } => (
            format!("Name {service} the sealed gateway {name}, asking {model}"),
            vec![
                field("name", Value::text(name)),
                field("service", Value::text(service)),
                field("model", Value::text(model)),
            ],
        ),
        Op::Ask {
            thread, gateway, ..
        } => (
            format!("Ask a model through gateway {gateway} for conversation {thread}"),
            vec![
                field("thread", Value::count(*thread)),
                field("gateway", Value::text(gateway)),
            ],
        ),
    };
    describe::Description { title, fields }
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
            "Wait",
            "Unwait",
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
            "RetireWaits",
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
            "FillWaitsNotOver",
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
            "WaitSince",
            "LookBack",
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
            "Waits",
            "Wait",
            "Armed",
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
            "WaitsNotOver",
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
            "Height", "Pod", "Message", "Change", "Ref", "File", "Settled", "Status"
        ]
    );
}

#[test]
fn seen_variants_only_append() {
    assert_eq!(
        describe::variants::<Seen>(),
        ["Ref", "Change", "File", "Message"]
    );
}

#[test]
fn the_delivery_prefix_decodes_as_attributed() {
    let change = Change {
        seq: 7,
        source: attribution::Source {
            program: "chat".into(),
            object: attribution::Object::new("message", "m1").unwrap(),
        },
        revision: 1,
        recipient: 4,
        reason: attribution::Reason::Mention,
        kind: attribution::Kind::Added,
        detail: Vec::new(),
        actor: attribution::Actor::Account(2),
        cause: attribution::Cause::Direct,
        height: 1,
    };
    let delivered = Change::payload(&attributed_as(), &change);
    assert_eq!(
        abi::decode::<Op>(&delivered).unwrap(),
        Op::Attributed(Box::new(change))
    );
}

#[test]
fn the_watch_prefix_decodes_as_heard() {
    let event = Event {
        id: 5,
        seq: 1,
        data: b"event: alive".to_vec(),
    };
    assert_eq!(
        abi::decode::<Op>(&[heard_as(3), abi::encode(&event)].concat()).unwrap(),
        Op::Heard { watch: 3, event }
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
