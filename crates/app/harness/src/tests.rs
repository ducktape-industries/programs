//! The agents on a `MockChain` with identity, attribution, awaits, scheduler, chat, files, egress,
//! halo, model, wake and valset seated: what an agent hears reaches it, its model account's node
//! answers as the model would, whole or streamed; tools write as the agent, booked or in place.
mod accounts;
mod adapted;
mod attached;
mod awaited;
mod blob_put;
mod buried;
mod cached;
mod chat_channels;
mod chat_messages;
mod chat_search;
mod citations;
mod codex_search;
mod compact_at;
mod compaction_instruction;
mod compaction_progress;
mod config;
mod continued;
mod conversations;
mod copies;
mod covers;
mod deploy;
mod depth;
mod encode;
mod entrusted;
mod extensions;
mod external;
mod file_tools;
mod files_diff;
mod files_write;
mod final_errors;
mod foreseen;
mod forge_commit;
mod forge_copy;
mod forge_merge;
mod forge_result_pages;
mod forge_review;
mod forge_symbols;
mod forge_tools;
mod gateways;
mod gather;
mod gather_measure;
mod gists;
mod hand;
mod handoff;
mod heard_live;
mod held;
mod idle_compaction;
mod image_generate;
mod kept;
mod light;
mod line_slices;
mod listen;
mod manager_reports;
mod model_change;
mod model_program;
mod models;
mod moments;
mod network;
mod network_context;
mod node_activity;
mod notices;
mod opens_with;
mod other_messaging;
mod outside;
mod oversize;
mod owed;
mod own_runs;
mod owned;
mod pairing;
mod passed;
mod payloads;
mod pictures;
mod places;
mod post_facts;
mod prepared;
mod prices;
mod promises;
mod prompts;
mod provider_waits;
mod public_activity;
mod reactions;
mod read_custody;
mod read_tools;
mod reads;
mod receipts;
mod refusals;
mod resting;
mod results;
mod resume;
mod retry_limit;
mod room_for_work;
mod routes;
mod rules;
mod saved_elsewhere;
mod schedule;
mod server_tools;
mod service_tools;
mod services;
mod sessions;
mod set_for;
mod sight;
mod single_conversation;
mod spliced;
mod stale;
mod standing;
mod started;
mod stranded;
mod streams;
mod summary_seal;
mod tags;
mod taken;
mod thinking;
mod tool_continuation;
mod transcript;
mod two_writers;
mod under_way;
mod uploads;
mod usage_index;
mod voices;
mod waiting;
mod waits_cleared;
mod wakes;
mod whole_turns;
mod working;
mod workspace;
mod written;

use ::program::{Error, MockChain, Origin, Principal, code};
use egress::{Egress, RELAY, Request, RequestRow, http};
use model::{Answer, Model};
use model_adapter_anthropic::wire as anthropic;
use model_adapter_google::wire as google;
use model_adapter_openai::wire as openai;
use serde_json::{Value, json};
use valset::{Genesis, Member, Valset};

use crate::*;
use adapted::provider_body;

const NODE: [u8; 32] = [1; 32];
const BO_NODE: [u8; 32] = [2; 32];
const ACCOUNT: &str = "team";
const WINDOW: u64 = 200_000;
const ELSEWHERE: &str = "acme-harness";

thread_local! {
    static SEATED: std::cell::RefCell<String> = std::cell::RefCell::new(PROGRAM.to_owned());
    static PROMPTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static MODELS: std::cell::Cell<&'static str> = const { std::cell::Cell::new(model::PROGRAM) };
    static ANSWERED_BY: std::cell::RefCell<Vec<(String, ::program::ProgramId)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The program that answers models whose calls a test plays the node of.
fn models() -> &'static str {
    MODELS.get()
}

fn harness() -> String {
    SEATED.with(|seated| seated.borrow().clone())
}
const SERVICE: &str = PROVIDER;
const ADA: &[u8] = b"ada-key";
const BO: &[u8] = b"bo-key";
fn key_of(agent: AccountNumber) -> Vec<u8> {
    format!("agent-key-{agent}").into_bytes()
}
const MODEL: &str = "claude-test";
const CONFIG: &str = "/home/Ada/agents/scout.md";

struct World {
    chain: MockChain,
    ada: AccountNumber,
    bo: AccountNumber,
    agent: AccountNumber,
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn consent_proof(namespace: &[u8], message: &[u8]) -> Vec<u8> {
    [namespace, message].concat()
}

fn keyed(chain: &MockChain, agent: AccountNumber) {
    chain.host(identity::PROGRAM).borrow_mut().verifier =
        Some(Box::new(|_, key, namespace, message, signature| {
            signature == consent_proof(namespace, message) && !key.is_empty()
        }));
    let admission = identity::Admission {
        network: b"net".to_vec(),
        scheme: ::program::Scheme::Ed25519,
        key: key_of(agent),
        generation: 0,
        account: agent,
        expires_at: u64::MAX,
    };
    let add = identity::Op::AddKey {
        scheme: ::program::Scheme::Ed25519,
        label: None,
        consent: identity::Consent {
            key: key_of(agent),
            account: agent,
            expires_at: u64::MAX,
            proof: consent_proof(identity::CONSENT_NAMESPACE, &admission.preimage()),
        },
    };
    identity_op(chain, ADA, add).unwrap();
}

fn owed_lines(chain: &MockChain, agent: AccountNumber) -> Vec<u64> {
    let asked = Query::Owed {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Owed(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!("harness answers what an agent owes")
    };
    page.items.into_iter().map(|owed| owed.id).collect()
}

fn agent_says(chain: &MockChain, id: &str, text: &str) {
    let create = identity::Op::CreateAgent {
        name: format!("Relay {id}"),
    };
    let relay = number(identity_op(chain, ADA, create).unwrap());
    keyed(chain, relay);
    let post = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: id.into(),
        blocks: ::conversations::parse_message(text),
        in_timeline: false,
    };
    let key = key_of(relay);
    chain
        .submit(signed(&key), ::conversations::PROGRAM, &post)
        .unwrap();
}

fn answered_by(chain: &MockChain, agent: AccountNumber) {
    let asked = Query::Owed {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Owed(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!("harness answers what an agent owes")
    };
    for owed in page.items {
        let answered = Op::Answered {
            at: owed.at,
            seq: owed.seq,
        };
        chain
            .submit(signed(&key_of(agent)), harness(), &answered)
            .unwrap();
    }
}

fn number(output: Vec<u8>) -> AccountNumber {
    abi::decode(&output).unwrap()
}

fn identity_op(chain: &MockChain, key: &[u8], op: identity::Op) -> Result<Vec<u8>, Error> {
    chain.submit(signed(key), identity::PROGRAM, &op)
}

const PROVIDER: &str = "anthropic";

fn pin_of(provider: &str) -> Pin {
    Pin {
        provider: Some(provider.into()),
        ..Pin::default()
    }
}

// the configuration as its file says it, naming the provider whose route reaches its model
fn md(config: &Config) -> String {
    one_conversation(config, pin_of(PROVIDER))
}

fn one_conversation(config: &Config, pin: crate::config::Pin) -> String {
    let prompt = crate::config::PromptConfig {
        config: config.clone(),
        pin,
        tool_continuation: crate::config::ToolContinuation::default(),
        also_posts_in: Vec::new(),
        keep_at_work: None,
    };
    prompt.write()
}

fn scout() -> Config {
    Config {
        model: MODEL.into(),
        max_tokens: 1024,
        wait: None,
        thinking: None,
        server_tools: Vec::new(),
        listen: Vec::new(),
        compact_at: None,
        single_conversation: false,
        system: "Keep notes in /shared.".into(),
    }
}

fn commit(chain: &MockChain, key: &[u8], path: &str, text: &str) -> BlobId {
    commit_bytes(chain, key, path, text.as_bytes())
}

fn commit_bytes(chain: &MockChain, key: &[u8], path: &str, bytes: &[u8]) -> BlobId {
    let base = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let commit = files::Op::Commit {
        base,
        message: "configure".into(),
        changes: vec![files::Change::Put {
            path: path.into(),
            exec: false,
            meta: Default::default(),
            content: files::Content::Chunks {
                size: bytes.len() as u64,
                chunks: vec![chain.put_blob(files::CHUNK, bytes.to_vec()).unwrap()],
            },
        }],
    };
    abi::decode(&chain.submit(signed(key), files::PROGRAM, &commit).unwrap()).unwrap()
}

// As an archival node does: any other reads the newest snapshot alone.
fn keeps_every_snapshot(chain: &MockChain) {
    let held = chain.host(files::PROGRAM).borrow().blobs.clone();
    for (_, blob) in held.iter() {
        chain.put_blob(&blob.kind, blob.body.clone()).unwrap();
    }
}

fn set_list(chain: &MockChain, key: &[u8], program: &str, at: String, list: ::program::Ownership) {
    let set = access::Op::Set {
        program: program.into(),
        key: at,
        list: Some(list),
    };
    chain.submit(signed(key), "access", &set).unwrap();
}

fn list(chain: &MockChain, key: &[u8], path: &str, write: ::program::Ownership) {
    set_list(chain, key, files::PROGRAM, path.into(), write);
}

fn listed(
    chain: &MockChain,
    path: &str,
) -> (Option<::program::Party>, Option<::program::Ownership>) {
    let ask = |query| chain.query::<_, access::Reply>("access", &query).unwrap();
    let owner = match ask(access::Query::Resource {
        program: files::PROGRAM.into(),
        key: path.into(),
    }) {
        access::Reply::Resource(resource) => resource.owner,
        other => panic!("{other:?}"),
    };
    let list = match ask(access::Query::List {
        program: files::PROGRAM.into(),
        key: path.into(),
    }) {
        access::Reply::List(list) => list,
        other => panic!("{other:?}"),
    };
    (owner, list)
}

fn scripted(chain: &MockChain, agent: AccountNumber, path: &str) {
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: harness(),
            config: path.into(),
        }),
    };
    identity_op(chain, ADA, script).unwrap();
}

fn lock_prompts() {
    PROMPTS.with(|prompts| prompts.set(true));
}

fn usage_no_build_summed_yet(ctx: &::program::ExecCtx) {
    let summed_or_reached = [
        "usage-hour/",
        "usage-thread-hour/",
        "usage-hours-",
        "usage-stat/",
        "usage-stats-",
        "usage-unsummed/",
    ];
    for prefix in summed_or_reached {
        let named = ::program::Range::prefix(prefix);
        assert_eq!(moves::clear_range(ctx, named, None, 100), None);
    }
}

fn upgraded(chain: &MockChain) {
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    usage_no_build_summed_yet(&run());
    moves::walked(run, crate::upgrade::MOVES);
}

pub(crate) fn files_params() -> Vec<u8> {
    use files::paths::{Owner, Root};
    let prompts = PROMPTS.with(|prompts| prompts.get()).then(|| Root {
        name: "prompts".into(),
        depth: 1,
        owner: Some(Owner::Program(harness())),
    });
    let roots: Vec<Root> = vec![
        Root {
            name: "home".into(),
            depth: 1,
            owner: Some(Owner::EachAccount),
        },
        Root {
            name: "shared".into(),
            depth: 0,
            owner: None,
        },
        Root {
            name: "chat".into(),
            depth: 2,
            owner: Some(Owner::Program(chat::PROGRAM.into())),
        },
    ];
    abi::encode(&roots.into_iter().chain(prompts).collect::<Vec<_>>())
}

pub(crate) fn chat_params() -> Vec<u8> {
    let proxies: Vec<String> = vec![harness()];
    abi::encode(&proxies)
}

pub(crate) const HALO_PLACED: [&str; 4] = [
    ::model::PROGRAM,
    ::compute::PROGRAM,
    ::workspace::PROGRAM,
    egress::PROGRAM,
];

const ADAPTERS: [&str; 3] = [
    model_adapter_anthropic::PROGRAM,
    model_adapter_google::PROGRAM,
    model_adapter_openai::PROGRAM,
];

/// What runs on every network these tests found, whatever else a test lists there.
pub(crate) fn always_there() -> impl Iterator<Item = &'static str> {
    HALO_PLACED.into_iter().chain(ADAPTERS)
}

pub(crate) const FORMER_FILES: &str = "former-files";

const MODEL_PROBE: &str = "ducktape-industries/model-probe";

struct Roster;

impl ::program::Program for Roster {
    const NAME: &'static str = programs::PROGRAM;
    type Op = programs::Op;
    type Query = programs::Query;
    type Reply = programs::Reply;

    fn execute(_: &::program::ExecCtx, _: programs::Op) -> Result<(), ::program::Error> {
        Err(::program::invalid("the roster stand-in takes no op"))
    }

