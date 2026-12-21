//! The founding against a fake node that reads each query and op by the target's published schema
//! (crates/sdk/founding/interfaces) and answers from a small chain of its own.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;

use abi::founding::{
    Action, Answer, Build, Consent, Created, Details, Genesis, Key, LEVEL, ModelAccount, Progress,
    Request, Step,
};
use abi::{BlobId, Outcome};
use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use borsh_json::Interface;
use crosspond_contract as crosspond;
use halo_contract as halo;
use identity_contract as identity;
use ownership_contract as ownership;
use valset_contract as valset;

use crate::port::Port;

mod welcome;

const FOUNDER: [u8; 32] = [1; 32];
const NODE: [u8; 32] = [2; 32];
const HALO: [u8; 32] = [3; 32];
const FOUNDER_ACCOUNT: u64 = 10;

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
    placed: Vec<String>,
    catalog: Option<egress_contract::RegisteredService>,
    endpoint: Option<egress_contract::Endpoint>,
    attached: bool,
    account: Option<model::Availability>,
    logins: Vec<String>,
    policies: Vec<ownership::Policy>,
    halos: Vec<crosspond::Relay>,
    introduction: Option<crosspond::Introduction>,
    welcome: welcome::Welcome,
}

#[derive(Default)]
struct Fake {
    interfaces: RefCell<BTreeMap<String, Interface>>,
    chain: RefCell<Chain>,
    sent: RefCell<Vec<String>>,
    shown: RefCell<Vec<Step>>,
    found: RefCell<Option<Creation>>,
    fails: Option<&'static str>,
    running: Option<Vec<&'static str>>,
    full: Option<u64>,
}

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

fn page<T>(items: Vec<T>) -> identity::PageResponse<T> {
    identity::PageResponse {
        height: 0,
        items,
        next: None,
    }
}

const CODE: BlobId = BlobId::Sha256([5; 32]);

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> T {
    abi::decode(bytes).expect("the procedure's bytes read as their contract type")
}

