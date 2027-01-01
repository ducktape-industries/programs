//! The `harness` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
#[cfg(feature = "account-tab")]
pub mod account_tab;
mod asked_with;
mod channels;
pub mod config;
mod context_shares;
pub mod envelope;
mod examples;
pub mod gathered;
mod gist;
mod holding;
mod let_go;
mod live_reply;
mod meter;
mod network_context;
pub mod notice;
mod owed;
mod own_runs;
mod post_facts;
mod post_fate;
pub mod post_input;
mod price;
mod public_activity;
mod reading;
mod replies;
pub mod rooms;
pub mod sealed_talk;
mod sessions;
mod state;
mod under_way;
mod usage;
mod wire;

pub use ::program::{BlobId, Principal};
use abi::open::Open;
pub use agents_trait::link::{AGENTS, of as conversation_of, path as conversation_path};
pub use agents_trait::{AskableAgent, LivePost, LiveReply};
pub use asked_with::AskedWith;
pub use body::Body;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use channels::{BoundConversation, ThreadPlace};
pub use config::{Config, Malformed, Pin, ServerTool, Settings, Thinking};
pub use context_shares::{ContextKind, ContextReport, ContextShare, FrameShare, ToolShare};
pub use envelope::{AskedIn, Closed, Envelope, HeardInput, HeardWhy, Named, Spot, Via};
pub use gist::{
    Asked, Gist, GistPart, GistTold, HeardAs, Moment, MomentKind, PostedWith, RefusedCall,
    Settlement, Since, StepsBy, Stretch, WhenNoted, Work, sources,
};
pub use holding::Holding;
pub use identity_role::{AccountNumber, Standing};
pub use let_go::Waited;
pub use live_reply::LiveFeed;
pub use meter::MeterRow;
pub use network_context::ContextPiece;
pub use notice::{
    CallSaid, HarnessNotice, MissingEntry, OWN_NOTE, PromptHunk, RoomRules, ToolOffer,
    UnansweredCall,
};
pub use notifier_trait::Change;
pub use op::Op;
pub use owed::Owed;
pub use own_runs::OwnRun;
pub use pending_trait::Event;
pub use post_facts::{PostDetails, PostFacts, PostTurn};
pub use post_fate::{PostFate, PostHeard};
pub use price::{Cost, ModelPrice, Price};
pub use public_activity::{
    Activity, ActivityState, ActivityTool, Draft, DraftHeld, KeptAtWork, Mark, PostedWork,
    ProviderWait, ToldOfRoom, ToolKind, ToolOf, TurnNow, WorkNow,
};
pub use reading::{quoted, unescaped, unescaped as result_text};
pub use replies::{PartialDelta, Piece, PieceAt, grown_partial, text, text_mut};
pub use rooms::{address_of, of, thread_at};
pub use state::{CONVERSATIONS, Conversations};
pub use store::{PageRequest, PageResponse, PageRows};
pub use under_way::{UnderWay, UnderWayOf, Waiter};
pub use usage::{
    AgentUsageStat, AskedOfAModel, CallsOfATool, FacetName, Paced, PacedSpread, Summed, ThreadHour,
    Timing, ToolTotal, UsageByAgent, UsageCause, UsageEgress, UsageFacet, UsageFacets, UsageHour,
    UsageKind, UsageNames, UsagePace, UsagePage, UsageRecord, UsageStat, UsageStatRow, UsageStats,
    UsageSum, UsageTool, UsageTotal, cause_code, facets, named,
};
pub use wire::{
    CALL_CLOSED_EARLY, CALL_MAY_RUN, EndOf, ReadInput, SYSTEM_CHANGED, SYSTEM_RESTORED,
    context_words, end_told, fold, harness_model, heard_words, json_head, model_changes,
    notice_words, said_in, summary_head, summary_words,
};

pub const PROGRAM: &str = "ducktape-industries/harness";
/// The tab under which the view shows the account provider's own paths.
pub const AI_ACCOUNTS: &str = "accounts";

/// The provider's path in the AI accounts tab. Only this view offers the tab, and it always frames
/// the program in the provider seat. A provider elsewhere still opens its own path.
pub fn in_ai_accounts<'a>(
    agents: Option<&str>,
    serving: Option<&str>,
    provider: &str,
    path: &[&'a str],
) -> Option<Vec<&'a str>> {
    match (agents, serving) {
        (Some(PROGRAM), Some(shown)) if shown == provider => {
            let mut route = vec![AI_ACCOUNTS];
            route.extend_from_slice(path);
            Some(route)
        }
        _ => None,
    }
}

/// What a reader is told in place of the words of a conversation its place does not let them read.
pub const SAID_PRIVATELY: &str =
    "Said in a private conversation, and shown only to the people in it.";