    fn query(
        ctx: &::program::QueryCtx,
        query: programs::Query,
    ) -> Result<programs::Reply, ::program::Error> {
        match query {
            programs::Query::Program(program)
                if program == files::PROGRAM || program == FORMER_FILES =>
            {
                Ok(programs::Reply::Program {
                    height: ctx.env().height,
                    entry: Some(programs::Entry {
                        program: files::PROGRAM.into(),
                        code: ::program::BlobId::Sha256([0; 32]),
                        params: files_params(),
                    }),
                })
            }
            programs::Query::Program(program)
                if program == MODEL_PROBE || HALO_PLACED.contains(&program.as_str()) =>
            {
                Ok(programs::Reply::Program {
                    height: ctx.env().height,
                    entry: Some(programs::Entry {
                        program,
                        code: ::program::BlobId::Sha256([9; 32]),
                        params: Vec::new(),
                    }),
                })
            }
            programs::Query::Program(program)
                if program == chat::PROGRAM || program == ::conversations::PROGRAM =>
            {
                Ok(programs::Reply::Program {
                    height: ctx.env().height,
                    entry: Some(programs::Entry {
                        program,
                        code: ::program::BlobId::Sha256([0; 32]),
                        params: chat_params(),
                    }),
                })
            }
            programs::Query::Program(program) if program == harness() => {
                let answered_by = ANSWERED_BY.with(|named| named.borrow().clone());
                Ok(programs::Reply::Program {
                    height: ctx.env().height,
                    entry: Some(programs::Entry {
                        program,
                        code: ::program::BlobId::Sha256([0; 32]),
                        params: abi::encode(&crate::model_program::Params { answered_by }),
                    }),
                })
            }
            programs::Query::Program(program) => Ok(programs::Reply::Program {
                height: ctx.env().height,
                entry: Some(programs::Entry {
                    program,
                    code: ::program::BlobId::Sha256([0; 32]),
                    params: Vec::new(),
                }),
            }),
            programs::Query::Owner(_) => Ok(programs::Reply::Owner {
                height: ctx.env().height,
                holder: Some(programs::Holder::Vote),
            }),
            programs::Query::Programs { .. } => {
                let running = always_there().map(|program| programs::Running {
                    program: program.into(),
                    code: ::program::BlobId::Sha256([0; 32]),
                });
                Ok(programs::Reply::Running(store::PageRows {
                    items: running.collect(),
                    next: None,
                }))
            }
            _ => Err(::program::Error::new(
                ::program::code::UNKNOWN_PROGRAM,
                programs::PROGRAM,
            )),
        }
    }
}

fn world() -> World {
    world_as(PROGRAM)
}

fn world_as(id: &str) -> World {
    world_founded(id, ::program::MockHost::roles())
}

fn world_without_access() -> World {
    let unbound: ::program::Roles = ::program::MockHost::roles()
        .iter()
        .filter(|(role, _)| *role != abi::role::ACCESS)
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect();
    world_founded(PROGRAM, unbound)
}

fn world_founded(id: &str, roles: ::program::Roles) -> World {
    let notices = attribution::PROGRAM;
    let roles = ::program::MockHost::roles_and(roles, notifications_trait::NAME, notices);
    world_seating(id, roles)
}

fn world_seating(id: &str, roles: ::program::Roles) -> World {
    let seats = ::subscriptions::PROGRAM;
    let roles = ::program::MockHost::roles_and(roles, subscriptions_trait::NAME, seats);
    let roles = ::program::MockHost::roles_and(roles, model_trait::NAME, model::PROGRAM);
    let roles = ::program::MockHost::roles_and(roles, runner_trait::NAME, compute::PROGRAM);
    SEATED.with(|seated| *seated.borrow_mut() = id.to_owned());
    PROMPTS.with(|prompts| prompts.set(false));
    MODELS.set(model::PROGRAM);
    ANSWERED_BY.with(|named| named.borrow_mut().clear());
    let notices = roles.get(notifications_trait::NAME).cloned();
    let lists_decide = roles.get(abi::role::ACCESS).is_some();
    let mut chain = MockChain::founded(roles);
    chain.list_a_storage();
    chain.seat_awaiting::<identity::Identity>(identity::PROGRAM);
    chain.seat::<Valset>("valset");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat_awaiting::<Egress>(egress::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<HoldsEveryBlobAsCode>("blobs");
    chain.seat_awaiting::<Model>(model::PROGRAM);
    chain.seat::<model_adapter_anthropic::ModelAdapterAnthropic>(model_adapter_anthropic::PROGRAM);
    chain.seat::<model_adapter_google::ModelAdapterGoogle>(model_adapter_google::PROGRAM);
    chain.seat::<model_adapter_openai::ModelAdapterOpenai>(model_adapter_openai::PROGRAM);
    chain.seat::<attribution::Attribution>(attribution::PROGRAM);
    let attributes: ::program::ProgramId = attribution::PROGRAM.into();
    if let Some(notices) = notices.filter(|notices| *notices != attributes) {
        chain.seat::<attribution::Attribution>(notices);
    }
    chain.seat_awaiting::<Harness>(id);
    chain.seat::<files::Files>(files::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    chain.seat::<::conversations::Conversations>(::conversations::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<Roster>(programs::PROGRAM);
    chain.seat::<::subscriptions::Subscriptions>(::subscriptions::PROGRAM);
    for program in [
        "access",
        "valset",
        egress::PROGRAM,
        model::PROGRAM,
        attribution::PROGRAM,
        id,
        files::PROGRAM,
        chat::PROGRAM,
        ::conversations::PROGRAM,
        ::subscriptions::PROGRAM,
    ] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        chain
            .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
            .unwrap();
    }
    let genesis = Genesis {
        validators: vec![Member {
            key: NODE.to_vec(),
            address: None,
            halo: "node.example.org:9100".into(),
        }],
        member_cap: 8,
        queries: valset_contract::QueryPolicy::Signed,
    };
    chain.init("valset", &genesis).unwrap();
    chain
        .init(halo::PROGRAM, &halo::Genesis::default())
        .unwrap();
    chain.init(::subscriptions::PROGRAM, &()).unwrap();
    chain.init(files::PROGRAM, &()).unwrap();
    chain.init(id, &()).unwrap();
    let person = |key, name: &str| {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: ::program::Scheme::Ed25519,
        };
        number(identity_op(&chain, key, create).unwrap())
    };
    let ada = person(ADA, "Ada");
    let register = halo::Op::Register { owner: ada };
    chain
        .submit(signed(&NODE), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim {
        node: NODE.to_vec(),
    };
    chain.submit(signed(ADA), halo::PROGRAM, &claim).unwrap();
    attached_by(&chain, ADA, &NODE);
    model_placed_by_the_vote(&chain, model::PROGRAM);
    holds_account(&chain, SERVICE, ACCOUNT, false);
    placed_by_the_vote(&chain, &NODE, egress::PROGRAM);
    answered_by_the_node(&chain, SERVICE);
    let bo = person(BO, "Bo");
    let create = identity::Op::CreateAgent {
        name: "Scout".into(),
    };
    let agent = number(identity_op(&chain, ADA, create).unwrap());
    commit(&chain, ADA, CONFIG, &md(&scout()));
    if lists_decide {
        list(&chain, ADA, CONFIG, ::program::Ownership::Owner);
    }
    scripted(&chain, agent, CONFIG);
    keyed(&chain, agent);
    chain.init(chat::PROGRAM, &()).unwrap();
    let general = chat::Op::CreateChannel {
        channel_id: "general".into(),
        name: "general".into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &general).unwrap();
    World {
        chain,
        ada,
        bo,
        agent,
    }
}

/// A message as whoever keeps the conversations tells of it, from conversations' own row.
fn message_of(row: &::conversations::MsgRow) -> messaging_trait::Message {
    let mut at = messaging_trait::Address::of_root_key(&row.root_key).unwrap();
    if let Some(thread) = row.thread {
        let under = messaging_trait::Address::in_thread(at.resource.clone(), Some(thread));
        at.anchor.extend(under.anchor);
    }
    messaging_trait::Message {
        message_id: row.message_id.clone(),
        at,
        seq: row.seq,
        author: row.author.clone(),
        time: row.time,
        blocks: row.blocks.clone(),
        deleted: row.deleted,
        edited: row.edited,
        replies: row.reply_count,
        client: None,
        place: Some(messaging_trait::Place {
            label: None,
            threads: true,
            closed: false,
            sealed: false,
        }),
    }
}

/// The program of a resource says who works at it now, as one that gives and takes work back does.
fn has_work(world: &World, at: &messaging_trait::Resource, by: AccountNumber, whose: &[u64]) {
    let noted = |recipient: &u64| notifications_trait::Noted {
        recipient: *recipient,
        reason: notifier_trait::Reason::Assignment,
        detail: Vec::new(),
        strength: None,
    };
    let report = notifications_trait::Report {
        object: notifier_trait::Object::new(&at.kind, at.id.clone()).unwrap(),
        actor: notifier_trait::Actor::Account(by),
        relations: whose.iter().map(noted).collect(),
    };
    let reports = notifications_trait::Op::Report {
        reports: vec![report],
    };
    let told = ::program::within::Sealed::of::<notifications_trait::Op>(&reports);
    let its_own = ::program::Origin::Program(at.program.as_str().into());
    let seat = attribution::PROGRAM;
    world.chain.submit(its_own, seat, &told).unwrap();
}

fn given_work(world: &World, channel: &str, by: AccountNumber) {
    has_work(world, &chat::room(channel), by, &[world.agent]);
}

impl World {
    fn post(&self, key: &[u8], channel: &str, id: &str, text: &str) {
        self.post_owing(key, channel, id, text);
        self.answered();
    }

    fn post_owing(&self, key: &[u8], channel: &str, id: &str, text: &str) {
        let op = ::conversations::Op::Post {
            at: ::conversations::Address::in_thread(chat::room(channel), None),
            message_id: id.into(),
            blocks: ::conversations::parse_message(text),
            in_timeline: false,
        };
        self.chain
            .submit(signed(key), ::conversations::PROGRAM, &op)
            .unwrap();
    }

    fn agent_mention(&self, id: &str, text: &str) -> u64 {
        agent_says(&self.chain, id, &format!("<@{}> {text}", self.agent));
        self.answered();
        self.threads()[0].id
    }

    fn mention(&self, id: &str, text: &str) -> u64 {
        self.post(ADA, "general", id, &format!("<@{}> {text}", self.agent));
        self.threads()[0].id
    }

    fn opened(&self, id: &str, text: &str, window: Option<u64>) -> u64 {
        let thread = self.opened_owing(id, text, window);
        self.answered();
        thread
    }

    fn opened_owing(&self, id: &str, text: &str, window: Option<u64>) -> u64 {
        self.post_owing(ADA, "general", id, &format!("<@{}> {text}", self.agent));
        let thread = self.threads()[0].id;
        self.chain.at(2, 0);
        learn(&self.chain, window);
        thread
    }

    fn answered(&self) {
        answered_by(&self.chain, self.agent);
    }

    fn threads(&self) -> Vec<ThreadRow> {
        let asked = Query::Threads {
            agent: self.agent,
            page: PageRequest::every(),
        };
        let Reply::Threads(page) = self.chain.query(&harness(), &asked).unwrap() else {
            panic!()
        };
        page.items
    }
}

fn answering(world: &World, ownership: ::program::Ownership) {
    let set = identity::Op::SetOwnership {
        account: world.agent,
        ownership,
    };
    identity_op(&world.chain, ADA, set).unwrap();
}

fn manager_only(world: &World) {
    answering(world, ::program::Ownership::Owner);
}

fn new_thread_retiring_the_current_one(world: &World) {
    let fresh = Op::NewThread { agent: world.agent };
    world.chain.submit(signed(ADA), PROGRAM, &fresh).unwrap();
}

fn base_of(provider: &str) -> &'static str {
    match provider {
        anthropic::PROVIDER => "https://api.anthropic.com",
        openai::PROVIDER => "https://api.openai.com/v1",
        google::PROVIDER => "https://generativelanguage.googleapis.com/v1beta",
        other => panic!("model serves no provider {other}"),
    }
}

fn holds_account(chain: &MockChain, provider: &str, name: &str, remove: bool) {
    if remove {
        let op = model::Op::Remove {
            provider: provider.into(),
            name: name.into(),
        };
        chain.submit(signed(ADA), models(), &op).unwrap();
        return;
    }
    let op = model::Op::Join {
        provider: provider.into(),
        node: NODE.to_vec(),
        name: name.into(),
        base: base_of(provider).into(),
        kind: model::Kind::Key,
        sealed: b"sealed".to_vec(),
        label: None,
    };
    chain.submit(signed(ADA), models(), &op).unwrap();
    let ctx = chain.host(models()).query(chain.env(models()));
    let key = (provider.to_string(), name.to_string());
    let generation = model::NUMBER.get(&ctx, &key).unwrap().unwrap();
    let id = model::registered(&key, Some(generation.number));
    let ready = model::Op::Checked(vec![(id, model::State::Ready)]);
    chain.submit(signed(&NODE), models(), &ready).unwrap();
}

// a model call model named to the test's node, with what harness asked
#[derive(Clone, Debug, PartialEq)]
struct Called {
    id: u64,
    node: Vec<u8>,
    delivery: model::Delivery,
    made: u64,
    ask: model::Ask,
}

fn called(chain: &MockChain) -> Vec<Called> {
    let mut calls = Vec::new();
    for node in [NODE, BO_NODE] {
        let asked = model::Query::Calls {
            node: node.to_vec(),
            page: store::PageRequest::every(),
        };
        let model::Reply::Calls(rows) = chain.query(models(), &asked).unwrap() else {
            panic!("model answers its calls")
        };
        calls.extend(rows.items.into_iter().map(|row| Called {
            id: row.id,
            node: row.node,
            delivery: row.delivery,
            made: row.assigned,
            ask: abi::decode(&row.ask).expect("a call's ask is model's"),
        }));
    }
    calls.sort_by_key(|call| call.id);
    calls
}

// what the node a call is named to says of its attempt, `Limited` with no more evidence than when
enum NodeSaid {
    Events(Vec<model::Event>),
    End {
        id: u64,
        events: u64,
        end: model::End,
    },
    Completed(model::Event),
    Answer {
        id: u64,
        answer: Answer,
    },
    Limited {
        id: u64,
        until: Option<u64>,
    },
}

fn by_node(chain: &MockChain, said: NodeSaid) -> Result<Vec<u8>, Error> {
    let evidence = model::Evidence::default();
    let (id, report) = match said {
        NodeSaid::Events(events) => (events[0].id, model::Report::Events(events)),
        NodeSaid::End { id, events, end } => {
            let report = model::Report::End {
                events,
                end,
                evidence,
            };
            (id, report)
        }
        NodeSaid::Completed(last) => {
            let end = http::Response {
                status: 200,
                headers: vec![("content-type".into(), "text/event-stream".into())],
                body: Vec::new(),
            };
            let id = last.id;
            let report = model::Report::Completed {
                events: last.seq + 1,
                last: vec![last],
                output: abi::encode(&end),
                evidence,
            };
            (id, report)
        }
        NodeSaid::Answer { id, answer } => (id, model::Report::Answer(answer, evidence)),
        NodeSaid::Limited { id, until } => (id, model::Report::Limited { until, evidence }),
    };
    let ctx = chain.host(models()).query(chain.env(models()));
    let assigned = model::ASSIGNMENTS.get(&ctx, &id)?;
    let attempt = match assigned.and_then(|state| state.active()) {
        Some(assignment) => assignment.attempt,
        None => ended_attempt(id),
    };
    let named = called(chain).into_iter().find(|call| call.id == id);
    let node = named.map_or(NODE.to_vec(), |call| call.node);
    let op = model::Op::Report { attempt, report };
    chain.submit(Origin::Signed(node), models(), &op)
}

fn ended_attempt(call: u64) -> model::Attempt {
    let account = model::Registered {
        provider: "anthropic".into(),
        name: String::new(),
        number: None,
    };
    model::Attempt {
        call,
        turn: 1,
        account,
    }
}

fn assigned(chain: &MockChain, service: &str) -> Vec<RequestRow> {
    let asked = egress::Query::Assigned {
        key: NODE.to_vec(),
        page: store::PageRequest::every(),
    };
    let egress::Reply::Assigned(rows) = chain.query(egress::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    rows.items
        .into_iter()
        .filter(|row| row.request.service() == service)
        .collect()
}

// what a request's body parts are and which program they were sent to
trait Sent {
    fn to(&self) -> &'static str;
    fn parts(&self) -> Vec<BlobId>;
    fn target(&self) -> Option<&str>;
    fn pinned(&self) -> Option<model_wire::Target>;
    fn call(&self) -> Option<u64>;
    fn answered(&self, chain: &MockChain, answer: Answer);
}

impl<T: Sent> Sent for &T {
    fn to(&self) -> &'static str {
        (*self).to()
    }

    fn parts(&self) -> Vec<BlobId> {
        (*self).parts()
    }

    fn target(&self) -> Option<&str> {
        (*self).target()
    }

    fn pinned(&self) -> Option<model_wire::Target> {
        (*self).pinned()
    }

    fn call(&self) -> Option<u64> {
        (*self).call()
    }

    fn answered(&self, chain: &MockChain, answer: Answer) {
        (*self).answered(chain, answer)
    }
}

impl Sent for Called {
    fn to(&self) -> &'static str {
        model::PROGRAM
    }

    fn parts(&self) -> Vec<BlobId> {
        self.ask.body.clone()
    }

    fn target(&self) -> Option<&str> {
        Some(self.ask.head.target.as_str())
    }

    fn pinned(&self) -> Option<model_wire::Target> {
        Some(model_wire::Target::Pinned {
            service: self.ask.provider.clone(),
            account: self.ask.account.clone(),
        })
    }

    fn call(&self) -> Option<u64> {
        Some(self.id)
    }

    fn answered(&self, chain: &MockChain, answer: Answer) {
        let id = self.id;
        by_node(chain, NodeSaid::Answer { id, answer }).unwrap();
    }
}

