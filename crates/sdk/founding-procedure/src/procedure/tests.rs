//! The founding against a fake node that reads each query and op by the target's published schema
//! (crates/sdk/founding/interfaces) and answers from a small chain of its own.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;

use abi::founding::{
    Action, Answer, Consent, Created, Genesis, Input, InputKind, Key, LEVEL, Named, Opened,
    Progress, Reply, Request, Step,
};
use abi::open::{Later, Open};
use abi::{BlobId, Outcome, Refusal, bulk};
use awaits_contract as awaits;
use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use borsh_json::Interface;
use crosspond_contract as crosspond;
use halo_contract as halo;
use identity_contract as identity;
use model_contract::sign_in::{Blank, Gives, WayToAdd};
use model_wire::naming::Naming;
use ownership_contract as ownership;
use profile_contract as profile;
use release_contract as release;
use valset_contract as valset;

use super::folder::{WORKSPACE, Works};
use super::pack::{PublicLinks, Recommended};
use crate::port::Port;
use crate::sentences::PACK;

mod by_link;
mod first_day;
mod folder;
mod labels;
mod older;
mod placing;
mod welcome;
mod words;

const FOUNDER: [u8; 32] = [1; 32];
const NODE: [u8; 32] = [2; 32];
const HALO: [u8; 32] = [3; 32];
const FOUNDER_ACCOUNT: u64 = 10;
const RELEASES: u64 = 40;

fn interface(program: &str) -> Interface {
    let name = program.rsplit('/').next().unwrap_or(program);
    let path = format!(
        "{}/../founding/interfaces/{name}.schema",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let json: serde_json::Value = serde_json::from_slice(&text).expect("a baseline is json");
    let container = BorshSchemaContainer::for_type::<BorshSchemaContainer>();
    let bytes = borsh_json::encode(&container, container.declaration(), "baseline", &json)
        .unwrap_or_else(|fault| panic!("{path} names no interface: {fault}"));
    Interface::read(&bytes).unwrap_or_else(|why| panic!("{path} {why}"))
}

#[derive(Default)]
struct Chain {
    founder: Option<u64>,
    agents: Vec<(String, u64, u64)>,
    voter_keyed: bool,
    web: Option<valset::web::Web>,
    placed: Vec<String>,
    claimed: bool,
    let_in: BTreeMap<String, Vec<halo::Capability>>,
    /// Whom what stands there answers, null for everyone.
    answers: BTreeMap<String, Option<Vec<u64>>>,
    works_for_the_network: Vec<String>,
    attached: bool,
    account: Option<model::Availability>,
    added: Vec<String>,
    rooms: Vec<String>,
    desk: first_day::Desk,
    newcomers_room: Option<String>,
    relinked: Vec<u64>,
    policies: Vec<ownership::Policy>,
    groups: Vec<Vec<u64>>,
    owners: Option<u64>,
    link_page: Option<profile::Entry>,
    halos: Vec<crosspond::Relay>,
    found_through: Vec<Vec<u8>>,
    reached: Vec<([u8; 32], String)>,
    followed: Vec<release::Op>,
    installer: Option<u64>,
    decided: Vec<valset::Motion>,
    welcome: welcome::Welcome,
    notices: Vec<String>,
    lent: Vec<u64>,
    described: bool,
    lists_itself_late: bool,
    homes: BTreeMap<String, u64>,
    written: Vec<String>,
    listed: bool,
    owed: Vec<awaits::TicketRow>,
}

const HEIGHT: u64 = 1;
const LISTING: awaits::Ticket = 9;

fn owed_harness(ticket: awaits::Ticket, opened: u64) -> awaits::TicketRow {
    awaits::TicketRow {
        ticket,
        frame: ticket,
        caller: harness::PROGRAM.to_owned(),
        target: model::PROGRAM.to_owned(),
        opened,
    }
}

impl Chain {
    fn places(&mut self, program: String) {
        let is_let = asks(&program).is_empty() || self.let_in.contains_key(&program);
        assert!(is_let, "{program} is placed before its owner let it");
        self.placed.push(program);
    }

    fn place(&mut self, program: String, does: Vec<halo::Capability>, callers: halo::Callers) {
        if !does.is_empty() {
            let let_in = self.let_in.entry(program.clone()).or_default();
            let_in.extend(does);
        }
        if !self.placed.contains(&program) {
            self.places(program.clone());
        }
        let owner = || Some(vec![FOUNDER_ACCOUNT]);
        let answers = self.answers.entry(program).or_insert_with(owner);
        match callers {
            halo::Callers::Everyone => *answers = None,
            halo::Callers::Named(added) => {
                if let Some(answers) = answers {
                    answers.extend(added);
                }
            }
        }
    }

    fn home_of(&self, account: u64) -> String {
        let mut agents = self.agents.iter();
        let (name, ..) = agents.find(|(_, number, _)| *number == account).unwrap();
        match self.homes.get(name) {
            Some(held) if *held != account => format!("/home/{name}-{account}"),
            _ => format!("/home/{name}"),
        }
    }

    fn committed(&mut self, founder: &str, changes: Vec<files::Change>) {
        for change in changes {
            let files::Change::Put { path, .. } = change else {
                panic!("the founding only puts files");
            };
            let home = path
                .strip_prefix("/home/")
                .and_then(|at| at.split_once('/'));
            if home.is_some_and(|(home, _)| home == founder) {
                self.homes.insert(founder.to_owned(), FOUNDER_ACCOUNT);
            }
            self.written.push(path);
        }
    }
}

const TERMS: &str = "The provider may review what is sent.";
const KEY: &str = "anthropic/anthropic-key";

fn choose(way: &str) -> Reply {
    Reply::Chosen(vec![way.to_owned()])
}

#[derive(Default)]
struct Fake {
    language: &'static str,
    founder: &'static str,
    interfaces: RefCell<BTreeMap<String, Interface>>,
    chain: RefCell<Chain>,
    sent: RefCell<Vec<String>>,
    frames: RefCell<usize>,
    shown: RefCell<Vec<Step>>,
    showings: RefCell<Vec<Vec<Step>>>,
    found: RefCell<Option<Creation>>,
    fails: Option<&'static str>,
    lists: Option<&'static str>,
    running: Option<Vec<&'static str>>,
    full: Option<u64>,
    unpooled: bool,
    packs_web: bool,
    way: &'static str,
    alone: Option<Gives>,
    said: RefCell<VecDeque<Reply>>,
    refuses: Option<&'static str>,
    vote_refused: Option<&'static str>,
    no_account: Option<&'static str>,
    /// Its core knows the power to keep a command to its folder, and its kernel can't.
    unconfined: bool,
    /// From before that power had a name.
    has_an_older_core: bool,
    alone_votes: bool,
    declines: Option<&'static str>,
    asked: RefCell<Vec<Input>>,
    halo: Knows,
    /// From before an agent's settings could name an adapter.
    has_an_older_harness: bool,
    /// From before it told of its adapters, let an account name its provider, or knew a way that asks for
    /// more than a key.
    has_an_older_model: bool,
    /// Whether Acme's way asks where the founder's own server stands.
    asks_where: bool,
    coordinators: Vec<halo::Coordinator>,
    public_links: Option<PublicLinks>,
    has_an_older_profile: bool,
    has_an_older_agents_page: bool,
    /// From before a network was found by its link.
    has_an_older_halo: bool,
}

/// How a program is put on a computer by the halo the network runs.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Knows {
    #[default]
    Place,
    /// From before `Place`, with a yes for each program.
    EachYes,
    /// From before a yes was for one program.
    OneYesForAll,
}

fn adapter_of(word: &str) -> String {
    format!("ducktape-industries/model-adapter-{word}")
}

fn adapter(name: &str, product: &str) -> Open<model::Adapter> {
    let claude = Naming {
        prefix: "claude".into(),
        families: ["Opus", "Haiku"].map(Into::into).to_vec(),
        family_last: false,
        dated: true,
    };
    Open::of(&model::Adapter {
        provider: name.to_lowercase(),
        name: Some(name.into()),
        program: Some(adapter_of(&name.to_lowercase())),
        off: None,
        ways: Vec::new(),
        product: Later(Some(product.into())),
        naming: Later((product == "Claude").then_some(claude)),
    })
}

fn pooled(provider: &str) -> model::AccountStatus {
    model::AccountStatus {
        account: model::Account {
            provider: provider.into(),
            name: "main".into(),
            node: HALO.to_vec(),
            base: "https://api.anthropic.com".into(),
            kind: model::Kind::Grant,
            owner: FOUNDER_ACCOUNT,
            state: model::State::Ready,
        },
        registration: Some(1),
        label: None,
        as_of: 0,
        restricted_until: None,
        refusal_until: None,
        observations: model::Observations::default(),
        last_check: None,
        checking: false,
        answered: 0,
        limited: 0,
    }
}

const LISTED: [(&str, &str); 3] = [
    ("claude-opus-4", "Claude Opus 4"),
    ("claude-haiku-3-5", ""),
    ("claude-opus-4-1", "Claude Opus 4.1"),
];

struct Creation {
    picked: Vec<String>,
    params: Vec<(String, Vec<u8>)>,
}