/// What a reader is told an agent does now in such a conversation.
pub const WORKS_PRIVATELY: &str = "working in a private conversation";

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
        "Makes and runs this network's agents. Reach for it when somebody wants an agent of their own, or a change to one (its model, how hard it thinks, what it is told, which rooms it hears), when an agent is silent or costs too much, when every agent should know a rule or have a tool, when something is to be done later, and when a piece of work wants a conversation of its own. An agent is an account whose settings file, kept in files, names its model and holds its prompt; its account, its name and whom it answers are identity's, and the logins that answer its model calls are model's. The guide has the steps of each: ## Make an agent, ## Change an agent, ## What an agent is told, and what it remembers, ## Rules every agent is told, ## An agent's conversations, ## An agent that does not answer, ## Later, and when something happens, ## Tool files."
    )]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        #[tool_op(ends = at_once, description = "Close a conversation, canonical or bound to a place (OpenThread); it stays readable. A coding agent can resume the same talk when that conversation reopens. The agent itself always may; otherwise its manager, for a program agent a member of the owners group (Owners), or, where a program fills the access role, whom the conversation's write list there names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. A reply that closed its own conversation, as by setting its task done, goes on to its end, and Close stops it then; closing one that is closed and at no reply changes nothing, whoever asks. What the conversation still owed goes to another of the agent's, or, for an agent harness doesn't run that keeps no other open (OpenExternal), is owed no more. What the conversation uploaded to blobs as a part or a pack ends with it, once no call of it streams and no run it booked is still to come; an op that waits for a person in approvals does not keep them.", example = examples::close)]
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
        #[tool_op(ends = at_once, description = "Start a fresh conversation for an agent, which becomes its current one. A coding agent starts a new session too. The agent itself always may; otherwise its manager, for a program agent a member of the owners group (Owners), or, where a program fills the access role, whom the agent's conversation list there names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Where its current one is fresh, nothing said in it yet, and runs the model its configuration names now, that one stands and its id is answered. Refused while it has any other current one if its configuration says single_conversation: Renew starts that one afresh. The one that was current closes once what it is doing is over: it stays readable and hears nothing more. Returns the conversation's id.", returns = u64, example = examples::new_thread)]
        NewThread { agent: AccountNumber },
        #[tool_op(ends = at_once, description = "Start a conversation that begins from the agent's current one (its frames, summary included) and becomes current in its place: what the agent hears next goes there, and the one it began from closes once what it is doing is over, stays readable and hears nothing more, so the two never go on side by side. A coding agent starts a separate session with the network record of recent discussions, not a copy of its own memory. Who may is as for NewThread, but that once its manager claims the agent's conversations (ClaimConversations) that row's policy decides the agent's own fork too. Refused for an agent whose configuration says single_conversation. Returns the conversation's id.", returns = u64, example = examples::fork_thread)]
        ForkThread { agent: AccountNumber },
        #[tool_op(ends = at_once, description = "Open a conversation for an agent bound to a place (a chat channel or a thread): what's heard there goes to it, but in a room for the threads another conversation of the agent writes in. Any account; where the agent has one open there already, that one stands and its id is answered. Sent by the agent, one for a thread where another of its conversations talks is refused: that one alone passes it on. In a room another network reads, the first word opens one by itself, and this has the agent answer there what tags nobody. An agent whose configuration says single_conversation already hears every other place in its one conversation, so there it binds nothing and answers that one, opening it if the agent has none. Returns the conversation's id.", returns = u64, example = examples::open_thread)]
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
        #[tool_op(ends = at_once, description = "Kick a conversation that stopped: sent by someone, it also asks again the input a failed step gave up on, but one the model refused, without replenishing an exhausted retry allowance. Use Retry explicitly for exhaustion. Any account may.", example = examples::resume)]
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
        #[tool_op(ends = at_once, description = "Claim who besides an agent itself may act on its conversations: the ownership role records the row as yours, and from then on its policy decides who else starts one (NewThread, OpenExternal, and ForkThread, the agent's own too), closes, renews or binds one (Close, CloseBound, CloseQuiet, Renew, Bind, BindFor), changes the model of one (ChangeModel), and speaks as the agent in one kept outside harness (Record, Ask). Whoever that policy lists may do all of these. Claimed alone the row follows your default in ownership, Only me where you set none; to name somebody, send ownership's LetWrite right after it, in the same request, with this program and the key ClaimKey answers. An agent given another manager leaves the row yours until you Transfer it. The agent's manager only.", example = examples::claim)]
        ClaimConversations { agent: AccountNumber } = 24,
        #[tool_op(ends = at_once, description = "Close a conversation bound to a place, or the current conversation of an agent whose configuration says single_conversation, and open its heir there in one op (a current conversation's heir becomes current): the heir takes over the work under way for it and its unanswered messages and starts with a post naming the one it renews, so the place is never left without one. A turn the old one is at is stopped where the agent is one made elsewhere, whose turns are whole (acp), and the heir answers what it had not. A coding agent resumes the talk of a bound place, but starts a fresh session when renewing its single conversation. The parts and packs the old one uploaded to blobs end with it as Close says, so the heir uploads again what no request or run has named yet. Who may is as for Close; a conversation that is neither is refused and stays as it is, and one closed already answers the heir that took its place, or is refused where it has none. Returns the heir's id.", returns = u64, example = examples::renew)]
        Renew { thread: u64 } = 39,
        #[tool_op(ends = at_once, description = "Explicitly pick up a conversation whose model ask failed (retrying, exhausted or given up) with a fresh initial attempt and three automatic retries, preserving its context: the input a step gave up on is asked again, and a failed idle compaction compacts again. What the model itself refused is no failure to pick up: it is never asked again, and its conversation answers the next input. A conversation still waiting on its model call has that call withdrawn, and its turn asks again. Any account may, as with Resume; closed conversations, inactive agents and conversations neither failed nor waiting on the model cannot be retried. Background Resume does not replenish exhaustion. It asks the model ConversationModels names now. Except for coding agents following their current coding settings, a file edit does not move an open conversation: where FinalErrors says that the provider has no such model, send ChangeModel for this conversation instead, which asks the input again on the new one.", example = examples::retry)]
        Retry { thread: u64 } = 41,
        #[tool_op(
            ends = at_once,
            description = "Request an in-place model change. Who may is as for Close: the agent itself always; otherwise its manager, for a program agent a member of the network's owners group, or, where a program fills the access role, whom the conversation's write list there names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Anyone else asks one of those, or puts this op to one of them through approvals. The expected kept settings prevent stale replacement: refused naming the model the conversation keeps now, or who asked for the change under way. Asking for the settings it keeps already, or for the change under way, changes nothing. A destination provider harness has no route for is refused; the destination is applied at once for a switch between whole-turn providers and otherwise only after its answered turn, and a change that fails leaves the conversation asking on its kept settings. What is chosen here stays, the settings it keeps already too: where the agent's settings name a model for each size of work (sizes), this conversation follows them no more, whatever size its task is said to be, until FollowSize leaves it to them again. The conversation keeps its tools, its history and the work under way for it. Name the destination's model as the provider lists it now (ListModels, then ProviderModels), never from memory: one it does not have fails only once it is asked, after this op, or the approval that ran it, has answered. ModelChange says whether it was applied, so read that before saying it is done.",
            example = examples::change_model
        )]
        ChangeModel {
            thread: u64,
            expected: ModelKept,
            destination: ModelKept,
            compact: bool,
        },
        #[tool_op(
            ends = at_once,
            description = "From the program bound to the egress role only: ordered ready events from one delivered frame of a model reply, preserving tool-action boundaries."
        )]
        StreamedBatch { thread: u64, events: Vec<Event> } = 44,
        #[tool_op(
            ends = at_once,
            description = "Harness's own scheduled run only: runs a tool call in the block after the one that accepted it, while the call is still the one booked (its made height unchanged)."
        )]
        RunCall {
            thread: u64,
            call: String,
            made: u64,
        } = 46,
        #[tool_op(ends = at_once, description = "Bind an open conversation bound to a place to one more place (a chat channel, a thread, or any other resource, such as a task) beside those it has: what's heard there goes to it and it answers there, its manual names every place, Close lets every place go and Renew moves every place to the heir. Once the work at a place added so is over, as a task's is once it is done, the conversation lets go of that place and goes on where it was opened. Who may is as for Close. A place that belongs to another open conversation of the agent, bound there or, for a thread, the first that wrote in it, is passed on by this same op: that one keeps its other places and whatever it waits on, and what it still owes an answer there goes to thread, which hears those messages now, as does work it was given there. Nothing else is told, so Hand thread what was said and decided before. Whoever talks there is talking with that one, so sent from another conversation of the agent it is refused: the one that has the place sends it, or the agent's manager. In a room with people in it one conversation talks, in its threads too, so that they talk with one that knows the talk: it passes on the room, but no single thread to a conversation opened for something else, such as a task, whose words for that room reach the one that talks there by themselves. Refused too for the place a conversation was opened for, which says what that one is called, who reads it and when it ends: Close it first, and thread takes over what it waits on. A conversation that hears the place already, one bound there, an agent's canonical conversation bound to no place or the one conversation of an agent whose configuration says single_conversation, stays bound as it is; but work the agent then gives itself there, as by task's assign, goes on in the canonical one too, and no second conversation opens for it. A room another network reads takes none but a conversation opened there, so that what another one knows never stands before the model as it answers there: any other is refused, whoever sends this, and OpenThread opens one for that room. It takes over the waits of the closed conversation last bound there.", example = examples::bind)]
        Bind { thread: u64, place: Place } = 48,
        #[tool_op(ends = at_once, description = "Open a conversation an agent keeps itself, outside harness: it records its own frames there and what it is forming now (Record), harness shows it beside the conversations it runs, asks no model for it, and writes nothing it hears into it. While an agent harness doesn't run has one open, harness decides that agent's turns too, by the rules of every other agent: each message that gives it the turn stands in Owed until it answers with a key of its own, so a program outside needs no rule of its own of when to answer (the guide's ### Turns of an agent harness doesn't run). place names where it happens as a thread's place does (chat/<channel>), or is empty; topic is its line, or empty. The agent itself, which may be any account; else as for NewThread. Returns the conversation's id.", returns = u64, example = examples::open_external)]
        OpenExternal {
            agent: AccountNumber,
            place: String,
            topic: String,
        } = 50,
        #[tool_op(ends = at_once, description = "Append frames, in order, to a conversation its agent keeps outside harness (OpenExternal), when it holds from frames: posts, turns, refusals, results and notices. Then show what it is forming now, a partial turn as harness shows its own streaming, running; or with forming null, nothing, idle. The agent itself, its manager, or, where a program fills the access role, whom a write list there at its kept key (threads/<n>/kept) or above names; and once its manager claims the agent's conversations (ClaimConversations), only whom that row's policy admits. Refused whole for a conversation harness runs, one closed, one holding other than from frames (the refusal says how many), or a frame of another kind.", example = examples::record)]
        Record {
            thread: u64,
            from: u64,
            bodies: Vec<Body>,
            forming: Option<Partial>,
        },
        #[tool_op(ends = at_once, description = "Ask a provider for the models its accounts reach: model asks a ready account of the provider the harness wire's GET /models, whose list replaces the one ProviderModels read before. Any account may. Returns how many it lists.", returns = u64, example = examples::list_models)]
        ListModels { provider: String } = 55,
        #[tool_op(ends = at_once, description = "Name the files folder the network's context is read from: its context.toml lists sections, each [[section]] with a name and a file (its text) or a folder (one entry per agent, named <account>.md; an agent suspended or retired is left out until it is resumed). Every agent harness runs is told it whole in the system prompt its conversation starts with, or goes on with after a summary, and the lines that changed before its next answer once it changes, waking no one; a folder that goes missing leaves the last context read. Refused for a root that files does not take as a path of a folder in it, / included. An account holding the name harness runs under in programs (programs' Names) sends it, or the validators' vote, which holds that name on a new network: as a vote of the role scheduler, whose Book for this block carries this op to harness.", example = examples::set_context)]
        SetContext { root: String } = 57,
        #[tool_op(ends = at_once, description = "Name a sealed model gateway: an egress service that opens a turn sealed to key (core node-seal), asks model (the model each turn names) on the accounts it holds and seals the answer to the one-time key the turn names, so a conversation kept outside harness asks a model (Ask) with words no node reads. An account holding the name harness runs under in programs (programs' Names) sends it, as for SetContext: a person's device trusts the key a gateway names.", example = examples::set_gateway)]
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
        #[tool_op(
            ends = at_once,
            description = "Name the programs harness tells as a conversation's frames settle: as it compacts, as it closes, and as a closed one still records a frame. Each extension is sent Settled { thread } after its deliver prefix (the tag of its own op that takes it), through the scheduler the block after, so nothing it does runs in a harness frame; what settled is the conversation's own row to read (base, or every frame once closed). The list replaces the one before, whoever named it: ChangeExtensions adds and removes one and leaves the rest. An empty list tells no one. An account holding the name harness runs under in programs (programs' Names) sends it, as for SetContext.",
            example = examples::set_extensions
        )]
        SetExtensions { extensions: Vec<Extension> } = 61,
        #[tool_op(
        ends = at_once,
        description = "Rewrite a prompt file whole as the agent that sends it, one way among any writer's: harness reads the source message itself (as the agent reads it: source's channel is a chat room's id, or any other place as `/<program> <kind> <id>`, like `/ducktape-industries/pages page 17960`, and seq the message there), the rule prompts are rewritten by (the network context's revise.md, or harness's own where the network keeps none) and the file, and a model asked afresh, without the conversation that asked, writes the file's whole new text under that rule; the front matter stays byte for byte, and harness commits it as the sending agent on the snapshot it read, so the file's write list judges it as any write of the agent's own, the commit naming the source, the reason and the model's note. An agent harness runs sends it; a person writes a file with files. model_of names the agent whose model repasses it, the sender if omitted. Refused naming the step (resolve, source, rule, repass, write), or stale if the file changed meanwhile. A file not there yet is written new from an empty text. Each conversation that reads the file is told what changed before its next turn, as for any write. Returns the new snapshot, the snapshot it read as replaced, the body's length before and after, and a note: the model's, which alone the commit names, and below it, for an agent's settings or a file of the network's context, what the answer to a files_write of the new text would say of it, first what of it does nothing as it stands.",
        returns = Revised,
        example = examples::revise
    )]
        Revise {
            path: String,
            source: PromptSource,
            reason: String,
            model_of: Option<u64>,
        } = 63,
        #[tool_op(ends = at_once, description = "As an agent harness runs, from a conversation of yours (thread): open a work conversation of yours bound to a place (a chat channel or thread, or a resource's conversation or a thread in it), whose first input is handoff, the brief thread writes for it. What is heard there goes to it, and so do the answers thread owes there, which it answers from then on. When it closes, thread (or the conversation that took its place) is told, with the topic it set. Refused for a place that belongs to another conversation of yours than this one, bound there or, for a thread, the first that wrote in it, or in a room with people in it the one that talks there, for the place this one was opened for, and for an agent whose configuration says single_conversation, but in a room another network reads. Returns the work conversation's id.", returns = u64, example = examples::open_work)]
        OpenWork {
            thread: u64,
            place: Place,
            handoff: String,
        } = 68,
        #[tool_op(ends = at_once, description = "Close every open conversation bound to a resource's conversation or to a thread in it. Sent by the program the resource names, as it finishes the resource (task, as a task is done), it closes them whatever the bound agents' lists say, but one with something left stays open and lets go of the resource: work given it, the other place it was opened for (a room, say) unless that place's program says the work there is over too, or another resource of the program bound to it since that the program does not say is over; from anyone else, each under Close's own check. A refusal of any refuses them all; none bound changes nothing.", example = examples::close_bound)]
        CloseBound {
            resource: ::resource_trait::Resource,
        },
        #[tool_op(ends = at_once, description = "Does nothing. Which places a resource takes in, harness asks the program the resource names as it hears a message (the `resource` trait's TakenIn), of each program that gave an agent work: a conversation bound to the resource whole then hears what reaches its agent at such a place and posts there as at its own. It stays for programs that said so before they were asked.")]
        #[deprecated(
            note = "say which places a resource takes in as its program is asked (the `resource` trait, TakenIn)"
        )]
        Covers {
            resource: ::resource_trait::Resource,
            place: Place,
            covered: bool,
        } = 74,
        #[tool_op(ends = at_once, description = "From the program a place belongs to only, as itself (task, for a task's conversation): bind an open conversation to that place for account, the account that sent that program the op that binds it. account is judged as Bind judges its sender: the conversation's agent always may; otherwise its manager, for a program agent a member of the owners group, or, where a program fills the access role, whom its rule admits to the write Bind needs (threads/<n>); and once the agent's manager claims its conversations, only whom that row's policy admits. Otherwise as Bind, but that a place another conversation of the agent is bound to is refused, and that an agent's current conversation bound to no place, which stays unbound, carries the place's work from then on as if given it, so none is opened there for the work, and the work's end does not close it.", example = examples::bind_for)]
        BindFor {
            account: AccountNumber,
            thread: u64,
            place: Place,
        } = 77,
        #[tool_op(ends = at_once, description = "As an agent harness runs, from an open conversation of yours (from): hand text to another conversation of yours (to), or to the one that took its place once it closed. It hears the text as a harness notice naming from and the place from was opened bound to, and wakes with it as with anything it hears; while it is asking, the text waits until its turn settles. Sent with answers you owe named in the call's owed, it moves them to that conversation, which answers them from then on; words another conversation wrote for you to say (why=to-say) stay with you. Refused for a conversation of another agent, for from itself, for empty text, for a closed one no conversation took the place of, and for one kept outside harness.", example = examples::hand)]
        Hand { from: u64, to: u64, text: String } = 81,
        #[tool_op(
            ends = at_once,
            description = "From the program in the role workspace only, and only for a tool call this conversation asked it for: an op the command it runs for that call sends as the call's agent, by the prefix harness gave with it. Sent as network_call sends one, it is refused for harness and identity, which keep who an agent is, and kept under that tool call (Carried). Answers what it answered, or why it was refused."
        )]
        Carried {
            thread: u64,
            call: String,
            carried: workspace_trait::Carried,
        } = 84,
        #[tool_op(ends = at_once, description = "As an agent, run by harness or not: mark the messages you owe an answer at a place answered without posting there: each one said at at (a resource's conversation, or a thread in it) whose seq is at most seq, as a post there would, and pass the turn to no one. Nobody hears anything of it, so it is for a message that asks nothing of you: whoever asked you for something is told with a post what came of it. An agent whose tag handed you one of them no longer counts on your answer there, so what it still owes itself is asked of it again. Refused where it would close nothing, naming what you do owe in that conversation: a message said in a thread is owed in that thread, at the address Owed gives it.", example = examples::answered)]
        Answered {
            at: ::resource_trait::Address,
            seq: u64,
        } = 86,
        #[tool_op(ends = at_once, description = "Does nothing. A program gives an agent work by telling the notifications role that its own object concerns the agent as an Assignment: harness opens a conversation of the agent's at that object, as OpenThread would, and starts its turn there, where the agent answers whoever's act gave it, keeps more than a single conversation and hears none of its own there yet. It stays for programs that gave work before they told of it so.")]
        #[deprecated(
            note = "tell the notifications role that the work's object concerns the agent as an Assignment"
        )]
        Give {
            resource: ::resource_trait::Resource,
            agent: AccountNumber,
            by: AccountNumber,
        } = 89,
        #[tool_op(
            ends = at_once,
            description = "From harness itself only, as a conversation comes to rest, once the posts and calls its turn made are heard: tells it so when it carries given work and nothing is left to wake it, once until it hears something new; and tells its agent's current conversation when fewer of the agent's conversations are at work than its settings file keeps (keep_at_work), once until one opens."
        )]
        Rested { thread: u64 } = 92,
        #[tool_op(ends = at_once, description = "Close agent's quiet conversations: each open one opened bound to a place (a task's, a change's, a page's or a room's conversation; never its canonical one, nor one kept outside harness, nor one kept for a talk with the agent alone, as a quickchat is, which goes on however long it rested) whose turn is idle, with no tool call out and no input unseen, and that has not moved since block before (its newest frame, or its opening when it has none, is below before). Each one the sender may close as Close judges it (the agent, its manager, a member of the owners group or, where a program fills the access role, whom the conversation's write list there names, and once claimed only whom the claimed row's policy admits) closes as Close would, its uploaded parts and packs with it; the rest stay open. It reads at most limit of the agent's open conversations a block, newest first, closes at most one of them a block, and books itself for the next block until it has read them all. Refused with a zero limit, and while a close of the same agent's quiet conversations has a booked run still to come; once its booked run has passed without going on, any account may start afresh.", example = examples::close_quiet)]
        CloseQuiet {
            agent: AccountNumber,
            before: u64,
            limit: u64,
        } = 93,
        #[tool_op(ends = at_once, description = "Stop waiting for what one of an agent's calls sent, which a machine that sleeps or is gone may never answer: a stream by its watch, as the call answered it; a tool call still running, by its conversation and id as Calls lists them (a gather ends each of its calls that waits, and each stream it waits for); or a booked run that has started, by its entry. The program that holds it ends it: a command or a build it still runs is stopped, what that command sent is ended too, and the conversation hears that it broke off. A call that waits for any other answer is told at once that harness waits no more, and what it sent may still run. Who may is as for Close. Refused as not_found for what waits for nothing.", example = examples::let_go)]
        LetGo { of: Waited } = 97,
        #[tool_op(
            ends = at_once,
            description = "From the subscriptions role only: an activity announced at an address harness subscribed to. Harness subscribes to the address of the program at the messaging role as it is founded and upgraded, so every post on the network reaches harness here: an activity of kind posted from that program carries the `messaging` trait's borsh Posted as event, and harness decides from it whose move the post passes and delivers it. It subscribes to what concerns the accounts harness acts for at the notifications role's address too. Any other activity changes nothing."
        )]
        Announced(::subscriber_trait::Announcement),
        #[tool_op(ends = at_once, description = "From the program a resource names only, as itself (task, as something linked to a task ends what its owner waits on or asks its owner to look): tell agent what happened there. text is heard from by as a notice at the resource, in agent's conversation that hears the resource's conversation, or in one opened there as for work it is given, which then carries the place as given work, and that conversation wakes. Refused when agent is no active agent harness runs, when it neither hears the place nor gets a conversation there as given work would (it keeps a single conversation, or does not answer by), when that conversation is kept outside harness, when text is empty, and from anyone else, so the sender hears that no one was told.", example = examples::tell)]
        Tell {
            resource: ::resource_trait::Resource,
            agent: AccountNumber,
            by: AccountNumber,
            text: String,
        },
        #[tool_op(ends = at_once, description = "Does nothing. Work an agent was given is taken back as the program that gave it tells the notifications role that it concerns the agent as an Assignment no longer: the conversation that carried it hears so once, unless the agent gave it up itself, and where nobody posts at the work's place any more, it closes. It stays for programs that took work back before they told of it so.")]
        #[deprecated(
            note = "tell the notifications role that the work's object concerns the agent as an Assignment no longer"
        )]
        TakeBack {
            resource: ::resource_trait::Resource,
            agent: AccountNumber,
            by: AccountNumber,
        },
        #[tool_op(ends = at_once, description = "From the scheduler only, right after it ran one of harness's own runs that was refused whole (it trapped, or ran out of fuel, so it kept nothing): ends what waited on that run with why. A tool call fails, a stream breaks off, a conversation's turn gives up as FinalErrors lists it, a manager's report can be booked again, and a run an agent booked ends as failed and wakes its conversation.", example = examples::unran)]
        Unran {
            run: OwnRun,
            refused: scheduler_role::RunRefused,
        },
        #[tool_op(
            ends = at_once,
            description = "End the custody blobs still keeps for harness of the reads it was answered, in harness's own bundles numbered from up to to: a page of them a block, booking itself for the next block until the last. The kernel now ends each answered read's custody itself, so this is for the bundles put before it did; name as to a bundle no later than that, since a read still being answered loses the bytes it waits for. Refused until harness's walk \"reads held by their frames\" has ended, as an older conversation's read has only that bundle until then. An account holding the name harness runs under in programs (programs' Names) sends it, as for SetContext."
        )]
        EndReadCustody { from: u64, to: u64 },
        #[tool_op(
            ends = at_once,
            description = "The next page of what harness' rows from earlier builds need. An upgrade starts it and harness books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account."
        )]
        CarryOn,
        #[tool_op(ends = at_once, description = "From harness's own scheduled run only, which new harness code books at its first run, at block since: wakes the next page of the conversations whose turn, tool call or stream the old code left under way, and books the page after it a block later until every one is woken.", example = examples::pick_up)]
        PickUp { since: u64 },
        #[tool_op(ends = at_once, description = "Let go of the next page of what closed conversations held. A closed conversation's frames stay readable; its requests' parts, what its calls held and its sealed pictures are let go, and the bundles its agent put in blobs ended as the agent, 64 rows a block across every conversation that closed, by harness's own run, which books the next until none is left. So what a close costs a block does not grow with how long the conversation was. Any account may, though nobody needs to: it goes on by itself, and a call by hand does one more page and books the next where a booked run was refused.", example = examples::let_go_closed)]
        LetGoClosed,
        #[tool_op(
            ends = at_once,
            description = "From the program bound to the awaits role only: what came of a call harness sent for an agent, as the start harness gave awaits before the call ran says. An end becomes one message in the conversation that made the call, or in the one that took its work over, else in its agent's main conversation; a first answer that came once new harness code had cut off the run that sent the call closes that call with it."
        )]
        Brought {
            waiter: Waiter,
            agent: AccountNumber,
            brought: awaits_role::CallBrought,
        },
        #[tool_op(ends = at_once, description = "Change which programs harness tells as a conversation's frames settle (SetExtensions says when and how), one by one: each of add joins the list, or takes the place of the deliver prefix kept for its program, and each program of remove leaves it, there or not. Every other program stays as it is. An account holding the name harness runs under in programs (programs' Names) sends it, as for SetContext.", example = examples::change_extensions)]
        ChangeExtensions {
            add: Vec<Extension>,
            remove: Vec<String>,
        },
        #[tool_op(
            ends = at_once,
            description = "From harness itself only: hears what it took down at block height, place in that block, for an agent (a post, a change, work it was given or that is over, that it has room for more), with the copies it has of the files that agent runs by. One heard already is nothing to hear."
        )]
        HearKept { height: u64, place: u64 },
        #[tool_op(ends = at_once, description = "Set what a provider charges for one of its models from a time on, in milliseconds since Unix epoch (0 where it was never another): price is in millionths of a US dollar for a million tokens, input the tokens no cache held, output, cache_read those a cache held and cache_write those put in one for as long as harness's requests ask (an hour at anthropic). source is where the price was read, the provider's own page. The row at that model and time is replaced, and price null takes it off. An hour costs what the newest row from no later than it says, so set a change of price as a row of its own and leave the one before. The row keeps who set it and when. Any account may.", example = examples::set_price)]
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
        #[tool_op(ends = at_once, description = "Answer text back to whoever sends it, and do nothing else: it is posted nowhere and notifies nobody, so it reminds you and no one else (to remind a person, book the post that reaches them), but anyone can read it on chain (Bookings, Frames), so put no secret in it. Booked for later (schedule_run, Book, BookAt), it is how an agent wakes itself with words of its own, such as what to look up and post then. Empty text is refused. Any account may.", returns = String, example = examples::note_to_self)]
        NoteToSelf { text: String },
        #[tool_op(
            ends = at_once,
            description = "From harness itself only: takes a copy of the files that what it took down at block height, place in that block, is heard by, where it has none of them as they are now, then hears it as HearKept does. A file that does not come leaves the hearing to the copy there is. One heard already is nothing to hear."
        )]
        HearOnceRead { height: u64, place: u64 },
        #[tool_op(
            ends = at_once,
            description = "From harness itself only: one of its own runs that no older op stands for. Each does a piece of what would be too much for one run however much a network holds: a page of the answers a conversation at rest owes, the end of one that never came, a page of those told as over, a place that hears that the model refused, a page of the conversations that wait on a provider that answers again, what was said to an agent while it heard nothing, or one program's line in the list every agent's system prompt carries."
        )]
        Own { run: OwnRun },
        #[tool_op(
            ends = at_once,
            description = "From harness itself only, once a run of its own that had begun under message began was refused, at its start or after a wait: ends what waited on that run with why, as Unran does for one the scheduler tells of. The conversation it went on with hears why, and answers the next message."
        )]
        Broke { began: u64, why: String },
        #[tool_op(ends = at_once, description = "As an agent: say no more what another conversation of yours wrote for you to say (heard as why=to-say), where it was said already or is of no use to anybody now. owed is the owed=<n> it was heard with, and only that one is closed. Nobody hears anything of it, the conversation that wrote it neither. Refused for a number that stands for no such words, as once they were said; a message somebody else wrote is Answered's to mark.", example = examples::leave_unsaid)]
        LeaveUnsaid { owed: u64 },
        #[tool_op(ends = at_once, description = "Leave a conversation's model to the kind of its work again, after ChangeModel chose one for it: before its next answer harness asks what kind of work is left in the task it was opened for, and moves it to what its agent's settings name for that size (sizes), or to their own model for a size they name nothing for. Where nobody said a size it keeps the model it has until somebody does. One that nobody chose a model for goes by the size already, and nothing changes. Who may is as for ChangeModel.", example = examples::follow_size)]
        FollowSize { thread: u64 },
        #[tool_op(ends = at_once, description = "Clear what an agent noted in the encrypted direct conversation of one person and it. The person alone. The agent hears at its next turn there that the notes are gone, and what it still writes in a turn under way is not kept.", example = examples::clear_notes)]
        ClearNotes {
            resource: ::resource_trait::Resource,
        },
        #[tool_op(ends = at_once, description = "As an agent's manager: have it say words written beforehand, as its own message at a place, with no model asked. at is the resource and the parts inside it as conversations has them, text what is said there, in markdown, id a new id of yours among what this agent is had to say. Whoever answers them there is answered by the agent, whose conversation then hears its own words beside the answer. Refused where the agent may not post, and for an id it said something under already, so words sent twice are said once. An agent says its own words with its post tool.", example = examples::speak_for)]
        SpeakFor {
            agent: AccountNumber,
            at: ::resource_trait::Address,
            id: String,
            text: String,
        },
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
        resource: ::resource_trait::Resource,
        root: Option<u64>,
    },
    Part {
        at: ::resource_trait::Address,
        root: Option<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BoundPlaces {
    pub opened: Option<Place>,
    pub added: PageResponse<Place>,
}

impl From<::resource_trait::Address> for Place {
    fn from(at: ::resource_trait::Address) -> Place {
        let root = at.thread();
        Place::of(at, root)
    }
}

const THREAD_ROOT: char = '\u{1f}';
const CHAT_PLACES: &str = "chat";

impl Place {
    pub fn of(at: ::resource_trait::Address, root: Option<u64>) -> Place {
        let anchor = at.timeline().to_vec();
        let channel = (anchor.is_empty())
            .then(|| crate::rooms::id_of(&at.resource).map(str::to_owned))
            .flatten();
        match (channel, root) {
            (Some(channel), Some(root)) => Place::Thread { channel, root },
            (Some(channel), None) => Place::Channel { channel },
            (None, root) if anchor.is_empty() => Place::Resource {
                resource: at.resource,
                root,
            },
            (None, root) => Place::Part {
                at: ::resource_trait::Address::at(at.resource, anchor),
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
        Some(Place::of(::resource_trait::Address::of_root_key(at)?, root))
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
                crate::rooms::of(&::resource_trait::Address::of(resource.clone()))
            }
            Place::Part { at, .. } => crate::rooms::of(at),
        }
    }

    pub fn settled(&self) -> Place {
        let (at, root) = match self {
            Place::Channel { .. } | Place::Thread { .. } => return self.clone(),
            Place::Resource { resource, root } => {
                (::resource_trait::Address::of(resource.clone()), *root)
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

    pub fn resource(&self) -> ::resource_trait::Resource {
        match self {
            Place::Channel { channel } | Place::Thread { channel, .. } => {
                crate::rooms::room(channel)
            }
            Place::Resource { resource, .. } => resource.clone(),
            Place::Part { at, .. } => at.resource.clone(),
        }
    }

    pub fn address(&self) -> ::resource_trait::Address {
        match self {
            Place::Part { at, .. } => at.clone(),
            _ => ::resource_trait::Address::of(self.resource()),
        }
    }

    /// Its address, with its thread in it.
    pub fn threaded(&self) -> ::resource_trait::Address {
        self.address().threaded(self.root())
    }

    pub fn is_a_room(&self) -> bool {
        matches!(self, Place::Channel { .. } | Place::Thread { .. })
    }

    pub fn thread_address(&self, thread: Option<u64>) -> ::resource_trait::Address {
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
                    crate::rooms::program_now(&resource.program, None),
                    resource.kind,
                    resource.id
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
                    crate::rooms::program_now(&resource.program, None),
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
                "the agent's configuration {path} names no provider: add a line like provider = \"ducktape-industries/model-adapter-anthropic\""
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
            Body::Harness {
                notice: HarnessNotice::SaidByAnother { .. } | HarnessNotice::HandedOn { .. },
            } => false,
            _ => self.role() == Some(Role::User),
        }
    }

    pub fn is_a_turn_that_goes_on_in_a_later_frame(&self) -> bool {
        match self {
            Body::Turn { stop, usage, .. } => *stop == Stop::Pause && !usage.is_counted(),
            _ => false,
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
        let of = model_wire::result_of(call, tool, asked, failed);
        format!("{of}\n{text}")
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

impl Usage {
    /// A model reads something at every call, so all zero is a count nobody told.
    pub fn is_counted(&self) -> bool {
        *self != Usage::default()
    }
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

/// Whose next turn `Serving` is asked about.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum ServingOf {
    /// an agent's, asked something new
    Agent(AccountNumber),
    /// one conversation's, asked on: it may go on where no new one begins, and the other way about
    Conversation(u64),
}

/// Whether a turn would be answered if it were asked now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Serving {
    /// How many may take its turn at once: the ready accounts of its provider that may answer it, or 1 for
    /// a program that does its turns itself.
    pub ready: u64,
    /// Why nobody takes it, in the words of the program that would, shown as they are. None where one does,
    /// and where one will by itself, as when a limit is over.
    pub held: Option<String>,
    /// What people call the provider whose accounts answer it. None where no account is asked.
    pub accounts_of: Option<String>,
    /// Whether that provider answers nobody for want of an account: one to add, or one to put back in use.
    /// Where it is false, `held` says what mends it.
    pub lacks_an_account: bool,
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
    /// The provider's own name for the account's organization, which only turns from while harness still
    /// read one provider's header for it carry.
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
    #[tool_query(description = "What harness resolves for an agent: its manager, standing, config path, the config and its model or what is wrong with them, and its current conversation. It says that harness can run the agent, not that its model answers: for one that stays silent, FinalErrors has what its provider said; Retry asks again and ChangeModel moves an open conversation to another model. A coding agent takes a new coding provider from its settings on the next turn unless ChangeModel chose for that conversation. The config holds the keys harness routes on; Settings answers every key the configuration file sets.", example = examples::agent)]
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
    #[tool_query(description = "A conversation's frames in order: posts heard, turns with what the model said and its tool calls, results, notices. Long frames end a page early, so it may hold fewer than asked for and still have next. What was said in a private conversation (a direct room, a quickchat), and what the agent says and does for it, is told to its people and to the agent alone: anyone else is answered every frame, with one line in place of its words. So is an agent for what the model refused for good, since the agent's own model would refuse it as well: only a person reads that whole.", example = examples::frames)]
    Frames { thread: u64, page: PageRequest },
    #[ask(Reply::Held(Vec<Body>))]
    #[tool_query(description = "The inputs a conversation holds behind its running loop. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::held)]
    Held { thread: u64 },
    #[ask(Reply::Calls(PageResponse<CallRow>))]
    #[tool_query(description = "A conversation's tool calls with their state. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::calls)]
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
    #[tool_query(description = "The reply a model is streaming into a conversation now, or null. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::partial)]
    Partial { thread: u64 },
    /// the line the thread's agent last set with `thread_topic`, if it set one
    #[ask(Reply::Topic(Option<String>))]
    #[tool_query(description = "The line a conversation's agent last set with thread_topic, or null. Null too for a reader who may not read the private conversation (a direct room, a quickchat) it was set in.", example = examples::topic)]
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
    #[tool_query(description = "A conversation's frames from seq from on. Long frames end a page early, so it may hold fewer than asked for and still have next. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::frames_from)]
    FramesFrom {
        thread: u64,
        from: u64,
        page: PageRequest,
    },
    #[ask(Reply::Call(Option<CallRow>))]
    #[tool_query(description = "One tool call of a conversation, by its id, or null. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::call)]
    Call { thread: u64, call: String },
    #[ask(Reply::Bookings(PageResponse<Booking>))]
    #[tool_query(description = "The runs an agent booked. One booked for a time (BookAt) that waits still has the block it was booked in as its height: BookedFor says its time. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::bookings)]
    Bookings {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Booking(Option<Booking>))]
    #[tool_query(description = "One booked run by entry, and what it did once it ran, or null. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::booking)]
    Booking { entry: u64 },
    #[ask(Reply::Agent(Option<AgentSetup>))]
    #[tool_query(description = "Agent, with the system prompt left out: what a list of agents needs of each.", example = examples::card)]
    Card { agent: AccountNumber } = 25,
    #[ask(Reply::Route(Option<Route>))]
    #[tool_query(description = "The service and account a conversation's model calls go to, or null.", example = examples::route)]
    Route { thread: u64 } = 27,
    #[ask(Reply::Routes(PageResponse<Routed>))]
    #[tool_query(description = "Every conversation's route, some conversations a page: one with no route is passed over, so a page may hold few or none and still have next.", example = examples::routes)]
    Routes { page: PageRequest },
    #[ask(Reply::Answerers(PageResponse<Answerer>))]
    #[tool_query(description = "Which service and account answered each turn and summary of a conversation, newest first, and whether it moved there.", example = examples::answerers)]
    Answerers { thread: u64, page: PageRequest },
    #[ask(Reply::Wakes(Vec<Wake>))]
    #[tool_query(description = "What will wake a conversation again (an unseen input harness will ask the model with, a turn, open calls, a call in flight, a retry, a settle window, work of its calls that goes on, a stream, a booking, an agent it handed the turn to by a tag, whose answer hands it back, until that agent answered or stopped acting); none means nothing will.", example = examples::wakes)]
    Wakes { thread: u64 },
    #[ask(Reply::AgentTools(AgentTools))]
    #[tool_query(description = "Every tool an agent gets on its next model call, each with where it comes from (harness's own, a tool file's path and the snapshot it was read at, or a program that runs and the code it brings the tool with), the tool files another of the same name takes the place of (the agent's own first, then a shared one, then a program's), and why each tool file left out does not load. Where its settings say light, only the tools they name, and why each other name has none.", example = examples::agent_tools)]
    AgentTools { agent: AccountNumber },
    #[ask(Reply::Cards(PageResponse<AgentCard>))]
    #[tool_query(description = "Every agent harness runs, as a list of agents draws each: its setup without the system prompt, how many conversations it has open and closed, when one last moved, its newest and each open one asking with their topics, and how many accounts model holds ready for its provider.", example = examples::cards)]
    Cards { page: PageRequest },
    #[ask(Reply::FinalErrors(PageResponse<FinalError>))]
    #[tool_query(description = "An agent's conversations whose model asks go unanswered: each input that ends in a final error, and each busy retry once its backoff reaches egress's wait for one request, with its newest error, that error's notice frame, the block the run of them began, and how many came in a row. An input the model itself refused is not among them: whoever waits for it is told that no answer is coming, nothing is left to ask again, and its conversation answers the next. A conversation leaves the list at its next answered turn or once it is closed. For every agent at once: AllFinalErrors.", example = examples::final_errors)]
    FinalErrors {
        agent: AccountNumber,
        page: PageRequest,
    } = 35,
    #[ask(Reply::Conversations(PageResponse<Conversation>))]
    #[tool_query(description = "An agent's conversations, newest first, each with its topic and its token and cost tally as harness keeps it, in one read; a conversation an upgrade has not tallied yet answers null.", example = examples::conversations)]
    Conversations {
        agent: AccountNumber,
        page: PageRequest,
    } = 37,
    #[ask(Reply::Agent(Option<AgentSetup>))]
    #[tool_query(description = "Card, as one conversation runs it: its agent's setup without the system prompt, with the model, max_tokens, thinking, compact_at, provider and service for its next turn (last kept, if closed) laid over the agent's front matter, and that model's route and window; null for no such conversation.", example = examples::thread_card)]
    ThreadCard { thread: u64 } = 42,
    #[ask(Reply::ConversationModels(PageResponse<ConversationModel>))]
    #[tool_query(description = "An agent's conversations, newest first, each with the model settings it uses (model, max_tokens, thinking, compact_at, provider, service) and the window harness learned for that model; kept is null for one that keeps none yet, which runs on its agent's front matter.", example = examples::conversation_models)]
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
    #[ask(Reply::PostedWork(PageResponse<PostedWork>))]
    #[tool_query(description = "Current public work and its latest successful post identity in one chat place: thinking, asking its model again or the current running tool, and public answer text. Only conversations in the middle of a turn in this channel and optional thread are selected before paging; no private model text, tool inputs or results.", example = examples::posted_work)]
    PostedWork {
        channel: String,
        thread: Option<u64>,
        page: PageRequest,
    } = 50,
    #[ask(bytes)]
    #[tool_query(description = "One read tool call of a conversation, run as a read: harness asks `$reads` for it, so the member the epoch assigns runs the tool off the block path. It answers the call's result text JSON-escaped (what goes between the quotes of a JSON string) as plain UTF-8 bytes, not as a Reply, so the blob the member puts of it is a request part as it stands; a read the tool refuses answers that refusal.", example = examples::tool)]
    Tool { thread: u64, call: String } = 52,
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
    #[ask(Reply::ThreadPlaces(PageResponse<ThreadPlace>))]
    #[tool_query(description = "For each conversation named, its agent and the chat channel it was opened bound to (null for one opened unbound, such as an agent's canonical conversation), a page at a time; a conversation that does not exist is left out. Anyone may.", example = examples::thread_places)]
    ThreadPlaces {
        conversations: Vec<u64>,
        page: PageRequest,
    } = 66,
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
    #[ask(Reply::Owners(Option<::ownership_role::GroupId>))]
    #[tool_query(
        description = "The ownership group whose members, as ownership's GroupWith answers at each op, close, renew, bind and start a program agent's conversations (Close, Renew, Bind, BindFor's account, NewThread, ForkThread, OpenExternal) as its manager does, whatever a list at its keys says; a kept conversation's Record and Ask stay its owner's. It is the network's owners (ownership's Owners); null while ownership names none. Anyone may."
    )]
    Owners = 80,
    #[ask(Reply::AgentCard(Option<Box<AgentCard>>))]
    #[tool_query(description = "One agent as a list of agents draws it, the card `Cards` pages through: its setup without the system prompt, how many conversations it has open and closed, when one last moved, its newest and each open one asking with their topics, and how many accounts model holds ready for its provider; null for an account that is no agent harness runs.", example = examples::agent_card)]
    AgentCard { agent: AccountNumber },
    #[ask(Reply::BoundPlaces(Option<BoundPlaces>))]
    #[tool_query(description = "Every place a conversation is bound to: the place it was opened bound to (null for one opened unbound, such as an agent's canonical conversation) and a page of the places Bind and BindFor added since, each keyed as harness hears it. null for a conversation that does not exist. Anyone may.", example = examples::bound_places)]
    BoundPlaces {
        conversation: u64,
        page: PageRequest,
    } = 83,
    #[ask(Reply::Marks(PageResponse<Mark>))]
    #[tool_query(description = "Who is in the middle of a turn at one conversation, or stopped there with what it was asked unanswered, in it or in any thread under it, each such conversation's agent, the place it answers and whether it is preparing, asking its model again after an ask that failed, running a tool, writing a post or stopped, which Retry asks again. A block that only grows a post's text moves none of them.", example = examples::marks)]
    Marks {
        at: ::resource_trait::Address,
        page: PageRequest,
    } = 85,
    #[ask(Reply::Marks(PageResponse<Mark>))]
    #[tool_query(description = "Marks's rows for the parts of one resource: who is in the middle of a turn or stopped at each part, every part at once, in part order.", example = examples::marks_in_parts)]
    MarksInParts {
        resource: ::resource_trait::Resource,
        page: PageRequest,
    } = 87,
    #[ask(Reply::PartialSince(Option<PartialDelta>))]
    #[tool_query(description = "The reply a model is streaming into a conversation after what a reader holds: the reply's number, its head without text and a page of the text pieces after after, each block's first piece marked starts; every piece when after is null or names an earlier reply. grown_partial folds an answer onto what the reader holds. null when no reply streams, and to whoever may not read what one says, such as work asked in a private conversation: ReplyForming says which of the two it is.", example = examples::partial_since)]
    PartialSince {
        thread: u64,
        after: Option<PieceAt>,
        page: PageRequest,
    },
    #[ask(Reply::Askable(PageResponse<AskableAgent>))]
    #[tool_query(description = "The agents harness runs that an account may ask, in account order, a page at a time: each active agent whose script calls harness, that identity says hears the account (Hears, the rule harness delivers by) and that the account does not block, with its name. What a person chooses whom to ask from, such as a quickchat's agent. Anyone may.", example = examples::askable)]
    Askable {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Carried(PageResponse<CarriedOp>))]
    #[tool_query(
        description = "The ops the command of a tool call (thread and call) sent as its agent from the computer it ran on, oldest first, a page at a time: each one's block, the call as the program in the role workspace numbers it, its program and op, and what it answered or why it was refused. Anyone may. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::carried
    )]
    Carried {
        thread: u64,
        call: String,
        page: PageRequest,
    },
    #[ask(Reply::Owed(PageResponse<Owed>))]
    #[tool_query(description = "The answers an agent owes, whether harness runs it or it keeps a conversation of its own (OpenExternal), a page at a time in the order the messages were said at each place: each message that gave it the turn and that it has not answered where it was said, by its record number (the owed=<n> its heard input names, where harness runs it), with the address it was said at, its seq, its message_id and who said it. What it asks is in the message itself: chat_messages or chat_thread reads it by its seq, conversations' MessageById by its message_id. Words another conversation of the agent wrote for it to say are among them, with the agent as author and seq 0, since they are no message yet. Anyone may.", example = examples::owed)]
    Owed {
        agent: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::PostDetails(PageResponse<PostDetails>))]
    #[tool_query(description = "Who wrote each of the messages asked, by its message id: its conversation and tool call, the model, usage and context of the turn it was written in, and the thinking effort requested, a page at a time. Off is explicit; null means no recorded setting, including older or unfinished answers. Unknown posts are omitted. Anyone may read.", example = examples::post_details)]
    PostDetails {
        messages: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::Settings(Option<Settings>))]
    #[tool_query(description = "Every key an agent's settings file (its configuration's TOML front matter) sets but keep_at_work, which KeptAtWork answers, light and tools, whose tools AgentTools answers, and sizes, the other models it names for work of each size, which the file itself says (Agent names its path), as the file reads at the head, each key it leaves out at its default. The guide's section The settings file says what each key does and takes. null for an account harness runs no agent for, or a file that does not read as settings (Agent says why). Anyone may.", example = examples::settings)]
    Settings { agent: AccountNumber },
    #[ask(Reply::BoundHere(PageResponse<BoundConversation>))]
    #[tool_query(description = "Every open conversation, of any agent, bound to one place (a chat room, or any resource's conversation such as a task's), by conversation, each with its agent, what it is asking, the block it opened at, the time of its last activity, the model it keeps (null until a turn keeps one) and what it waits for (the newest work of its calls that goes on, else its model where that is asked again later, or null): what works there and what rests, a page at a time. asking is idle only where the conversation is not at work, as AtWork says it: one whose model is asked nothing while its calls run, or while a command or build of a turn that is over still streams, answers running. A conversation leaves the list as it closes. Anyone may.", example = examples::bound_here)]
    BoundHere {
        at: ::resource_trait::Address,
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
    #[tool_query(description = "Usage sums named one by one: for each, an agent, one facet (all its records, or those of one model, tool, egress service and method, failure reason or conversation) and the milliseconds since Unix epoch [from,to) whose UTC hours it is summed over. Answers one row for each sum in the order asked, equal to the row UsageStats answers for that facet over those hours; a facet with no records there answers a stat of zeros. spreads and complete read as UsageStats reads them, a page at a time. A reader that holds usage sums is sent again only the ones that moved. Anyone may.", example = examples::usage_sums)]
    UsageSums {
        sums: Vec<UsageSum>,
        spreads: Option<bool>,
        page: PageRequest,
    },
    #[ask(Reply::Agents(PageRows<AccountNumber>))]
    #[tool_query(description = "Which accounts are agents: each one whose script calls harness, and each one harness keeps an external agent's conversations for, by number alone, a page at a time. AgentCard draws one of them and Cards draws them all; this moves only when an agent is made or taken back. Setups answers how each is set up beside it, and AgentNow what one does now. To find one by its name, ask identity's Find (network_accounts). Anyone may.", example = examples::agents)]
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
    #[tool_query(description = "What each conversation asked is doing in its current turn, in conversation order: how many tools it has called, what the one it called last does, in the words its tool gives itself (a tool file's `doing`, or what its workspace or compute step does) or by its name when it gives none, and the kind of act that tool's call is, read off what the tool sends: looks (it only reads), writes (it changes something) or runs (it runs work on a computer), and null for a tool that is none of them, such as gather, and the name of the icon its tool says for itself, null for one that says none. One whose turn is over while a call it made still streams answers what that call does, with tools 0. One whose agent works on a computer of its own that has not taken the turn yet, as while that computer is off, says is_on_its_way, with tools 0, and in computer what that one is called, null where more than one may take it. Any other that has called no tool this turn and has none streaming is left out. Anyone may. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::turns_now)]
    TurnsNow { conversations: Vec<u64> },
    #[ask(Reply::Drafts(Vec<Open<Draft>>))]
    #[tool_query(description = "The post each conversation asked is writing, as Working shows it, without the part of its text the reader holds: in conversation order, the place it answers, the id of the message it becomes once posted, and its text from byte from on. Name the message and how many bytes of its text are held: from is that many when the post is still the one held, and 0 when it is another or nothing is held. may_give_way says that the text is what its agent's turn would end on and the turn goes on, so that other words, under a message of their own, may yet take its place there: the agent has said it only once it may not. Such words are answered through a step or a call that comes behind them, until the next ones do. A conversation writing no post is left out. Anyone may. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::drafts)]
    Drafts { held: Vec<DraftHeld> },
    #[ask(Reply::HeldInputs(PageRows<Body>))]
    #[tool_query(description = "The inputs a conversation holds behind its running loop, in the order they came, a page at a time. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::held_inputs)]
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
    #[tool_query(description = "A conversation's frames from seq from on as a person follows its work, a page at a time: who said what to it, why it reached it, where it could answer and how an owed answer ended where known, each call it made in the words its tool gives itself with the kind of act it is, what it posted and where, the names of attached files and which questions it named as answered (a refused post remains a call, not a message), when it reacted to a message or marked one answered (nodded: an emoji is a reaction only, no emoji means marked answered), where a turn ended with nothing it called left to answer and the words it ended on, which calls came back, ended badly or were refused, the duck:// links a call that writes answered, and what reached it that nobody said (noticed: work it started ended, a run it booked ran, a reminder; summed_up). No tool input or private model text. Of a tool result only the reason a stream ended badly (up to 1,000 characters per part) and links; a booked run tells what it returned; what it does for its own affairs (its topic and bookings) and the rules and tools it is told are left out, so a frame may tell nothing. FramesFrom answers the same frames whole. Long frames end a page early, so it may hold fewer than asked for and still have next. Anyone may. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::gists)]
    Gists {
        thread: u64,
        from: u64,
        page: PageRequest,
    },
    #[ask(bytes)]
    #[tool_query(description = "What a program answers a query the command of a bash call asks while it runs, read as the agent whose call it is: call is the open call of the program in the role workspace, and query is written as network_query writes one. harness gives that program the prefix of this query with the call, and answers it with the bytes of the workspace trait's CarriedAnswer, not with a Reply. Only the node that call runs on may ask, by its own key, and only until the call ends; that key signs for every program placed on the node, so each of them may.", example = examples::command_reads)]
    CommandReads { read: workspace_trait::CarriedQuery },
    #[ask(Reply::GistsBetween(PageRows<(u32, Open<Gist>)>))]
    #[tool_query(description = "What led to each post named, as Gists tells a frame: for each stretch in the order asked, its number from 0 with the gists of its conversation's frames, newest first, from the frame that made the post to (or from where the conversation stands now, when to is null) back to where since begins it: the frame of the earlier post it names (the time that post was made, where another conversation made it), or the first frame at or after a time in ms, a page at a time. A frame that makes calls also tells how each ended, as far as that is known now, where the frame that says so came after the stretch. A stretch whose post is not one of that conversation's answers nothing. Anyone may. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::gists_between)]
    GistsBetween {
        stretches: Vec<Stretch>,
        page: PageRequest,
    },
    #[ask(Reply::AtWork(PageRows<Open<WorkNow>>))]
    #[tool_query(description = "Who works now, of every agent: each open conversation whose model is being asked or whose calls run, and each whose turn is over while a call it made still streams (a command, a build), by agent and newest first, a page at a time, with the place it is bound to, the topic its agent set and the message that last asked its agent for something (who wrote it, where it stands and its thread), so a reader names work that is bound to nothing with a name by the words that gave it. TurnsNow says what each is doing. A conversation whose calls only wait for the end of work they started, or for a time at which its model is asked again, is not at work. It names no step of a turn, so it moves only as work begins, ends, is asked for or is named anew: a reader that shows who works keeps this one answer current instead of Conversing for each agent. Anyone may.", example = examples::at_work)]
    AtWork { page: PageRequest },
    #[ask(Reply::KeptAtWork(Option<Open<KeptAtWork>>))]
    #[tool_query(description = "How many of its conversations an agent keeps at work: the number its settings file sets (keep_at_work, null for none, a key Settings leaves out), how many have work in hand now, and, once its current conversation was told that fewer have, which one was told and at what block, until a conversation of the agent opens. One has work in hand while its model is asked or is to be asked again, its calls run or a call it made still streams; one that only waits for an event has none. null for an account that is no agent harness runs. Anyone may.", example = examples::kept_at_work)]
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
    #[tool_query(description = "What a person follows a conversation by, newest first and a page at a time: the frames in which somebody said something to it (asked), it posted, reacted or marked a message answered (posted), a call of it that writes answered duck:// links (made), a call of it was refused or a command of it ended badly (refused, with what each did and why), its turn ended on words it said nowhere else (ended) or something reached it that nobody said (news: work it started ended, a run it booked ran, a reminder, a call harness could not make), each told as Gists tells it, with its time and whether it came while a turn went on. work is what it did from there to the next moment of the kinds asked for, or until now: its calls by kind, what it thought in words or wrote beside its calls, what was refused or ended badly, and when the last of it was done; Gists reads the frames of it, those from this seq up to the next moment's. StepsAt says how many steps it had taken by one. kinds names the kinds wanted, every one where it names none. A post that was refused is told as refused alone, so a page may hold fewer than asked for and still have next. Read this in place of Gists for what a long conversation comes to: it reads those frames and no others. not_yet, never an empty page, for a conversation whose older frames harness has still to note, which it does by itself after an upgrade; Gists reads those meanwhile, and where only the news and the work are still to be noted, work is null and the other kinds are answered. Anyone may. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::moments)]
    Moments {
        thread: u64,
        kinds: Vec<MomentKind>,
        page: PageRequest,
    },
    #[ask(Reply::StepsAt(WhenNoted<Vec<Open<StepsBy>>>))]
    #[tool_query(description = "How far a conversation had come by each of these times in ms, in the order asked: how many steps it had taken and the last frame by then that took one (0 before its first): one call it made is a step, a refused one too, each call of a gather by itself, and what it does for its own affairs (its topic and bookings) is none. The steps between two times are the difference of their two counts, and lie in the frames after the one's and up to the other's, which Gists reads. not_yet, never a count that leaves some out, for a conversation whose older frames harness has still to note, which it does by itself after an upgrade. Anyone may.", example = examples::steps_at)]
    StepsAt { thread: u64, times: Vec<u64> },
    #[ask(Reply::CallEnd(WhenNoted<Option<Frame>>))]
    #[tool_query(description = "The frame that says how one tool call of a conversation ended, by the call's id: what came back, or why it was refused. A call that streams or was answered late ends many frames after the one that made it, and this finds that frame at once. Null for a call that has not ended or is not there, and for a good end harness kept quiet, which Call's state tells; not_yet where the frame may be among older ones harness has still to note, which it does by itself after an upgrade. Anyone may. Of work asked in a private conversation, anyone but its people and the agent is told as Frames says.", example = examples::call_end)]
    CallEnd { thread: u64, call: String },
    #[ask(Reply::LinkGlances(::store::glance::Glances))]
    #[tool_query(description = "What stands now, for whoever reads it, at what a reader's links name, a page at a time: with an empty path, the agents at work, as AtWork says who works, as the few words that fit beside this program's name, whether a person's hand is wanted (due), something goes on (works) or neither (rests), and the accounts the words count; null for every other path and when there is nothing to say. An omitted limit returns one reference.", example = examples::link_glances)]
    LinkGlances(::store::glance::LinkGlances),
    #[ask(Reply::ClaimKey(Vec<u8>))]
    #[tool_query(description = "The key ownership knows an agent's conversations by once its manager claims them (ClaimConversations): ownership's LetWrite lets somebody act on them or stops letting them, and its Rule says whom it lets. It is the same before the claim and after, so one request can hold both. Anyone may.", example = examples::claim_key)]
    ClaimKey { agent: AccountNumber },
    #[ask(Reply::ToolKinds(Vec<Open<ToolOf>>))]
    #[tool_query(description = "What an agent can do: every tool it gets on its next model call, by name and in the order of AgentTools, each with the kind of act a call of it is: looks (it only reads), writes (it changes something, as the agent) or runs (it runs work on a computer), and null for a tool that is none of them, such as gather. A tool file's or a program's tool is of the strongest kind among its steps. AgentTools says where each comes from, and why a tool file left out does not load. Anyone may.", example = examples::tool_kinds)]
    ToolKinds { agent: AccountNumber },
    #[ask(Reply::WorkOf(PageRows<Open<WorkNow>>))]
    #[tool_query(description = "What each conversation named works on, told as AtWork tells it but in the order named, at work now or not: the place it is bound to, the topic its agent set and the message that last asked its agent for something, a page at a time. It moves only as one of those named is asked for something, named anew or closed, so a reader that shows the conversations of one place (Marks) keeps this one answer current to name their work, instead of AtWork, which moves as any agent of the network begins or ends. A conversation that is closed or does not exist is left out. Anyone may.", example = examples::work_of)]
    WorkOf {
        conversations: Vec<u64>,
        page: PageRequest,
    },
    #[ask(Reply::AskedWith(Option<Open<AskedWith>>))]
    #[tool_query(description = "What the agent knew as it gave one answer: the words the model was asked with ahead of the conversation itself, which are its system prompt (its settings file's words, what the network's programs are and do, what the network tells every agent) and its tools, as the JSON text the request opened with. seq is the frame of the answer, a turn's or a summary's; the text is told a stretch at a time from the byte offset, next being where to go on. since is the conversation's newest frame as it was first asked with these same words, so answers that say one since were given the same. A change of the system prompt or of the tools since the last summary is told in the conversation instead, as a frame before the answer. It is kept for good, open or closed. Null for a frame that is no answer, and for an answer harness has this of nowhere: one asked for outside harness, or given before it kept this. Anyone may.", example = examples::asked_with)]
    AskedWith { thread: u64, seq: u64, offset: u64 },
    #[ask(Reply::UsageStretches(PageRows<UsageHour>))]
    #[tool_query(description = "Reported model tokens summed per agent and model over stretches of step milliseconds (a whole number of hours; a day is 86400000) counted from the hour of from, over the hours that meet [from,to) in milliseconds since Unix epoch (2027-01-01T00:00Z is 1798761600000), oldest stretch first: what UsageHours answers in fewer rows, for more hours than are worth reading one by one, such as a month by the day. From a reader's own midnight a stretch of a day is that reader's day. hour is the first hour of its stretch in which the agent used the model; where a price of the model (Prices) begins inside a stretch, its hours from then on are a row of their own, so the price that held at hour is what all of a row costs. The limit counts stretches, and none is split over two pages. It says no block, so an answer about hours that are over never moves. Anyone may.", example = examples::usage_stretches)]
    UsageStretches {
        from: u64,
        to: u64,
        step: u64,
        page: PageRequest,
    },
    #[ask(Reply::WaitsOnProvider(Vec<Open<ProviderWait>>))]
    #[tool_query(description = "Which of the conversations asked wait for an account of their provider, in conversation order, each with the provider: its model ask failed and is asked again with nothing landed of its reply yet, or model holds it and has named it to no node. One with some of its reply landed, or that asks nothing, is left out. So is one whose agent works on a computer of its own, asked by another program than model: it waits for no account, and while it waits for that computer TurnsNow says is_on_its_way. A reply in words alone lands as it ends, so whoever hears one form (LiveFeeds) knows sooner that it is answered. Model's Standstill says why no account of that provider answers and what ends it, and answers null while one still may; the ask goes on by itself once one can, so nobody asks the agent again. Anyone may.", example = examples::waits_on_provider)]
    WaitsOnProvider { conversations: Vec<u64> },
    #[ask(Reply::LiveFeeds(Vec<Open<LiveFeed>>))]
    #[tool_query(description = "Where the reply each conversation asked is writing is heard as it forms, in the order asked: the lane, the node and what to ask it there, as a view's lane.follow takes them (LiveReply reads what comes), and the reply's number, as PartialSince answers it. One writing no reply, or whose reply nobody hears, is left out. The node lets in whom the reply's place lets read it. What is heard is only for eyes: the finished reply is the chain's. Anyone may.", example = examples::live_feeds)]
    LiveFeeds { conversations: Vec<u64> },
    #[ask(Reply::ReplyForming(Option<u64>))]
    #[tool_query(description = "The number of the reply a conversation is writing now, as PartialSince counts them, and none of its words, so it is told of private work too. Every reply before it is over, and what became of each is in Frames. null while none is written, so all of them are over. PartialSince answers null as well for a reply whose words the asker may not read: ask this before you take one to have ended. Anyone may.", example = examples::reply_forming)]
    ReplyForming { thread: u64 },
    #[ask(Reply::UsageTotals(PageRows<Open<UsageTotal>>))]
    #[tool_query(description = "All there has been of each AI model since harness began to count it, by the model's name, a page at a time: how many answers it gave, how many asks of it brought none (each try counted), its tokens, how long the timed answers took together (took_us, microseconds) and how many of them took how long (took): a list of [bucket, count], where bucket n is of at most 2^(n/8) microseconds and of more than the bucket before it, so 184 is up to 8.4 seconds. Each only grows, so what came between two times is the difference of two reads, which metrics keeps: ask its figures for how one went, as model-time, and model-time@95 for what 95 of 100 answers stayed under. Of a span you name, per agent, ask usage_stats. Anyone may.", example = examples::usage_totals)]
    UsageTotals { page: PageRequest },
    #[ask(bytes)]
    #[tool_query(description = "What one program finds of the texts a call of network_search looks for, as JSON, read as the agent whose call it is. harness asks it for that call, one of these a program, so that a program that answers slowly or not at all is told apart from the others. Nobody else needs it: network_search gives the whole answer, and links_found of the program itself the pages after it.", example = examples::searched)]
    Searched {
        thread: u64,
        call: String,
        program: String,
        part: SearchPart,
    },
    #[ask(Reply::PostFates(Vec<Open<PostFate>>))]
    #[tool_query(description = "What became of posts heard as their agent wrote them, in the order asked, all told of one block: whoever shows such words asks this, and only this, whether to go on showing them. Name each by its message and by the feed it was heard at, as LiveFeeds answered it, or null where Drafts or PostedWork told of it. Forms: it may still become its message, or stands until other words of its agent take its place (Drafts' may_give_way). Posted: it is that message, which conversations' MessageById answers; where that still answers null, the message is on its way to you, so keep the words until it is there. Failed: its call was refused. Withdrawn: it was taken back, as where the reply was begun anew. BrokeOff: the reply that said it ended without it, or other words took its place. The last three become no message for good. Anyone may.", example = examples::post_fates)]
    PostFates { posts: Vec<PostHeard> },
    #[ask(Reply::UsagePaces(PageRows<Open<UsagePace>>))]
    #[tool_query(description = "Where the time of the AI models' answers went, by the model and the computer that received them (after a space, the key it is a member of the network with in hex: its node's, or its halo's where it runs no node), a page at a time: how many answers, and how long they took together until each began, be it with a thought or a tool call opened before a word of it (first_us), and from there to their end (written_us, for output tokens), both the provider's work and the way to it, and beyond that on the network's own side (ours_us): waiting for an account, to that computer and back into a block. spread says how many were how large, each a list of [bucket, count] with the buckets of usage_totals (n is of at most 2^(n/8) microseconds): the answers by the time until each began (first) and by the time on the network's own side (ours), and the output tokens, not the answers, by the time one took in its answer (token). Only answers whose computer can tell are in it. Each only grows, so what came between two times is the difference of two reads, which metrics keeps: its figures model-answer-begins, model-token-time and model-own-time are these, and with @95 after them what 95 of 100 stayed under. A model slow on every computer is its provider's doing, one slow on a single computer that computer's. Anyone may.", example = examples::usage_paces)]
    UsagePaces { page: PageRequest },
    #[ask(Reply::AccountsOf(Option<String>))]
    #[tool_query(description = "The provider whose accounts in model answer the agents whose settings name this one, by the word that model's Accounts and Standstill and this program's prices and usage have it by: anthropic, whether settings name it by that word or by the program that adapts it. null where the program named does the turns itself, or hands them to one that does, and no account is asked: a coding agent on a computer of its person's. Anyone may.", example = examples::accounts_of)]
    AccountsOf { provider: String },
    #[ask(Reply::Serving(Option<Open<Serving>>))]
    #[tool_query(description = "Whether an agent would be answered if somebody asked it something new now, or one conversation if it were asked on, as the program that takes the turns says. Ask of a conversation by its own number, since one that began may go on where no new one does, and a provider chosen by hand stays even when the settings change. A coding agent otherwise takes the coding provider its settings name now. held is why nobody takes the turn, in that program's own words, which say what ends it, and null where somebody takes it or soon will by itself. lacks_an_account says whether what is missing is an account of the provider, to add or to put back in use in Agents under AI accounts: where it is false, held says what mends it. ready is how many may take it at once: the ready accounts of the provider that may answer this agent, 0 while each is at its limit, or 1 where a program does the turns itself, such as a coding agent on its person's computer, which waits for that computer and says nothing of whether it is on. accounts_of is what people call the provider whose accounts answer, null where none is asked. Why a conversation's last ask went unanswered is its FinalError. It moves with the accounts and approvals and never as the agent works. null for an account that is no agent harness runs, for one whose settings name no provider or do not read (Card says why), and for a conversation that is closed, that there is none of, or whose model is being changed. Anyone may.", example = examples::serving)]
    Serving { of: ServingOf },
    #[ask(Reply::ToolTotals(PageRows<Open<ToolTotal>>))]
    #[tool_query(description = "All there has been of each tool agents here call since harness began to count it, by the tool's name, a page at a time: how many calls of it ended (ended), and how many of those failed (failed), be it that the tool is broken, that it was used wrong or that what it was asked for was refused. A call refused before it ran, of a tool there is none of or with an input that does not fit it, counts in neither. Each only grows, so what came between two times is the difference of two reads, which metrics keeps: ask its figures tool-calls and tool-failures for how a tool went, and lay one beside the other for the share that fails. A call that goes on after it answered, such as a command on a computer, counts by that first answer. Of a span you name, per agent, ask usage_stats. Anyone may.", example = examples::tool_totals)]
    ToolTotals { page: PageRequest },
    #[ask(Reply::Holds(PageRows<Open<Holding>>))]
    #[tool_query(description = "What a conversation holds now, a page at a time: first each answer it owes (owes: whose words, in which place and which message), then what it started that has not ended (runs: a command, in its tool's words; awaits: work another program goes on with after its answer, by the program and the work's own link), each agent whose turn it waits to hear of (handed), each run it booked (booked: the block, the time where it was booked for one, and the words it left itself), and the block its model is asked again at after an ask of it failed (asks_again). An empty first page says it owes nothing and waits for nothing, so read it to see what an agent sits on, or what an answer of its own is still out for. Whether anything will wake it at all is Wakes. A since is ms, when the call that started it was made. Of a private conversation's work, a command and a booked note are told only to who may read that conversation.", example = examples::holds)]
    Holds { thread: u64, page: PageRequest },
    #[ask(bytes)]
    #[tool_query(description = "What an agent looks up in an encrypted direct conversation, for the computer that answers it: thread and call name the tool call, input is what the agent wrote into it, as an app of its person's told that computer, and step is how far it has come: a look-up that takes more than one read, like network_search, answers with the reads it needs, which that computer asks each by itself and goes on from with their answers. harness hands the program that takes the turns the start of this query with the look-up (harness-provider's LookUpOwn), and answers it with the bytes of that trait's LookupSaid, not with a Reply. The call's tool is read as the agent, and one that does more than read is refused. Only the computer the look-up is asked of may ask, by its own key, and only until the call ends; that key signs for every program placed on the computer, so each of them may.", example = examples::look_up)]
    LookUp {
        thread: u64,
        call: String,
        input: String,
        step: sealed_asks_trait::LookupStep,
    },
}