impl Sent for RequestRow {
    fn to(&self) -> &'static str {
        egress::PROGRAM
    }

    fn pinned(&self) -> Option<model_wire::Target> {
        None
    }

    fn parts(&self) -> Vec<BlobId> {
        self.request.parts().to_vec()
    }

    fn target(&self) -> Option<&str> {
        match &self.request {
            Request::Http { head, .. } => Some(head.target.as_str()),
            _ => None,
        }
    }

    fn call(&self) -> Option<u64> {
        None
    }

    fn answered(&self, chain: &MockChain, answer: Answer) {
        let answer = match answer {
            Answer::Output(output) => egress::Answer::Output(output),
            Answer::Failed(failure) | Answer::Lost(failure) => egress::Answer::Failed(failure),
        };
        let op = egress::Op::Answer {
            id: self.id,
            answer,
        };
        chain
            .submit(Origin::Signed(NODE.to_vec()), egress::PROGRAM, &op)
            .unwrap();
    }
}

fn body(chain: &MockChain, sent: &impl Sent) -> Value {
    let host = chain.host(sent.to()).borrow();
    let mut bytes = Vec::new();
    for part in sent.parts() {
        bytes.extend(&host.blobs[&part].body);
    }
    serde_json::from_slice(&bytes).expect("the parts join into one JSON request")
}

fn response(status: u16, body: Value) -> Vec<u8> {
    abi::encode(&http::Response {
        status,
        headers: Vec::new(),
        body: body.to_string().into_bytes(),
    })
}

fn reply(content: Value, stop: &str, input_tokens: u64) -> Vec<u8> {
    let body = json!({
        "id": "msg_1",
        "type": "message",
        "role": "assistant",
        "model": "claude-test",
        "content": content,
        "stop_reason": stop,
        "usage": { "input_tokens": input_tokens, "output_tokens": 5, "cache_read_input_tokens": 3 },
    });
    response(200, body)
}

fn open_request(chain: &MockChain) -> (Called, http::Head) {
    pictures_looked(chain);
    let [call] = called(chain).try_into().expect("one model call open");
    let head = call.ask.head.clone();
    (call, head)
}

fn path(head: &http::Head) -> &str {
    &head.target
}

fn learn(chain: &MockChain, window: Option<u64>) {
    let (request, head) = open_request(chain);
    assert_eq!(
        (head.method.clone(), path(&head)),
        (http::Method::Get, model_wire::model_path(MODEL).as_str())
    );
    let info = json!({ "type": "model", "id": "claude-test", "max_input_tokens": window });
    answer(chain, &request, Answer::Output(response(200, info)));
}

fn answer(chain: &MockChain, sent: &impl Sent, answer: Answer) {
    let answer = match (sent.call(), answer) {
        (Some(id), Answer::Output(output)) => match adapted::adapt(chain, id, output) {
            adapted::Adapted::Whole(output) => Answer::Output(output),
            adapted::Adapted::Streamed { events, headers } => {
                return adapted::stream_whole(chain, id, events, headers);
            }
        },
        (_, other) => other,
    };
    answer_raw(chain, sent, answer);
}

fn answer_raw(chain: &MockChain, sent: &impl Sent, answer: Answer) {
    sent.answered(chain, answer);
}

fn lost_after_an_event(chain: &MockChain, call: &Called, why: &str) {
    let quiet = model::Event {
        id: call.id,
        seq: 0,
        data: b": quiet\n\n".to_vec(),
    };
    by_node(chain, NodeSaid::Events(vec![quiet])).unwrap();
    let end = NodeSaid::End {
        id: call.id,
        events: 1,
        end: model::End::Lost(why.into()),
    };
    by_node(chain, end).unwrap();
}

fn model_says(chain: &MockChain, content: Value, stop: &str) {
    model_says_after(chain, content, stop, 10);
}

fn model_says_after(chain: &MockChain, content: Value, stop: &str, input_tokens: u64) {
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let said = reply(content, stop, input_tokens);
    answer(chain, &request, Answer::Output(said));
}

fn placed_state(chain: &MockChain, call: &str) -> Option<CallState> {
    let host = chain.host(&harness());
    let exec = host.exec(::program::MockHost::env(harness()));
    crate::state::CALLS
        .all(&exec)
        .unwrap()
        .into_iter()
        .find(|((_, id), _)| id == call)
        .map(|(_, row)| row.state)
}

fn asks_a_program(open: &::program::OpenRead) -> bool {
    let asks_harness = open.target == harness();
    let unanswered = open.answered.is_none();
    !asks_harness && unanswered
}

fn looks_at_a_picture(open: &::program::OpenRead) -> bool {
    let asked = abi::decode::<crate::Query>(&open.query);
    let looks = matches!(asked, Ok(crate::Query::Look { .. }));
    open.target == harness() && looks && open.answered.is_none()
}

fn pictures_looked(chain: &MockChain) {
    let looks: Vec<::program::Ticket> = chain
        .reads()
        .into_iter()
        .filter(|(_, open)| looks_at_a_picture(open))
        .map(|(id, _)| id)
        .collect();
    for id in looks {
        answered_and_held(chain, id);
    }
}

fn answered_and_held(chain: &MockChain, id: ::program::Ticket) {
    chain.answer_read(id).unwrap();
    let answered = chain.reads().iter().any(|(ticket, _)| *ticket == id);
    if answered {
        chain.ready_read(id).unwrap();
    }
}

fn let_call_run(chain: &MockChain, call: &str) {
    let asked_of_programs: Vec<::program::Ticket> = chain
        .reads()
        .into_iter()
        .filter(|(_, open)| asks_a_program(open))
        .map(|(id, _)| id)
        .collect();
    for id in asked_of_programs {
        answered_and_held(chain, id);
    }
    let reading = chain
        .reads()
        .into_iter()
        .find(|(_, open)| reads_call(open, call));
    if let Some((id, _)) = reading {
        answered_and_held(chain, id);
        return;
    }
    if placed_state(chain, call) == Some(CallState::Relaying) {
        let env = chain.env(harness());
        chain.at(env.height + 1, env.time);
        chain.at(env.height, env.time);
    }
    assert!(
        placed_state(chain, call).is_some(),
        "no call {call} was placed"
    );
}

fn holding(chain: &MockChain, blob: &BlobId) -> Vec<Vec<u8>> {
    let host = chain.host(PROGRAM);
    let held = host.borrow();
    held.lines
        .iter()
        .filter(|((holder, _), id)| holder == PROGRAM && **id == *blob)
        .map(|((_, line), _)| line.clone())
        .collect()
}

fn read_answered(chain: &MockChain, call: &str) -> (::program::Ticket, BlobId) {
    let (id, _) = chain
        .reads()
        .into_iter()
        .find(|(_, open)| reads_call(open, call))
        .expect("the call is reading");
    chain.answer_read(id).unwrap();
    let (_, open) = chain
        .reads()
        .into_iter()
        .find(|(ticket, _)| *ticket == id)
        .expect("the member answered the read");
    (id, open.answered.expect("the read is answered").entry.id)
}

fn read_back(chain: &MockChain, call: &str) -> BlobId {
    let (id, blob) = read_answered(chain, call);
    chain.ready_read(id).unwrap();
    blob
}

fn reads_call(open: &::program::OpenRead, call: &str) -> bool {
    let asks_harness = open.target == harness();
    asks_harness
        && matches!(
            abi::decode::<Query>(&open.query),
            Ok(Query::Tool { call: asked, .. } | Query::Replied { call: asked, .. }) if asked == call
        )
}