impl Fake {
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
        let chain = self.chain.borrow();
        let reply = match program {
            "identity" => abi::encode(&match decoded::<identity::Query>(query) {
                identity::Query::OfKey { key } if key == FOUNDER => {
                    identity::Reply::Number(chain.founder)
                }
                identity::Query::OfKey { .. } => {
                    identity::Reply::Number(chain.voter_keyed.then_some(11))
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
            "valset" => {
                let voices = match chain.voter_keyed {
                    true => vec![NODE.to_vec()],
                    false => Vec::new(),
                };
                abi::encode(&valset::Reply::Voices(voices))
            }
            "halo" => abi::encode(&match decoded::<halo::Query>(query) {
                halo::Query::Node { key } => halo::Reply::Node(Some(halo::Node {
                    key,
                    owner: Some(FOUNDER_ACCOUNT),
                    asks: None,
                    since: 0,
                })),
                halo::Query::Grants { .. } => halo::Reply::Grants(Some(halo::Grants {
                    grants: Vec::new(),
                    targets: Vec::new(),
                })),
                halo::Query::Hosting { key } => halo::Reply::Hosting(Some(halo::Hosting {
                    node: halo::Node {
                        key,
                        owner: Some(FOUNDER_ACCOUNT),
                        asks: None,
                        since: 0,
                    },
                    chain_places: chain.attached,
                    allowed: Vec::new(),
                    takes: Vec::new(),
                })),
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
            model::PROGRAM => {
                let model::Query::Availability { provider, usage } = decoded(query) else {
                    panic!("the procedure needs only the provider's availability");
                };
                assert_eq!(provider, "anthropic");
                let status = chain
                    .account
                    .clone()
                    .unwrap_or(model::Availability::Missing);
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
            "ducktape-industries/conversations" => chain.welcome.conversations(query),
            harness::PROGRAM => chain.welcome.harness(decoded(query)),
            "crosspond" => abi::encode(&match decoded::<crosspond::Query>(query) {
                crosspond::Query::Halos => crosspond::Reply::Halos(chain.halos.clone()),
                crosspond::Query::Introduction => {
                    crosspond::Reply::Introduction(chain.introduction.clone())
                }
                crosspond::Query::To { .. } => crosspond::Reply::Linked {
                    links: vec![],
                    next: None,
                },
                other => panic!("unexpected crosspond query {other:?}"),
            }),
            egress_contract::PROGRAM => {
                abi::encode(&match decoded::<egress_contract::Query>(query) {
                    egress_contract::Query::Service { name } => {
                        assert_eq!(name, "app-catalog");
                        egress_contract::Reply::Service(chain.catalog.clone())
                    }
                    egress_contract::Query::Endpoint { service } => {
                        assert_eq!(service, "app-catalog");
                        egress_contract::Reply::Endpoint(chain.endpoint.clone())
                    }
                    other => panic!("unexpected egress query {other:?}"),
                })
            }
            "ownership" => abi::encode(&ownership::Reply::Policies(page(chain.policies.clone()))),
            "programs" => {
                let programs_contract::Query::Program(id) = decoded(query) else {
                    panic!("programs is asked another query than Program");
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
            files::PROGRAM => abi::encode(&match decoded::<files::Query>(query) {
                files::Query::Stat { .. } => files::Reply::Stat {
                    snapshot: None,
                    entry: None,
                },
                files::Query::Guarded { .. } => files::Reply::Guarded(None),
                other => panic!("files is asked {other:?}"),
            }),
            other => panic!("the procedure asks {other} {shape}"),
        };
        self.read(program, |read| {
            let decoded = borsh_json::decode(&read.schema, &read.reply, "reply", &reply);
            decoded.unwrap_or_else(|fault| panic!("{program}'s reply misread: {fault}"));
            String::new()
        });
        reply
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
            egress_contract::PROGRAM => {
                match decoded::<egress_contract::Op>(op) {
                    egress_contract::Op::Register { service } => {
                        assert_eq!(service, "app-catalog");
                        assert!(chain.catalog.is_none());
                        chain.catalog = Some(egress_contract::RegisteredService {
                            name: service,
                            owner: ownership::Party::Account(FOUNDER_ACCOUNT),
                            nodes: vec![],
                            registered: 1,
                        });
                    }
                    egress_contract::Op::Assign { service, nodes } => {
                        let row = chain.catalog.as_mut().unwrap();
                        assert_eq!(row.name, service);
                        row.nodes = nodes;
                    }
                    egress_contract::Op::Endpoint { service, endpoint } => {
                        assert_eq!(chain.catalog.as_ref().unwrap().name, service);
                        chain.endpoint = endpoint;
                    }
                    other => panic!("unexpected egress op {other:?}"),
                }
                Vec::new()
            }
            "identity" => match decoded::<identity::Op>(op) {
                identity::Op::CreateAgent { name } => {
                    let number = 20 + chain.agents.len() as u64;
                    chain.agents.push((name, number, FOUNDER_ACCOUNT));
                    abi::encode(&number)
                }
                identity::Op::AddKey { .. } => {
                    chain.voter_keyed = true;
                    Vec::new()
                }
                _ => Vec::new(),
            },
            "valset" => {
                let valset::Op::Vote(valset::Motion::Role { role, op }) = decoded(op) else {
                    panic!("valset is sent another op than a role vote");
                };
                match role.as_str() {
                    abi::role::CROSSPOND => match decoded::<crosspond::Op>(&op) {
                        crosspond::Op::Halos { halos } => chain.halos = halos,
                        crosspond::Op::Introduce { invitation } => {
                            assert!(chain.introduction.is_none());
                            chain.introduction = Some(crosspond::Introduction {
                                invitation,
                                since: 0,
                                discovery: crosspond::Discovery::Offered,
                            });
                        }
                        other => panic!("unexpected crosspond vote {other:?}"),
                    },
                    _ => {
                        let halo::Op::PlaceOn { program, .. } = decoded(&op) else {
                            panic!("the vote carries another op than PlaceOn");
                        };
                        chain.placed.push(program);
                    }
                }
                abi::encode(&valset::Voted::Enacted)
            }
            model::PROGRAM => {
                match decoded::<model::Op>(op) {
                    model::Op::AddMany { node, accounts } => {
                        assert_eq!(node, HALO);
                        let mut results = Vec::new();
                        for login in accounts {
                            assert!(login.allow_failure);
                            if login.sealed.is_empty() {
                                results.push(model::Registration::Rejected("missing seal".into()));
                                continue;
                            }
                            if chain.logins.contains(&login.name) {
                                results.push(model::Registration::Kept);
                                continue;
                            }
                            if login.base == "api.anthropic.com" {
                                chain
                                    .account
                                    .get_or_insert(model::Availability::Waiting { after: 2 });
                            }
                            chain.logins.push(login.name);
                            results.push(model::Registration::Added);
                        }
                        return abi::encode(&results);
                    }
                    model::Op::Add { node, sealed, .. } => {
                        assert_eq!(node, HALO);
                        assert!(!sealed.is_empty());
                        chain.account = Some(model::Availability::Waiting { after: 2 });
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
                if let halo::Op::Attach { attached, .. } = decoded(op) {
                    chain.attached = attached;
                }
                Vec::new()
            }
            harness::PROGRAM => match decoded::<harness::Op>(op) {
                harness::Op::Retry { .. } => {
                    assert_eq!(chain.welcome, welcome::Welcome::Failed);
                    chain.welcome = welcome::Welcome::Asking;
                    Vec::new()
                }
                _ => abi::encode(&2u64),
            },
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
                _ => Vec::new(),
            },
            "ducktape-industries/conversations" => {
                chain.welcome.notified(op);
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
            other => panic!("the procedure waits on {other}'s writes"),
        }
        after + 1
    }
}

impl Port for Fake {
    fn call(&self, request: Request) -> impl Future<Output = Answer> {
        let answer = match request {
            Request::Ask(_) => panic!("no question after Begin"),
            Request::FounderKey { network } => {
                assert_eq!(network, "pond");
                Answer::Keyed(Key {
                    founded: 7,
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
            Request::Query { program, query } => Answer::Queried(Ok(self.query(&program, &query))),
            Request::Send { program, op } => Answer::Sent(Outcome::Applied {
                output: self.send(&program, &op),
            }),
            Request::Written { program, after } => Answer::Written(self.written(&program, after)),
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
        *self.shown.borrow_mut() = steps;
    }
}

fn run(fake: &Fake, start: Build) -> Result<(), String> {
    futures::executor::block_on(super::founding(fake, start)).map_err(|stop| match stop {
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

#[test]
fn a_new_network_is_named_founded_and_set_up_with_each_op_its_program_reads() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    let shown = fake.shown.borrow();
    let stages: Vec<_> = shown.iter().map(|step| step.title.as_str()).collect();
    assert_eq!(stages, ["The network", "Your team", "First message"]);
    assert!(shown.iter().all(|step| step.progress == Progress::Done));
    assert!(shown.iter().all(|step| !step.about.is_empty()));
    let parts =
        |step: &Step| -> Vec<String> { step.parts.iter().map(|part| part.title.clone()).collect() };
    assert_eq!(parts(&shown[0])[0], "Creating the network");
    assert!(parts(&shown[1]).contains(&"Setting up prompts and tools".to_owned()));
    let writing = format!("chief is writing in #{}", super::team::room());
    assert_eq!(parts(&shown[2]), [writing]);
    let mut every_part = shown.iter().flat_map(|step| &step.parts);
    assert!(every_part.all(|part| part.progress == Progress::Done));
    assert_eq!(
        ops(&fake, model::PROGRAM),
        [
            "ducktape-industries/model AddMany",
            "ducktape-industries/model AskUsage"
        ]
    );
    let creation = fake.found.borrow();
    let found = creation.as_ref().unwrap();
    let identity = decoded::<identity::Genesis>(&found.params[0].1);
    let identity::Founding::Named { founder, name } = identity.founder else {
        panic!("the founding names its founder as asked");
    };
    assert_eq!((founder.key, name.as_str()), (FOUNDER.to_vec(), "Ada"));
    let sent = fake.sent.borrow().clone();
    let first = ["identity CreateAgent", "identity AddKey"];
    assert_eq!(&sent[..2], first);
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
    {
        let chain = fake.chain.borrow();
        assert!(chain.placed.contains(&egress_contract::PROGRAM.to_owned()));
        assert_eq!(chain.catalog.as_ref().unwrap().nodes, [HALO.to_vec()]);
        let endpoint = chain.endpoint.as_ref().unwrap();
        assert_eq!(
            endpoint.base.as_deref(),
            Some(egress_contract::CATALOG_BASE)
        );
        assert_eq!(endpoint.needs, [halo::Capability::Submit]);
        assert_eq!(endpoint.code, CODE);
    }
    let own = crosspond::Relay {
        key: HALO.to_vec(),
        at: String::new(),
    };
    assert_eq!(fake.chain.borrow().halos, [own]);
    let chain = fake.chain.borrow();
    let intro = chain.introduction.as_ref().unwrap();
    assert_eq!(intro.discovery, crosspond::Discovery::Offered);
    assert_eq!(intro.invitation.signer, FOUNDER_ACCOUNT);
    let chief = chain
        .agents
        .iter()
        .find(|(name, ..)| name == "chief")
        .unwrap();
    assert_eq!(intro.invitation.asker, chief.1);
    assert_eq!(
        Some((intro.invitation.network, intro.invitation.origin.as_str())),
        super::pack::INTRODUCTION
    );
    drop(chain);
    assert!(fake.chain.borrow().attached);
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
        "ducktape-industries/apps",
    ] {
        assert!(founded.contains(&id), "a new network founds {id}");
    }
}

fn new() -> Build {
    Build {
        details: Details {
            level: LEVEL,
            network: "pond".into(),
            name: "Ada".into(),
            model: "claude-4.5".into(),
            others: Vec::new(),
            account: ModelAccount {
                provider: "anthropic".into(),
                name: "main".into(),
                base: "api.anthropic.com".into(),
                kind: "grant".into(),
                sealed: vec![4],
            },
        },
        created: None,
    }
}

fn resume(action: Action) -> Build {
    let mut build = new();
    build.created = Some(Box::new(Created {
        key: Key {
            founder: FOUNDER.to_vec(),
            founded: 7,
        },
        genesis: Genesis {
            node: NODE.to_vec(),
            halo: HALO.to_vec(),
            read: Vec::new(),
        },
        action,
    }));
    build
}

#[test]
fn a_mismatched_bundle_stops_before_the_first_request() {
    let fake = Fake::default();
    let mut build = new();
    build.details.level -= 1;
    let stopped = futures::executor::block_on(super::founding(&fake, build));
    assert!(matches!(stopped, Err(super::Stop::Failed(why)) if why.contains("Update")));
    assert!(fake.found.borrow().is_none());
    assert!(fake.sent.borrow().is_empty());
    assert!(fake.shown.borrow().is_empty());
}

#[test]
fn a_model_account_its_node_fails_ends_the_founding_with_the_node_reason() {
    let fake = Fake {
        fails: Some("the provider refused the key"),
        ..Fake::default()
    };
    let failed = run(&fake, new()).unwrap_err();
    assert!(failed.contains("the provider refused the key"), "{failed}");
    let listed = format!("{} ListModels", harness::PROGRAM);
    assert!(!ops(&fake, harness::PROGRAM).contains(&listed));
}

#[test]
fn a_full_pool_stops_before_the_team_and_reports_the_reset() {
    let fake = Fake {
        full: Some(60_000),
        ..Fake::default()
    };
    let stopped = futures::executor::block_on(super::founding(&fake, new()));
    let Err(super::Stop::Recover(failed)) = stopped else {
        panic!("expected model recovery")
    };
    assert!(failed.contains("1970-01-01 00:01:00 UTC"), "{failed}");
    assert_eq!(fake.shown.borrow()[1].progress, Progress::Failed);
    let failed_part = fake.shown.borrow()[1]
        .parts
        .last()
        .map(|part| part.progress);
    assert_eq!(failed_part, Some(Progress::Failed));
    assert!(ops(&fake, "ducktape-industries/conversations").is_empty());
    assert_eq!(
        ops(&fake, model::PROGRAM),
        [
            "ducktape-industries/model AddMany",
            "ducktape-industries/model AskUsage"
        ]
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
    assert!(chain.catalog.is_none());
}

#[test]
fn a_restarted_founding_reads_what_was_done_and_does_it_no_more() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    fake.sent.borrow_mut().clear();
    run(&fake, resume(Action::Continue)).unwrap();
    assert!(ops(&fake, egress_contract::PROGRAM).is_empty());
    for done in [
        "identity CreateAgent",
        "identity AddKey",
        "valset Vote",
        "ducktape-industries/model Add",
    ] {
        assert!(
            !fake.sent.borrow().iter().any(|sent| sent == done),
            "{done} again"
        );
    }
}

#[test]
fn an_explicit_replacement_can_open_the_pool_without_creating_a_second_network() {
    let mut fake = Fake {
        full: Some(60_000),
        ..Fake::default()
    };
    run(&fake, new()).unwrap_err();
    fake.full = None;
    fake.sent.borrow_mut().clear();
    let mut other = new().details.account;
    other.name = "second".into();
    run(&fake, resume(Action::AddModel(other))).unwrap();
    assert_eq!(
        ops(&fake, model::PROGRAM),
        [
            "ducktape-industries/model Add",
            "ducktape-industries/model AskUsage"
        ]
    );
    assert_eq!(fake.chain.borrow().welcome, welcome::Welcome::Posted);
}

#[test]
fn retry_reads_usage_again_without_reinstalling_the_original_login() {
    let mut fake = Fake {
        full: Some(60_000),
        ..Fake::default()
    };
    run(&fake, new()).unwrap_err();
    fake.full = None;
    fake.sent.borrow_mut().clear();
    run(&fake, resume(Action::Continue)).unwrap_err();
    assert_eq!(
        ops(&fake, model::PROGRAM),
        ["ducktape-industries/model AddMany"]
    );
    fake.sent.borrow_mut().clear();
    run(&fake, resume(Action::Retry)).unwrap();
    assert_eq!(
        ops(&fake, model::PROGRAM),
        ["ducktape-industries/model AskUsage"]
    );
    assert_eq!(fake.chain.borrow().welcome, welcome::Welcome::Posted);
}

#[test]
fn retry_does_not_overwrite_a_failed_replacement_with_the_first_secret() {
    let fake = Fake {
        fails: Some("login failed"),
        ..Fake::default()
    };
    run(&fake, new()).unwrap_err();
    let mut other = new().details.account;
    other.sealed = vec![5];
    run(&fake, resume(Action::AddModel(other))).unwrap_err();
    fake.sent.borrow_mut().clear();
    assert!(
        run(&fake, resume(Action::Retry))
            .unwrap_err()
            .contains("login failed")
    );
    assert!(ops(&fake, model::PROGRAM).is_empty());
}

#[test]
fn a_partial_batch_keeps_the_selection_first_and_reports_the_missing_login() {
    let fake = Fake::default();
    let mut build = new();
    let mut bad = build.details.account.clone();
    bad.name = "bad".into();
    bad.sealed.clear();
    let mut other = build.details.account.clone();
    other.name = "also".into();
    other.provider = "openai".into();
    other.base = "https://api.openai.com".into();
    build.details.others = vec![bad, other];
    let mut restart = resume(Action::Continue);
    restart.details = build.details.clone();
    run(&fake, build).unwrap();
    assert_eq!(
        ops(&fake, model::PROGRAM),
        [
            "ducktape-industries/model AddMany",
            "ducktape-industries/model AskUsage"
        ]
    );
    assert_eq!(fake.chain.borrow().logins, ["main", "also"]);
    assert_eq!(fake.chain.borrow().welcome, welcome::Welcome::Posted);
    fake.sent.borrow_mut().clear();
    run(&fake, restart).unwrap();
    assert_eq!(
        ops(&fake, model::PROGRAM),
        ["ducktape-industries/model AddMany"]
    );
    assert_eq!(fake.chain.borrow().logins, ["main", "also"]);
    assert_eq!(
        fake.shown.borrow()[0].caption,
        "Not registered: anthropic bad: missing seal"
    );
}

#[test]
fn another_login_can_answer_for_a_rejected_selection_but_another_provider_cannot() {
    for base in ["api.anthropic.com", "https://api.openai.com"] {
        let fake = Fake::default();
        let mut build = new();
        let mut next = build.details.account.clone();
        next.name = "backup".into();
        next.base = base.into();
        let same_provider = base == build.details.account.base;
        if !same_provider {
            next.provider = "openai".into();
        }
        build.details.account.sealed.clear();
        build.details.others.push(next);
        let result = futures::executor::block_on(super::founding(&fake, build));
        assert_eq!(fake.chain.borrow().logins, ["backup"]);
        assert!(
            fake.shown.borrow()[0]
                .caption
                .contains("main: missing seal")
        );
        if same_provider {
            assert!(result.is_ok());
        } else {
            assert!(
                matches!(result, Err(super::Stop::Recover(why)) if why.contains("No anthropic"))
            );
        }
    }
}

#[test]
fn the_founders_rooms_reach_tech_and_chief_hears_only_what_is_said_to_it() {
    let members: Vec<super::team::Member> = super::team::names()
        .into_iter()
        .zip(20..)
        .map(|(name, account)| super::team::Member {
            name: name.to_owned(),
            account,
            manager: FOUNDER_ACCOUNT,
        })
        .collect();
    let model = super::models::Selected {
        provider: "anthropic",
        id: "claude-sonnet-5-5",
    };
    let at = super::team::Where {
        network: "mynet",
        node: &HALO,
        read: &[],
    };
    let files = super::team::files(&members, &model, &at);
    let listens = |name: &str| {
        let path = format!("/shared/agents/{name}/agent.md");
        let (_, bytes) = files.iter().find(|(written, _)| *written == path).unwrap();
        let Ok(config) = harness::config::Config::parse(bytes) else {
            panic!("{path} reads as an agent's configuration");
        };
        config.listen
    };
    let rooms: Vec<String> = std::iter::once(super::team::room())
        .chain(super::pack::ONBOARDING.rooms.iter().copied())
        .map(str::to_owned)
        .collect();
    assert_eq!(listens("tech"), rooms);
    assert!(listens("chief").is_empty());
    assert!(listens("reviewer").is_empty());
}