/// What one read of a search asks one program: every text by links_found, the one at this place
/// alone, where they are more together than one read has fuel for, or every text by links_inside.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum SearchPart {
    Found = 0,
    Text(u32) = 1,
    Inside = 2,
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
    PostedWork(PageResponse<PostedWork>) = 42,
    Usage(UsagePage) = 44,
    UsageEgress(PageResponse<UsageEgress>),
    Meter(PageResponse<MeterRow>),
    UsageHours(PageResponse<UsageHour>) = 48,
    UsageThreadHours(PageResponse<ThreadHour>),
    UsageStats(UsageStats),
    UsageCalls(UsagePage),
    Context(Option<ContextReport>),
    ProviderModels(PageResponse<ProviderModel>) = 54,
    ThreadPlaces(PageResponse<ThreadPlace>) = 56,
    Gateway(Option<Gateway>),
    Gateways(PageResponse<Gateway>),
    SealedAnswer(Option<SealedAnswer>),
    UsageByAgent(UsageByAgent),
    Extensions(Vec<Extension>),
    Inherited(u64),
    LinkPreviews(::store::labels::Labels) = 65,
    Owners(Option<::ownership_role::GroupId>) = 67,
    AgentCard(Option<Box<AgentCard>>),
    BoundPlaces(Option<BoundPlaces>) = 70,
    Marks(PageResponse<Mark>) = 72,
    PartialSince(Option<PartialDelta>) = 74,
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
    WorkOf(PageRows<Open<WorkNow>>),
    AskedWith(Option<Open<AskedWith>>),
    UsageStretches(PageRows<UsageHour>),
    WaitsOnProvider(Vec<Open<ProviderWait>>),
    LiveFeeds(Vec<Open<LiveFeed>>),
    ReplyForming(Option<u64>),
    UsageTotals(PageRows<Open<UsageTotal>>),
    PostFates(Vec<Open<PostFate>>),
    UsagePaces(PageRows<Open<UsagePace>>),
    AccountsOf(Option<String>),
    Serving(Option<Open<Serving>>),
    ToolTotals(PageRows<Open<ToolTotal>>),
    Holds(PageRows<Open<Holding>>),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CarriedOp {
    pub height: u64,
    pub call: u64,
    pub program: String,
    pub op: String,
    pub answer: Option<workspace_trait::CarriedAnswer>,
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

pub fn deliveries(thread: u64) -> [pending_trait::Delivery; 2] {
    use pending_trait::Delivery;
    [
        Delivery::Events {
            deliver: streamed_as(thread),
        },
        Delivery::Batches {
            deliver: streamed_batch_as(thread),
        },
    ]
}

/// The conversation whose replies are delivered so: the way back from `deliveries`.
pub fn delivers_to(delivery: &pending_trait::Delivery) -> Option<u64> {
    use pending_trait::Delivery;
    let (Delivery::Events { deliver } | Delivery::Batches { deliver }) = delivery else {
        return None;
    };
    let thread = u64::from_le_bytes(*deliver.last_chunk()?);
    deliveries(thread).contains(delivery).then_some(thread)
}

pub fn metadata_as(thread: u64) -> pending_trait::Delivery {
    let name = abi::encode(&("metadata", thread));
    pending_trait::Delivery::Named { name }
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
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "Renew",
            "-",
            "Retry",
            "ChangeModel",
            "-",
            "StreamedBatch",
            "-",
            "RunCall",
            "-",
            "Bind",
            "-",
            "OpenExternal",
            "Record",
            "-",
            "-",
            "-",
            "ListModels",
            "-",
            "SetContext",
            "SetGateway",
            "Ask",
            "-",
            "SetExtensions",
            "-",
            "Revise",
            "-",
            "-",
            "-",
            "-",
            "OpenWork",
            "CloseBound",
            "-",
            "-",
            "-",
            "-",
            "Covers",
            "-",
            "-",
            "BindFor",
            "-",
            "-",
            "-",
            "Hand",
            "-",
            "-",
            "Carried",
            "-",
            "Answered",
            "-",
            "-",
            "Give",
            "-",
            "-",
            "Rested",
            "CloseQuiet",
            "-",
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
            "HearOnceRead",
            "Own",
            "Broke",
            "LeaveUnsaid",
            "FollowSize",
            "ClearNotes",
            "SpeakFor",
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
            "-",
            "-",
            "-",
            "PostedWork",
            "-",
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
            "-",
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
            "-",
            "-",
            "Owners",
            "AgentCard",
            "-",
            "BoundPlaces",
            "-",
            "Marks",
            "-",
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
            "WorkOf",
            "AskedWith",
            "UsageStretches",
            "WaitsOnProvider",
            "LiveFeeds",
            "ReplyForming",
            "UsageTotals",
            "Searched",
            "PostFates",
            "UsagePaces",
            "AccountsOf",
            "Serving",
            "ToolTotals",
            "Holds",
            "LookUp",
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