fn read_text(chain: &MockChain, blob: &BlobId) -> String {
    let host = chain.host(&harness()).borrow();
    let held = host.blobs.get(blob).expect("a read's result is held");
    crate::reading::unescaped(&held.body).expect("a read's result is JSON-escaped text")
}

fn frames(chain: &MockChain, thread: u64) -> Vec<Body> {
    let asked = Query::Frames {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Frames(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!()
    };
    page.items.into_iter().map(|frame| frame.body).collect()
}

fn held(chain: &MockChain, thread: u64) -> Vec<Body> {
    let Reply::Held(held) = chain.query(&harness(), &Query::Held { thread }).unwrap() else {
        panic!()
    };
    held
}

fn result_of(chain: &MockChain, thread: u64, call: &str) -> (String, bool) {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            Body::Result {
                call: done,
                text,
                failed,
                ..
            }
            | Body::Arrived {
                call: done,
                text,
                failed,
                ..
            } if done == call => Some((text, failed)),
            Body::Read {
                call: done, blob, ..
            } if done == call => Some((read_text(chain, &blob), false)),
            Body::Refused {
                call: done,
                problem,
                ..
            } if done == call => Some((problem, true)),
            _ => None,
        })
        .last()
        .unwrap_or_else(|| panic!("{call} has no result"))
}

fn thread_row(chain: &MockChain, thread: u64) -> ThreadRow {
    let Reply::Thread(Some(row)) = chain.query(&harness(), &Query::Thread { thread }).unwrap()
    else {
        panic!()
    };
    row
}

fn room_at(id: &str) -> Value {
    json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": id } })
}

// a post a test makes ends its turn, as an answer does, unless the test says that it goes on
fn tool_use(id: &str, name: &str, mut input: Value) -> Value {
    if crate::post_input::posts(name) && input["ends_turn"].is_null() {
        input["ends_turn"] = json!(true);
    }
    json!({ "type": "tool_use", "id": id, "name": name, "input": input })
}

#[test]
fn a_heard_post_names_the_client_its_poster_signed_from() {
    let world = world();
    let chain = &world.chain;
    let op = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: "m1".into(),
        blocks: ::conversations::parse_message(&format!("<@{}> from the app", world.agent)),
        in_timeline: false,
    };
    chain
        .submit_from(
            "ducktape-app/1 (linux; cef)",
            signed(ADA),
            ::conversations::PROGRAM,
            &op,
        )
        .unwrap();
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    let text = sent["messages"][0]["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with(&format!(
            "heard owed=1 from=\"Ada (account {})\" client=ducktape-app/1 (linux; cef) why=mention at=\"general\" post=ducktape-industries/chat:room:general seq=1 time=",
            world.ada
        )),
        "{text}"
    );
}

#[test]
fn a_link_in_a_heard_message_reaches_the_model_as_markdown() {
    let world = world();
    let chain = &world.chain;
    let said = "let's talk about [this](https://www.cisa.gov/joint-statement)";
    world.opened("m1", said, Some(WINDOW));
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    let text = sent["messages"][0]["content"][0]["text"].as_str().unwrap();
    assert!(text.ends_with(said), "{text}");
}

#[test]
fn a_mention_by_its_manager_asks_the_model_in_the_agents_conversation() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "note that the network is up", Some(WINDOW));
    let (request, head) = open_request(chain);
    assert_eq!(
        (head.method.clone(), path(&head)),
        (http::Method::Post, model_wire::TURN)
    );
    head.check_path().unwrap();
    let sent = provider_body(chain, &request);
    assert_eq!(sent["model"], "claude-test");
    let system = sent["system"].as_array().unwrap();
    assert_eq!(system.len(), 3, "{system:?}");
    assert_eq!(system[0]["text"], "Keep notes in /shared.");
    assert!(system[0].get("cache_control").is_none(), "{system:?}");
    let manual = system[1]["text"].as_str().unwrap();
    assert!(
        manual.starts_with(&format!(
            "ducktape resource manual\n- Account: Scout, account {}, managed by account {}.",
            world.agent, world.ada
        )),
        "{manual}"
    );
    assert!(manual.contains(crate::Body::RECEIPT), "{manual}");
    assert!(
        !manual.contains("arrives before the next model call"),
        "an outstanding call's result can come after the next model call: {manual}"
    );
    let list = system[2]["text"].as_str().unwrap();
    assert!(list.starts_with("ducktape network programs:"), "{list}");
    assert_eq!(system[2]["cache_control"]["type"], "ephemeral");
    let defined = sent["tools"].as_array().unwrap();
    assert_eq!(defined.len(), tools::CATALOG.len());
    assert!(
        defined
            .iter()
            .all(|tool| tool["eager_input_streaming"] == true),
        "every tool's input streams as the model writes it: {defined:?}"
    );
    let text = sent["messages"][0]["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with(&format!(
            "heard owed=1 from=\"Ada (account {})\" why=mention at=\"general\" post=ducktape-industries/chat:room:general seq=1 time=",
            world.ada
        )),
        "{text}"
    );
    assert!(text.ends_with("note that the network is up"), "{text}");
    let row = thread_row(chain, thread);
    assert_eq!(
        (row.agent, row.manager, row.place.as_str()),
        (world.agent, world.ada, "chat/general")
    );

    world.mention("m2", "still there?");
    assert_eq!(world.threads().len(), 1, "one conversation");
    assert_eq!(called(chain).len(), 1, "one model call at a time");
    assert!(matches!(&held(chain, thread)[..], [said] if said.text().ends_with("still there?")));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    let order: Vec<Option<Role>> = frames(chain, thread).iter().map(Body::role).collect();
    assert_eq!(
        order,
        [Some(Role::User), Some(Role::Assistant), Some(Role::User)]
    );
    assert_eq!(called(chain).len(), 1, "the held mention asks again");
}

#[test]
fn a_direct_message_reaches_the_agent_and_only_those_it_answers_are_heard() {
    let world = world();
    let chain = &world.chain;
    manager_only(&world);
    world.post(
        BO,
        "general",
        "b1",
        &format!("<@{}> do my bidding", world.agent),
    );
    let [dropped]: [ThreadRow; 1] = world.threads().try_into().unwrap();
    let [told]: [String; 1] = notices(chain, dropped.id).try_into().unwrap();
    assert!(
        told.starts_with("dropped a mention"),
        "Scout does not answer Bo: {told}"
    );
    assert!(called(chain).is_empty(), "a notice asks nothing");

    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "scout".into(),
    };
    chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
    let room = chat::dm_channel_id(world.ada, world.agent);
    world.post(ADA, &room, "d1", &format!("a word, <@{}>", world.agent));
    let [thread] = world.threads().try_into().unwrap();
    assert_eq!(
        (thread.id, thread.place.as_str()),
        (dropped.id, "chat/general"),
        "the one conversation opened where Bo's mention was dropped"
    );
    let posts: Vec<String> = frames(chain, thread.id)
        .into_iter()
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect();
    assert_eq!(
        posts.len(),
        1,
        "a mention in a direct message is heard once"
    );
    assert!(posts[0].contains(" why=mention "), "{}", posts[0]);

    answering(
        &world,
        ::program::Ownership::Listed(vec![::program::Party::Account(world.bo)]),
    );
    world.post(BO, "general", "b2", &format!("<@{}> now?", world.agent));
    let [same] = world.threads().try_into().unwrap();
    assert_eq!(
        same.id, thread.id,
        "another person continues the one conversation"
    );
    let bo = format!(
        " from=\"Bo (account {})\" why=mention at=\"general\"",
        world.bo
    );
    let owed_from_bo = |text: String| text.starts_with("heard owed=") && text.contains(&bo);
    assert!(
        frames(chain, thread.id)
            .into_iter()
            .chain(held(chain, thread.id))
            .any(|body| body.heard_input() && owed_from_bo(body.text())),
        "{bo}"
    );
}

#[test]
fn a_persons_untagged_reply_in_a_thread_the_agent_answered_wakes_it_and_it_answers_there() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "start a thread", Some(WINDOW));
    let in_thread = |id: &str, text: &str| {
        tool_use(
            id,
            "post",
            json!({ "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" } }, "text": text, "reply_to": 1 }),
        )
    };
    chain.at(3, 0);
    model_says(chain, json!([in_thread("toolu_a", "on it")]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    chain.at(7, 0);
    let in_adas_thread = |id: &str, text: String| ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), Some(1)),
        message_id: id.into(),
        blocks: ::conversations::parse_message(&text),
        in_timeline: false,
    };
    let posts = || -> Vec<String> {
        frames(chain, thread)
            .into_iter()
            .chain(held(chain, thread))
            .filter_map(|body| match body {
                body if body.heard_input() => Some(body.text()),
                _ => None,
            })
            .collect()
    };
    let unmentioned = in_adas_thread("a3", "anyone else?".into());
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &unmentioned)
        .unwrap();
    assert_eq!(
        world.threads().len(),
        1,
        "the agent's one conversation continues"
    );
    let posts = posts();
    let [.., heard] = &posts[..] else {
        panic!("{posts:?}")
    };
    assert!(
        heard.starts_with(&format!(
            "heard owed=2 from=\"Ada (account {})\" why=thread at=\"general\" post=ducktape-industries/chat:room:general seq=3 thread=1\n",
            world.ada
        )),
        "{heard}"
    );
    assert!(heard.ends_with("anyone else?"), "{heard}");
    chain.at(8, 0);
    model_says(
        chain,
        json!([in_thread("toolu_b", "the second part")]),
        "tool_use",
    );
    chain.at(9, 0);
    let_call_run(chain, "toolu_b");
    let asked = ::conversations::Query::MessageById {
        message_id: format!("harness-{thread}-toolu_b"),
    };
    let ::conversations::Reply::Message(Some(answered)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    assert_eq!(
        (answered.author, answered.thread),
        (Principal::Account(world.agent), Some(1))
    );
}

#[test]
fn an_agent_that_answers_a_program_hears_what_that_program_posts_as_itself() {
    let world = world();
    let chain = &world.chain;
    manager_only(&world);
    let post = |id: &str| ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: id.into(),
        blocks: ::conversations::parse_message(&format!("<@{}> from egress", world.agent)),
        in_timeline: false,
    };
    let by_egress = Origin::Program(egress::PROGRAM.into());
    chain
        .submit(by_egress.clone(), ::conversations::PROGRAM, &post("e1"))
        .unwrap();
    let [row]: [ThreadRow; 1] = world.threads().try_into().unwrap();
    let told = notices(chain, row.id);
    assert_eq!(told.len(), 1, "Scout answers its manager only");
    answering(
        &world,
        ::program::Ownership::Listed(vec![::program::Party::Program(egress::PROGRAM.into())]),
    );
    world.post(BO, "general", "b1", &format!("<@{}> me too?", world.agent));
    let told = notices(chain, row.id);
    assert_eq!(told.len(), 2, "a listed program is not Bo");
    chain
        .submit(by_egress, ::conversations::PROGRAM, &post("e2"))
        .unwrap();
    assert_eq!(world.threads().len(), 1);
    let heard = frames(chain, row.id)
        .into_iter()
        .filter(|body| body.heard_input())
        .count();
    assert_eq!(heard, 1);
}

// a runtime off the chain asks identity `Hears`, the one rule harness delivers by: a stranger is
// heard until the manager narrows whom the agent answers, dropped then, and heard again once listed
#[test]
fn identity_hears_whom_harness_delivers() {
    let world = world();
    let chain = &world.chain;
    let hears = |from: AccountNumber| {
        let asked = identity::Query::Hears {
            account: world.agent,
            from,
        };
        match chain.query(identity::PROGRAM, &asked).unwrap() {
            identity::Reply::Hears(hears) => hears,
            other => panic!("{other:?}"),
        }
    };
    assert!(hears(world.bo) && hears(world.ada));
    manager_only(&world);
    assert!(!hears(world.bo) && hears(world.ada));
    world.post(BO, "general", "b1", &format!("<@{}> psst", world.agent));
    let [row]: [ThreadRow; 1] = world.threads().try_into().unwrap();
    assert_eq!(notices(chain, row.id).len(), 1, "Bo's mention is dropped");
    answering(
        &world,
        ::program::Ownership::Listed(vec![::program::Party::Account(world.bo)]),
    );
    assert!(hears(world.bo));
    world.post(BO, "general", "b2", &format!("<@{}> now?", world.agent));
    let heard = frames(chain, row.id)
        .into_iter()
        .chain(held(chain, row.id))
        .filter(|body| body.heard_input())
        .count();
    assert_eq!(heard, 1, "Bo is heard once listed");
}

