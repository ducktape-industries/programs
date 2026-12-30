//! Adding an app over a fake host: the needs added with it, what it does on a node, who adds it by
//! themselves and what is one vote, and taking it back before it starts.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ::program::requires;
use ::program::schema::{CALLS_SECTION, Calls};
use abi::open::{Later, Open};
use halo::Capability;
use halo_contract::Contract as Halo;
use node_wire::{CatalogPage, Offered, tells};
use programs::{Change, Holder, NOTICE, Needs, Op, Pending, Programs, Step};
use schedule_view::{PAGE, adds as change};
use updating::Update;
use valset::protocol::{Activation, Adoption, Founding, Start, Upgrade};
use valset::{Motion, Valset};
use view::methods::{
    BlobBody, BlobSection, ChainDoor, HaloDoor, HostMethods, HostSession, Hosted, NewBlob,
    NodeStatus, OpBulk, OpPut, PUTS_OFFERED, ProgramDescribe, PutBlobs, Putting, Sectioned,
    Session, Submit, refusal,
};
use view::prelude::Query as Asked;
use view::prelude::*;
use view::testing::TestAppContext;

use super::computers::{self, Computers, READER, RUNNING};
use super::{
    approvals_answers, asked, has_none, is_busy, press, reads, request, says, started, steps,
};
use crate::Software;
use crate::adding::{op, to_add, with_needs};
use crate::pack::{Landing, Pack, Runs};

const KEY: &str = "ab";
const HEIGHT: u64 = 10;
const TEN_BLOCKS_IN_AT_3_40_PM: u64 = 56_400_000;
const HERE: [u8; 32] = [0xa1; 32];
const RANK: &str = "ducktape-industries/rank";
const TOWN: &str = "ducktape-industries/town";
const CODE: [u8; 32] = [7; 32];

fn code() -> String {
    schedule_view::code_id(&abi::BlobId::Sha256(CODE))
}

/// What the code of every app holds: `states`, and that it calls nothing.
fn section(name: &str, states: Option<&requires::Stated>) -> Option<Vec<u8>> {
    match name {
        requires::SECTION => states.map(requires::write),
        CALLS_SECTION => Some(borsh::to_vec(&Calls::default()).unwrap()),
        _ => None,
    }
}

fn offered(id: &str, needs: &[&str], roles: &[&str], view: bool) -> Offered {
    Offered {
        id: id.to_owned(),
        title: id.rsplit('/').next().unwrap_or(id).to_owned(),
        summary: format!("{id} summary"),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        view,
        needs: needs.iter().map(|need| (*need).to_owned()).collect(),
        code: abi::BlobId::Sha256(CODE),
        code_len: 9,
        params: vec![1, 2],
        founded: false,
        required: false,
        needed_by: Vec::new(),
    }
}

fn catalog() -> Vec<Offered> {
    vec![
        offered("chat", &[], &[], false),
        offered("sessions", &[], &["sessions"], false),
        offered(TOWN, &["sessions"], &[], false),
        offered("explorer", &[], &[], true),
        offered(RANK, &[], &[], false),
    ]
}

fn offers(offered: Vec<Offered>, running: &[&str]) -> Pack {
    let runs = running.iter().map(|id| {
        let runs = Runs::default();
        ((*id).to_owned(), runs)
    });
    Pack {
        offered: offered.into_iter().map(Into::into).collect(),
        runs: runs.collect(),
        ..Pack::default()
    }
}

#[test]
fn an_app_is_added_with_the_needs_it_finds_missing_in_catalog_order() {
    let catalog = || {
        vec![
            offered("sessions", &[], &["sessions"], false),
            offered(TOWN, &["sessions"], &[], false),
            offered("letters", &["stamps"], &[], false),
            offered("stamps", &["letters"], &[], false),
        ]
    };
    let ids = |added: Vec<&schedule_view::Offered>| -> Vec<String> {
        added.iter().map(|app| app.id.clone()).collect()
    };
    let mut pack = offers(catalog(), &[]);
    assert_eq!(ids(with_needs(&pack, TOWN)), ["sessions", TOWN]);
    assert_eq!(ids(to_add(&pack, TOWN)), ["sessions", TOWN]);
    let stamps = with_needs(&pack, "stamps");
    assert_eq!(ids(stamps), ["letters", "stamps"]);
    assert!(with_needs(&pack, "board").is_empty());
    pack.landing.push(Landing {
        app: "sessions".into(),
        code: String::new(),
        at: 11,
        by: None,
        after: Vec::new(),
    });
    assert_eq!(ids(with_needs(&pack, TOWN)), ["sessions", TOWN]);
    assert_eq!(ids(to_add(&pack, TOWN)), [TOWN]);
    let pack = offers(catalog(), &["sessions"]);
    assert_eq!(ids(with_needs(&pack, TOWN)), [TOWN]);
    let mut pack = offers(catalog(), &["their/rooms"]);
    pack.roles = vec![("sessions".into(), "their/rooms".into())];
    assert_eq!(ids(with_needs(&pack, TOWN)), [TOWN]);
}

/// What the network holds of the page's presses: changes to come, and votes nobody answered yet.
#[derive(Default)]
struct Chain {
    waiting: Vec<Pending>,
    needs: Vec<Needs>,
    asked: Vec<valset::Asked>,
}

type Held = Rc<RefCell<Chain>>;

impl Chain {
    fn takes(&mut self, sent: Op) {
        match sent {
            Op::ScheduleOverIn { blocks, change, .. } => self.waiting.push(Pending {
                height: HEIGHT + blocks,
                change,
                by: Some(READER),
            }),
            Op::Cancel { height, program } => self.waiting.retain(|pending| {
                (pending.height, pending.change.program()) != (height, program.as_str())
            }),
            other => panic!("unexpected op: {other:?}"),
        }
    }

    fn schedules(&mut self, step: Step) {
        let height = HEIGHT + NOTICE;
        self.needs.push(Needs {
            program: step.change.program().to_owned(),
            height,
            after: step.after,
        });
        self.waiting.push(Pending {
            height,
            change: step.change,
            by: None,
        });
    }
}

