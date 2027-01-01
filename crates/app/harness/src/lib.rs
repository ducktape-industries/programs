//! The `harness` program: agents that consensus runs. An agent is a program account whose script
//! calls harness and names its configuration in files (`config.rs`); what it hears reaches harness
//! through `attribution`, its model through the egress role (`wire/`, the account by `routes.rs`).
mod agents;
mod answering;
mod apart;
#[cfg(test)]
mod as_sent;
mod askable;
mod asked;
mod asked_with;
mod at_work;
mod attached;
mod audience;
mod bookings;
mod buried;
mod by_trait;
mod calls;
mod cards;
mod carried;
mod channels;
mod clock;
mod codec;
pub mod config;
mod context_shares;
mod context_told_before;
mod conversations;
mod copies;
mod covers;
mod cut_off;
mod dated;
mod deploy;
mod earlier_calls;
mod errands;
mod extensions;
mod external;
mod failures;
mod figures;
mod foreseen;
mod gate;
mod gateways;
mod gather;
mod gists;
mod given;
mod heard_live;
mod hearing;
mod holds;
mod idle_compaction;
mod kept;
mod kept_system;
mod kept_tools;
mod labels;
mod leaving;
mod left_to_listeners;
mod left_unanswered;
mod let_go;
mod light;
mod listening;
mod manual;
mod messages;
mod meter;
mod model_change;
mod model_program;
mod models;
mod moments;
mod moved_pictures;
mod network_context;
mod network_list;
mod optional_compaction;
mod output_limit;
mod owed;
mod own_runs;
mod pairing;
mod payloads;
mod pictures;
mod place_names;
mod post_facts;
mod post_fates;
mod posted;
mod prepared;
mod prices;
mod private_work;
mod program;
mod promises;
mod prompts;
mod provider_waits;
mod providers;
mod public_activity;
mod queries;
mod quiet;
mod read_custody;
mod readers;
mod reading;
mod recode;
mod refusals;
mod relined;
mod replies;
mod respelled;
mod resting;
mod resume;
mod retired;
mod room_for_a_person;
mod room_rules;
mod routes;
mod schema;
mod sessions;
mod settings;
mod sight;
mod sizes;
mod speaks;
mod spoken;
mod state;
mod stood;
mod stream_ends;
mod streams;
mod summaries;
mod talks;
mod tallies;
#[cfg(test)]
mod tests;
mod threads;
mod timelines;
mod told_managers;
mod tools;
mod transcript;
mod turn;
mod turn_pages;
mod turns;
mod unbooked;
mod under_way;
mod unheard;
mod unsettled;
mod unsummarized;
mod upgrade;
mod uploads;
mod usage;
mod voices;
mod waits;
mod wakes;
mod watches;
mod whole_turns;
mod wire;
mod works;
mod written;

sentence::sentences!();

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use gate::{agent_key, conversation_key, kept_key, thread_key};
pub use harness_contract::*;
pub use program::Harness;

pub const PART: &str = "part";

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed {
    pub end: u64,
    pub role: Role,
    pub wire: Wire,
    pub part: BlobId,
}

/// How what a tool starts on a computer sends and reads as its agent while `call` is open.
pub fn as_agent(thread: u64, call: &str) -> workspace_trait::AsAgent {
    workspace_trait::AsAgent {
        sends: carried_as(thread, call),
        reads: reads_as(),
    }
}