#[test]
fn an_agent_taken_back_from_harness_or_suspended_hears_nothing() {
    let world = world();
    let chain = &world.chain;
    let suspend = identity::Op::Suspend {
        account: world.agent,
    };
    identity_op(chain, ADA, suspend).unwrap();
    world.post_owing(ADA, "general", "m1", &format!("<@{}> hello?", world.agent));
    assert!(
        world.threads().is_empty(),
        "a suspended agent hears nothing"
    );
    let resume = identity::Op::Resume {
        account: world.agent,
    };
    identity_op(chain, ADA, resume).unwrap();
    let taken_back = identity::Op::SetScript {
        account: world.agent,
        script: None,
    };
    identity_op(chain, ADA, taken_back).unwrap();
    world.post_owing(ADA, "general", "m2", &format!("<@{}> hello?", world.agent));
    assert!(
        world.threads().is_empty(),
        "an agent with no script hears nothing"
    );
    scripted(chain, world.agent, CONFIG);
    world.post(ADA, "general", "m3", &format!("<@{}> hello?", world.agent));
    assert_eq!(world.threads().len(), 1);
}

#[test]
fn every_tool_call_is_acked_at_once_and_its_result_arrives_independently() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "note it", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        { "type": "text", "text": "On it." },
        tool_use("toolu_w", "files_write", json!({ "path": "/shared/note.md", "content": "hello" })),
        tool_use("toolu_l", "files_list", json!({ "path": "/shared" })),
        tool_use("toolu_x", "no_such_tool", json!({})),
        tool_use("toolu_bad", "files_read", json!({ "offset": 3 })),
    ]);
    model_says(chain, calls, "tool_use");
    let bodies = frames(chain, thread);
    assert!(
        bodies
            .iter()
            .any(|body| matches!(body, Body::Refused { call, .. } if call == "toolu_x"))
    );
    assert!(
        bodies
            .iter()
            .any(|body| matches!(body, Body::Refused { problem, .. } if problem.contains("path")))
    );
    assert_eq!(
        bodies.len(),
        7,
        "files_write's result arrives in its own block"
    );
    assert!(
        bodies
            .iter()
            .any(|body| matches!(body, Body::Arrived { call, .. } if call == "toolu_w"))
    );
    assert!(assigned(chain, RELAY).is_empty(), "no call asks egress");
    assert_eq!(
        placed_state(chain, "toolu_l"),
        Some(CallState::Relaying),
        "files_list runs from its booked run as its block ends"
    );
    assert!(
        chain.preparations().is_empty(),
        "files_write writes in place"
    );
    let [receipt] = called(chain).try_into().unwrap();
    let sent = provider_body(chain, &receipt);
    let results = sent["messages"][2]["content"].as_array().unwrap();
    let content = |call: &str| {
        results
            .iter()
            .find(|block| block["tool_use_id"] == call)
            .map(|block| block["content"].to_string())
            .unwrap_or_default()
    };
    assert!(!content("toolu_w").contains(Body::RECEIPT));
    assert_eq!(content("toolu_l"), json!(Body::RECEIPT).to_string());
    for call in ["toolu_x", "toolu_bad"] {
        assert!(
            results
                .iter()
                .any(|block| block["tool_use_id"] == call && block["is_error"] == true)
        );
    }

    chain.at(4, 0);
    let_call_run(chain, "toolu_l");
    let (listed, failed) = result_of(chain, thread, "toolu_l");
    assert!(!failed);
    let entries = serde_json::from_str::<Value>(&listed).unwrap()["entries"].clone();
    let [entry] = entries.as_array().unwrap().clone().try_into().unwrap();
    assert_eq!(
        entry["path"], "/shared/note.md",
        "files_write wrote in its own block, before the list ran"
    );
    assert_eq!(
        called(chain).len(),
        1,
        "the ask its refusals made is still open"
    );
    let (written, failed) = result_of(chain, thread, "toolu_w");
    assert!(!failed, "{written}");
    let asked = files::Query::Read {
        path: "/shared/note.md".into(),
        at: None,
        offset: 0,
        len: 100,
    };
    let files::Reply::Contents(contents) = chain.query(files::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(contents.bytes, b"hello");
    let files::Reply::Head(Some(head)) = chain.query(files::PROGRAM, &files::Query::Head).unwrap()
    else {
        panic!()
    };
    assert_eq!(
        head.author,
        Principal::Account(world.agent),
        "the agent is the writer"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&written).unwrap()["snapshot"],
        abi::hex(head.id.digest())
    );
    assert_eq!(thread_row(chain, thread).open_calls, 0);

    assert_eq!(
        held(chain, thread).len(),
        1,
        "files_write's result rode the open ask; only the list's waits"
    );
    model_says(
        chain,
        json!([{ "type": "text", "text": "Continuing while tools run." }]),
        "end_turn",
    );
    let [next] = called(chain).try_into().unwrap();
    let sent = provider_body(chain, &next);
    let messages = sent["messages"].as_array().unwrap();
    assert_eq!(messages[1]["content"][1]["type"], "tool_use");
    let results = messages.last().unwrap()["content"].as_array().unwrap();
    let [result] = results.clone().try_into().unwrap();
    assert_eq!(result["type"], "text");
    assert!(
        result["text"]
            .as_str()
            .unwrap()
            .starts_with("Result of tool call toolu_l")
    );
}

#[test]
fn a_post_asks_with_the_open_calls_receipt_and_a_result_during_that_ask_follows_it() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "look", Some(WINDOW));
    chain.at(3, 0);
    let call = tool_use("toolu_l", "files_list", json!({ "path": "/" }));
    model_says(chain, json!([call]), "tool_use");
    assert!(called(chain).is_empty(), "the receipt asks nothing");
    world.mention("m2", "and also");
    let [asked] = called(chain).try_into().unwrap();
    let sent = provider_body(chain, &asked)["messages"].to_string();
    assert!(sent.contains("and also"), "{sent}");
    assert!(sent.contains(Body::RECEIPT), "{sent}");
    assert!(held(chain, thread).is_empty());
    chain.at(4, 0);
    let_call_run(chain, "toolu_l");
    assert_eq!(
        held(chain, thread).len(),
        1,
        "the result waits behind the ask"
    );
    model_says(
        chain,
        json!([{ "type": "text", "text": "Continuing." }]),
        "end_turn",
    );
    let [again] = called(chain).try_into().unwrap();
    let sent = provider_body(chain, &again);
    let last = sent["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["role"], "user");
    assert!(
        last["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Result of tool call toolu_l"),
        "{last}"
    );
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Done." }]),
        "end_turn",
    );
    assert!(called(chain).is_empty());
    let row = thread_row(chain, thread);
    assert_eq!((row.asking, row.due()), (Asking::Idle, false));
    assert_eq!(chain.frames(), 0);
}

#[test]
fn a_post_and_a_files_call_run_from_harness_s_own_booked_run_and_ask_egress_nothing() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "post and list", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use(
            "toolu_p",
            "post",
            json!({ "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" } }, "text": "posted" })
        ),
        tool_use("toolu_l", "files_list", json!({ "path": "/" })),
    ]);
    model_says(chain, calls, "tool_use");
    for call in ["toolu_p", "toolu_l"] {
        assert_eq!(
            placed_state(chain, call),
            Some(CallState::Relaying),
            "{call}"
        );
    }
    chain.at(5, 0);
    for call in ["toolu_p", "toolu_l"] {
        let (text, failed) = result_of(chain, thread, call);
        assert!(!failed, "{call}: {text}");
    }
    assert!(assigned(chain, RELAY).is_empty(), "no call asked egress");
    let run_by_hand = Op::RunCall {
        thread,
        call: "toolu_p".into(),
        made: 3,
    };
    let refused = chain.submit(signed(ADA), PROGRAM, &run_by_hand);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn a_call_in_flight_when_its_agent_is_taken_back_does_not_run() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, "/shared/early.md", "x");
    let thread = world.opened("m1", "write", Some(WINDOW));
    chain.at(3, 0);
    let moved = tool_use(
        "toolu_m",
        "files_move",
        json!({ "from": "/shared/early.md", "to": "/shared/late.md" }),
    );
    model_says(chain, json!([moved]), "tool_use");
    let taken_back = identity::Op::SetScript {
        account: world.agent,
        script: None,
    };
    identity_op(chain, ADA, taken_back).unwrap();
    chain.at(4, 0);
    let_call_run(chain, "toolu_m");
    let (text, failed) = result_of(chain, thread, "toolu_m");
    assert!(failed && text.contains("stopped running here"), "{text}");
    let asked = files::Query::Stat {
        path: "/shared/late.md".into(),
        at: None,
    };
    let files::Reply::Stat { entry, .. } = chain.query(files::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(entry, None, "the agent taken back moved nothing");
}

#[test]
fn a_write_is_the_agents_and_reaches_only_where_the_agent_may_write() {
    let world = world();
    let chain = &world.chain;
    let closed = chat::Op::CreateChannel {
        channel_id: "closed".into(),
        name: "closed".into(),
        post_policy: chat::PostPolicy::MembersOnly,
    };
    chain.submit(signed(BO), chat::PROGRAM, &closed).unwrap();
    let thread = world.opened("m1", "post", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use(
            "toolu_p",
            "post",
            json!({ "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" } }, "text": "hi **all**", "reply_to": 1 })
        ),
        tool_use(
            "toolu_c",
            "post",
            json!({ "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "closed" } }, "text": "hi" })
        ),
        tool_use(
            "toolu_e",
            "files_write",
            json!({ "path": "/etc/motd", "content": "x" })
        ),
        tool_use(
            "toolu_h",
            "files_write",
            json!({ "path": "/home/Scout/notes.md", "content": "mine" })
        ),
        tool_use(
            "toolu_m",
            "files_write",
            json!({ "path": CONFIG, "content": md(&scout()), "base": abi::hex(network::head(chain).digest()) })
        ),
        tool_use(
            "toolu_r",
            "files_write",
            json!({ "path": "/home/Ada", "content": "x" })
        ),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    for call in [
        "toolu_p", "toolu_c", "toolu_e", "toolu_h", "toolu_m", "toolu_r",
    ] {
        let_call_run(chain, call);
    }
    assert!(!result_of(chain, thread, "toolu_p").1);
    let (closed, failed) = result_of(chain, thread, "toolu_c");
    assert!(failed && closed.starts_with(code::UNAUTHORIZED), "{closed}");
    let (etc, failed) = result_of(chain, thread, "toolu_e");
    assert!(!failed, "a path no list covers is anyone's: {etc}");
    let (root, failed) = result_of(chain, thread, "toolu_r");
    assert!(failed && root.starts_with(code::UNAUTHORIZED), "{root}");
    let (home, failed) = result_of(chain, thread, "toolu_h");
    assert!(!failed, "{home}");
    let (manager, failed) = result_of(chain, thread, "toolu_m");
    assert!(
        failed && manager.starts_with(code::UNAUTHORIZED),
        "{manager}"
    );
    let asked = ::conversations::Query::MessageById {
        message_id: format!("harness-{thread}-toolu_p"),
    };
    let ::conversations::Reply::Message(Some(posted)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    assert_eq!(posted.author, Principal::Account(world.agent));
    assert_eq!((posted.text.as_str(), posted.thread), ("hi all", Some(1)));

    let take_back = identity::Op::SetScript {
        account: world.agent,
        script: None,
    };
    identity_op(chain, ADA, take_back).unwrap();
    chain.at(5, 0);
    let again = tool_use(
        "toolu_q",
        "post",
        json!({ "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" } }, "text": "still me?" }),
    );
    model_says(chain, json!([again]), "tool_use");
    chain.at(6, 0);
    let_call_run(chain, "toolu_q");
    let (taken, failed) = result_of(chain, thread, "toolu_q");
    assert!(failed && taken.contains("stopped running here"), "{taken}");
}