struct Network {
    /// Whether the reader acts for a validator.
    votes: bool,
    /// Who holds the namespace of every name that has one.
    namespace: Option<Holder>,
    touch: bool,
    runs: &'static [&'static str],
    waiting: Vec<Pending>,
    hosting: Hosting,
    /// What the code of every app states it needs, where it states anything.
    states: Option<requires::Stated>,
    offers: fn() -> Vec<Offered>,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            votes: false,
            namespace: Some(Holder::Account(READER)),
            touch: false,
            runs: &["chat"],
            waiting: Vec::new(),
            hosting: Hosting::default(),
            states: None,
            offers: catalog,
        }
    }
}

fn one_page<T>(items: Vec<T>) -> programs::PageResponse<T> {
    programs::PageResponse {
        height: HEIGHT,
        items,
        next: None,
    }
}

fn programs_answer(
    cx: &TestAppContext,
    namespace: Option<Holder>,
    running: &'static [&'static str],
    chain: Held,
) {
    cx.host().answers_who_fills();
    let held = chain.clone();
    cx.host().handle::<Asked<Programs>>(move |query| {
        let chain = held.borrow();
        Ok(match query {
            programs::Query::Roster => {
                let runs = running.iter().map(|program| programs::Entry {
                    program: (*program).into(),
                    code: abi::BlobId::Sha256(CODE),
                    params: Vec::new(),
                });
                programs::Reply::Roster {
                    height: HEIGHT,
                    programs: runs.collect(),
                    views: Vec::new(),
                }
            }
            programs::Query::Filled => programs::Reply::Filled(vec![programs::Filled {
                role: "identity".to_owned(),
                program: "identity".to_owned(),
                office: true,
            }]),
            programs::Query::Renames(_) => programs::Reply::Renames(Vec::new()),
            programs::Query::Scheduled { .. } => {
                programs::Reply::Scheduled(one_page(chain.waiting.clone()))
            }
            programs::Query::Needs { .. } => programs::Reply::Needs(one_page(chain.needs.clone())),
            programs::Query::LandAsOne => programs::Reply::LandAsOne(false),
            programs::Query::Unlanded { .. } => programs::Reply::Unlanded(one_page(Vec::new())),
            programs::Query::Before { names } => {
                programs::Reply::Before(names.iter().map(|_| None).collect())
            }
            programs::Query::Owner(name) => programs::Reply::Owner {
                height: HEIGHT,
                holder: (name == "sessions").then_some(Holder::Vote),
            },
            programs::Query::Namespace(_) => programs::Reply::Namespace {
                height: HEIGHT,
                holder: namespace.clone(),
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<Submit<Programs>>(move |sent| {
        chain.borrow_mut().takes(sent);
        Ok(view::testing::applied(Vec::new()))
    });
}

fn its_rules_began_just_now() -> Adoption {
    let begins = |version, from| Activation { version, from };
    Adoption {
        at: 1,
        upgrade: Upgrade {
            previous: begins(abi::began::FIRST, 0),
            next: begins(RUNNING, HEIGHT),
        },
    }
}

fn valset_answers(cx: &TestAppContext, votes: bool, chain: Held) {
    let held = chain.clone();
    approvals_answers(cx, move || held.borrow().asked.clone());
    let held = chain.clone();
    cx.host().handle::<Asked<Valset>>(move |query| {
        if let valset::Query::Voices { .. } = query {
            let voices = votes.then(|| computers::node_key(0));
            return Ok(valset::Reply::Voices(voices.into_iter().collect()));
        }
        if let Some(reply) = Computers::default().answers(&query) {
            return Ok(reply);
        }
        Ok(match query {
            valset::Query::Decision { .. } => valset::Reply::Decision(Some(valset::Decision {
                height: 1,
                outcome: valset::Outcome::Applied,
            })),
            valset::Query::Waiting { .. } => valset::Reply::Waiting {
                needed: 1,
                page: one_page(Vec::new()),
            },
            valset::Query::Asked { .. } => {
                let asked = held.borrow().asked.iter().map(Open::of).collect();
                valset::Reply::Asked(one_page(asked))
            }
            valset::Query::AllPassed { .. } => valset::Reply::AllPassed(one_page(Vec::new())),
            valset::Query::Web => valset::Reply::Web(None),
            valset::Query::ProtocolStart => {
                valset::Reply::ProtocolStart(Some(Start::Created(Founding {
                    genesis: [0; 32],
                    epoch_length: 64,
                    version: abi::began::FIRST,
                })))
            }
            valset::Query::Upgrades { .. } => {
                let adoption = its_rules_began_just_now();
                valset::Reply::Upgrades(programs::PageResponse {
                    height: adoption.at,
                    ..one_page(vec![adoption])
                })
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<Submit<Valset>>(move |sent| {
        if let valset::Op::Ask { motion, note } = sent {
            let asked = request(&motion, note, vec![READER]);
            chain.borrow_mut().asked.push(asked);
        }
        Ok(view::testing::applied(Vec::new()))
    });
}

fn catalog_answers(cx: &TestAppContext, offers: fn() -> Vec<Offered>) {
    cx.host().handle::<Tells<tells::Catalog>>(move |ask| {
        let all = offers();
        let is_last = |app: &Offered| Some(&app.id) == ask.after.as_ref();
        let from = all.iter().position(is_last).map_or(0, |at| at + 1);
        let end = (from + 2).min(all.len());
        Ok(CatalogPage {
            offered: all[from..end].to_vec(),
            next: (end < all.len()).then(|| all[end - 1].id.clone()),
        })
    });
    cx.host()
        .refuse::<Tells<tells::Pack>>(refusal::UNKNOWN_REQUEST, "no such method");
    cx.host()
        .ends::<OpPut>(|put| Ok(Putting::Held(vec![CODE; put.blobs.len()])));
}

fn passed_vote() -> Located {
    let receipt = Receipt {
        program: valset::PROGRAM.into(),
        outcome: Outcome::Applied {
            output: abi::encode(&valset::Voted::Enacted),
        },
        events: vec![],
        nested: vec![],
    };
    Located {
        tx: Tx {
            target: valset::PROGRAM.into(),
            receipt: Some(receipt),
            ..Tx::default()
        },
        ..Located::default()
    }
}

fn on_chain(network: Network) -> (TestAppContext, Held) {
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let chain = Rc::new(RefCell::new(Chain {
        waiting: network.waiting,
        ..Chain::default()
    }));
    catalog_answers(&cx, network.offers);
    computers::identity_answers(&cx, None);
    computers::offers(&cx, &Computers::default());
    programs_answer(&cx, network.namespace, network.runs, chain.clone());
    valset_answers(&cx, network.votes, chain.clone());
    hosting(&cx, network.hosting);
    let states = network.states;
    cx.host().handle::<BlobSection>(move |asked| {
        let section = section(&asked.name, states.as_ref());
        Ok(Some(Sectioned { section }))
    });
    cx.host().handle::<ChainDoor>(|_| {
        Ok(Some(HaloDoor {
            address: Some("http://127.0.0.1:8844".into()),
            halo: Some(HERE.to_vec()),
            ends_with_app: Some(false),
        }))
    });
    let status = NodeStatus {
        height: HEIGHT,
        block_time_ms: 1000,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, TEN_BLOCKS_IN_AT_3_40_PM);
    cx.host()
        .handle::<Submit<Halo>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().handle::<ChainTx>(|_| Ok(Some(passed_vote())));
    cx.open::<Software>();
    session.send(seated(Some(READER)));
    cx.simulate_touch(network.touch);
    cx.run_until_parked();
    (cx, chain)
}

fn opened(network: Network) -> TestAppContext {
    on_chain(network).0
}

/// Enough validators approve everything they were asked for.
fn agreed(cx: &mut TestAppContext, chain: &Held) {
    let mut held = chain.borrow_mut();
    for asked in std::mem::take(&mut held.asked) {
        for step in steps(&asked.motion.read().unwrap()) {
            held.schedules(step);
        }
    }
    drop(held);
    cx.host().landed();
    cx.run_until_parked();
}

#[derive(Clone, Default)]
struct Hosting {
    chat: Option<Vec<Capability>>,
    rank: Option<Vec<Capability>>,
    works_without: Vec<Capability>,
    works_for_owners: bool,
    takes: Vec<Capability>,
    /// What the computer itself does not accept.
    barred: Vec<Capability>,
    /// What the node's owner has not let the app do.
    unsaid: Vec<Capability>,
    told: Vec<(Capability, String)>,
    chain_places: bool,
    slot: Option<Vec<u64>>,
    more_nodes: u8,
    halo_reads_no_change: bool,
}

fn beyond(without: &[Capability]) -> Vec<Capability> {
    let every = [CALLS_OUT, [Capability::Shell, Capability::Screen]].concat();
    let left = every.into_iter().filter(|grant| !without.contains(grant));
    left.collect()
}

fn hosting(cx: &TestAppContext, hosting: Hosting) {
    let node = halo::Node {
        key: HERE.to_vec(),
        owner: Some(21),
        asks: None,
        since: 1,
    };
    let slot = halo::Placement {
        id: 4,
        node: HERE.to_vec(),
        program: "chat".into(),
        code: abi::BlobId::Sha256([1; 32]),
        grants: Vec::new(),
        folder: None,
        by: 21,
        since: 2,
    };
    let row = move |program: &str| {
        let grants = match program {
            "chat" => hosting.chat.clone()?,
            RANK => hosting.rank.clone()?,
            _ => return None,
        };
        Some(halo::Grants {
            grants,
            targets: vec!["blobs".into()],
        })
    };
    let on_a_slot = hosting.slot.is_some();
    let reads_changes = !hosting.halo_reads_no_change;
    cx.host().handle::<ProgramDescribe>(move |(program, op)| {
        assert_eq!(program, halo::PROGRAM);
        let op: halo::Op = abi::decode(&op).unwrap();
        Ok(reads_changes.then(|| halo::describe(&op)))
    });
    let slots = move |program: &str| {
        let placed = on_a_slot && program == "chat";
        placed.then(|| slot.clone())
    };
    cx.host().handle::<Asked<halo::Contract>>(move |query| {
        use halo::{Query, Reply};
        Ok(match query {
            Query::Running { .. } => Computers::default().their_halos(),
            Query::Grants { program } => Reply::Grants(row(&program)),
            Query::Optional { .. } => Reply::Optional(hosting.works_without.clone()),
            Query::ForOwners { .. } => Reply::ForOwners(hosting.works_for_owners.then_some(false)),
            Query::GrantsOf { .. } => Reply::GrantsOf {
                height: 10,
                grants: (row("chat").into_iter())
                    .map(|grants| halo::ProgramGrants {
                        program: "chat".into(),
                        grants,
                    })
                    .collect(),
                next: None,
            },
            Query::SlotsOf { program, .. } => Reply::SlotsOf {
                height: 10,
                placements: slots(&program).into_iter().collect(),
                next: None,
            },
            Query::SlotOf { program, .. } => Reply::SlotOf(slots(&program)),
            Query::NodesOf { owner, .. } => Reply::Nodes {
                height: 10,
                nodes: (0..=hosting.more_nodes)
                    .filter(|_| owner == 21)
                    .map(|at| halo::Node {
                        key: vec![HERE[0] + at; 32],
                        ..node.clone()
                    })
                    .collect(),
                next: None,
            },
            Query::Hosting { .. } => Reply::Hosting(Some(halo::Hosting {
                node: node.clone(),
                chain_places: hosting.chain_places,
                allowed: hosting.takes.clone(),
                takes: hosting.takes.clone(),
            })),
            Query::Machine { .. } => Reply::Machine(Some(beyond(&hosting.barred))),
            Query::May { .. } if hosting.halo_reads_no_change => {
                let why = "halo: Query did not decode";
                return Err(Error::new(abi::reason::INVALID_INPUT, why));
            }
            Query::May { .. } => Reply::May {
                height: 10,
                programs: vec![halo::ProgramMay {
                    program: "chat".into(),
                    may: beyond(&hosting.unsaid),
                }],
                next: None,
            },
            Query::Lacks { .. } => Reply::Lacks(hosting.told.clone()),
            Query::Does { .. } => {
                let stands = halo::Stands {
                    id: 4,
                    callers: hosting.slot.clone(),
                    for_its_owner: false,
                    unrunnable: None,
                };
                let does = halo::Does {
                    program: "chat".into(),
                    for_owners: false,
                    stands: Some(stands),
                    lacks: Vec::new(),
                    kept_back: Vec::new(),
                    asks: Later(Vec::new()),
                    may: Later(Vec::new()),
                };
                Reply::Does {
                    height: 10,
                    programs: vec![abi::open::Open::of(&does)],
                    next: None,
                }
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn chat_on_a_node(votes: bool, hosting: Hosting, touch: bool) -> TestAppContext {
    let mut cx = opened(Network {
        votes,
        touch,
        hosting,
        ..Network::default()
    });
    press(&mut cx, "app-chat");
    cx
}

fn press_id() -> String {
    format!("on-node-{}", abi::hex(&HERE))
}

const CALLS_OUT: [Capability; 2] = [Capability::Http, Capability::Submit];

#[test]
fn an_app_on_no_node_says_what_it_asks_there_and_its_reader_runs_it_on_theirs() {
    for touch in [false, true] {
        let on = Hosting {
            chat: Some(CALLS_OUT.to_vec()),
            takes: CALLS_OUT.to_vec(),
            ..Hosting::default()
        };
        let mut cx = chat_on_a_node(false, on, touch);
        for line in [
            "Needs a node",
            "On a node",
            "Call out to the web",
            "Write to the network, signed as that node",
            &format!("{} · this app's node", design::fingerprint(&HERE)),
            "Run it on your node",
        ] {
            assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
        }
        let named = cx.interactivity(&press_id()).aria.label.clone();
        let letters = design::spelled(&design::fingerprint(&HERE));
        let spoken = format!("Run it on your node: {letters} · this app's node");
        assert_eq!(named.as_deref(), Some(spoken.as_str()));
        cx.simulate_focus(&press_id());
        cx.simulate_click(&press_id());
        cx.run_until_parked();
        let place = halo::Op::PlaceOn {
            node: HERE.to_vec(),
            program: "chat".into(),
            folder: None,
        };
        assert_eq!(cx.host().requests::<Submit<Halo>>(), vec![place]);
        assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    }
}

#[test]
fn an_app_that_works_for_a_computers_owner_answers_all_their_agents_from_the_press_that_runs_it() {
    let on = Hosting {
        chat: Some(CALLS_OUT.to_vec()),
        works_for_owners: true,
        takes: CALLS_OUT.to_vec(),
        ..Hosting::default()
    };
    let mut cx = chat_on_a_node(false, on, false);
    press(&mut cx, &press_id());
    let place = halo::Op::PlaceFor {
        node: HERE.to_vec(),
        program: "chat".into(),
        callers: None,
    };
    assert_eq!(cx.host().requests::<Submit<Halo>>(), [place]);
}

#[test]
fn an_app_its_reader_turns_down_on_the_apps_card_leaves_the_page_as_it_stood() {
    let on = Hosting {
        chat: Some(CALLS_OUT.to_vec()),
        takes: CALLS_OUT.to_vec(),
        ..Hosting::default()
    };
    let mut cx = chat_on_a_node(false, on, false);
    let stood = cx.texts();
    cx.host()
        .refuse::<Submit<Halo>>(refusal::CONSENT_REFUSED, "the person did not confirm");
    press(&mut cx, &press_id());
    assert_eq!(cx.host().requests::<Submit<Halo>>().len(), 1);
    assert_eq!(cx.texts(), stood);
    assert!(!is_busy(&cx, &press_id()));
}

#[test]
fn an_app_opens_as_soon_for_a_reader_of_many_nodes_as_for_a_reader_of_one() {
    let waited = |more_nodes: u8| {
        let mut cx = opened(Network {
            hosting: Hosting {
                chat: Some(CALLS_OUT.to_vec()),
                takes: CALLS_OUT.to_vec(),
                more_nodes,
                ..Hosting::default()
            },
            ..Network::default()
        });
        cx.simulate_click("app-chat");
        let asked = cx.host().requests::<Asked<halo::Contract>>();
        let hosted = |query: &&halo::Query| matches!(query, halo::Query::Hosting { .. });
        let nodes = asked.iter().filter(hosted).count();
        assert!(nodes > usize::from(more_nodes), "every node of theirs");
        cx.reports().len()
    };
    assert_eq!(
        waited(0),
        waited(5),
        "each node is asked while the others answer"
    );
}

#[test]
fn a_founder_places_an_app_by_the_vote_so_everyone_here_may_call_it() {
    let on = Hosting {
        chat: Some(CALLS_OUT.to_vec()),
        takes: CALLS_OUT.to_vec(),
        chain_places: true,
        ..Hosting::default()
    };
    let mut cx = chat_on_a_node(true, on, false);
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    let place = halo::Op::PlaceOn {
        node: HERE.to_vec(),
        program: "chat".into(),
        folder: None,
    };
    let voted = valset::Op::Vote(Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(&place),
    });
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![voted]);
    assert!(cx.host().requests::<Submit<Halo>>().is_empty());
}

#[test]
fn what_only_a_computers_owner_gives_is_asked_as_they_place_an_app_and_not_as_the_vote_does() {
    let on = |chain_places| Hosting {
        chat: Some(CALLS_OUT.to_vec()),
        works_without: vec![Capability::Loopback],
        takes: CALLS_OUT.to_vec(),
        chain_places,
        ..Hosting::default()
    };
    let place = halo::Op::PlaceOn {
        node: HERE.to_vec(),
        program: "chat".into(),
        folder: None,
    };
    let mut cx = chat_on_a_node(false, on(false), false);
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    let yes = halo::Op::AllowProgram {
        node: HERE.to_vec(),
        program: "chat".into(),
        add: vec![Capability::Loopback],
        remove: Vec::new(),
    };
    assert_eq!(cx.host().requests::<Submit<Halo>>(), [yes, place.clone()]);
    let mut cx = chat_on_a_node(true, on(true), false);
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    let voted = valset::Op::Vote(hosting_view::motion(&place));
    assert_eq!(cx.host().requests::<Submit<Valset>>(), [voted]);
    assert!(cx.host().requests::<Submit<Halo>>().is_empty());
    let mut has_it = on(true);
    has_it.takes.push(Capability::Loopback);
    let mut cx = chat_on_a_node(true, has_it, false);
    press(&mut cx, &press_id());
    let sent = cx.host().requests::<Submit<Halo>>();
    assert_eq!(sent.last(), Some(&place), "halo refuses the vote's there");
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

#[test]
fn of_two_nodes_the_one_pressed_is_seen_to_go() {
    let on = Hosting {
        chat: Some(CALLS_OUT.to_vec()),
        takes: CALLS_OUT.to_vec(),
        more_nodes: 1,
        ..Hosting::default()
    };
    let mut cx = chat_on_a_node(false, on, false);
    cx.host().never::<Submit<Halo>>();
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    let other = format!("on-node-{}", abi::hex(&[HERE[0] + 1; 32]));
    assert!(cx.interactivity(&press_id()).aria.busy);
    let other = cx.interactivity(&other).aria.clone();
    assert_eq!((other.disabled, other.busy), (Some(true), false));
}

#[test]
fn a_node_the_app_runs_on_is_named_over_its_press_where_the_reader_has_another() {
    let is_named = |more_nodes: u8| {
        let on = Hosting {
            chat: Some(CALLS_OUT.to_vec()),
            takes: CALLS_OUT.to_vec(),
            slot: Some(vec![21]),
            more_nodes,
            ..Hosting::default()
        };
        let cx = chat_on_a_node(false, on, false);
        assert!(
            cx.has_text("Stop running it on your node"),
            "{:?}",
            cx.texts()
        );
        let name = format!("on-node-named-{}", abi::hex(&HERE));
        cx.find(&name).is_some()
    };
    assert!(is_named(1));
    assert!(!is_named(0), "the line over it says which");
}

#[test]
fn a_node_is_busy_on_the_page_of_the_app_pressed_and_on_no_others() {
    let mut cx = opened(Network {
        runs: &["chat", RANK],
        hosting: Hosting {
            chat: Some(CALLS_OUT.to_vec()),
            rank: Some(CALLS_OUT.to_vec()),
            takes: CALLS_OUT.to_vec(),
            ..Hosting::default()
        },
        ..Network::default()
    });
    cx.host().never::<Submit<Halo>>();
    let stands = |cx: &mut TestAppContext, app: &str| {
        cx.simulate_click(&format!("app-{app}"));
        cx.run_until_parked();
        let run = &cx.interactivity(&press_id()).aria;
        (run.disabled, run.busy)
    };
    stands(&mut cx, "chat");
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    assert_eq!(stands(&mut cx, RANK), (Some(true), false));
    assert!(stands(&mut cx, "chat").1, "it is still on its way");
}

#[test]
fn an_app_on_the_readers_node_is_stopped_there() {
    let on = Hosting {
        chat: Some(CALLS_OUT.to_vec()),
        takes: CALLS_OUT.to_vec(),
        slot: Some(vec![21]),
        ..Hosting::default()
    };
    let mut cx = chat_on_a_node(false, on, false);
    let called = design::fingerprint(&HERE);
    assert!(cx.has_text(&format!("Your node · {called} · this app's node")));
    assert!(
        (cx.texts().iter()).any(|text| text.starts_with("Only you may use it there")),
        "{:?}",
        cx.texts()
    );
    assert!(!cx.has_text("Needs a node"), "{:?}", cx.texts());
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<Halo>>(),
        vec![halo::Op::Unplace { id: 4 }]
    );
}

fn runs_on_a_node_that_has_not_said(cx: &mut TestAppContext, yes: halo::Op) {
    let says = "On your node it has no permission yet to see your screen. Running it there asks you first.";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    let place = halo::Op::PlaceOn {
        node: HERE.to_vec(),
        program: "chat".into(),
        folder: None,
    };
    assert_eq!(cx.host().requests::<Submit<Halo>>(), vec![yes, place]);
    assert_eq!(
        cx.host().requests::<OpBulk>().len(),
        1,
        "one press, one act"
    );
}

fn lets_chat_see_the_screen() -> halo::Op {
    halo::Op::AllowProgram {
        node: HERE.to_vec(),
        program: "chat".into(),
        add: vec![Capability::Screen],
        remove: Vec::new(),
    }
}

#[test]
fn what_an_app_asks_and_its_owner_never_allowed_there_is_allowed_by_running_it() {
    let on = Hosting {
        chat: Some(vec![Capability::Submit, Capability::Screen]),
        takes: CALLS_OUT.to_vec(),
        unsaid: vec![Capability::Screen],
        ..Hosting::default()
    };
    let mut cx = chat_on_a_node(false, on, false);
    runs_on_a_node_that_has_not_said(&mut cx, lets_chat_see_the_screen());
}

#[test]
fn a_halo_with_one_list_for_every_app_is_sent_that_as_an_app_is_run_there() {
    let on = Hosting {
        chat: Some(vec![Capability::Submit, Capability::Screen]),
        takes: CALLS_OUT.to_vec(),
        halo_reads_no_change: true,
        ..Hosting::default()
    };
    let mut cx = chat_on_a_node(false, on, false);
    let yes = halo::Op::ChangeAllowed {
        node: HERE.to_vec(),
        add: vec![Capability::Screen],
        remove: Vec::new(),
    };
    runs_on_a_node_that_has_not_said(&mut cx, yes);
}

#[test]
fn an_app_the_computer_does_not_accept_says_what_to_change_there() {
    let on = |told| Hosting {
        chat: Some(vec![Capability::Submit, Capability::Screen]),
        takes: CALLS_OUT.to_vec(),
        barred: vec![Capability::Screen],
        told,
        ..Hosting::default()
    };
    let narrowed = "Your node's computer does not accept what this app asks for. To run it there, add screen to accepts in that computer's halo-node.toml and start it again.";
    let unable = "Your node's computer cannot run it yet: it has no screen. Once that is put right, start your node there again.";
    let why = |grant| (grant, "it has no screen".to_owned());
    let told = [Capability::Screen, Capability::Input].map(why).to_vec();
    for (told, says) in [(Vec::new(), narrowed), (told, unable)] {
        let cx = chat_on_a_node(false, on(told), false);
        assert!(cx.has_text(says), "{:?}", cx.texts());
        assert!(cx.find(&press_id()).is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn an_app_that_runs_any_command_is_stopped_from_here_and_never_started() {
    let commands = vec![Capability::Submit, Capability::Shell];
    let on = |slot| Hosting {
        chat: Some(commands.clone()),
        takes: commands.clone(),
        chain_places: true,
        slot,
        ..Hosting::default()
    };
    let why = "It can run any command on the computer it is on, so it is never opened to everyone from here.";
    for votes in [false, true] {
        let cx = chat_on_a_node(votes, on(None), false);
        assert!(cx.has_text(why), "{:?}", cx.texts());
        assert!(cx.find(&press_id()).is_none(), "{:?}", cx.texts());
    }
    let mut cx = chat_on_a_node(true, on(Some(vec![21])), false);
    assert!(!cx.has_text(why), "{:?}", cx.texts());
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    let stopped = vec![halo::Op::Unplace { id: 4 }];
    assert_eq!(cx.host().requests::<Submit<Halo>>(), stopped);
}

fn states_calling_out_and_the_screen() -> Option<requires::Stated> {
    Some(requires::Stated {
        halo: Some(requires::StatedHalo {
            grants: CALLS_OUT.to_vec(),
            targets: vec!["blobs".into()],
            optional: vec![Capability::Screen],
        }),
        ..requires::Stated::default()
    })
}

fn its_powers(program: &str) -> [halo::Op; 2] {
    [
        halo::Op::ChangeGrants {
            program: program.to_owned(),
            add: halo::Grants {
                grants: CALLS_OUT.to_vec(),
                targets: vec!["blobs".into()],
            },
            remove: halo::Grants::default(),
        },
        halo::Op::ChangeOptional {
            program: program.to_owned(),
            add: vec![Capability::Screen],
            remove: Vec::new(),
        },
    ]
}

fn adds(app: Offered) -> Change {
    change(&app.into(), &[]).unwrap()
}

fn step(app: Offered, after: &[&str]) -> Step {
    Step {
        change: adds(app),
        expected: None,
        after: after.iter().map(|need| (*need).to_owned()).collect(),
    }
}

fn rank() -> Offered {
    offered(RANK, &[], &[], false)
}

fn rank_with(powers: &[halo::Op]) -> Update {
    Update {
        programs: [(RANK.to_owned(), step(rank(), &[]))].into(),
        powers: [(RANK.to_owned(), powers.to_vec())].into(),
        ..Update::default()
    }
}

/// The one vote a press on Add starts for Rank, whose code calls out and sees the screen.
fn asked_to_add_rank(hosting: Hosting) -> (Motion, String) {
    let mut cx = opened(Network {
        hosting,
        states: states_calling_out_and_the_screen(),
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/rank");
    press(&mut cx, "apps-add");
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    let mut started = started(&cx);
    assert_eq!(started.len(), 1, "one vote for all of it");
    started.remove(0)
}

const LETTERS: &str = "crosspond/letters";
const REACHES_RANK: &str = "Every linked network will reach rank by the crosspond/letters role, and so will each one linked later.";

fn rank_takes_letters_from_every_link() -> Network {
    Network {
        states: Some(requires::Stated {
            every_link: vec![requires::StatedEveryLink {
                role: LETTERS.into(),
                told: vec![1],
            }],
            ..requires::Stated::default()
        }),
        offers: || vec![offered(RANK, &[], &[LETTERS], false)],
        ..Network::default()
    }
}

fn its_note_says_who_reaches_rank(cx: &TestAppContext) {
    let notes = started(cx).into_iter().map(|(_, note)| note);
    let notes: Vec<String> = notes.collect();
    let says = format!("This adds rank to the network.\n{REACHES_RANK}");
    assert_eq!(notes, [says]);
}

#[test]
fn an_app_added_with_a_role_it_takes_from_every_linked_network_says_so_before_and_in_its_note() {
    let mut cx = opened(rank_takes_letters_from_every_link());
    press(&mut cx, "app-ducktape-industries/rank");
    reads(&cx, &[REACHES_RANK]);
    press(&mut cx, "apps-add");
    its_note_says_who_reaches_rank(&cx);
}

#[test]
fn what_only_the_press_could_read_of_an_added_app_is_shown_before_a_second_one_asks() {
    let network = rank_takes_letters_from_every_link();
    let states = network.states.clone();
    let mut cx = opened(network);
    let is_here = Rc::new(Cell::new(false));
    let arrives = is_here.clone();
    cx.host().ends::<OpPut>(move |put| {
        arrives.set(true);
        Ok(Putting::Held(vec![CODE; put.blobs.len()]))
    });
    cx.host().handle::<BlobSection>(move |asked| {
        let section = section(&asked.name, states.as_ref());
        Ok(is_here.get().then_some(Sectioned { section }))
    });
    press(&mut cx, "app-ducktape-industries/rank");
    assert!(!says(&cx, REACHES_RANK), "{:?}", cx.texts());
    press(&mut cx, "apps-add");
    assert!(started(&cx).is_empty(), "the code came by this press");
    let again = "Everything is ready. Press once more to go on.";
    reads(&cx, &[REACHES_RANK, again]);
    press(&mut cx, "apps-add");
    its_note_says_who_reaches_rank(&cx);
}

#[test]
fn an_app_whose_code_is_not_read_once_it_is_put_asks_for_no_vote() {
    let mut cx = opened(rank_takes_letters_from_every_link());
    cx.host().handle::<BlobSection>(|_| Ok(None));
    press(&mut cx, "app-ducktape-industries/rank");
    press(&mut cx, "apps-add");
    assert!(started(&cx).is_empty());
    reads(&cx, &["rank: Its code could not be checked."]);
}

fn with_its_note(update: &Update) -> (Motion, String) {
    let note = update.note("This adds rank to the network.");
    (update.motion().unwrap(), note)
}

#[test]
fn an_app_that_runs_is_allowed_by_one_vote_what_its_code_states_and_the_network_lacks() {
    let powers = its_powers("chat");
    let lacks_all = (
        "Not allowed on a node yet",
        "apps-allow",
        "chat runs already, and needs this to do its work.",
    );
    let lacks_what_it_works_without = (
        "On people's computers",
        "apps-by-itself",
        "chat runs already, and works without this.",
    );
    let cases = [
        (None, lacks_all, &powers[..]),
        (
            Some(CALLS_OUT.to_vec()),
            lacks_what_it_works_without,
            &powers[1..],
        ),
    ];
    for (chat, (says, start, why), powers) in cases {
        let mut cx = opened(Network {
            hosting: Hosting {
                chat,
                takes: CALLS_OUT.to_vec(),
                ..Hosting::default()
            },
            states: states_calling_out_and_the_screen(),
            ..Network::default()
        });
        press(&mut cx, "app-chat");
        reads(&cx, &[says, "See the screen (it runs without this too)"]);
        press(&mut cx, start);
        let update = Update {
            powers: [("chat".to_owned(), powers.to_vec())].into(),
            ..Update::default()
        };
        assert_eq!(started(&cx), [(update.motion().unwrap(), update.note(why))]);
        reads(&cx, &["In a vote"]);
        has_none(&cx, &[start]);
    }
}

#[test]
fn what_an_app_newly_does_where_the_reader_runs_it_already_is_allowed_by_them_and_the_vote_at_once()
{
    let mut cx = opened(Network {
        hosting: Hosting {
            chat: Some(CALLS_OUT.to_vec()),
            takes: CALLS_OUT.to_vec(),
            unsaid: vec![Capability::Screen],
            slot: Some(vec![READER]),
            ..Hosting::default()
        },
        states: states_calling_out_and_the_screen(),
        ..Network::default()
    });
    press(&mut cx, "app-chat");
    let asks_you = "Your own computer runs it already, so you are first asked to allow this there.";
    reads(&cx, &["On people's computers", asks_you]);
    press(&mut cx, "apps-by-itself");
    let sent = cx.host().requests::<Submit<Halo>>();
    assert_eq!(sent, [lets_chat_see_the_screen()]);
    assert_eq!(asked(&cx), [hosting_view::motion(&its_powers("chat")[1])]);
    assert_eq!(
        cx.host().requests::<OpBulk>().len(),
        1,
        "one press, one act"
    );
}

#[test]
fn an_app_that_does_more_on_a_node_than_the_network_allows_is_added_by_a_vote_that_allows_it() {
    let powers = its_powers(RANK);
    let all = rank_with(&powers);
    assert_eq!(asked_to_add_rank(Hosting::default()), with_its_note(&all));
    let granted = Hosting {
        rank: Some(CALLS_OUT.to_vec()),
        ..Hosting::default()
    };
    let the_rest = rank_with(&powers[1..]);
    assert_eq!(asked_to_add_rank(granted), with_its_note(&the_rest));
}

#[test]
fn a_halo_that_reads_no_change_is_asked_for_each_row_whole() {
    let grants = |grants: Vec<Capability>| halo::Op::Grants {
        program: RANK.into(),
        grants: Some(halo::Grants {
            grants,
            targets: vec!["blobs".into()],
        }),
    };
    let optional = || halo::Op::Optional {
        program: RANK.into(),
        grants: vec![Capability::Screen],
    };
    let on = |rank| Hosting {
        rank,
        halo_reads_no_change: true,
        ..Hosting::default()
    };
    let kept = vec![Capability::Submit, Capability::Secrets];
    let whole = [&kept[..], &[Capability::Http]].concat();
    for (allowed, powers) in [
        (None, vec![grants(CALLS_OUT.to_vec()), optional()]),
        (Some(CALLS_OUT.to_vec()), vec![optional()]),
        (Some(kept), vec![grants(whole), optional()]),
    ] {
        let asked = asked_to_add_rank(on(allowed));
        assert_eq!(asked, with_its_note(&rank_with(&powers)));
    }
}

fn town_with_sessions() -> Update {
    let sessions = offered("sessions", &[], &["sessions"], false);
    let town = offered(TOWN, &["sessions"], &[], false);
    let steps = [
        ("sessions", step(sessions, &[])),
        (TOWN, step(town, &["sessions"])),
    ];
    Update {
        programs: steps.map(|(id, step)| (id.to_owned(), step)).into(),
        ..Update::default()
    }
}

#[test]
fn an_app_is_added_with_what_it_needs_by_one_vote_anyone_with_an_account_starts() {
    for votes in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            votes,
            ..Network::default()
        });
        press(&mut cx, "app-ducktape-industries/town");
        press(&mut cx, "apps-code");
        let code = code();
        reads(
            &cx,
            &[
                "Running",
                "To add",
                "Views",
                "2 apps",
                "The validators",
                "Start a vote to add sessions and town",
                &code,
            ],
        );
        press(&mut cx, "apps-add");
        let file = NewBlob {
            kind: "program".into(),
            body: BlobBody::Offered { blob: code, len: 9 },
        };
        let blobs = vec![file.clone(), file];
        assert_eq!(cx.host().requests::<OpPut>(), [PutBlobs { blobs }]);
        let motion = town_with_sessions().motion().unwrap();
        let note = "This adds sessions and town to the network.";
        assert_eq!(started(&cx), [(motion, note.to_owned())]);
        assert!(cx.host().requests::<Submit<Programs>>().is_empty());
        for app in ["app-ducktape-industries/town", "app-sessions"] {
            press(&mut cx, app);
            reads(&cx, &["In a vote to add it", "0 of 1 agreed"]);
            has_none(&cx, &["apps-add"]);
        }

        agreed(&mut cx, &chain);
        for app in ["app-ducktape-industries/town", "app-sessions"] {
            press(&mut cx, app);
            let both = ["sessions summary", "ducktape-industries/town summary"];
            reads(&cx, &["Adding", "Starts around 3:41 PM"]);
            reads(&cx, &both);
            has_none(&cx, &["apps-add"]);
        }
        let asked = cx.host().requests::<Tells<tells::Catalog>>();
        assert!(asked.iter().all(|ask| ask.limit == PAGE), "{asked:?}");
    }
}

#[test]
fn an_app_whose_code_took_longer_to_put_than_its_press_lasts_is_added_by_the_next() {
    let mut cx = opened(Network {
        namespace: None,
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/rank");
    cx.host().spends_the_press();
    press(&mut cx, "apps-add");
    reads(&cx, &["Everything is ready. Press once more to go on."]);
    assert!(!says(&cx, "Not sent"), "{:?}", cx.texts());
    press(&mut cx, "apps-add");
    let adds = op(adds(rank()));
    let sent = cx.host().requests::<Submit<Programs>>();
    assert_eq!(sent, [adds.clone(), adds], "refused once, then taken");
}

#[test]
fn a_name_the_reader_holds_or_nobody_does_is_added_by_them_alone() {
    for namespace in [None, Some(Holder::Account(READER))] {
        let mut cx = opened(Network {
            namespace,
            ..Network::default()
        });
        press(&mut cx, "app-ducktape-industries/rank");
        reads(&cx, &["You", "Add rank"]);
        press(&mut cx, "apps-add");
        let sent = cx.host().requests::<Submit<Programs>>();
        assert_eq!(sent, [op(adds(rank()))]);
        assert!(started(&cx).is_empty());
    }
}

#[test]
fn a_name_another_holds_is_added_by_a_vote_and_a_new_bare_one_only_at_founding() {
    for holder in [Holder::Key(vec![5; 32]), Holder::Account(99)] {
        let mut cx = opened(Network {
            votes: true,
            namespace: Some(holder),
            ..Network::default()
        });
        press(&mut cx, "app-ducktape-industries/rank");
        reads(&cx, &["The validators"]);
        press(&mut cx, "apps-add");
        assert!(cx.host().requests::<Submit<Programs>>().is_empty());
        assert_eq!(asked(&cx), [rank_with(&[]).motion().unwrap()]);
    }
    let mut cx = opened(Network::default());
    press(&mut cx, "app-explorer");
    reads(&cx, &["Nobody now"]);
    has_none(&cx, &["apps-add"]);
}

fn seated(account: Option<u64>) -> Session {
    Session {
        connected: true,
        signer: KEY.into(),
        account,
        ..Session::default()
    }
}

fn seat(cx: &mut TestAppContext, account: Option<u64>) {
    cx.host().stream::<HostSession>().send(seated(account));
    cx.run_until_parked();
}

#[test]
fn what_one_account_began_is_never_signed_by_the_next_nor_is_its_page_pressed_by_them() {
    let mut cx = opened(Network::default());
    cx.host().never::<HostMethods>();
    press(&mut cx, "app-ducktape-industries/town");
    let methods = |cx: &TestAppContext| cx.host().requests::<HostMethods>().len();
    let before = methods(&cx);
    press(&mut cx, "apps-add");
    assert!(
        methods(&cx) > before,
        "the add waits for what the app takes"
    );
    cx.host().never::<Asked<Programs>>();
    seat(&mut cx, Some(22));
    has_none(&cx, &["apps-add"]);
    cx.host().handle::<HostMethods>(|()| {
        Ok(Hosted {
            level: view::wire::WIRE_LEVEL,
            kinds: vec![PUTS_OFFERED.into()],
        })
    });
    cx.host().answer_held::<HostMethods>();
    cx.run_until_parked();
    assert!(cx.host().requests::<OpPut>().is_empty());
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    assert!(started(&cx).is_empty());
}

#[test]
fn why_a_vote_was_not_started_waits_for_its_account_and_is_never_told_to_another() {
    let mut cx = opened(Network::default());
    let why = "nobody here may be asked";
    cx.host().refuse::<Submit<Valset>>("wrong_state", why);
    press(&mut cx, "app-ducktape-industries/town");
    press(&mut cx, "apps-add");
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    seat(&mut cx, None);
    for (account, is_told) in [(READER, true), (22, false)] {
        seat(&mut cx, Some(account));
        assert_eq!(says(&cx, why), is_told, "{account}: {:?}", cx.texts());
    }
}

fn town_asks_for_a_chat_by_another_name() -> Vec<Offered> {
    let chat = "ducktape-industries/chat";
    vec![
        offered(chat, &[], &["chat"], false),
        offered(TOWN, &[chat], &[], false),
    ]
}

#[test]
fn an_app_whose_need_runs_by_another_name_waits_until_both_names_are_the_same() {
    let mut cx = opened(Network {
        offers: town_asks_for_a_chat_by_another_name,
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/town");
    let why = "It needs chat as ducktape-industries/chat, and this network runs that as chat. It can be added once both names are the same.";
    reads(&cx, &[why, "not by the name it asks for"]);
    has_none(&cx, &["apps-add"]);
}

#[test]
fn a_phone_opens_an_app_on_its_own_page_and_comes_back() {
    let mut cx = opened(Network {
        touch: true,
        ..Network::default()
    });
    has_none(&cx, &["apps-detail"]);
    press(&mut cx, "app-ducktape-industries/rank");
    assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
    reads(&cx, &["Add rank"]);
}

#[test]
fn an_app_that_is_added_says_when_it_starts_and_is_taken_back_until_then() {
    let mut cx = opened(Network::default());
    press(&mut cx, "app-ducktape-industries/rank");
    press(&mut cx, "apps-add");
    reads(&cx, &["Adding", "Starts around 3:41 PM"]);
    has_none(&cx, &["apps-add"]);
    press(&mut cx, "apps-take-back");
    let cancel = Op::Cancel {
        height: HEIGHT + NOTICE,
        program: RANK.into(),
    };
    let sent = cx.host().requests::<Submit<Programs>>();
    assert_eq!(sent.last(), Some(&cancel));
    assert_eq!(sent.len(), 2);
    has_none(&cx, &["apps-take-back"]);
    reads(&cx, &["Add rank"]);
}

#[test]
fn an_app_whose_block_has_come_waits_to_start_and_is_not_added_again() {
    let mut cx = opened(Network {
        waiting: vec![Pending {
            height: HEIGHT,
            change: adds(rank()),
            by: Some(READER),
        }],
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/rank");
    reads(&cx, &["Adding", "Starts once the network is ready for it"]);
    has_none(&cx, &["apps-add"]);
    assert!(cx.find("apps-take-back").is_some(), "{:?}", cx.texts());
}