pub fn carried_as(thread: u64, call: &str) -> Vec<u8> {
    let carried = workspace_trait::Carried {
        call: 0,
        agent: 0,
        program: String::new(),
        request: workspace_trait::CarriedRequest::Op(String::new()),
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

pub fn reads_as() -> Vec<u8> {
    let read = workspace_trait::CarriedQuery {
        call: 0,
        program: String::new(),
        query: String::new(),
    };
    let tail = abi::encode(&read).len();
    let mut reads = abi::encode(&Query::CommandReads { read });
    reads.truncate(reads.len() - tail);
    reads
}

/// The start of the query a look-up of an encrypted conversation is asked with, which its input and its
/// step end.
pub fn looks_as(thread: u64, call: &str) -> Vec<u8> {
    let ends = (String::new(), sealed_asks_trait::LookupStep::Begins);
    let tail = abi::encode(&ends).len();
    let (input, step) = ends;
    let mut looks = abi::encode(&Query::LookUp {
        thread,
        call: call.to_owned(),
        input,
        step,
    });
    looks.truncate(looks.len() - tail);
    looks
}

// the prefix each event of a watched tool call's stream comes back under: `Op::Heard`
pub fn heard_as(watch: u64) -> Vec<u8> {
    let mut deliver = vec![15];
    deliver.extend(watch.to_le_bytes());
    deliver
}

#[allow(deprecated)]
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
        Op::FollowSize { thread } => (
            format!("Leave conversation {thread}'s model to the kind of its work"),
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
        Op::SpeakFor {
            agent, at, text, ..
        } => (
            format!("Have agent {agent} say words written beforehand"),
            vec![
                field("place", Value::text(at.resource.key())),
                field("text", Value::text(text)),
            ],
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
        Op::BookAt { time, target, .. } => (
            format!("Book a run of {target} for {}", clock::utc(*time)),
            vec![
                field("time", Value::text(clock::utc(*time))),
                field("program", Value::text(target)),
            ],
        ),
        Op::NoteToSelf { text } => (
            "Answer a note back to its sender".to_owned(),
            vec![field("text", Value::text(text))],
        ),
        Op::ClearNotes { resource } => (
            format!(
                "Clear the agent's notes of the encrypted conversation {}",
                resource.key()
            ),
            Vec::new(),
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
        Op::ClaimConversations { agent } => (
            format!("Claim who starts agent {agent}'s conversations"),
            vec![field("agent", Value::count(*agent))],
        ),
        Op::LetGo { of } => match of {
            Waited::Stream { watch } => (
                format!("End the stream watched as {watch}"),
                vec![field("watch", Value::count(*watch))],
            ),
            Waited::Call { thread, call } => (
                format!("Let go of call {call} of conversation {thread}"),
                vec![field("conversation", Value::count(*thread))],
            ),
            Waited::Run { entry } => (
                format!("Let go of booked run {entry}"),
                vec![field("entry", Value::count(*entry))],
            ),
        },
        Op::RunCall { thread, call, .. } => (
            format!("Run tool call {call} of thread {thread}"),
            vec![
                field("thread", Value::count(*thread)),
                field("call", Value::text(call.as_str())),
            ],
        ),
        #[allow(deprecated)]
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
        Op::ListModels { provider } => (
            format!("List provider {provider}'s models"),
            vec![field("provider", Value::text(provider))],
        ),
        Op::SetPrice {
            provider,
            model,
            price,
            source,
            ..
        } => (
            match price {
                Some(_) => format!("Set the price of {provider}'s {model}"),
                None => format!("Take a price of {provider}'s {model} off"),
            },
            vec![
                field("provider", Value::text(provider)),
                field("model", Value::text(model)),
                field("source", Value::text(source)),
            ],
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
        Op::Revise { path, source, .. } => (
            format!("Revise {path} on {}/{}", source.channel, source.seq),
            vec![field("path", Value::text(path))],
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
        Op::Answered { at, seq } => (
            format!(
                "Mark what is owed at {} up to {seq} answered",
                at.root_key()
            ),
            vec![field("seq", Value::count(*seq))],
        ),
        Op::LeaveUnsaid { owed } => (
            format!("Leave unsaid the words owed as {owed}"),
            vec![field("owed", Value::count(*owed))],
        ),
        Op::Rested { thread } => (
            format!("Say that conversation {thread} came to rest"),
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
        Op::PickUp { since } => (
            "Wake what an update cut off".to_owned(),
            vec![field("since", Value::count(*since))],
        ),
        Op::LetGoClosed => (
            "Let go of what closed conversations held".to_owned(),
            Vec::new(),
        ),
        Op::HearKept { height, .. } => (
            format!("Hear what was kept for an agent at block {height}"),
            vec![field("height", Value::count(*height))],
        ),
        Op::HearOnceRead { height, .. } => (
            format!("Read the files that what was kept for an agent at block {height} is heard by"),
            vec![field("height", Value::count(*height))],
        ),
        Op::Own { run } => (
            match run {
                OwnRun::OwedBelow { thread, .. } => {
                    format!("Look through more of the answers conversation {thread} owes")
                }
                OwnRun::Unanswered { thread, owed } => {
                    format!("End answer {owed}, which conversation {thread} never gave")
                }
                OwnRun::AnswersOver => "Tell of the answers that are over".to_owned(),
                OwnRun::Refused { thread, .. } => {
                    format!("Say where people wait that the model refused conversation {thread}")
                }
                OwnRun::AskSooner { provider, .. } => {
                    format!("Ask {provider} again for the conversations that wait on it")
                }
                OwnRun::ListProgram { program, .. } => {
                    format!("Read what {program} declares for every agent's system prompt")
                }
                OwnRun::Unheard { .. } => {
                    "Say to an agent what was said to it while it heard nothing".to_owned()
                }
                OwnRun::Call { .. }
                | OwnRun::Watch { .. }
                | OwnRun::Wake { .. }
                | OwnRun::Report { .. }
                | OwnRun::Booked
                | OwnRun::PickUp { .. } => "Run one of harness's own runs".to_owned(),
            },
            Vec::new(),
        ),
        Op::Broke { why, .. } => (
            "One of harness's own runs was refused".to_owned(),
            vec![field("why", Value::text(why))],
        ),
        Op::Brought { brought, .. } => (
            format!(
                "What came of call {} to {}",
                brought.call.ticket, brought.call.program
            ),
            vec![field("program", Value::text(&brought.call.program))],
        ),
        Op::Unran { refused, .. } => (
            format!("Harness's own run {} was refused", refused.entry),
            vec![field("why", Value::text(&refused.refusal.sentence))],
        ),
        Op::TakeBack {
            resource,
            agent,
            by,
        } => (
            format!(
                "Take back from agent {agent} the work given at {} for account {by}",
                resource.key()
            ),
            vec![
                field("agent", Value::count(*agent)),
                field("by", Value::count(*by)),
            ],
        ),
        Op::SetExtensions { extensions } => (
            format!("Tell {} programs of each recorded frame", extensions.len()),
            vec![field("extensions", Value::count(extensions.len() as u64))],
        ),
        Op::ChangeExtensions { add, remove } => (
            format!(
                "Tell {} more programs of each settled frame, and {} no longer",
                add.len(),
                remove.len()
            ),
            vec![
                field(
                    "added",
                    Value::List(
                        add.iter()
                            .map(|added| Value::text(&added.program))
                            .collect(),
                    ),
                ),
                field(
                    "removed",
                    Value::List(remove.iter().map(Value::text).collect()),
                ),
            ],
        ),
        Op::SetContext { root } => (
            format!("Read the workspace's context from {root}"),
            vec![field("root", Value::text(root))],
        ),
        Op::CarryOn => (
            "Move harness's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::Announced(activity) => (
            format!("Hear activity {}", activity.n),
            vec![field("activity", Value::count(activity.n))],
        ),
        Op::Tell {
            resource,
            agent,
            by,
            ..
        } => (
            format!(
                "Tell agent {agent} what account {by} did at {}",
                resource.key()
            ),
            vec![
                field("agent", Value::count(*agent)),
                field("by", Value::count(*by)),
            ],
        ),
        Op::EndReadCustody { from, to } => (
            "End the custody of harness's answered reads".to_owned(),
            vec![
                field("from", Value::count(*from)),
                field("to", Value::count(*to)),
            ],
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
