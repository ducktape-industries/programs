//! The founding against a fake node that reads each query and op by the target's published schema
//! (crates/sdk/founding/interfaces) and answers from a small chain of its own.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;

use abi::founding::{
    Answer, Consent, Found, Founded, Genesis, Key, ModelAccount, Reply, Request, Start, Step,
};
use abi::{BlobId, Outcome};
use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
use borsh_json::Interface;
use halo_contract as halo;
use identity_contract as identity;
use ownership_contract as ownership;
use valset_contract as valset;

use crate::port::Port;

const FOUNDER: [u8; 32] = [1; 32];
const NODE: [u8; 32] = [2; 32];
const HALO: [u8; 32] = [3; 32];
const FOUNDER_ACCOUNT: u64 = 10;
const SEEDED: &str = "6f94de771291697654b2e7b1f7b54a4aed6c65e6";
const SEED: &str = "[[seed]]\nrepo = \"programs\"\ncommit = \"6f94de771291697654b2e7b1f7b54a4aed6c65e6\"\nref = \"refs/heads/main\"\npack = \"programs.pack\"\n";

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
    attached: bool,
    accounts: Vec<model::State>,
    tickets: Vec<awaits_contract::TicketRow>,
    listing: Vec<String>,
    listed: Vec<String>,
    policies: Vec<ownership::Policy>,
    refs: Vec<(String, String)>,
}

#[derive(Default)]
struct Fake {
    interfaces: RefCell<BTreeMap<String, Interface>>,
    chain: RefCell<Chain>,
    sent: RefCell<Vec<String>>,
    asked: RefCell<Vec<String>>,
    found: RefCell<Option<Found>>,
    seed: Option<&'static str>,
    fails: Option<&'static str>,
    untick: Vec<&'static str>,
    running: Option<Vec<&'static str>>,
    unlisted: bool,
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

fn code() -> halo::Code {
    halo::Code {
        code: BlobId::Sha256([5; 32]),
        len: 9,
        grants: Vec::new(),
    }
}

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> T {
    abi::decode(bytes).expect("the procedure's bytes read as their contract type")
}

impl Fake {
    fn read(&self, program: &str, f: impl FnOnce(&Interface) -> String) -> String {
        let mut interfaces = self.interfaces.borrow_mut();
        let read = (interfaces.entry(program.to_owned())).or_insert_with(|| interface(program));
        f(read)
    }