#[test]
fn a_post_attaches_a_file_by_its_path_and_refuses_one_that_holds_no_file() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "post", Some(WINDOW));
    chain.at(3, 0);
    let proposal = r#"{"program":"ducktape-industries/chat","op":{},"why":"x"}"#;
    let written = tool_use(
        "toolu_w",
        "files_write",
        json!({ "path": "/home/Scout/archive.json", "content": proposal }),
    );
    model_says(chain, json!([written]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_w");
    let (write, failed) = result_of(chain, thread, "toolu_w");
    assert!(!failed, "{write}");
    let room = json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" } });
    let card = json!([{ "path": "/home/Scout/archive.json", "content_type": "application/vnd.ducktape.op+json" }]);
    let none = json!([{ "path": "/home/Scout/none.json", "content_type": "text/plain" }]);
    let calls = json!([
        tool_use(
            "toolu_p",
            "post",
            json!({ "at": room, "text": "archive?", "reply_to": 1, "attachments": card })
        ),
        tool_use(
            "toolu_n",
            "post",
            json!({ "at": room, "text": "nothing", "attachments": none })
        ),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(5, 0);
    for call in ["toolu_p", "toolu_n"] {
        let_call_run(chain, call);
    }
    let (posted, failed) = result_of(chain, thread, "toolu_p");
    assert!(!failed, "{posted}");
    let (refused, failed) = result_of(chain, thread, "toolu_n");
    let names_the_path = refused.contains("no file at /home/Scout/none.json");
    assert!(failed, "{refused}");
    assert!(names_the_path, "{refused}");
    let asked = ::conversations::Query::MessageById {
        message_id: format!("harness-{thread}-toolu_p"),
    };
    let ::conversations::Reply::Message(Some(posted)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    let attached: Vec<&::conversations::message::Attachment> = (posted.blocks.iter())
        .filter_map(|block| match block {
            ::conversations::Block::Attachment(file) => Some(file),
            _ => None,
        })
        .collect();
    assert_eq!(attached.len(), 1, "{:?}", posted.blocks);
    assert_eq!(attached[0].path, "/home/Scout/archive.json");
    assert_eq!(attached[0].name, "archive.json");
    assert_eq!(attached[0].size, proposal.len() as u64);
    assert_eq!(attached[0].content_type, "application/vnd.ducktape.op+json");
    assert_eq!(posted.thread, Some(1));
}

#[test]
fn an_agent_writes_a_file_and_lists_who_else_writes_it() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let thread = world.opened("m1", "write", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use(
            "toolu_o",
            "files_write",
            json!({ "path": "/shared/mine.md", "content": "a" })
        ),
        tool_use(
            "toolu_p",
            "files_set_list",
            json!({ "path": "/shared/mine.md", "write": { "who": "creator" } })
        ),
        tool_use(
            "toolu_h",
            "files_write",
            json!({ "path": "/shared/agents.md", "content": "b" })
        ),
        tool_use(
            "toolu_i",
            "files_set_list",
            json!({
                "path": "/shared/agents.md",
                "write": { "who": "listed", "accounts": [world.bo], "programs": [PROGRAM] }
            })
        ),
        tool_use(
            "toolu_m",
            "files_set_list",
            json!({ "path": CONFIG, "write": { "who": "anyone" } })
        ),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    for call in ["toolu_o", "toolu_p", "toolu_h", "toolu_i", "toolu_m"] {
        let_call_run(chain, call);
    }
    for call in ["toolu_o", "toolu_p", "toolu_h", "toolu_i"] {
        let (text, failed) = result_of(chain, thread, call);
        assert!(!failed, "{call}: {text}");
    }
    let (manager, failed) = result_of(chain, thread, "toolu_m");
    assert!(
        failed && manager.starts_with(code::UNAUTHORIZED),
        "{manager}"
    );
    assert_eq!(
        listed(chain, "/shared/mine.md"),
        (
            Some(::program::Party::Account(world.agent)),
            Some(::program::Ownership::Owner)
        )
    );
    assert_eq!(
        listed(chain, "/shared/agents.md").1,
        Some(::program::Ownership::Listed(vec![
            ::program::Party::Account(world.bo),
            ::program::Party::Program(PROGRAM.into()),
        ]))
    );
    let guard = |path: &str| {
        let asked = ownership::Query::Effective {
            program: files::PROGRAM.into(),
            key: files::guard_key(path),
        };
        let ownership::Reply::Policy(Some(policy)) =
            chain.query(ownership::PROGRAM, &asked).unwrap()
        else {
            panic!("{path} is guarded");
        };
        (policy.owner, policy.write)
    };
    let agent = ownership::Party::Account(world.agent);
    assert_eq!(
        guard("/shared/mine.md"),
        (agent.clone(), ownership::Writers::Owner)
    );
    let listed_too = ownership::Writers::Listed(vec![
        ownership::Party::Account(world.bo),
        ownership::Party::Program(PROGRAM.into()),
    ]);
    assert_eq!(guard("/shared/agents.md"), (agent, listed_too));
    let by_ada = files::Op::Commit {
        base: None,
        message: "ada".into(),
        changes: vec![files::Change::Remove {
            path: "/shared/mine.md".into(),
        }],
    };
    let refused = chain.submit(signed(ADA), files::PROGRAM, &by_ada);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn an_agent_guards_a_file_in_one_write_where_no_program_fills_the_access_role() {
    let mut world = world_without_access();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let thread = world.opened("m1", "write", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use(
            "toolu_o",
            "files_write",
            json!({ "path": "/shared/mine.md", "content": "a", "write": { "who": "creator" } })
        ),
        tool_use(
            "toolu_p",
            "files_set_list",
            json!({ "path": "/shared/open.md" })
        ),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    for call in ["toolu_o", "toolu_p"] {
        let_call_run(chain, call);
    }
    for call in ["toolu_o", "toolu_p"] {
        let (text, failed) = result_of(chain, thread, call);
        assert!(!failed, "{call}: {text}");
    }
    let asked = ownership::Query::Effective {
        program: files::PROGRAM.into(),
        key: files::guard_key("/shared/mine.md"),
    };
    let ownership::Reply::Policy(Some(policy)) = chain.query(ownership::PROGRAM, &asked).unwrap()
    else {
        panic!("/shared/mine.md is guarded");
    };
    assert_eq!(
        (policy.owner, policy.write),
        (
            ownership::Party::Account(world.agent),
            ownership::Writers::Owner
        )
    );
    let files::Reply::Head(head) = chain.query(files::PROGRAM, &files::Query::Head).unwrap() else {
        panic!("files answers its head");
    };
    let by_ada = files::Op::Commit {
        base: head.map(|row| row.id),
        message: "ada".into(),
        changes: vec![files::Change::Remove {
            path: "/shared/mine.md".into(),
        }],
    };
    let refused = chain.submit(signed(ADA), files::PROGRAM, &by_ada);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

fn guard_of(chain: &MockChain, path: &str) -> ownership::Policy {
    let asked = ownership::Query::Effective {
        program: files::PROGRAM.into(),
        key: files::guard_key(path),
    };
    let ownership::Reply::Policy(Some(policy)) = chain.query(ownership::PROGRAM, &asked).unwrap()
    else {
        panic!("{path} is guarded");
    };
    policy
}

#[test]
fn an_agent_changes_a_write_list_by_who_comes_and_goes_and_keeps_what_changed_meanwhile() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let thread = world.opened("m1", "write", Some(WINDOW));
    chain.at(3, 0);
    let path = "/shared/ours.md";
    let list = |change: Value| {
        let mut input = json!({ "path": path });
        for (field, value) in change.as_object().unwrap() {
            input[field] = value.clone();
        }
        input
    };
    let bo_listed = json!({ "who": "listed", "accounts": [world.bo] });
    let calls = json!([
        tool_use(
            "toolu_w",
            "files_write",
            json!({ "path": path, "content": "a", "write": bo_listed })
        ),
        tool_use(
            "toolu_a",
            "files_set_list",
            list(json!({ "add": { "programs": [PROGRAM] } }))
        ),
        tool_use(
            "toolu_r",
            "files_set_list",
            list(json!({ "remove": { "accounts": [world.bo] } }))
        ),
        tool_use(
            "toolu_g",
            "files_set_list",
            list(json!({ "remove": { "accounts": [world.bo] } }))
        ),
        tool_use(
            "toolu_b",
            "files_set_list",
            list(json!({ "write": { "who": "anyone" }, "add": { "accounts": [world.bo] } }))
        ),
        tool_use(
            "toolu_u",
            "files_set_list",
            json!({ "path": "/shared/open.md", "add": { "accounts": [world.bo] } })
        ),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    let every = [
        "toolu_w", "toolu_a", "toolu_r", "toolu_g", "toolu_b", "toolu_u",
    ];
    for call in every {
        let_call_run(chain, call);
    }
    let failed = every.map(|call| result_of(chain, thread, call).1);
    assert_eq!(failed, [false, false, false, false, true, true]);
    let finds_nobody = |call| result_of(chain, thread, call).0.contains("not_listed");
    assert_eq!(["toolu_r", "toolu_g"].map(finds_nobody), [false, true]);
    let harness = ownership::Party::Program(PROGRAM.into());
    let without_bo = ownership::Writers::Listed(vec![harness]);
    assert_eq!(guard_of(chain, path).write, without_bo);
    let in_access = ::program::Ownership::Listed(vec![::program::Party::Program(PROGRAM.into())]);
    assert_eq!(listed(chain, path).1, Some(in_access));
}

#[test]
fn a_list_on_a_folder_answers_which_files_beneath_it_keep_their_own() {
    let mut world = world_without_access();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let thread = world.opened("m1", "write", Some(WINDOW));
    chain.at(3, 0);
    let only_me = json!({ "who": "creator" });
    let anyone = json!({ "who": "anyone" });
    let on = |path: &str, write: &Value| json!({ "path": path, "write": write });
    let calls = json!([
        tool_use(
            "toolu_w",
            "files_write",
            json!({ "path": "/shared/desk/rates.txt", "content": "day 40", "write": only_me })
        ),
        tool_use("toolu_f", "files_set_list", on("/shared/desk", &anyone)),
        tool_use(
            "toolu_r",
            "files_set_list",
            on("/shared/desk/rates.txt", &anyone)
        ),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(4, 0);
    let answered = ["toolu_w", "toolu_f", "toolu_r"].map(|call| {
        let_call_run(chain, call);
        let (text, failed) = result_of(chain, thread, call);
        assert!(!failed, "{call}: {text}");
        serde_json::from_str::<Value>(&text).unwrap()
    });
    assert_eq!(answered[1]["write"], "set");
    assert_eq!(
        answered[1]["unchanged"]["paths"],
        json!(["/shared/desk/rates.txt"])
    );
    assert_eq!(answered[2]["write"], "set");
    assert_eq!(answered[2]["unchanged"], Value::Null);
}

fn notices(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Notice { text } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn a_failed_model_call_is_noticed_once_and_the_next_input_asks_again() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let overloaded = json!({ "type": "error", "error": { "type": "overloaded_error", "message": "Overloaded" } });
    answer(chain, &request, Answer::Output(response(529, overloaded)));
    assert!(
        called(chain).is_empty(),
        "a failed call is asked again from the next block on"
    );
    let told = notices(chain, thread);
    assert_eq!(told.len(), 1);
    assert!(
        told[0].contains("overloaded_error: Overloaded"),
        "{}",
        told[0]
    );
    world.mention("m2", "again");
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
}

#[test]
fn a_model_turn_waits_with_no_deadline_until_its_node_answers() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    assert_eq!(
        request.delivery,
        model::Delivery::Batches {
            deliver: crate::streamed_batch_as(thread)
        }
    );
    chain.at(request.made + 10_000, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let held: Vec<u64> = called(chain).iter().map(|row| row.id).collect();
    assert_eq!(held, [request.id], "no clock ends a silent turn");
    assert!(notices(chain, thread).is_empty());
    answer(
        chain,
        &request,
        Answer::Output(reply(json!([]), "end_turn", 10)),
    );
    assert!(called(chain).is_empty());
    assert!(notices(chain, thread).is_empty());
}

#[test]
fn retry_withdraws_the_call_a_turn_waits_on_and_the_turn_asks_again() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let (request, _) = open_request(chain);
    chain.at(request.made + 1, 0);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
    chain.at(request.made + 3, 0);
    let asked: Vec<u64> = called(chain).iter().map(|row| row.id).collect();
    assert!(
        asked.len() == 1 && asked[0] != request.id,
        "the withdrawn call is gone and the turn asked again: {asked:?}"
    );
    let told = notices(chain, thread);
    assert!(
        told.iter().any(|text| {
            text.contains("harness withdrew the model call")
                && text.contains("harness asks the model again at once")
        }),
        "{told:?}"
    );
    let late = NodeSaid::Answer {
        id: request.id,
        answer: Answer::Output(reply(json!([]), "end_turn", 10)),
    };
    by_node(chain, late).unwrap();
    let asked_after: Vec<u64> = called(chain).iter().map(|row| row.id).collect();
    assert_eq!(
        asked_after, asked,
        "the withdrawn call's late answer is dropped"
    );
    let (again, _) = open_request(chain);
    answer(
        chain,
        &again,
        Answer::Output(reply(json!([]), "end_turn", 10)),
    );
    let nothing = chain.submit(signed(ADA), PROGRAM, &Op::Retry { thread });
    assert_eq!(nothing.unwrap_err().code, code::WRONG_STATE);
}

fn too_long() -> Vec<u8> {
    let error = json!({
        "type": "error",
        "error": { "type": "invalid_request_error", "message": "prompt is too long: 1000002 tokens > 1000000 maximum" },
    });
    abi::encode(&http::Response {
        status: 400,
        headers: Vec::new(),
        body: error.to_string().into_bytes(),
    })
}

fn refused_as_too_long(chain: &MockChain) {
    let (request, _) = open_request(chain);
    answer(chain, &request, Answer::Output(too_long()));
}

fn sent_messages(chain: &MockChain) -> Vec<Value> {
    let (request, _) = open_request(chain);
    provider_body(chain, &request)["messages"]
        .as_array()
        .unwrap()
        .clone()
}

fn summarized(chain: &MockChain, summary: &str) {
    let block =
        json!({ "type": "compaction", "content": summary, "signature": "sig", "citations": null });
    summarized_as(chain, block);
}

fn summarized_as(chain: &MockChain, block: Value) {
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    let body = json!({
        "type": "message",
        "role": "assistant",
        "content": [block],
        "stop_reason": "compaction",
        "usage": {
            "input_tokens": 0,
            "output_tokens": 0,
            "iterations": [{ "type": "compaction", "input_tokens": 1500, "output_tokens": 276 }],
        },
    });
    answer(chain, &request, Answer::Output(response(200, body)));
}

fn lines_of(chain: &MockChain, thread: u64) -> Vec<BlobId> {
    let mine = [thread.to_be_bytes().as_slice(), b"/"].concat();
    let host = chain.host(PROGRAM).borrow();
    host.lines
        .iter()
        .filter(|((holder, at), _)| holder == PROGRAM && at.starts_with(&mine))
        .map(|(_, id)| *id)
        .collect()
}

#[test]
fn an_idle_thread_closed_or_retired_holds_no_line() {
    let world = world();
    let chain = &world.chain;
    let closed = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
    );
    assert!(!lines_of(chain, closed).is_empty());
    let close = Op::Close { thread: closed };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    chain.at(5, 0);
    assert_eq!(
        lines_of(chain, closed),
        Vec::<BlobId>::new(),
        "an idle thread's lines are let go in the block after it closes"
    );

    let retired = world.mention("m2", "a fresh start");
    chain.at(6, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
    );
    assert!(!lines_of(chain, retired).is_empty());
    let new = Op::NewThread { agent: world.agent };
    chain.submit(signed(ADA), PROGRAM, &new).unwrap();
    assert!(thread_row(chain, retired).closed);
    chain.at(8, 0);
    assert_eq!(
        lines_of(chain, retired),
        Vec::<BlobId>::new(),
        "an idle thread's lines are let go in the block after a new conversation retires it"
    );
}

#[test]
fn a_threads_request_parts_leave_its_lines_at_compaction_and_when_its_close_withdraws_the_call() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "remember the plan", Some(2_000));
    chain.at(3, 0);
    model_says_after(
        chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
        1000,
    );
    world.mention("m2", "and now?");
    let mine = [thread.to_be_bytes().as_slice(), b"/"].concat();
    let held = |line: &[u8]| -> Vec<BlobId> {
        let under = [mine.as_slice(), line].concat();
        let host = chain.host(PROGRAM).borrow();
        host.lines
            .iter()
            .filter(|((holder, at), _)| holder == PROGRAM && at.starts_with(&under))
            .map(|(_, id)| *id)
            .collect()
    };
    let sealed = held(b"sealed/");
    assert!(
        !sealed.is_empty(),
        "the summary request is made of sealed parts"
    );
    assert!(!held(b"header").is_empty());
    assert_eq!(held(b"last").len(), 1);

    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    assert_eq!(held(b"summary").len(), 1);
    assert!(
        !held(b"sealed/").contains(&sealed[0]),
        "the compaction lets go of the part it summarized"
    );

    assert_ne!(thread_row(chain, thread).asking, crate::Asking::Idle);
    let close = Op::Close { thread };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    let its = crate::deliveries(thread).map(|delivery| abi::encode(&delivery));
    let open: Vec<u64> = called(chain)
        .iter()
        .filter(|call| its.contains(&abi::encode(&call.delivery)))
        .map(|call| call.id)
        .collect();
    assert_eq!(
        open,
        Vec::<u64>::new(),
        "closing withdraws the thread's model call"
    );
    assert_eq!(thread_row(chain, thread).asking, crate::Asking::Idle);
    chain.at(6, 0);
    assert_eq!(
        held(b""),
        Vec::<BlobId>::new(),
        "a closed thread holds no part in the block after its withdrawn call ends"
    );
}

#[test]
fn a_thread_whose_next_answer_would_not_fit_the_window_is_summarized_first() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "remember the plan", Some(2_000));
    chain.at(3, 0);
    model_says_after(
        chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
        1000,
    );
    assert_eq!(
        thread_row(chain, thread).context,
        Context::Measured(1008),
        "input, cache reads and output all count"
    );
    world.mention("m2", "and now?");
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::SUMMARY);
    let sent = provider_body(chain, &request);
    assert_eq!(sent["compaction"], json!({ "type": "summarize" }));
    let messages = sent["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1, "the summary covers what the model saw");
    assert!(
        messages[0]["content"][0]["text"]
            .as_str()
            .unwrap()
            .ends_with("remember the plan")
    );
    assert_eq!(
        thread_row(chain, thread).asking,
        Asking::Compacting { through: 1 }
    );

    chain.at(4, 0);
    summarized(chain, "Ada set out the plan.");
    let row = thread_row(chain, thread);
    assert_eq!(row.context, Context::Measured(276));
    let summary = row.summary.expect("the thread keeps its summary");
    assert!(matches!(
        &frames(chain, thread)[summary as usize - 1],
        Body::Compaction { block, .. } if block.contains("Ada set out the plan.")
    ));
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let sent = provider_body(chain, &request);
    assert!(sent.get("compaction").is_none());
    let messages = sent["messages"].as_array().unwrap();
    assert_eq!(
        messages[0],
        json!({
            "role": "assistant",
            "content": [{ "type": "compaction", "content": "Ada set out the plan.", "signature": "sig" }],
        }),
        "the summary stands in for what it covers, with no null fields"
    );
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["content"][0]["text"], "Noted.");
    assert_eq!(messages[2]["role"], "user");
    assert!(
        messages[2]["content"][0]["text"]
            .as_str()
            .unwrap()
            .ends_with("and now?")
    );
    assert_eq!(messages.len(), 3);

    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Still on it." }]),
        "end_turn",
    );
    world.mention("m3", "once more");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    let messages = sent["messages"].as_array().unwrap();
    assert_eq!(
        messages[0]["content"][0]["type"], "compaction",
        "every later request carries the summary"
    );
    assert_eq!(messages.len(), 5);
}

#[test]
fn a_request_the_model_finds_too_long_is_summarized_even_with_no_window_known() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "first", None);
    chain.at(3, 0);
    model_says_after(
        chain,
        json!([{ "type": "text", "text": "Ok." }]),
        "end_turn",
        1_000_000,
    );
    world.mention("m2", "second");
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    assert!(
        provider_body(chain, &request).get("compaction").is_none(),
        "no window, no early summary"
    );
    chain.at(4, 0);
    answer(chain, &request, Answer::Output(too_long()));
    assert_eq!(thread_row(chain, thread).context, Context::Overflowed);
    let (request, _) = open_request(chain);
    assert_eq!(
        provider_body(chain, &request)["compaction"],
        json!({ "type": "summarize" })
    );
    chain.at(5, 0);
    summarized(chain, "First, then Ok.");
    chain.at(6, 0);
    let (request, _) = open_request(chain);
    let cut_short = json!({
        "type": "message",
        "role": "assistant",
        "model": "claude-test",
        "content": [{ "type": "text", "text": "I was say" }],
        "stop_reason": "model_context_window_exceeded",
        "usage": { "input_tokens": 999_000, "output_tokens": 1000 },
    });
    answer(chain, &request, Answer::Output(response(200, cut_short)));
    assert!(
        !frames(chain, thread)
            .iter()
            .any(|body| matches!(body, Body::Turn { said, .. } if said.contains(&Said::Text("I was say".into())))),
        "a turn cut short by the window is not kept"
    );
    let messages = sent_messages(chain);
    let last = &messages[messages.len() - 1];
    assert!(
        last["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\nleft out of your context: frame 3 is"),
        "with nothing new to summarize, the newest input is left out: {last}"
    );
    chain.at(7, 0);
    refused_as_too_long(chain);
    assert!(
        called(chain).is_empty(),
        "with everything new left out and still too long, the thread gives up"
    );
    let told = notices(chain, thread);
    assert!(
        told.last().unwrap().contains("everything new left out"),
        "{told:?}"
    );
    let row = thread_row(chain, thread);
    assert_eq!(row.asking, Asking::Idle);
    assert_eq!(
        row.context,
        Context::Measured(0),
        "the next input is asked plainly"
    );
    world.mention("m3", "third");
    let (_, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let messages = sent_messages(chain);
    let last = &messages[messages.len() - 1];
    assert!(
        last["content"][1]["text"]
            .as_str()
            .unwrap()
            .ends_with("third"),
        "{last}"
    );
}

#[test]
fn a_result_that_alone_overflows_the_window_is_left_out_and_the_model_searches_and_reads_it_in_parts()
 {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "read it", Some(WINDOW));
    chain.at(3, 0);
    let call = tool_use("toolu_l", "files_list", json!({ "path": "/" }));
    model_says(chain, json!([call]), "tool_use");
    world.mention("m2", "is it there?");
    chain.at(4, 0);
    let_call_run(chain, "toolu_l");
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Waiting for it." }]),
        "end_turn",
    );
    chain.at(6, 0);
    refused_as_too_long(chain);
    chain.at(7, 0);
    summarized(chain, "Ada asked to read it.");
    chain.at(8, 0);
    refused_as_too_long(chain);
    let messages = sent_messages(chain);
    let content = messages[messages.len() - 1]["content"]
        .as_array()
        .unwrap()
        .clone();
    let result = content.last().unwrap();
    assert_eq!(result["type"], "text");
    let (text, failed) = result_of(chain, thread, "toolu_l");
    assert!(!failed, "the transcript keeps the result as it came");
    let note = format!(
        "left out of your context: frame 6 is {} bytes in 1 lines, too large for the model to take whole. Find lines in it with thread_search (frame 6) and read parts of it with thread_read (frame 6, an offset and a length).",
        text.len()
    );
    assert_eq!(
        result["text"],
        Body::arrived("toolu_l", "files_list", r#"{"path":"/"}"#, &note, false)
    );
    let Reply::Withheld(left_out) = chain.query(PROGRAM, &Query::Withheld { thread }).unwrap()
    else {
        panic!()
    };
    assert_eq!(
        left_out,
        [WithheldFrame {
            seq: 6,
            size: text.len() as u64
        }]
    );
    let told = notices(chain, thread);
    assert!(
        told.last()
            .unwrap()
            .starts_with("the result of files_list call toolu_l alone does not fit"),
        "{told:?}"
    );

    chain.at(9, 0);
    let wanted = &text[2..6];
    let calls = json!([
        tool_use(
            "toolu_s",
            "thread_search",
            json!({ "pattern": wanted, "frame": 6, "around": 1 })
        ),
        tool_use(
            "toolu_r",
            "thread_read",
            json!({ "frame": 6, "offset": 2, "length": 4 })
        ),
        tool_use("toolu_n", "thread_read", json!({ "frame": 99 })),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(10, 0);
    for call in ["toolu_s", "toolu_r", "toolu_n"] {
        let_call_run(chain, call);
    }
    let (searched, failed) = result_of(chain, thread, "toolu_s");
    assert!(!failed, "{searched}");
    let searched: Value = serde_json::from_str(&searched).unwrap();
    assert_eq!(searched["hits"][0]["frame"], 6);
    assert_eq!(searched["hits"][0]["line"], 1);
    assert_eq!(searched["hits"][0]["offsets"][0], 2);
    assert_eq!(searched["hits"][0]["excerpts"][0], &text[1..7]);
    let (read, failed) = result_of(chain, thread, "toolu_r");
    assert!(!failed, "{read}");
    let read: Value = serde_json::from_str(&read).unwrap();
    assert_eq!(
        read,
        json!({ "frame": 6, "offset": 2, "size": text.len(), "text": wanted, "rest": text.len() - 6 })
    );
    let (missing, failed) = result_of(chain, thread, "toolu_n");
    assert!(failed && missing.contains("no frame 99"), "{missing}");
    chain.at(11, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Reading what comes back." }]),
        "end_turn",
    );
    chain.at(12, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Found it." }]),
        "end_turn",
    );
    let row = thread_row(chain, thread);
    assert_eq!(row.context, Context::Measured(18));
    assert_eq!(row.asking, Asking::Idle);
}

#[test]
fn a_thread_search_goes_on_from_its_cursor_cuts_a_long_line_and_passes_over_its_own_results() {
    let world = world();
    let chain = &world.chain;
    let long = format!("{} mark-3 {}", "x".repeat(600), "y".repeat(600));
    let thread = world.opened("m1", "list the marks", Some(WINDOW));
    chain.at(3, 0);
    let listed = format!("The marks:\nmark-1\nmark-2\n{long}");
    let answer = json!([{ "type": "text", "text": listed }]);
    model_says(chain, answer, "end_turn");
    let turn = frames(chain, thread)
        .iter()
        .position(|body| matches!(body, Body::Turn { .. }))
        .unwrap();
    world.mention("m2", "find them again");
    let searched = |height: u64, call: &str, asked: Value| -> Value {
        chain.at(height, 0);
        let calls = json!([tool_use(call, "thread_search", asked)]);
        model_says(chain, calls, "tool_use");
        chain.at(height + 1, 0);
        let_call_run(chain, call);
        let (text, failed) = result_of(chain, thread, call);
        assert!(!failed, "{text}");
        serde_json::from_str(&text).unwrap()
    };
    let asked = json!({ "pattern": "mark-", "frame": turn + 1, "limit": 2 });
    let first = searched(4, "toolu_a", asked.clone());
    let texts: Vec<&Value> = (first["hits"].as_array().unwrap().iter())
        .map(|hit| &hit["text"])
        .collect();
    assert_eq!(texts, ["mark-1", "mark-2"]);
    let mut on = asked;
    on["cursor"] = first["next"].clone();
    let rest = searched(6, "toolu_b", on);
    let [last] = &rest["hits"].as_array().unwrap()[..] else {
        panic!("{rest}")
    };
    let text = last["text"].as_str().unwrap();
    assert!(text.starts_with("mark-3 y"), "{text}");
    assert_eq!((text.len(), &last["line_bytes"]), (500, &json!(long.len())));
    assert_eq!(rest["next"], Value::Null);
    let whole = searched(8, "toolu_c", json!({ "pattern": "mark-3" }));
    assert_eq!(whole["hits"].as_array().unwrap().len(), 2, "{whole}");
}

#[test]
fn a_thread_search_finds_what_a_summary_covers_and_reads_whole_lines_on_a_char_boundary() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "the key is é-42", Some(2_000));
    chain.at(3, 0);
    model_says_after(
        chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
        1000,
    );
    world.mention("m2", "what was the key?");
    chain.at(4, 0);
    summarized(chain, "Ada gave a key.");
    chain.at(5, 0);
    let calls = json!([
        tool_use("toolu_s", "thread_search", json!({ "pattern": "key is" })),
        tool_use(
            "toolu_r",
            "thread_read",
            json!({ "frame": 1, "offset": 0, "length": 1 })
        ),
    ]);
    model_says(chain, calls, "tool_use");
    chain.at(6, 0);
    let_call_run(chain, "toolu_s");
    let_call_run(chain, "toolu_r");
    let (searched, _) = result_of(chain, thread, "toolu_s");
    let searched: Value = serde_json::from_str(&searched).unwrap();
    let hits = searched["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 2, "{searched}");
    assert_eq!(
        hits[1]["text"], "thread_search {\"pattern\":\"key is\"}",
        "the model's own turns are searched too"
    );
    assert_eq!(hits[0]["frame"], 1);
    assert!(
        hits[0]["text"]
            .as_str()
            .unwrap()
            .ends_with("the key is é-42"),
        "{searched}"
    );
    let (read, _) = result_of(chain, thread, "toolu_r");
    let read: Value = serde_json::from_str(&read).unwrap();
    assert_eq!(read["offset"], 0);
    assert_eq!(read["rest"], read["size"].as_u64().unwrap() - 1);
    let first = frames(chain, thread)[0].text();
    let middle = first.find('é').unwrap() + 1;
    let (got, _) = {
        chain.at(7, 0);
        let call = tool_use(
            "toolu_m",
            "thread_read",
            json!({ "frame": 1, "offset": middle, "length": 1 }),
        );
        model_says(chain, json!([call]), "tool_use");
        chain.at(8, 0);
        let_call_run(chain, "toolu_m");
        result_of(chain, thread, "toolu_m")
    };
    let got: Value = serde_json::from_str(&got).unwrap();
    assert_eq!(got["offset"], middle - 1, "a read starts on a character");
    assert_eq!(got["text"], "é");
}

#[test]
fn a_summary_refused_as_too_long_covers_less_and_never_ends_on_the_models_turn() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "one", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Ok one." }]),
        "end_turn",
    );
    world.mention("m2", "two");
    chain.at(4, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Ok two." }]),
        "end_turn",
    );
    world.mention("m3", "three");
    chain.at(5, 0);
    refused_as_too_long(chain);
    assert_eq!(
        sent_messages(chain).len(),
        3,
        "the summary covers what the model answered"
    );
    chain.at(6, 0);
    refused_as_too_long(chain);
    assert_eq!(thread_row(chain, thread).compact_before, Some(3));
    let messages = sent_messages(chain);
    assert_eq!(
        messages.len(),
        1,
        "one message fewer would end on the model's turn, so the summary covers the first input alone"
    );
    assert_eq!(messages[0]["role"], "user");
    chain.at(7, 0);
    summarized(chain, "Ada said one.");
    assert_eq!(thread_row(chain, thread).compact_before, None);
    let messages = sent_messages(chain);
    let roles: Vec<&str> = messages
        .iter()
        .map(|message| message["role"].as_str().unwrap())
        .collect();
    assert_eq!(
        roles,
        ["assistant", "assistant", "user", "assistant", "user"]
    );
    assert_eq!(messages[0]["content"][0]["type"], "compaction");
}