fn agent(name: &str, number: u64, manager: u64) -> identity::Account {
    identity::Account {
        number,
        card: identity::Card {
            name: name.to_owned(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control: identity::Control::Program {
            manager,
            category: identity::Category::Agent,
            life: identity::Life::Active { keys: Vec::new() },
            script: None,
        },
    }
}

fn asks(program: &str) -> Vec<halo::Capability> {
    match program {
        model::PROGRAM => vec![halo::Capability::Http, halo::Capability::Secrets],
        egress_contract::PROGRAM => vec![halo::Capability::Http],
        WORKSPACE => vec![
            halo::Capability::Workdir,
            halo::Capability::Shell,
            halo::Capability::Screen,
            halo::Capability::Input,
        ],
        _ => Vec::new(),
    }
}

fn untold(program: String) -> halo::Does {
    halo::Does {
        for_owners: program == WORKSPACE,
        program,
        stands: None,
        lacks: Vec::new(),
        kept_back: Vec::new(),
        asks: Later(Vec::new()),
        may: Later(Vec::new()),
        placing: Later(Vec::new()),
        listed: Later(None),
        is_kept_back: Later(false),
        gives: Later(None),
        given: Later(None),
    }
}

fn page<T>(items: Vec<T>) -> identity::PageResponse<T> {
    identity::PageResponse {
        height: 0,
        items,
        next: None,
    }
}

fn opened(channel_id: String) -> chat::ChannelInfo {
    chat::ChannelInfo {
        channel: chat::ChannelRow {
            name: channel_id.clone(),
            id: channel_id,
            created_at: 0,
            post_policy: chat::PostPolicy::Open,
            owner: chat::Principal::Account(FOUNDER_ACCOUNT),
            archived: false,
        },
        meta: BTreeMap::new(),
    }
}

const CODE: BlobId = BlobId::Sha256([5; 32]);

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> T {
    abi::decode(bytes).expect("the procedure's bytes read as their contract type")
}

impl Fake {
    /// What model offers, in the first of `languages`.
    fn ways(&self, languages: &[String]) -> Vec<WayToAdd> {
        let korean = languages == ["ko"];
        assert_eq!(korean, self.language == "ko");
        let said = |english: &str, other: &str| match korean {
            true => other.to_owned(),
            false => english.to_owned(),
        };
        let resource = Blank {
            name: "resource".into(),
            label: "Resource name".into(),
            example: "contoso-west".into(),
        };
        let blanks = self.asks_where.then(|| Open::of(&resource));
        let way = |name: &str, way: &str, gives: Gives| WayToAdd {
            provider: name.to_lowercase(),
            provider_name: name.into(),
            way: way.into(),
            name: said(way, &format!("{way} 계정")),
            gives,
            terms: (gives != Gives::Key)
                .then(|| said(TERMS, "제공자가 보낸 말을 검토할 수 있습니다.")),
            blanks: blanks.iter().cloned().collect(),
        };
        match self.alone {
            Some(gives) => vec![way("Acme", "acme-way", gives)],
            None => vec![
                way("Anthropic", "claude", Gives::Subscription),
                way("Anthropic", "anthropic-key", Gives::Key),
                way("OpenAI", "chatgpt", Gives::Subscription),
                way("OpenAI", "openai-key", Gives::Key),
            ],
        }
    }

    fn read(&self, program: &str, f: impl FnOnce(&Interface) -> String) -> String {
        let mut interfaces = self.interfaces.borrow_mut();
        let read = (interfaces.entry(program.to_owned())).or_insert_with(|| interface(program));
        f(read)
    }

    fn query(&self, program: &str, query: &[u8]) -> Vec<u8> {
        let shape = self.read(program, |read| {
            let decoded = borsh_json::decode(&read.schema, &read.query, "query", query);
            decoded.unwrap_or_else(|fault| panic!("{program} reads no such query: {fault}"));
            borsh_json::variant(&read.schema, &read.query, query).unwrap_or_default()
        });
        let mut chain = self.chain.borrow_mut();
        let reply = match program {
            "identity" => abi::encode(&match decoded::<identity::Query>(query) {
                identity::Query::OfKey { key } if key == FOUNDER => {
                    identity::Reply::Number(chain.founder)
                }
                identity::Query::OfKey { .. } => {
                    identity::Reply::Number(chain.voter_keyed.then_some(11))
                }
                identity::Query::OfProgram { program } => {
                    assert_eq!(program, release::PROGRAM);
                    identity::Reply::Number(Some(RELEASES))
                }
                identity::Query::Generation { .. } => identity::Reply::Generation(0),
                identity::Query::Managed { by, .. } => {
                    let managed = chain.agents.iter().filter(|(_, _, manager)| *manager == by);
                    let accounts =
                        managed.map(|(name, number, manager)| agent(name, *number, *manager));
                    identity::Reply::Accounts(page(accounts.collect()))
                }
                other => panic!("identity is asked {other:?}"),
            }),
            "valset" => abi::encode(&match decoded::<valset::Query>(query) {
                valset::Query::Web => valset::Reply::Web(chain.web),
                valset::Query::BlockTime => valset::Reply::BlockTime {
                    now: Some(1_000),
                    next: None,
                },
                valset::Query::Voices { .. } => valset::Reply::Voices(match chain.voter_keyed {
                    true => vec![NODE.to_vec()],
                    false => Vec::new(),
                }),
                valset::Query::Decision { motion } => {
                    let has_passed = chain.decided.contains(&motion);
                    let outcome = match self.vote_refused {
                        None => valset::Outcome::Applied,
                        Some(why) => valset::Outcome::Refused {
                            code: "wrong_state".into(),
                            why: why.into(),
                        },
                    };
                    let decision = valset::Decision { height: 1, outcome };
                    valset::Reply::Decision(has_passed.then_some(decision))
                }
                other => panic!("valset is asked {other:?}"),
            }),
            "halo" => abi::encode(&match decoded::<halo::Query>(query) {
                halo::Query::Writes { .. } => halo::Reply::Writes(Some(halo::Writes {
                    account: None,
                    why: self.no_account.map(str::to_owned),
                })),
                halo::Query::Node { key } => halo::Reply::Node(Some(halo::Node {
                    key,
                    owner: Some(FOUNDER_ACCOUNT),
                    asks: None,
                    since: 0,
                })),
                halo::Query::Grants { program } => {
                    let grants = match program.as_str() {
                        WORKSPACE => match self.halo {
                            Knows::Place => vec![halo::Capability::Workdir],
                            Knows::EachYes | Knows::OneYesForAll => vec![halo::Capability::Shell],
                        },
                        _ => Vec::new(),
                    };
                    halo::Reply::Grants(Some(halo::Grants {
                        grants,
                        targets: Vec::new(),
                    }))
                }
                halo::Query::OpensByLink => halo::Reply::OpensByLink(chain.found_through.clone()),
                halo::Query::Coordinators => halo::Reply::Coordinators(halo::Coordinators {
                    list: self.coordinators.clone(),
                    sequence: 1,
                }),
                halo::Query::Machine { key } => {
                    assert_eq!(key, HALO);
                    assert!(chain.claimed, "it tells once an account claimed it");
                    let mut able = vec![
                        halo::Capability::Http,
                        halo::Capability::Shell,
                        halo::Capability::Workdir,
                    ];
                    if !self.has_an_older_core {
                        able.push(halo::Capability::Upload);
                        able.extend((!self.unconfined).then_some(halo::Capability::Confined));
                    }
                    halo::Reply::Machine(chain.described.then_some(able))
                }
                halo::Query::Hosting { .. } if chain.lists_itself_late => {
                    halo::Reply::Hosting(None)
                }
                halo::Query::Hosting { key } => halo::Reply::Hosting(Some(halo::Hosting {
                    node: halo::Node {
                        key,
                        owner: chain.claimed.then_some(FOUNDER_ACCOUNT),
                        asks: None,
                        since: 0,
                    },
                    chain_places: chain.attached,
                    allowed: Vec::new(),
                    takes: Vec::new(),
                })),
                halo::Query::DoesThere { program, .. } => {
                    let answers = chain.answers.get(&program).cloned().flatten();
                    halo::Reply::DoesThere(Some(Open::of(&halo::Does {
                        listed: Later(answers),
                        ..untold(program)
                    })))
                }
                halo::Query::Does { node, after, .. } => {
                    assert_eq!((node.as_slice(), after), (&HALO[..], None));
                    let programs = [
                        "crosspond",
                        egress_contract::PROGRAM,
                        model::PROGRAM,
                        WORKSPACE,
                    ];
                    let does = programs.map(|program| {
                        let mut unsaid = asks(program);
                        let said = chain.let_in.get(program);
                        unsaid.retain(|power| !said.is_some_and(|said| said.contains(power)));
                        let asks = match self.halo {
                            Knows::OneYesForAll => Vec::new(),
                            _ => unsaid.clone(),
                        };
                        Open::of(&halo::Does {
                            kept_back: unsaid,
                            asks: Later(asks),
                            ..untold(program.to_owned())
                        })
                    });
                    halo::Reply::Does {
                        height: 0,
                        programs: does.to_vec(),
                        next: None,
                    }
                }
                halo::Query::Placements { node, .. } => {
                    let placed = chain.placed.iter().enumerate();
                    let placements = placed.map(|(id, program)| halo::Placement {
                        id: id as u64,
                        node: node.clone(),
                        program: program.clone(),
                        code: CODE,
                        grants: Vec::new(),
                        folder: None,
                        by: FOUNDER_ACCOUNT,
                        since: 0,
                    });
                    halo::Reply::Placements {
                        height: 0,
                        placements: placements.collect(),
                        next: None,
                    }
                }
                other => panic!("halo is asked {other:?}"),
            }),
            model::PROGRAM => match decoded(query) {
                model::Query::Status { .. } => {
                    let held = match self.unpooled && chain.added.is_empty() {
                        true => Vec::new(),
                        false => vec![pooled("anthropic")],
                    };
                    let page = model::PageResponse {
                        height: 1,
                        items: held,
                        next: None,
                    };
                    abi::encode(&model::Reply::Status(page))
                }
                model::Query::Availability { provider, usage } => {
                    assert!(["anthropic", "openai"].contains(&provider.as_str()));
                    let status = match self.unpooled && chain.added.is_empty() {
                        true => model::Availability::Missing,
                        false => chain
                            .account
                            .get_or_insert(model::Availability::Waiting { after: 2 })
                            .clone(),
                    };
                    let status = match (usage, status) {
                        (model::UsageCheck::Refresh, model::Availability::Limited { .. }) => {
                            model::Availability::NeedsUsage { after: 3 }
                        }
                        (model::UsageCheck::After(since), status) => {
                            assert_eq!(since, 3);
                            status
                        }
                        (_, status) => status,
                    };
                    abi::encode(&model::Reply::Availability(status))
                }
                model::Query::Adapters { .. } => {
                    let page = model::PageResponse {
                        height: 1,
                        items: vec![adapter("Anthropic", "Claude"), adapter("OpenAI", "ChatGPT")],
                        next: None,
                    };
                    abi::encode(&model::Reply::Adapters(page))
                }
                model::Query::WaysToAdd { languages, .. } => {
                    let items = self.ways(&languages).iter().map(Open::of).collect();
                    let page = model::PageResponse {
                        height: 1,
                        items,
                        next: None,
                    };
                    abi::encode(&model::Reply::WaysToAdd(page))
                }
                model::Query::WaysIn { languages, .. } => {
                    assert!(
                        self.has_an_older_model,
                        "a newer one is asked for WaysToAdd"
                    );
                    let ways = self.ways(&languages).into_iter();
                    let page = model::PageResponse {
                        height: 1,
                        items: ways.filter_map(WayToAdd::offered).collect(),
                        next: None,
                    };
                    abi::encode(&model::Reply::WaysIn(page))
                }
                model::Query::SignIn { way, state, .. } => {
                    let back = match way.as_str() {
                        "chatgpt" => "http://localhost:1455/auth/callback",
                        _ => "",
                    };
                    let opening = model::sign_in::Opening {
                        url: format!("https://sign-in.example/{way}?state={state}"),
                        back: back.into(),
                    };
                    abi::encode(&model::Reply::SignIn(Some(opening)))
                }
                other => panic!("model is asked {other:?}"),
            },
            "ducktape-industries/conversations" => chain.welcome.conversations(query),
            harness::PROGRAM => match decoded(query) {
                harness::Query::ProviderModels { provider, .. } => {
                    let items = LISTED.map(|(id, name)| harness::ProviderModel {
                        provider: provider.clone(),
                        id: id.into(),
                        name: name.into(),
                    });
                    let page = harness::PageResponse {
                        height: HEIGHT,
                        items: match chain.listed {
                            true => items.to_vec(),
                            false => Vec::new(),
                        },
                        next: None,
                    };
                    abi::encode(&harness::Reply::ProviderModels(page))
                }
                harness::Query::AccountsOf { provider } => {
                    let mut words = ["anthropic", "openai"].into_iter();
                    let word = words.find(|word| adapter_of(word) == provider);
                    abi::encode(&harness::Reply::AccountsOf(word.map(str::to_owned)))
                }
                asked => chain.welcome.harness(asked),
            },
            awaits::PROGRAM => abi::encode(&match decoded(query) {
                awaits::Query::Owed {
                    target,
                    after,
                    limit,
                } => {
                    assert_eq!(target, model::PROGRAM);
                    let owed = chain.owed.iter();
                    let rest = owed.filter(|row| after.is_none_or(|after| row.ticket > after));
                    awaits::Reply::Tickets(rest.take(limit as usize).cloned().collect())
                }
                awaits::Query::Ticket { ticket } => {
                    let mut owed = chain.owed.iter();
                    awaits::Reply::Ticket(owed.find(|row| row.ticket == ticket).cloned())
                }
                other => panic!("unexpected awaits query {other:?}"),
            }),
            "crosspond" => abi::encode(&match decoded::<crosspond::Query>(query) {
                crosspond::Query::Halos => crosspond::Reply::Halos(chain.halos.clone()),
                crosspond::Query::Home => crosspond::Reply::Home(first_day::HOME),
                other => panic!("unexpected crosspond query {other:?}"),
            }),
            "ownership" => abi::encode(&match decoded(query) {
                ownership::Query::Owners => ownership::Reply::Owners(chain.owners),
                _ => ownership::Reply::Policies(page(chain.policies.clone())),
            }),
            profile::PROGRAM => abi::encode(&match decoded(query) {
                profile::Query::Kinds => {
                    let mut kinds = vec![("bio".to_owned(), profile::Kind::Text)];
                    if !self.has_an_older_profile {
                        kinds.push((profile::LINKS.to_owned(), profile::Kind::Text));
                    }
                    profile::Reply::Kinds(kinds)
                }
                profile::Query::Entries { names } => {
                    assert!(!self.has_an_older_profile);
                    assert_eq!(names, [profile::LINKS]);
                    profile::Reply::Entries(vec![(
                        profile::LINKS.to_owned(),
                        chain.link_page.clone(),
                    )])
                }
                other => panic!("unexpected profile query {other:?}"),
            }),
            "programs" => {
                let id = match decoded(query) {
                    programs_contract::Query::Program(id) => id,
                    programs_contract::Query::CarriedBy { program, sections } => {
                        assert_eq!(program, harness::PROGRAM);
                        assert_eq!(sections, [program::view::MANIFEST_SECTION]);
                        let places = match self.has_an_older_agents_page {
                            true => "stats icons/chart-column.svg Stats,",
                            false => {
                                "stats icons/chart-column.svg Stats,accounts icons/key-round.svg AI accounts,"
                            }
                        };
                        let lines = view_wire::manifest::LINES.map(|line| match line {
                            "places" => places,
                            _ => "",
                        });
                        let manifest =
                            programs_contract::Section::Read(lines.join("\n").into_bytes());
                        let reply = programs_contract::Reply::CarriedBy(Some(vec![manifest]));
                        return abi::encode(&reply);
                    }
                    other => panic!("unexpected programs query {other:?}"),
                };
                let found = self.found.borrow();
                let runs = match &self.running {
                    Some(running) => running.contains(&id.as_str()),
                    None => {
                        let mut picked = found.iter().flat_map(|found| found.picked.iter());
                        picked.any(|picked| *picked == id)
                    }
                };
                let entry = runs.then(|| programs_contract::Entry {
                    program: id,
                    code: CODE,
                    params: Vec::new(),
                });
                abi::encode(&programs_contract::Reply::Program { height: 0, entry })
            }
            chat::PROGRAM => match decoded(query) {
                chat::Query::Channel { channel_id } => {
                    let open = chain.rooms.contains(&channel_id);
                    abi::encode(&chat::Reply::Channel(open.then(|| opened(channel_id))))
                }
                chat::Query::NewcomersRoom => {
                    abi::encode(&chat::Reply::NewcomersRoom(chain.newcomers_room.clone()))
                }
                other => panic!("chat is asked {other:?}"),
            },
            files::PROGRAM => abi::encode(&match decoded::<files::Query>(query) {
                files::Query::Stat { .. } => files::Reply::Stat {
                    snapshot: None,
                    entry: None,
                },
                files::Query::Guarded { .. } => files::Reply::Guarded(None),
                files::Query::Homes { accounts } => {
                    let homes = accounts.into_iter();
                    files::Reply::Homes(homes.map(|account| Some(chain.home_of(account))).collect())
                }
                other => panic!("files is asked {other:?}"),
            }),
            hierarchy_contract::PROGRAM
            | pages_contract::PROGRAM
            | task_contract::PROGRAM
            | approvals_contract::PROGRAM => chain.desk.answers(program, query),
            other => panic!("the procedure asks {other} {shape}"),
        };
        self.read(program, |read| {
            let decoded = borsh_json::decode(&read.schema, &read.reply, "reply", &reply);
            decoded.unwrap_or_else(|fault| panic!("{program}'s reply misread: {fault}"));
            String::new()
        });
        reply
    }

    fn frame(&self, program: &str, op: &[u8]) -> Vec<u8> {
        *self.frames.borrow_mut() += 1;
        if program != bulk::PROGRAM {
            return self.send(program, op);
        }
        let mut outputs = Vec::new();
        for step in decoded::<bulk::Bulk>(op).steps {
            let payload = bulk::payload(&step, &outputs).expect("a step fills from one before it");
            outputs.push(self.send(&step.target, &payload));
        }
        abi::encode(&outputs)
    }

    fn send(&self, program: &str, op: &[u8]) -> Vec<u8> {
        let variant = self.read(program, |read| {
            let decoded = read.decode_op(op);
            decoded.unwrap_or_else(|fault| panic!("{program} reads no such op: {fault}"));
            borsh_json::variant(&read.schema, &read.op, op).unwrap_or_default()
        });
        self.sent.borrow_mut().push(format!("{program} {variant}"));
        let mut chain = self.chain.borrow_mut();
        match program {
            "identity" => match decoded::<identity::Op>(op) {
                identity::Op::CreateAgent { name } => {
                    let number = 20 + chain.agents.len() as u64;
                    chain.agents.push((name, number, FOUNDER_ACCOUNT));
                    abi::encode(&number)
                }
                identity::Op::SetManager { account, manager } => {
                    let held = chain.agents.iter_mut();
                    for (_, _, by) in held.filter(|(_, number, _)| *number == account) {
                        assert_eq!(std::mem::replace(by, manager), FOUNDER_ACCOUNT);
                    }
                    Vec::new()
                }
                identity::Op::AddKey { .. } => {
                    chain.voter_keyed = true;
                    Vec::new()
                }
                _ => Vec::new(),
            },
            "valset" if self.alone_votes => abi::encode(&valset::Voted::Counted {
                votes: 1,
                needed: 2,
            }),
            "valset" => {
                let valset::Op::Vote(motion) = decoded(op) else {
                    panic!("the founding sends valset votes alone");
                };
                chain.decided.push(motion.clone());
                let (role, op) = match motion {
                    valset::Motion::Role { role, op } => (role, op),
                    valset::Motion::Web { archive } => {
                        assert!(chain.voter_keyed);
                        let before = None;
                        chain.web = Some(valset::web::Web { archive, before });
                        return abi::encode(&valset::Voted::Enacted);
                    }
                    other => panic!("the founding votes {other:?}"),
                };
                if self.vote_refused.is_some() {
                    return abi::encode(&valset::Voted::Enacted);
                }
                match role.as_str() {
                    abi::role::CROSSPOND => match decoded::<crosspond::Op>(&op) {
                        crosspond::Op::Halos { halos } => chain.halos = halos,
                        crosspond::Op::Reach { network, origin } => {
                            let egress = egress_contract::PROGRAM;
                            let runs = chain.placed.iter().any(|program| program == egress);
                            let is_in_time = runs || !chain.let_in.contains_key(egress);
                            assert!(is_in_time, "crosspond tries once, through egress");
                            chain.reached.push((network, origin));
                        }
                        other => panic!("unexpected crosspond vote {other:?}"),
                    },
                    release::ROLE => chain.followed.push(decoded(&op)),
                    abi::role::PROGRAMS => {
                        let lets_it = decoded(&op);
                        let programs_contract::Op::LetUpdate { account, may: true } = lets_it
                        else {
                            panic!("the vote lets nobody update: {lets_it:?}");
                        };
                        let asks = !chain.followed.is_empty();
                        assert!(
                            asks,
                            "programs lets in who asks, and release asks as it follows"
                        );
                        assert!(chain.installer.replace(account).is_none());
                    }
                    abi::role::OWNERSHIP => {
                        let ownership::Op::NameOwners { group } = decoded(&op) else {
                            panic!("the vote sends ownership another op than NameOwners");
                        };
                        assert!(chain.owners.replace(group).is_none());
                    }
                    _ => match decoded(&op) {
                        halo::Op::SendWork {
                            program,
                            sends: true,
                            ..
                        } if self.halo == Knows::Place => {
                            assert!(chain.placed.contains(&program), "nothing takes the work");
                            chain.works_for_the_network.push(program);
                        }
                        halo::Op::PlaceOn { program, .. } if self.halo != Knows::Place => {
                            chain.places(program);
                        }
                        halo::Op::OpenByLink { through } => {
                            assert!(!through.is_empty(), "a founding turns no link off");
                            chain.found_through = through;
                        }
                        other => panic!("unexpected halo vote {other:?}"),
                    },
                }
                abi::encode(&valset::Voted::Enacted)
            }
            model::PROGRAM => {
                match decoded::<model::Op>(op) {
                    model::Op::Add { node, name, .. } => {
                        assert!(self.has_an_older_model, "a newer one is told the provider");
                        assert_eq!(node, HALO);
                        chain.added.push(name);
                    }
                    model::Op::Join {
                        provider,
                        node,
                        name,
                        label: None,
                        ..
                    } => {
                        assert!(!self.has_an_older_model, "an older one knows no Join");
                        assert_eq!(node, HALO);
                        chain.added.push(format!("{provider}/{name}"));
                    }
                    model::Op::AskUsage => match chain.account {
                        Some(model::Availability::NeedsUsage { .. }) => (),
                        Some(model::Availability::Limited { .. }) => {
                            chain.account = Some(model::Availability::NeedsUsage { after: 3 });
                        }
                        _ => panic!("asked for usage without a login to measure"),
                    },
                    other => panic!("unexpected model op {other:?}"),
                }
                Vec::new()
            }
            "halo" => {
                match decoded(op) {
                    halo::Op::Claim { node } => {
                        assert_eq!(node, HALO);
                        assert!(!chain.claimed, "it is the founder's already");
                        chain.claimed = true;
                    }
                    halo::Op::Place {
                        node,
                        program,
                        does,
                        callers,
                    } if self.halo == Knows::Place => {
                        assert_eq!(node, HALO);
                        chain.place(program, does, callers);
                    }
                    halo::Op::AllowProgram { program, add, .. } if self.halo == Knows::EachYes => {
                        chain.let_in.entry(program).or_default().extend(add);
                    }
                    halo::Op::ChangeAllowed { add, .. } if self.halo == Knows::OneYesForAll => {
                        let all = [model::PROGRAM, egress_contract::PROGRAM, WORKSPACE];
                        for program in all {
                            let let_in = chain.let_in.entry(program.to_owned()).or_default();
                            let_in.extend(add.clone());
                        }
                    }
                    halo::Op::Attach { attached, .. } if self.halo != Knows::Place => {
                        chain.attached = attached;
                    }
                    halo::Op::PlaceFor {
                        program, callers, ..
                    } if self.halo != Knows::Place => {
                        assert_eq!((program.as_str(), callers), (WORKSPACE, None));
                        chain.places(program);
                    }
                    halo::Op::LendTo { add, .. } if self.halo != Knows::Place => chain.lent = add,
                    other => panic!("unexpected halo op {other:?}"),
                }
                Vec::new()
            }
            harness::PROGRAM => match decoded::<harness::Op>(op) {
                harness::Op::Retry { .. } => {
                    assert_eq!(chain.welcome, welcome::Welcome::Failed);
                    chain.welcome = welcome::Welcome::Asking;
                    Vec::new()
                }
                harness::Op::ListModels { .. } => {
                    chain.owed.push(owed_harness(LISTING, HEIGHT + 1));
                    Vec::new()
                }
                other => panic!("unexpected harness op {other:?}"),
            },
            profile::PROGRAM => {
                let profile::Op::Set { name, value } = decoded(op) else {
                    panic!("the founder only sets the page for public links");
                };
                assert_eq!(name, profile::LINKS);
                let group = chain.owners.expect("the vote names the owners first");
                assert_eq!(chain.groups[group as usize - 1], [FOUNDER_ACCOUNT]);
                chain.link_page = Some(profile::Entry {
                    value,
                    set_by: FOUNDER_ACCOUNT,
                    height: HEIGHT,
                });
                Vec::new()
            }
            "ownership" => match decoded::<ownership::Op>(op) {
                ownership::Op::Create { name, write } => {
                    let id = 30 + chain.policies.len() as u64;
                    chain.policies.push(ownership::Policy {
                        id,
                        owner: ownership::Party::Account(FOUNDER_ACCOUNT),
                        name,
                        write,
                        retired: false,
                        switched_to: None,
                    });
                    abi::encode(&id)
                }
                ownership::Op::CreateGroup {
                    manager, members, ..
                } => {
                    assert_eq!(manager, ownership::Party::Account(FOUNDER_ACCOUNT));
                    chain.groups.push(members);
                    abi::encode(&(chain.groups.len() as u64))
                }
                ownership::Op::Relink { policy, .. } => {
                    chain.relinked.push(policy);
                    chain.relinked.dedup();
                    Vec::new()
                }
                other => panic!("unexpected ownership op {other:?}"),
            },
            chat::PROGRAM => {
                match decoded(op) {
                    chat::Op::CreateChannel { channel_id, .. } => {
                        assert!(
                            !chain.rooms.contains(&channel_id),
                            "a bulk is refused whole"
                        );
                        chain.rooms.push(channel_id);
                    }
                    chat::Op::SetNewcomersRoom {
                        channel_id: Some(room),
                    } => {
                        assert!(chain.rooms.contains(&room), "chat names a room it holds");
                        assert!(chain.newcomers_room.replace(room).is_none());
                    }
                    other => panic!("unexpected chat op {other:?}"),
                }
                Vec::new()
            }
            hierarchy_contract::PROGRAM
            | pages_contract::PROGRAM
            | task_contract::PROGRAM
            | approvals_contract::PROGRAM => chain.desk.takes(program, op),
            files::PROGRAM => {
                if let files::Op::Commit { changes, .. } = decoded(op) {
                    chain.committed(self.founder, changes);
                }
                Vec::new()
            }
            "ducktape-industries/conversations" => {
                match decoded(op) {
                    conversations::Op::Notify { notice, .. } => {
                        chain.notices.extend([notice.subject, notice.detail]);
                        chain.welcome.notified(op);
                    }
                    conversations::Op::Follow {
                        resource,
                        account: FOUNDER_ACCOUNT,
                        following: false,
                    } => chain.desk.unfollowed(resource),
                    other => panic!("unexpected conversations op {other:?}"),
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

impl Fake {
    fn written(&self, program: &str, after: u64) -> u64 {
        let mut chain = self.chain.borrow_mut();
        match program {
            model::PROGRAM => {
                use model::Availability::*;
                chain.account = Some(match chain.account.take().unwrap() {
                    Waiting { after: 2 } => match self.fails {
                        Some(why) => Unavailable(why.into()),
                        None => NeedsUsage { after: 3 },
                    },
                    NeedsUsage { after: 3 } => NeedsUsage { after: 4 },
                    NeedsUsage { after: 4 } => match self.full {
                        Some(reset) => Limited { until: Some(reset) },
                        None => Available(1),
                    },
                    other => panic!("unexpected wait for {other:?}"),
                });
            }
            harness::PROGRAM => chain.welcome.advance(),
            awaits::PROGRAM if after > HEIGHT => {
                let owed = chain.owed.len();
                chain.owed.retain(|row| row.ticket != LISTING);
                assert_eq!(
                    chain.owed.len() + 1,
                    owed,
                    "the listing is answered already"
                );
                match self.lists {
                    None => chain.listed = true,
                    Some(why) => chain.account = Some(model::Availability::Unavailable(why.into())),
                }
            }
            awaits::PROGRAM => (),
            "halo" => {
                chain.described = true;
                chain.lists_itself_late = false;
            }
            other => panic!("the procedure waits on {other}'s writes"),
        }
        after + 1
    }
}

impl Port for Fake {
    fn call(&self, request: Request) -> impl Future<Output = Answer> {
        let answer = match request {
            Request::Ask(input) => {
                let said = self.said.borrow_mut().pop_front();
                let reply = said.unwrap_or_else(|| match &input.kind {
                    InputKind::Choose { choices, .. } => {
                        let way = match self.way {
                            "" => KEY,
                            way => way,
                        };
                        let product = way.split('/').next().unwrap_or(way);
                        let offers = |id: &str| choices.iter().any(|choice| choice.id == id);
                        match offers(way) {
                            true => choose(way),
                            false => {
                                assert!(offers(product), "{product} is not offered");
                                choose(product)
                            }
                        }
                    }
                    InputKind::Secret => Reply::Text("sk-ant-example".into()),
                    InputKind::Open { url, back } => {
                        let state = url.split("state=").nth(1);
                        let state = state.and_then(|rest| rest.split('&').next());
                        let state = state.unwrap_or_default();
                        Reply::Text(format!("{back}?code=abc&state={state}"))
                    }
                    other => panic!("the founding asks {other:?}"),
                });
                self.asked.borrow_mut().push(input);
                Answer::Answered(reply)
            }
            Request::Random { len } => Answer::Random(vec![3; len as usize]),
            Request::Lane { node, lane, body } => {
                assert_eq!(node, HALO);
                assert_eq!(lane, model::sign_in::lane(model::PROGRAM));
                assert!(abi::decode::<model::sign_in::Request>(&body).is_ok());
                let made = match self.refuses {
                    Some(why) => model::sign_in::Answer::Failed(why.into()),
                    None => model::sign_in::Answer::Made {
                        base: "https://api.anthropic.com".into(),
                        kind: model::Kind::Key,
                        sealed: vec![5],
                    },
                };
                Answer::Laned(Ok(abi::encode(&made)))
            }
            Request::FounderKey { network } => {
                assert_eq!(network, "pond");
                Answer::Keyed(Key {
                    founded: 7,
                    scheme: abi::Scheme::MlDsa65,
                    founder: FOUNDER.to_vec(),
                })
            }
            Request::Create { picked, params } => {
                assert!(
                    self.found
                        .borrow_mut()
                        .replace(Creation { picked, params })
                        .is_none()
                );
                self.chain.borrow_mut().founder = Some(FOUNDER_ACCOUNT);
                Answer::Genesis(Ok(Genesis {
                    node: NODE.to_vec(),
                    halo: HALO.to_vec(),
                    read: Vec::new(),
                }))
            }
            Request::Query { program, .. } if self.declines == Some(program.as_str()) => {
                let refusal = Refusal::new(abi::reason::NOT_FOUND, "no such row");
                Answer::Queried(Err(refusal))
            }
            Request::Query { program, query }
                if self.halo != Knows::Place
                    && program == halo::PROGRAM
                    && matches!(decoded(&query), halo::Query::DoesThere { .. }) =>
            {
                let refusal = Refusal::new(abi::reason::INVALID_INPUT, "no such query");
                Answer::Queried(Err(refusal))
            }
            Request::Query { program, query }
                if self.has_an_older_harness
                    && program == harness::PROGRAM
                    && matches!(decoded(&query), harness::Query::AccountsOf { .. }) =>
            {
                let refusal = Refusal::new(abi::reason::INVALID_INPUT, "no such query");
                Answer::Queried(Err(refusal))
            }
            Request::Query { program, query }
                if self.has_an_older_model
                    && program == model::PROGRAM
                    && matches!(
                        decoded(&query),
                        model::Query::WaysToAdd { .. } | model::Query::Adapters { .. }
                    ) =>
            {
                let refusal = Refusal::new(abi::reason::INVALID_INPUT, "no such query");
                Answer::Queried(Err(refusal))
            }
            Request::Query { program, query }
                if self.has_an_older_halo
                    && program == halo::PROGRAM
                    && matches!(decoded(&query), halo::Query::OpensByLink) =>
            {
                let refusal = Refusal::new(abi::reason::INVALID_INPUT, "no such query");
                Answer::Queried(Err(refusal))
            }
            Request::Query { program, query } => Answer::Queried(Ok(self.query(&program, &query))),
            Request::Send { program, op } => Answer::Sent(Outcome::Applied {
                output: self.frame(&program, &op),
            }),
            Request::Written { program, after } => Answer::Written(self.written(&program, after)),
            Request::Read { path, .. } => {
                assert_eq!(path, valset::web::FILE);
                Answer::Read(Ok(self.packs_web.then(Vec::new)))
            }
            Request::Put { blobs, .. } => {
                let ids = (0..blobs.len()).map(|nth| BlobId::Sha256([nth as u8; 32]));
                Answer::Put(Ok(ids.collect()))
            }
            Request::NodeConsent { .. } => Answer::Consented(Ok(Consent {
                key: NODE.to_vec(),
                proof: vec![9],
            })),
            other => panic!("the procedure requests {other:?} of the node"),
        };
        async move { answer }
    }

    fn show(&self, steps: Vec<Step>) {
        self.showings.borrow_mut().push(steps.clone());
        *self.shown.borrow_mut() = steps;
    }
}

fn run(fake: &Fake, start: Opened) -> Result<(), String> {
    recommending(None, fake, start)
}

fn recommending(
    recommended: Option<Recommended>,
    fake: &Fake,
    start: Opened,
) -> Result<(), String> {
    let speech = PACK.speech(&[fake.language.to_owned()]);
    let founding = || {
        futures::executor::block_on(super::founding(fake, start, recommended, fake.public_links))
    };
    speech.saying(founding).map_err(|stop| match stop {
        super::Stop::Failed(why) | super::Stop::Recover(why) => why,
    })
}

fn ops(fake: &Fake, program: &str) -> Vec<String> {
    let sent = fake.sent.borrow();
    let of = sent
        .iter()
        .filter(|sent| sent.starts_with(&format!("{program} ")));
    of.cloned().collect()
}

fn calls_to_chief(fake: &Fake) -> usize {
    let sent = fake.sent.borrow();
    let call = "ducktape-industries/conversations Notify";
    sent.iter().filter(|sent| *sent == call).count()
}

fn titles(steps: &[Step]) -> Vec<String> {
    let parts = steps.iter().flat_map(|step| &step.parts);
    parts.map(|part| part.title.clone()).collect()
}

fn left_to_begin_with() -> [String; 2] {
    super::first_day::parts("pond").map(|part| part.title)
}

fn kinds(steps: &[Step]) -> Vec<&str> {
    let parts = steps.iter().flat_map(|step| &step.parts);
    parts.map(|part| part.kind.as_str()).collect()
}

#[test]
fn everything_made_is_listed_from_the_start_and_only_ticked_off_after() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    let showings = fake.showings.borrow();
    let listed = titles(&showings[0]);
    let at = |steps: &[Step], progress: Progress| {
        let parts = steps.iter().flat_map(|step| &step.parts);
        parts.filter(|part| part.progress == progress).count()
    };
    let mut done = 0;
    for steps in showings.iter() {
        assert_eq!(titles(steps), listed);
        assert!(at(steps, Progress::Done) >= done);
        done = at(steps, Progress::Done);
        let mut ended = steps.iter().filter(|step| step.progress == Progress::Done);
        assert!(ended.all(|step| step.caption.is_empty()));
    }
    assert_eq!(done, listed.len());
}

#[test]
fn a_new_network_is_named_founded_and_set_up_with_each_op_its_program_reads() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    let shown = fake.shown.borrow();
    let stages: Vec<_> = shown.iter().map(|step| step.title.as_str()).collect();
    assert_eq!(stages, ["Making your network", "Making your team"]);
    assert!(shown.iter().all(|step| step.progress == Progress::Done));
    assert_eq!(titles(&shown[..1]), ["pond", "Ada"]);
    let greeting = "chief's first message".to_owned();
    let agents = super::team::names().into_iter().map(str::to_owned);
    let made: Vec<String> = agents
        .chain(super::team::rooms())
        .chain(left_to_begin_with())
        .chain([greeting])
        .collect();
    assert_eq!(titles(&shown[1..]), made);
    let (agents, rooms) = (super::team::names(), super::team::rooms());
    let whose = agents.iter().map(|_| "agent");
    let whose = whose.chain(rooms.iter().map(|_| "room"));
    let whose: Vec<_> = whose.chain(["page", "folder", "message"]).collect();
    assert_eq!(kinds(&shown[..1]), ["network", "person"]);
    assert_eq!(kinds(&shown[1..]), whose);
    let mut every_part = shown.iter().flat_map(|step| &step.parts);
    assert!(every_part.all(|part| part.progress == Progress::Done));
    assert_eq!(
        ops(&fake, model::PROGRAM),
        ["ducktape-industries/model AskUsage"]
    );
    let creation = fake.found.borrow();
    let found = creation.as_ref().unwrap();
    let identity = decoded::<identity::Genesis>(&found.params[0].1);
    let identity::Founding::Named { founder, name } = identity.founder else {
        panic!("the founding names its founder as asked");
    };
    assert_eq!(
        (founder.scheme, founder.key, name.as_str()),
        (abi::Scheme::MlDsa65, FOUNDER.to_vec(), "Ada")
    );
    let sent = fake.sent.borrow().clone();
    let first = ["identity CreateAgent", "halo Claim", "identity AddKey"];
    assert_eq!(&sent[..3], first);
    assert_eq!(
        sent.last().map(String::as_str),
        Some("ducktape-industries/conversations Notify")
    );
    assert!(
        fake.chain
            .borrow()
            .placed
            .contains(&model::PROGRAM.to_owned())
    );
    assert!(fake.chain.borrow().placed.contains(&"crosspond".to_owned()));
    assert_eq!(fake.chain.borrow().groups, [vec![FOUNDER_ACCOUNT]]);
    assert_eq!(fake.chain.borrow().owners, Some(1));
    assert_eq!(
        fake.chain.borrow().newcomers_room.as_deref(),
        Some(super::team::room())
    );
    assert!(
        fake.chain
            .borrow()
            .placed
            .contains(&egress_contract::PROGRAM.to_owned())
    );
    let own = crosspond::Relay {
        key: HALO.to_vec(),
        at: String::new(),
    };
    assert_eq!(fake.chain.borrow().halos, [own]);
    assert!(fake.chain.borrow().reached.is_empty());
    assert!(fake.chain.borrow().followed.is_empty());
    let agents = fake
        .chain
        .borrow()
        .agents
        .iter()
        .map(|(name, ..)| name.clone())
        .collect::<Vec<_>>();
    assert_eq!(agents[0], "validator");
    assert_eq!(&agents[1..], super::team::names());
    assert_eq!(
        ops(&fake, files::PROGRAM).last(),
        Some(&format!("{} Guard", files::PROGRAM))
    );
    assert_eq!(
        ops(&fake, files::PROGRAM)[0],
        format!("{} Commit", files::PROGRAM)
    );
    let founded: Vec<&str> = found.picked.iter().map(String::as_str).collect();
    assert_eq!(founded, super::pack::FOUNDED);
    for id in [
        "programs",
        chat::PROGRAM,
        harness::PROGRAM,
        model::PROGRAM,
        "ducktape-industries/quickchat",
        "ducktape-industries/updates",
    ] {
        assert!(founded.contains(&id), "a new network founds {id}");
    }
}

const RECOMMENDED: Recommended = Recommended {
    network: [10; 32],
    name: "harbor",
    origin: "https://node.example.org",
};

fn what_is_on(fake: &Fake) -> Vec<String> {
    let showings = fake.showings.borrow();
    let mut said: Vec<String> = showings
        .iter()
        .map(|steps| steps[0].about.clone())
        .collect();
    said.dedup();
    said
}

#[test]
fn a_pack_that_recommends_a_network_links_with_it_and_lets_its_updates_install_themselves() {
    let fake = Fake::default();
    recommending(Some(RECOMMENDED), &fake, new()).unwrap();
    let Recommended {
        network,
        name,
        origin,
    } = RECOMMENDED;
    let told = format!(
        "Updates come from {name} and install by themselves. You can turn that off in “About this network”."
    );
    assert_eq!(what_is_on(&fake), ["", told.as_str()]);
    let chain = fake.chain.borrow();
    assert_eq!(chain.reached, [(network, origin.to_owned())]);
    let follow = release::Op::FollowNetwork {
        network,
        channel: release::STABLE.to_owned(),
        auto: true,
        ring: Some(FOUNDER_ACCOUNT),
    };
    assert_eq!(chain.followed, [follow]);
    assert_eq!(chain.installer, Some(RELEASES));
}

#[test]
fn a_founding_that_goes_on_leaves_updates_as_its_founder_left_them() {
    let fake = Fake::default();
    recommending(Some(RECOMMENDED), &fake, new()).unwrap();
    fake.chain.borrow_mut().followed.clear();
    fake.chain.borrow_mut().installer = None;
    recommending(Some(RECOMMENDED), &fake, resume(Action::Continue)).unwrap();
    let chain = fake.chain.borrow();
    assert!(chain.followed.is_empty() & chain.installer.is_none());
}

#[test]
fn a_network_that_runs_less_than_updates_take_is_told_of_none_and_linked_with_nobody() {
    let takes = [
        crosspond::PROGRAM,
        egress_contract::PROGRAM,
        release::PROGRAM,
    ];
    let with = |running: Vec<&'static str>| {
        let fake = Fake {
            running: Some(running),
            ..Fake::default()
        };
        recommending(Some(RECOMMENDED), &fake, new()).unwrap();
        fake
    };
    let whole = with(takes.to_vec());
    assert_eq!(whole.chain.borrow().reached.len(), 1);
    assert!(!whole.shown.borrow()[0].about.is_empty());
    for missing in takes {
        let fake = with(takes.into_iter().filter(|id| *id != missing).collect());
        let chain = fake.chain.borrow();
        assert!(chain.reached.is_empty() & chain.followed.is_empty() & chain.installer.is_none());
        assert_eq!(fake.shown.borrow()[0].about, "", "without {missing}");
    }
}

fn new() -> Opened {
    Opened {
        named: Named {
            level: LEVEL,
            network: "pond".into(),
            name: "Ada".into(),
        },
        created: None,
    }
}

fn resume(action: Action) -> Opened {
    let mut opened = new();
    opened.created = Some(Box::new(Created {
        key: Key {
            founder: FOUNDER.to_vec(),
            scheme: abi::Scheme::MlDsa65,
            founded: 7,
        },
        genesis: Genesis {
            node: NODE.to_vec(),
            halo: HALO.to_vec(),
            read: Vec::new(),
        },
        action,
    }));
    opened
}

#[test]
fn what_no_answer_separates_is_one_frame() {
    let fake = by_link::with_page();
    run(&fake, new()).unwrap();
    let asked = [
        "the voting agent, whose number the node's consent names",
        "the founder's claim to the node, from which on it tells what it can do",
        "the vote, apps, halo programs, network link, owners and page for public links",
        "the model pool's usage",
        "the provider's models",
        "the agents' workspace on this node",
        "the team: its agents, files, writers, scripts, managers, rooms and whose computers it may use",
        "the tools in each home",
        "the tasks and the requests, whose numbers the pages link",
        "the pages and where they stand",
        "the notice",
    ];
    assert_eq!(*fake.frames.borrow(), asked.len());
    let paths = ops(&fake, "ownership");
    let relinks = paths.iter().filter(|sent| *sent == "ownership Relink");
    let guard = format!("{} Guard", files::PROGRAM);
    let files = ops(&fake, files::PROGRAM);
    let guards = files.iter().filter(|sent| **sent == guard);
    assert_eq!(relinks.count(), guards.count());
    assert_eq!(fake.chain.borrow().relinked, [30]);
}

#[test]
fn a_founding_runs_whatever_level_its_names_carry() {
    let fake = Fake::default();
    let mut opened = new();
    opened.named.level += 1;
    run(&fake, opened).unwrap();
}

#[test]
fn a_team_starts_on_the_newest_model_of_a_provider_that_answers_and_nothing_is_asked() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    assert!(fake.asked.borrow().is_empty());
    let agents = fake.chain.borrow().agents.len();
    assert_eq!(agents, 1 + super::team::names().len());
    let listed = format!("{} ListModels", harness::PROGRAM);
    assert_eq!(
        ops(&fake, harness::PROGRAM)
            .iter()
            .filter(|sent| **sent == listed)
            .count(),
        1
    );
    let starts = starts_on(&fake);
    assert_eq!(starts.provider, adapter_of("anthropic"));
    assert_eq!(starts.id, "claude-opus-4-1");
}

fn starts_on(fake: &Fake) -> super::models::Selected {
    let starts =
        super::models::team_model(fake, &HALO, FOUNDER_ACCOUNT, Works::Here, &Action::Continue);
    futures::executor::block_on(starts).unwrap().unwrap()
}

#[test]
fn a_team_is_never_told_a_name_that_an_older_harness_does_not_know() {
    let fake = Fake {
        has_an_older_harness: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert_eq!(starts_on(&fake).provider, "anthropic");
}

#[test]
fn a_network_with_no_model_account_signs_one_in_with_a_key_and_goes_on() {
    let fake = Fake {
        unpooled: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let kinds: Vec<&str> = fake
        .asked
        .borrow()
        .iter()
        .map(|input| match input.kind {
            InputKind::Choose { .. } => "choose",
            InputKind::Secret => "secret",
            InputKind::Open { .. } => "open",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["choose", "choose", "secret"]);
    assert_eq!(fake.chain.borrow().added, [KEY]);
    assert_eq!(
        ops(&fake, model::PROGRAM),
        [
            "ducktape-industries/model Join",
            "ducktape-industries/model AskUsage"
        ]
    );
    assert_eq!(fake.chain.borrow().welcome, welcome::Welcome::Posted);
}

#[test]
fn a_founder_with_no_model_account_picks_later_and_the_network_opens_without_a_team() {
    let fake = Fake {
        unpooled: true,
        way: "later",
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    assert_eq!(asked.len(), 1);
    let InputKind::Choose { choices, .. } = &asked[0].kind else {
        panic!("the model question is a choice");
    };
    assert_eq!(
        choices.first().map(|choice| choice.id.as_str()),
        Some("later"),
        "the way on stands in sight however many ways follow it"
    );
    assert!(choices.iter().all(|choice| !choice.chosen));
    let shown = fake.shown.borrow();
    let stages: Vec<_> = shown.iter().map(|step| step.title.as_str()).collect();
    assert_eq!(stages, ["Making your network", "Opening your network"]);
    let mut made = super::team::rooms();
    let rooms = made.len();
    made.extend(left_to_begin_with());
    assert_eq!(titles(&shown[1..]), made);
    let whose = kinds(&shown[1..]);
    assert!(whose[..rooms].iter().all(|kind| *kind == "room"));
    assert_eq!(whose[rooms..], ["page", "folder"]);
    assert!(shown.iter().all(|step| step.progress == Progress::Done));
    assert_eq!(shown[1].about, super::models::without());
    let rooms: Vec<&str> = starting_team::rooms().collect();
    assert_eq!(fake.chain.borrow().rooms, rooms);
    let filed = rooms
        .iter()
        .map(|room| format!("@{}/{room}", chat::PROGRAM));
    let folder = starting_team::ONBOARDING.folder;
    let held = fake.chain.borrow().desk.within(folder);
    assert_eq!(held, filed.collect::<Vec<_>>());
    assert_eq!(
        fake.chain.borrow().newcomers_room.as_deref(),
        Some(super::team::room())
    );
    assert!(ops(&fake, model::PROGRAM).is_empty());
    assert!(fake.chain.borrow().notices.is_empty(), "nobody is called");
    let chain = fake.chain.borrow();
    let team = super::team::names();
    let of_team = |(name, ..): &(String, u64, u64)| team.contains(&name.as_str());
    assert!(!chain.agents.iter().any(of_team));
    assert!(chain.placed.contains(&model::PROGRAM.to_owned()));
}

#[test]
fn a_network_founded_without_agents_opens_its_rooms_where_chat_can_seat_its_newcomers() {
    let chat_alone = vec![chat::PROGRAM];
    let with_subscriptions = vec![chat::PROGRAM, super::SUBSCRIPTIONS];
    let network = "Making your network";
    for (running, stages, rooms) in [
        (chat_alone, vec![network], Vec::new()),
        (
            with_subscriptions,
            vec![network, "Opening your network"],
            starting_team::rooms().collect(),
        ),
    ] {
        let fake = Fake {
            running: Some(running),
            ..Fake::default()
        };
        run(&fake, new()).unwrap();
        let shown = fake.shown.borrow();
        let titled: Vec<_> = shown.iter().map(|step| step.title.as_str()).collect();
        assert_eq!(titled, stages);
        assert!(shown.iter().all(|step| step.progress == Progress::Done));
        let chain = fake.chain.borrow();
        assert_eq!(chain.rooms, rooms);
        assert!(chain.desk.is_bare(), "no Workspace runs to file them in");
        assert_eq!(chain.newcomers_room.as_deref(), rooms.first().copied());
    }
}

fn offered(input: &Input) -> Vec<(&str, &str, &str)> {
    let InputKind::Choose { choices, .. } = &input.kind else {
        panic!("{} is no choice", input.title);
    };
    let rows = choices.iter().map(|row| {
        let (id, title) = (row.id.as_str(), row.title.as_str());
        (id, title, row.caption.as_str())
    });
    rows.collect()
}

#[test]
fn the_products_are_asked_by_the_names_shown_and_one_pressed_shows_its_ways_and_their_terms() {
    let fake = Fake {
        unpooled: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    let both = "Subscription or API key";
    let without = super::models::without();
    assert_eq!(
        offered(&asked[0])[1..],
        [("openai", "ChatGPT", both), ("anthropic", "Claude", both)]
    );
    assert_eq!(
        offered(&asked[1]),
        [
            ("anthropic/claude", "claude", TERMS),
            (KEY, "anthropic-key", ""),
            ("later", "Choose later", without),
        ]
    );
}

#[test]
fn a_product_with_one_way_opens_it_at_once_unless_it_has_terms_to_tell() {
    let signed_in = vec!["Sign in to Acme", "Sign in: acme-way"];
    let alone = [
        (Gives::Key, "API key", vec!["acme-way"]),
        (Gives::Subscription, "Subscription", signed_in.clone()),
        (Gives::Account, "Account", signed_in),
    ];
    for (gives, takes, then) in alone {
        let presses = match gives {
            Gives::Key => vec!["acme", "later"],
            _ => vec!["acme", "acme/acme-way", "later"],
        };
        let fake = Fake {
            unpooled: true,
            alone: Some(gives),
            said: RefCell::new(presses.into_iter().map(choose).collect()),
            ..Fake::default()
        };
        run(&fake, new()).unwrap();
        let asked = fake.asked.borrow();
        assert_eq!(offered(&asked[0])[1..], [("acme", "Acme", takes)]);
        let asked = asked[1..].iter().map(|input| input.title.as_str());
        assert_eq!(asked.collect::<Vec<_>>(), then);
    }
}

#[test]
fn a_way_that_stands_at_the_founders_own_address_asks_for_it_before_the_key() {
    let why = "no such resource";
    let fake = Fake {
        unpooled: true,
        alone: Some(Gives::Key),
        asks_where: true,
        refuses: Some(why),
        said: RefCell::new(VecDeque::from([
            choose("acme"),
            Reply::Text(" ".into()),
            Reply::Text("contoso-east".into()),
            Reply::Text("sk-example".into()),
            choose("later"),
        ])),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    let [_, first, unfilled, key, again] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    let text = |default: &str| InputKind::Text {
        default: default.into(),
    };
    assert_eq!((&*first.title, &first.kind), ("Resource name", &text("")));
    assert!(first.caption.contains("contoso-west"), "{}", first.caption);
    assert_eq!(unfilled.title, "Resource name");
    assert!(unfilled.caption.starts_with("Fill this in to go on."));
    assert_eq!((&*key.title, &key.kind), ("acme-way", &InputKind::Secret));
    assert_eq!(again.kind, text("contoso-east"));
    assert!(again.caption.contains(why), "{}", again.caption);
}

#[test]
fn an_older_model_offers_the_ways_it_has_and_is_told_no_provider() {
    let fake = Fake {
        unpooled: true,
        has_an_older_model: true,
        way: KEY,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    let both = "Subscription or API key";
    assert_eq!(
        offered(&asked[0])[1..],
        [("anthropic", "Anthropic", both), ("openai", "OpenAI", both)]
    );
    assert_eq!(asked[2].kind, InputKind::Secret);
    assert_eq!(fake.chain.borrow().added, ["anthropic-key"]);
}

#[test]
fn another_way_is_chosen_while_one_is_asked_and_so_is_later() {
    let said = [
        choose("anthropic"),
        choose("anthropic/claude"),
        choose("openai"),
        choose("openai/openai-key"),
        Reply::Chosen(Vec::new()),
        choose(KEY),
        choose("later"),
    ];
    let fake = Fake {
        unpooled: true,
        said: RefCell::new(said.into()),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    let titles: Vec<&str> = asked.iter().map(|input| input.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Choose an AI for your agents",
            "Sign in to Claude",
            "Sign in: claude",
            "Sign in to ChatGPT",
            "openai-key",
            "Choose an AI for your agents",
            "anthropic-key",
        ]
    );
    assert!(fake.chain.borrow().added.is_empty());
    assert_eq!(fake.shown.borrow()[1].about, super::models::without());
}

#[test]
fn a_ways_terms_are_told_before_its_page_opens() {
    let fake = Fake {
        unpooled: true,
        way: "openai/chatgpt",
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    let way = offered(&asked[1])[0];
    assert_eq!(way, ("openai/chatgpt", "chatgpt", TERMS));
    assert!(matches!(asked[2].kind, InputKind::Open { .. }));
    assert!(asked[2].caption.contains(TERMS), "{}", asked[2].caption);
}

#[test]
fn a_plan_sign_in_opens_its_page_and_takes_back_the_address_it_returns_to() {
    let fake = Fake {
        unpooled: true,
        way: "openai/chatgpt",
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    let Some(InputKind::Open { url, back }) = asked.get(2).map(|input| &input.kind) else {
        panic!("a plan's sign-in asks to open its page");
    };
    assert!(url.starts_with("https://") && url.contains("state="));
    assert!(back.starts_with("http://"));
    assert_eq!(fake.chain.borrow().added, ["openai/chatgpt"]);
}

#[test]
fn a_sign_in_the_node_refuses_is_asked_again_with_its_reason_and_adds_nothing() {
    let said = [choose(KEY), Reply::Text("sk-old".into()), choose("later")];
    let fake = Fake {
        unpooled: true,
        said: RefCell::new(said.into()),
        refuses: Some("the provider refused the key"),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[2].title, asked[1].title);
    let caption = &asked[2].caption;
    assert!(
        caption.starts_with("The sign-in failed: the provider refused the key. "),
        "{caption}"
    );
    assert!(ops(&fake, model::PROGRAM).is_empty());
}

#[test]
fn an_account_its_node_fails_is_asked_for_again_with_the_node_reason() {
    let said = [choose(KEY), Reply::Text("sk-old".into()), choose("later")];
    let fake = Fake {
        unpooled: true,
        said: RefCell::new(said.into()),
        fails: Some("the provider refused the key"),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    assert_eq!(asked.len(), 3);
    assert!(
        asked[2]
            .caption
            .contains(": the provider refused the key. ")
    );
}

#[test]
fn a_key_its_provider_refuses_once_the_models_are_asked_of_it_is_asked_for_again() {
    let why = "the model answered 401, invalid_api_key: Incorrect API key provided";
    let said = [choose(KEY), Reply::Text("sk-old".into()), choose("later")];
    let fake = Fake {
        unpooled: true,
        said: RefCell::new(said.into()),
        lists: Some(why),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[2].title, asked[1].title);
    assert_eq!(
        asked[2].caption,
        format!("No anthropic account answers: {why}. The network's node keeps the key sealed.")
    );
}

#[test]
fn a_listing_waits_for_its_own_answer_and_for_no_call_before_it() {
    let fake = Fake::default();
    let of_a_turn = owed_harness(LISTING - 1, HEIGHT);
    fake.chain.borrow_mut().owed.push(of_a_turn.clone());
    assert_eq!(starts_on(&fake).id, "claude-opus-4-1");
    assert_eq!(fake.chain.borrow().owed, [of_a_turn]);
}

#[test]
fn a_way_nobody_offers_is_asked_again_where_it_was_chosen() {
    let said = ["opneai", "anthropic", "anthropic/cloud", "later"];
    let fake = Fake {
        unpooled: true,
        said: RefCell::new(said.map(choose).into()),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    let titles: Vec<&str> = asked.iter().map(|input| input.title.as_str()).collect();
    let (which, claude) = ("Choose an AI for your agents", "Sign in to Claude");
    assert_eq!(titles, [which, which, claude, claude]);
    let says_why = |input: &Input| input.caption.starts_with("That is not one of the ways");
    let why: Vec<bool> = asked.iter().map(says_why).collect();
    assert_eq!(why, [false, true, false, true]);
}

#[test]
fn an_empty_key_or_a_code_that_reads_as_nothing_is_asked_again() {
    for way in [KEY, "anthropic/claude"] {
        let said = [choose(way), Reply::Text(" ".into()), choose("later")];
        let fake = Fake {
            unpooled: true,
            said: RefCell::new(said.into()),
            ..Fake::default()
        };
        run(&fake, new()).unwrap();
        let asked = fake.asked.borrow();
        assert_eq!(asked.len(), 3, "{way}");
        assert_ne!(asked[2].caption, asked[1].caption, "{way} says why");
        assert!(fake.chain.borrow().added.is_empty());
    }
}

fn ids(input: &Input) -> Vec<&str> {
    let InputKind::Choose { choices, .. } = &input.kind else {
        panic!("the model question is a choice");
    };
    choices.iter().map(|choice| choice.id.as_str()).collect()
}

#[test]
fn an_account_held_that_does_not_answer_is_asked_about_beside_every_way_on() {
    let fake = Fake {
        fails: Some("the provider refused the key"),
        said: RefCell::new([choose("later")].into()),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    assert_eq!(asked.len(), 1);
    assert!(
        asked[0]
            .caption
            .contains(": the provider refused the key. ")
    );
    assert_eq!(ids(&asked[0]), ["later", "again", "openai", "anthropic"]);
    let listed = format!("{} ListModels", harness::PROGRAM);
    assert!(!ops(&fake, harness::PROGRAM).contains(&listed));
}

#[test]
fn a_founding_taken_up_again_asks_anew_while_no_account_answers() {
    let said = [choose(KEY), Reply::Text("sk-old".into()), choose("later")];
    let fake = Fake {
        unpooled: true,
        said: RefCell::new(said.into()),
        fails: Some("the provider refused the key"),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    assert_eq!(fake.chain.borrow().added, [KEY]);
    for action in [Action::Continue, Action::Retry] {
        fake.asked.borrow_mut().clear();
        fake.said.borrow_mut().push_back(choose("later"));
        run(&fake, resume(action)).unwrap();
        let asked = fake.asked.borrow();
        assert_eq!(asked.len(), 1);
        assert!(
            asked[0]
                .caption
                .contains(": the provider refused the key. ")
        );
        assert!(ids(&asked[0]).contains(&"anthropic"));
    }
}

#[test]
fn a_full_pool_says_when_it_resets_and_is_tried_again_where_it_is_asked() {
    let fake = Fake {
        full: Some(60_000),
        said: RefCell::new([choose("again"), choose("later")].into()),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let asked = fake.asked.borrow();
    assert_eq!(asked.len(), 2);
    let resets = |input: &Input| input.caption.contains("1970-01-01 00:01:00 UTC");
    assert!(asked.iter().all(resets));
    assert!(fake.chain.borrow().notices.is_empty(), "nobody is called");
    assert_eq!(
        ops(&fake, model::PROGRAM),
        ["ducktape-industries/model AskUsage"; 2]
    );
}

#[test]
fn what_is_set_up_follows_what_the_chain_runs() {
    let fake = Fake {
        running: Some(vec![model::PROGRAM, harness::PROGRAM]),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let chain = fake.chain.borrow();
    assert!(chain.placed.contains(&model::PROGRAM.to_owned()));
    assert!(!chain.placed.contains(&"crosspond".to_owned()));
    assert_eq!(chain.agents.len(), 1 + super::team::names().len());
    assert!(chain.owners.is_none());
}

#[test]
fn owners_named_before_a_restart_are_named_no_more() {
    let fake = Fake::default();
    fake.chain.borrow_mut().owners = Some(9);
    run(&fake, new()).unwrap();
    let chain = fake.chain.borrow();
    assert!(chain.groups.is_empty());
    assert_eq!(chain.owners, Some(9));
}

#[test]
fn a_passed_vote_whose_op_was_refused_stops_the_founding_and_says_why() {
    let fake = Fake {
        vote_refused: Some("this node takes no such program"),
        ..Fake::default()
    };
    let failed = run(&fake, new()).unwrap_err();
    assert!(
        failed.contains("this node takes no such program"),
        "{failed}"
    );
}

#[test]
fn a_founding_waits_for_a_node_that_is_yet_to_list_itself() {
    let fake = Fake::default();
    fake.chain.borrow_mut().lists_itself_late = true;
    run(&fake, new()).unwrap();
    let chain = fake.chain.borrow();
    assert!(!chain.lists_itself_late & !chain.placed.is_empty());
}

#[test]
fn a_node_whose_claim_gave_it_no_account_stops_the_founding_and_says_why() {
    let fake = Fake {
        no_account: Some("this key held an account before"),
        ..Fake::default()
    };
    let failed = run(&fake, new()).unwrap_err();
    assert!(
        failed.contains("this key held an account before"),
        "{failed}"
    );
}

#[test]
fn the_packs_web_app_is_voted_in_once_and_a_pack_without_one_leaves_the_node_its_own() {
    let fake = Fake {
        packs_web: true,
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let served = valset::web::Web {
        archive: BlobId::Sha256([0; 32]),
        before: None,
    };
    assert_eq!(fake.chain.borrow().web, Some(served));
    assert_eq!(ops(&fake, "blobs"), ["blobs Taken"]);
    let listed = |fake: &Fake| -> Vec<String> {
        let shown = fake.shown.borrow();
        shown[0]
            .parts
            .iter()
            .map(|part| part.title.clone())
            .collect()
    };
    let with_a_page = listed(&fake);
    let frames = *fake.frames.borrow();
    fake.sent.borrow_mut().clear();
    run(&fake, resume(Action::Continue)).unwrap();
    assert!(ops(&fake, "valset").is_empty());
    let bare = Fake::default();
    run(&bare, new()).unwrap();
    assert_eq!(bare.chain.borrow().web, None);
    assert_eq!(listed(&bare), with_a_page, "the page is no line of its own");
    assert_eq!(*bare.frames.borrow(), frames, "nor a frame of its own");
}

#[test]
fn a_restarted_founding_reads_what_was_done_and_does_it_no_more() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    fake.sent.borrow_mut().clear();
    run(&fake, resume(Action::Continue)).unwrap();
    assert!(ops(&fake, egress_contract::PROGRAM).is_empty());
    assert!(ops(&fake, model::PROGRAM).is_empty());
    assert!(ops(&fake, chat::PROGRAM).is_empty());
    for done in ["identity CreateAgent", "identity AddKey", "valset Vote"] {
        assert!(
            !fake.sent.borrow().iter().any(|sent| sent == done),
            "{done} again"
        );
    }
}

#[test]
fn a_limit_that_has_reset_is_read_again_by_retry_and_by_trying_again() {
    let again = [
        (Action::Retry, Vec::new()),
        (Action::Continue, vec![choose("again")]),
    ];
    for (action, said) in again {
        let mut fake = Fake {
            full: Some(60_000),
            said: RefCell::new([choose("later")].into()),
            ..Fake::default()
        };
        run(&fake, new()).unwrap();
        fake.full = None;
        fake.sent.borrow_mut().clear();
        fake.asked.borrow_mut().clear();
        let asks = said.len();
        *fake.said.borrow_mut() = said.into();
        run(&fake, resume(action)).unwrap();
        assert_eq!(fake.asked.borrow().len(), asks);
        assert_eq!(
            ops(&fake, model::PROGRAM),
            ["ducktape-industries/model AskUsage"]
        );
        assert_eq!(fake.chain.borrow().welcome, welcome::Welcome::Posted);
    }
}