    fn ask(&self, input: abi::founding::Input) -> Reply {
        self.asked.borrow_mut().push(input.title.clone());
        let chosen = |many: bool| match &input.kind {
            abi::founding::InputKind::Choose { choices, .. } => {
                let picked = choices.iter().filter(|choice| choice.chosen);
                let ids: Vec<String> = picked.map(|choice| choice.id.clone()).collect();
                assert!(many | (ids.len() == 1), "{} offers one choice", input.title);
                Reply::Chosen(ids)
            }
            other => panic!("{} asks {other:?}", input.title),
        };
        match input.title.as_str() {
            "Name your network" => Reply::Text("pond".into()),
            "Where members reach this node" => chosen(false),
            "Programs" => match chosen(true) {
                Reply::Chosen(ids) => {
                    let kept = ids
                        .into_iter()
                        .filter(|id| !self.untick.contains(&id.as_str()));
                    Reply::Chosen(kept.collect())
                }
                other => other,
            },
            "Your name" => Reply::Text("Ada".into()),
            "Model account" => Reply::ModelAccount(ModelAccount {
                provider: "anthropic".into(),
                name: "main".into(),
                base: "api.anthropic.com".into(),
                kind: "key".into(),
                sealed: vec![4],
            }),
            "Your team's model" => chosen(false),
            other => panic!("the procedure asks {other}"),
        }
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
                halo::Query::Codes { .. } => halo::Reply::Codes {
                    height: 0,
                    codes: vec![halo::Approved {
                        program: "model".into(),
                        code: code(),
                    }],
                    next: None,
                },
                halo::Query::Code { .. } => halo::Reply::Code(Some(code())),
                halo::Query::Grants { .. } => halo::Reply::Grants(Some(halo::Grants {
                    grants: code().grants,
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
                        code: code().code,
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
            "model" => {
                let held = chain.accounts.iter().map(|state| model::Held {
                    account: model::Account {
                        provider: "anthropic".into(),
                        name: "main".into(),
                        node: HALO.to_vec(),
                        base: "api.anthropic.com".into(),
                        kind: model::Kind::Key,
                        owner: FOUNDER_ACCOUNT,
                        state: state.clone(),
                    },
                    limited: None,
                });
                abi::encode(&model::Reply::Accounts(page(held.collect())))
            }
            "harness" => {
                let harness::Query::ProviderModels { provider, .. } = decoded(query) else {
                    panic!("harness is asked another query than ProviderModels");
                };
                let names = match chain.listed.contains(&provider) {
                    true => vec!["Claude 4.1", "Claude 4.5"],
                    false => Vec::new(),
                };
                let listed = names.into_iter().map(|name| harness::ProviderModel {
                    provider: provider.clone(),
                    id: name.to_lowercase().replace(' ', "-"),
                    name: name.into(),
                });
                abi::encode(&harness::Reply::ProviderModels(page(listed.collect())))
            }
            "awaits" => abi::encode(&awaits_contract::Reply::Tickets(chain.tickets.clone())),
            "ownership" => abi::encode(&ownership::Reply::Policies(page(chain.policies.clone()))),
            "programs" => {
                let programs_contract::Query::Program(id) = decoded(query) else {
                    panic!("programs is asked another query than Program");
                };
                let found = self.found.borrow();
                let runs = match &self.running {
                    Some(running) => running.contains(&id.as_str()),
                    None => {
                        let fixed = super::setup::fixed().contains(&id.as_str());
                        let mut picked = found.iter().flat_map(|found| found.picked.iter());
                        fixed | picked.any(|picked| *picked == id)
                    }
                };
                let entry = runs.then(|| programs_contract::Entry {
                    program: id,
                    code: BlobId::Sha256([5; 32]),
                    params: Vec::new(),
                });
                abi::encode(&programs_contract::Reply::Program { height: 0, entry })
            }
            "forge" => {
                let forge::Query::Refs { repo, .. } = decoded(query) else {
                    panic!("forge is asked another query than Refs");
                };
                let held = chain.refs.iter().filter(|(of, _)| *of == repo);
                let refs = held.map(|(_, target)| forge::RefInfo {
                    name: b"refs/heads/main".to_vec(),
                    target: target.clone(),
                });
                abi::encode(&forge::Reply::Refs {
                    height: 0,
                    page: page(refs.collect()),
                })
            }
            "files" => abi::encode(&match decoded::<files::Query>(query) {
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
            "identity" => match decoded::<identity::Op>(op) {
                identity::Op::Create { .. } => {
                    chain.founder = Some(FOUNDER_ACCOUNT);
                    abi::encode(&FOUNDER_ACCOUNT)
                }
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
                let valset::Op::Vote(valset::Motion::Role { op, .. }) = decoded(op) else {
                    panic!("valset is sent another op than a role vote");
                };
                let halo::Op::PlaceOn { program, .. } = decoded(&op) else {
                    panic!("the vote carries another op than PlaceOn");
                };
                chain.placed.push(program);
                abi::encode(&valset::Voted::Enacted)
            }
            "model" => {
                chain.accounts.push(model::State::Waiting);
                Vec::new()
            }
            "halo" => {
                if let halo::Op::Attach { attached, .. } = decoded(op) {
                    chain.attached = attached;
                }
                Vec::new()
            }
            "harness" => match decoded::<harness::Op>(op) {
                harness::Op::ListModels { provider } => {
                    let ticket = chain.tickets.len() as u64 + 1;
                    chain.tickets.push(awaits_contract::TicketRow {
                        caller: "harness".into(),
                        frame: ticket,
                        opened: 0,
                        target: "model".into(),
                        ticket,
                    });
                    chain.listing.push(provider);
                    Vec::new()
                }
                _ => abi::encode(&2u64),
            },
            "forge" => {
                if let forge::Op::Push { repo, .. } = decoded(op) {
                    chain.refs.push((repo, SEEDED.to_owned()));
                }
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
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }
}

impl Fake {
    fn refused(&self, program: &str, op: &[u8]) -> Option<abi::Refusal> {
        if program != "harness" {
            return None;
        }
        let harness::Op::ListModels { provider } = decoded(op) else {
            return None;
        };
        let chain = self.chain.borrow();
        let ready = chain
            .accounts
            .iter()
            .any(|state| matches!(state, model::State::Ready));
        let refusal = || abi::Refusal::new("wrong_state", format!("no ready {provider} account"));
        (!ready).then(refusal)
    }

    fn written(&self, program: &str, after: u64) -> u64 {
        let mut chain = self.chain.borrow_mut();
        match program {
            "model" => {
                let said = match self.fails {
                    Some(why) => model::State::Failed(why.into()),
                    None => model::State::Ready,
                };
                let waiting = chain.accounts.iter_mut();
                for state in waiting.filter(|state| matches!(state, model::State::Waiting)) {
                    *state = said.clone();
                }
            }
            "awaits" => {
                chain.tickets.clear();
                let listing = std::mem::take(&mut chain.listing);
                if !self.unlisted {
                    chain.listed.extend(listing);
                }
            }
            other => panic!("the procedure waits on {other}'s writes"),
        }
        after + 1
    }
}

impl Port for Fake {
    fn call(&self, request: Request) -> impl Future<Output = Answer> {
        let answer = match request {
            Request::Ask(input) => Answer::Answered(self.ask(input)),
            Request::FounderKey { network } => {
                assert_eq!(network, "pond");
                Answer::Keyed(Key {
                    founded: 7,
                    founder: FOUNDER.to_vec(),
                })
            }
            Request::Found(found) => {
                *self.found.borrow_mut() = Some(found);
                Answer::Genesis(Ok(Genesis {
                    node: NODE.to_vec(),
                    halo: HALO.to_vec(),
                    read: Vec::new(),
                }))
            }
            Request::Query { program, query } => Answer::Queried(Ok(self.query(&program, &query))),
            Request::Send { program, op } => match self.refused(&program, &op) {
                Some(refusal) => Answer::Sent(Outcome::Rejected(refusal)),
                None => Answer::Sent(Outcome::Applied {
                    output: self.send(&program, &op),
                }),
            },
            Request::Written { program, after } => Answer::Written(self.written(&program, after)),
            Request::Put { blobs, .. } => {
                let ids = (0..blobs.len()).map(|nth| BlobId::Sha256([nth as u8; 32]));
                Answer::Put(Ok(ids.collect()))
            }
            Request::NodeConsent { .. } => Answer::Consented(Ok(Consent {
                key: NODE.to_vec(),
                proof: vec![9],
            })),
            Request::Read { path, offset, len } => {
                assert_eq!(path, "seed/seed.toml");
                let read = self.seed.map(|seed| {
                    let rest = seed.as_bytes().iter().skip(offset as usize);
                    rest.take(len as usize).copied().collect()
                });
                Answer::Read(Ok(read))
            }
            other => panic!("the procedure requests {other:?} of the node"),
        };
        async move { answer }
    }

    fn show(&self, _: Vec<Step>) {}
}

fn run(fake: &Fake, start: Start) -> Result<(), String> {
    futures::executor::block_on(super::founding(fake, start))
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
    let start = Start {
        halo: vec!["203.0.113.7:7000".into()],
        founded: None,
    };
    run(&fake, start).unwrap();
    let asked = fake.asked.borrow().clone();
    let first = [
        "Name your network",
        "Where members reach this node",
        "Programs",
        "Your name",
    ];
    assert_eq!(&asked[..4], first);
    assert_eq!(&asked[4..], ["Model account", "Your team's model"]);
    let found = fake.found.borrow().clone().unwrap();
    assert_eq!(
        (found.network.as_str(), found.halo.as_str()),
        ("pond", "203.0.113.7:7000")
    );
    let identity = decoded::<identity::Genesis>(&found.params[0].1);
    assert_eq!(
        identity.founder.map(|founder| founder.key),
        Some(FOUNDER.to_vec())
    );
    let sent = fake.sent.borrow().clone();
    let first = [
        "identity Create",
        "identity CreateAgent",
        "identity AddKey",
        "blobs Put",
    ];
    assert_eq!(&sent[..4], first);
    assert_eq!(
        sent.last().map(String::as_str),
        Some("ducktape-industries/conversations Notify")
    );
    assert!(fake.chain.borrow().placed.contains(&"model".to_owned()));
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
        ops(&fake, "files").last().map(String::as_str),
        Some("files Guard")
    );
    assert_eq!(ops(&fake, "files")[0], "files Commit");
    assert!(
        found
            .picked
            .contains(&"ducktape-industries/apps".to_owned())
    );
    assert!(!found.picked.contains(&"programs".to_owned()));
}

fn new() -> Start {
    Start {
        halo: vec!["203.0.113.7:7000".into()],
        founded: None,
    }
}

#[test]
fn a_model_account_its_node_fails_ends_the_founding_with_the_node_reason() {
    let fake = Fake {
        fails: Some("the provider refused the key"),
        ..Fake::default()
    };
    let failed = run(&fake, new()).unwrap_err();
    assert!(failed.contains("the provider refused the key"), "{failed}");
    assert!(!ops(&fake, "harness").contains(&"harness ListModels".to_owned()));
}

#[test]
fn a_provider_whose_listing_ends_with_no_models_ends_the_founding() {
    let fake = Fake {
        unlisted: true,
        ..Fake::default()
    };
    let failed = run(&fake, new()).unwrap_err();
    assert!(
        failed.contains("The provider anthropic listed no models."),
        "{failed}"
    );
    assert!(fake.chain.borrow().tickets.is_empty());
}

#[test]
fn leaving_a_program_out_leaves_out_what_needs_it_and_the_chain_decides_what_is_set_up() {
    let fake = Fake {
        untick: vec!["model"],
        running: Some(vec!["model", "harness"]),
        ..Fake::default()
    };
    run(&fake, new()).unwrap();
    let programs = fake
        .asked
        .borrow()
        .iter()
        .filter(|asked| *asked == "Programs")
        .count();
    assert_eq!(programs, 2);
    let found = fake.found.borrow().clone().unwrap();
    assert!(!found.picked.contains(&"harness".to_owned()));
    let chain = fake.chain.borrow();
    assert!(chain.placed.contains(&"model".to_owned()));
    assert!(!chain.placed.contains(&"crosspond".to_owned()));
    assert_eq!(chain.agents.len(), 1 + super::team::names().len());
}

#[test]
fn a_restarted_founding_reads_what_was_done_and_does_it_no_more() {
    let fake = Fake::default();
    let first = Start {
        halo: vec!["203.0.113.7:7000".into()],
        founded: None,
    };
    run(&fake, first).unwrap();
    let found = fake.found.borrow().clone().unwrap();
    fake.sent.borrow_mut().clear();
    fake.asked.borrow_mut().clear();
    let again = Start {
        halo: Vec::new(),
        founded: Some(Founded {
            found,
            genesis: Genesis {
                node: NODE.to_vec(),
                halo: HALO.to_vec(),
                read: Vec::new(),
            },
        }),
    };
    run(&fake, again).unwrap();
    assert_eq!(*fake.asked.borrow(), ["Your team's model"]);
    for done in [
        "identity Create",
        "identity CreateAgent",
        "identity AddKey",
        "valset Vote",
        "model Add",
    ] {
        assert!(
            !fake.sent.borrow().iter().any(|sent| sent == done),
            "{done} again"
        );
    }
}

#[test]
fn the_newest_of_each_family_is_offered_first() {
    let offered = |name: &str| super::models::Offered {
        provider: "anthropic".into(),
        id: name.into(),
        name: name.into(),
    };
    let models = [
        offered("Claude 4.1"),
        offered("Claude 4.5"),
        offered("Haiku 3"),
    ];
    assert_eq!(super::models::newest(&models), [1, 2]);
}

#[test]
fn a_pack_that_carries_seeds_pushes_each_once_as_a_shallow_commit() {
    let fake = Fake {
        seed: Some(SEED),
        ..Fake::default()
    };
    let start = Start {
        halo: vec!["203.0.113.7:7000".into()],
        founded: None,
    };
    run(&fake, start).unwrap();
    let seeding = ["forge Create", "blobs Put", "forge Push", "blobs Taken"];
    let forge = ops(&fake, "forge");
    assert_eq!(forge, ["forge Create", "forge Push"]);
    let sent = fake.sent.borrow().clone();
    let at = sent.iter().position(|sent| sent == "forge Create").unwrap();
    let taken = sent.iter().position(|sent| sent == "blobs Taken").unwrap();
    assert_eq!(taken, at + 2);
    assert!(seeding.iter().all(|op| sent.iter().any(|sent| sent == op)));
    let found = fake.found.borrow().clone().unwrap();
    fake.sent.borrow_mut().clear();
    let again = Start {
        halo: Vec::new(),
        founded: Some(Founded {
            found,
            genesis: Genesis {
                node: NODE.to_vec(),
                halo: HALO.to_vec(),
                read: Vec::new(),
            },
        }),
    };
    run(&fake, again).unwrap();
    assert!(!fake.sent.borrow().iter().any(|sent| sent == "forge Push"));
}

#[test]
fn the_seed_push_names_its_commit_shallow_before_its_ref() {
    use gitcore::wire::pktline::{Pkt, Reader};
    let request = super::seed::request_of(SEEDED, "refs/heads/main");
    let packets: Vec<Pkt> = Reader::new(&request).collect::<Result<_, _>>().unwrap();
    let shallow = format!("shallow {SEEDED}");
    let zero = "0".repeat(40);
    let command = format!("{zero} {SEEDED} refs/heads/main\0report-status");
    let expected = [
        Pkt::Data(shallow.as_bytes()),
        Pkt::Data(command.as_bytes()),
        Pkt::Flush,
    ];
    assert_eq!(packets, expected);
}