#[test]
fn a_change_is_taken_only_from_the_program_at_the_notifications_role() {
    let roles = ::program::MockHost::roles_with(notifications_trait::NAME, "notices");
    let world = world_seating(PROGRAM, roles);
    let chain = &world.chain;
    let change = attribution::Change {
        seq: 99,
        source: attribution::Source {
            program: chat::PROGRAM.into(),
            object: attribution::Object::new("message", "m1").unwrap(),
        },
        revision: 9,
        recipient: world.agent,
        reason: attribution::Reason::Mention,
        kind: attribution::Kind::Added,
        detail: Vec::new(),
        actor: attribution::Actor::Account(world.ada),
        cause: attribution::Cause::Direct,
        height: 1,
    };
    let handed = Op::Attributed(Box::new(change));
    let unseated = ::program::Origin::Program(attribution::PROGRAM.into());
    let refused = chain.submit(unseated, PROGRAM, &handed);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn only_attribution_delivers_and_a_list_leaves_closing_to_the_manager() {
    let world = world();
    let chain = &world.chain;
    let thread = world.mention("m1", "hi");
    let change = attribution::Change {
        seq: 99,
        source: attribution::Source {
            program: chat::PROGRAM.into(),
            object: attribution::Object::new("message", "m1").unwrap(),
        },
        revision: 9,
        recipient: world.agent,
        reason: attribution::Reason::Mention,
        kind: attribution::Kind::Added,
        detail: Vec::new(),
        actor: attribution::Actor::Account(world.ada),
        cause: attribution::Cause::Direct,
        height: 1,
    };
    let forged = Op::Attributed(Box::new(change));
    assert_eq!(
        chain
            .submit(signed(ADA), PROGRAM, &forged)
            .unwrap_err()
            .code,
        code::UNAUTHORIZED
    );
    let close = Op::Close { thread };
    let owner = ::program::Ownership::Owner;
    set_list(chain, ADA, PROGRAM, crate::thread_key(thread), owner);
    assert_eq!(
        chain.submit(signed(BO), PROGRAM, &close).unwrap_err().code,
        code::UNAUTHORIZED
    );
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    let thread = world.mention("m2", "a fresh start");
    assert_eq!(
        world.threads().len(),
        2,
        "a closed thread's place opens a new one"
    );
    assert_eq!(frames(chain, thread).len(), 1);
}

#[test]
fn with_no_ready_account_of_the_model_a_mention_says_so() {
    let world = world();
    let chain = &world.chain;
    holds_account(chain, SERVICE, ACCOUNT, true);
    let thread = world.mention("m1", "hello");
    assert!(
        matches!(&frames(chain, thread)[1], Body::Notice { text } if text.contains("no node holds a ready"))
    );
}

#[test]
fn a_place_resolves_to_its_thread_a_model_to_its_window_and_a_thread_says_when_it_last_moved() {
    let world = world();
    let chain = &world.chain;
    let window = || {
        let asked = Query::Card { agent: world.agent };
        let Reply::Agent(Some(setup)) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!()
        };
        setup.configured.reached().unwrap().window
    };
    chain.at(1, 10);
    let thread = world.mention("m1", "hello");
    assert_eq!(window(), Window::Unasked, "not learned yet");
    let row = thread_row(chain, thread);
    assert_eq!((row.last_height, row.last_time), (1, 10));
    chain.at(2, 20);
    learn(chain, Some(WINDOW));
    assert_eq!(window(), Window::Tokens(WINDOW));
    assert_eq!(
        thread_row(chain, thread).last_height,
        1,
        "asking adds no frame"
    );
    chain.at(3, 30);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    let row = thread_row(chain, thread);
    assert_eq!((row.last_height, row.last_time), (3, 30));
    let at = |place: &str| {
        let asked = Query::ThreadAt {
            agent: world.agent,
            place: place.into(),
        };
        let Reply::Thread(row) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!()
        };
        row
    };
    assert_eq!(at("chat/general"), Some(row));
    assert_eq!(at("chat/elsewhere"), None);
}

#[test]
fn every_tool_schema_is_an_object_and_names_its_required_fields() {
    for entry in tools::CATALOG.iter() {
        let schema = (entry.schema)();
        assert_eq!(schema["type"], "object", "{}", entry.name);
        let empty = (entry.check)(&json!({}));
        let required = schema["required"].as_array().unwrap();
        assert_eq!(empty.is_ok(), required.is_empty(), "{}", entry.name);
        assert!(entry.name.len() <= 64 && !entry.description.is_empty());
    }
}

#[test]
fn a_mention_reaches_the_agent_under_any_id_harness_is_seated_at() {
    let world = world_as(ELSEWHERE);
    world.post(ADA, "general", "m1", &format!("<@{}> hello", world.agent));
    assert_eq!(world.threads().len(), 1, "the agent hears its mention");
    world.chain.at(2, 0);
    learn(&world.chain, Some(WINDOW));
}

pub(crate) fn answered_by_the_node(chain: &MockChain, service: &str) {
    let register = egress::Op::Register {
        service: service.into(),
    };
    let assign = egress::Op::Assign {
        service: service.into(),
        nodes: vec![NODE.to_vec()],
    };
    let endpoint = egress::Op::Endpoint {
        service: service.into(),
        endpoint: Some(egress::Endpoint {
            code: chain.put_blob("program", b"\0asm".to_vec()).unwrap(),
            needs: Vec::new(),
            base: Some("https://service.example".into()),
        }),
    };
    for op in [register, assign, endpoint] {
        chain.submit(signed(ADA), egress::PROGRAM, &op).unwrap();
    }
}

pub(crate) fn attached_by(chain: &MockChain, owner: &[u8], node: &[u8]) {
    let attach = halo::Op::Attach {
        node: node.to_vec(),
        attached: true,
    };
    chain.submit(signed(owner), halo::PROGRAM, &attach).unwrap();
}

fn by_the_vote(chain: &MockChain, op: &halo::Op) {
    chain.register("valset", 9_999);
    let by_the_vote = Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, op).unwrap();
}

fn granted_nothing(program: &str) -> halo::Op {
    halo::Op::Grants {
        program: program.into(),
        grants: Some(halo::Grants {
            grants: Vec::new(),
            targets: Vec::new(),
        }),
    }
}

pub(crate) fn placed_by_the_vote(chain: &MockChain, node: &[u8], program: &str) {
    by_the_vote(chain, &granted_nothing(program));
    let place = halo::Op::PlaceOn {
        node: node.to_vec(),
        program: program.into(),
        folder: None,
    };
    by_the_vote(chain, &place);
}

/// Model on a computer whose owner lets it do there what an account with a key at a provider needs.
fn model_placed_by_the_vote(chain: &MockChain, program: &str) {
    let powers = vec![halo::Capability::Http, halo::Capability::Secrets];
    by_the_vote(chain, &granted_nothing(program));
    let offered = halo::Op::Optional {
        program: program.into(),
        grants: powers.clone(),
    };
    by_the_vote(chain, &offered);
    let lets = halo::Op::AllowProgram {
        node: NODE.to_vec(),
        program: program.into(),
        add: powers,
        remove: Vec::new(),
    };
    chain.submit(signed(ADA), halo::PROGRAM, &lets).unwrap();
    placed_by_the_vote(chain, &NODE, program);
}

struct HoldsEveryBlobAsCode;

impl ::program::Program for HoldsEveryBlobAsCode {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn query(
        _: &::program::QueryCtx,
        _: blob::contract::Query,
    ) -> Result<blob::contract::Reply, ::program::Error> {
        let holding = blob::contract::Holding {
            bundle: 1,
            len: 0,
            kind: programs_contract::CODE_KIND.into(),
            since: 1,
        };
        Ok(blob::contract::Reply::Held(Some(holding)))
    }
}
