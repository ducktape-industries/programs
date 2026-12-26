//! Adding an app over a fake host: the needs added with it, what it does on a node, whose it is to
//! add, and taking it back before it starts.
use std::cell::RefCell;
use std::rc::Rc;

use ::program::requires;
use halo::Capability;
use halo_contract::Contract as Halo;
use identity::Identity;
use programs::{Holder, NOTICE, Op, Pending, Programs};
use schedule_view::{PAGE, Way, adds as change};
use valset::protocol::{Founding, Start};
use valset::{Motion, Valset};
use view::methods::catalog::{CatalogPage, Offered};
use view::methods::{
    BlobBody, BlobSection, ChainCatalog, ChainDoor, ChainPacked, HaloDoor, HostMethods,
    HostSession, Hosted, NewBlob, NodeStatus, OpBulk, OpPut, PUTS_OFFERED, ProgramDescribe,
    PutBlobs, Putting, Sectioned, Session, Submit, refusal,
};
use view::prelude::Query as Asked;
use view::prelude::*;
use view::testing::TestAppContext;

use crate::Apps;
use crate::adding::{op, to_add, with_needs};
use crate::pack::{Landing, Pack, Runs};

const KEY: &str = "ab";
const HEIGHT: u64 = 10;
const TEN_BLOCKS_IN_AT_3_40_PM: u64 = 56_400_000;
const HERE: [u8; 32] = [0xa1; 32];

fn offered(id: &str, needs: &[&str], roles: &[&str], view: bool) -> Offered {
    Offered {
        id: id.to_owned(),
        title: id.rsplit('/').next().unwrap_or(id).to_owned(),
        summary: format!("{id} summary"),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        view,
        needs: needs.iter().map(|need| (*need).to_owned()).collect(),
        code: format!("sha256:{}", "07".repeat(32)),
        code_len: 9,
        params: vec![1, 2],
        ..Offered::default()
    }
}

fn catalog() -> Vec<Offered> {
    vec![
        offered("chat", &[], &[], false),
        offered("sessions", &[], &["sessions"], false),
        offered("ducktape-industries/town", &["sessions"], &[], false),
        offered("explorer", &[], &[], true),
        offered("ducktape-industries/rank", &[], &[], false),
    ]
}

fn offers(offered: Vec<Offered>, running: &[&str]) -> Pack {
    let runs = running.iter().map(|id| {
        let runs = Runs::default();
        ((*id).to_owned(), runs)
    });
    Pack {
        offered,
        runs: runs.collect(),
        ..Pack::default()
    }
}

#[test]
fn an_app_is_added_with_the_needs_it_finds_missing_in_catalog_order() {
    let catalog = || {
        vec![
            offered("sessions", &[], &["sessions"], false),
            offered("ducktape-industries/town", &["sessions"], &[], false),
            offered("letters", &["stamps"], &[], false),
            offered("stamps", &["letters"], &[], false),
        ]
    };
    let ids =
        |added: Vec<&Offered>| -> Vec<String> { added.iter().map(|app| app.id.clone()).collect() };
    let town = "ducktape-industries/town";
    let mut pack = offers(catalog(), &[]);
    assert_eq!(ids(with_needs(&pack, town)), ["sessions", town]);
    assert_eq!(ids(to_add(&pack, town)), ["sessions", town]);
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
    assert_eq!(ids(with_needs(&pack, town)), ["sessions", town]);
    assert_eq!(ids(to_add(&pack, town)), [town]);
    let pack = offers(catalog(), &["sessions"]);
    assert_eq!(ids(with_needs(&pack, town)), [town]);
    let mut pack = offers(catalog(), &["their/rooms"]);
    pack.roles = vec![("sessions".into(), "their/rooms".into())];
    assert_eq!(ids(with_needs(&pack, town)), [town]);
}

type Waiting = Rc<RefCell<Vec<Pending>>>;

fn takes(waiting: &Waiting, sent: Op, by: Option<u64>) {
    let mut waiting = waiting.borrow_mut();
    match sent {
        Op::ScheduleOverIn { blocks, change, .. } => waiting.push(Pending {
            height: HEIGHT + blocks,
            change,
            by,
        }),
        Op::Cancel { height, program } => waiting
            .retain(|pending| (pending.height, pending.change.program()) != (height, &*program)),
        other => panic!("unexpected op: {other:?}"),
    }
}

fn programs_answer(cx: &TestAppContext, namespace: Option<Holder>, waiting: Waiting) {
    programs_run(cx, namespace, waiting, &["chat"]);
}

fn programs_run(
    cx: &TestAppContext,
    namespace: Option<Holder>,
    waiting: Waiting,
    running: &'static [&'static str],
) {
    cx.host().handle::<Asked<Identity>>(|query| match query {
        identity::Query::OfProgram { .. } => Ok(identity::Reply::Number(None)),
        other => panic!("unexpected query: {other:?}"),
    });
    cx.host().handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: HEIGHT,
                programs: (running.iter())
                    .map(|program| programs::Entry {
                        program: (*program).into(),
                        code: abi::BlobId::Sha256([7; 32]),
                        params: Vec::new(),
                    })
                    .collect(),
                views: Vec::new(),
            },
            programs::Query::Roles => {
                let filled = [("identity", "identity")];
                programs::Reply::Roles(filled.into_iter().collect())
            }
            programs::Query::Renames(_) => programs::Reply::Renames(Vec::new()),
            programs::Query::Scheduled { .. } => {
                programs::Reply::Scheduled(programs::PageResponse {
                    height: HEIGHT,
                    items: waiting.borrow().clone(),
                    next: None,
                })
            }
            programs::Query::Needs { .. } => programs::Reply::Needs(programs::PageResponse {
                height: HEIGHT,
                items: Vec::new(),
                next: None,
            }),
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
}

fn node(cx: &TestAppContext, voices: bool, namespace: Option<Holder>) {
    cx.host().handle::<ChainCatalog>(|ask| {
        let all = catalog();
        let from = match &ask.after {
            Some(after) => all
                .iter()
                .position(|app| &app.id == after)
                .map_or(0, |at| at + 1),
            None => 0,
        };
        let end = (from + 2).min(all.len());
        Ok(CatalogPage {
            offered: all[from..end].to_vec(),
            next: (end < all.len()).then(|| all[end - 1].id.clone()),
        })
    });
    cx.host()
        .refuse::<ChainPacked>(refusal::UNKNOWN_REQUEST, "no such method");
    cx.host()
        .ends::<OpPut>(|put| Ok(Putting::Held(vec![[7; 32]; put.blobs.len()])));
    let waiting = Waiting::default();
    programs_answer(cx, namespace, waiting.clone());
    valset_answers(cx, voices, valset::Outcome::Applied);
    hosting(cx, Hosting::default());
    cx.host()
        .handle::<BlobSection>(|_| Ok(Some(Sectioned { section: None })));
    cx.host().handle::<ChainDoor>(|_| {
        Ok(Some(HaloDoor {
            address: Some("http://127.0.0.1:8844".into()),
            halo: Some(HERE.to_vec()),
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
    let held = waiting.clone();
    cx.host().handle::<Submit<Programs>>(move |sent| {
        takes(&held, sent, Some(21));
        Ok(view::testing::applied(Vec::new()))
    });
    cx.host().handle::<Submit<Valset>>(move |sent| {
        match sent {
            valset::Op::Vote(Motion::Role { role, op }) if role == abi::role::PROGRAMS => {
                takes(&waiting, abi::decode(&op).unwrap(), None);
            }
            _ => {}
        }
        Ok(view::testing::applied(Vec::new()))
    });
    cx.host().handle::<ChainTx>(|_| Ok(Some(passed_vote())));
}

#[derive(Clone, Default)]
struct Hosting {
    chat: Option<Vec<Capability>>,
    rank: Option<Vec<Capability>>,
    takes: Vec<Capability>,
    barred: Vec<Capability>,
    chain_places: bool,
    slot: Option<Vec<u64>>,
    more_nodes: u8,
    halo_reads_no_change: bool,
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
            "ducktape-industries/rank" => hosting.rank.clone()?,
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
            Query::Grants { program } => Reply::Grants(row(&program)),
            Query::Optional { .. } => Reply::Optional(Vec::new()),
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
                allowed: [hosting.takes.clone(), hosting.barred.clone()].concat(),
                takes: hosting.takes.clone(),
            })),
            Query::Terms { .. } => Reply::Terms(Some(halo::Terms {
                callers: hosting.slot.clone(),
                ..halo::Terms::default()
            })),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn chat_on_a_node(voices: bool, on: Hosting, touch: bool) -> TestAppContext {
    let mut cx = opened_where(voices, Some(Holder::Account(21)), touch, |cx| {
        hosting(cx, on);
    });
    cx.simulate_click("app-chat");
    cx.run_until_parked();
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
            "a1a1 · this app's node",
            "Run it on your node",
        ] {
            assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
        }
        let named = cx.interactivity(&press_id()).aria.label.clone();
        let spoken = "Run it on your node: a1a1 · this app's node";
        assert_eq!(named.as_deref(), Some(spoken));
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
fn an_app_opens_as_soon_for_a_reader_of_many_nodes_as_for_a_reader_of_one() {
    let waited = |more_nodes: u8| {
        let on = Hosting {
            chat: Some(CALLS_OUT.to_vec()),
            takes: CALLS_OUT.to_vec(),
            more_nodes,
            ..Hosting::default()
        };
        let mut cx = opened_where(false, Some(Holder::Account(21)), false, |cx| {
            hosting(cx, on);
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
fn a_node_is_busy_on_the_page_of_the_app_pressed_and_on_no_others() {
    const RANK: &str = "ducktape-industries/rank";
    let on = Hosting {
        chat: Some(CALLS_OUT.to_vec()),
        rank: Some(CALLS_OUT.to_vec()),
        takes: CALLS_OUT.to_vec(),
        ..Hosting::default()
    };
    let me = Some(Holder::Account(21));
    let mut cx = opened_where(false, me.clone(), false, |cx| {
        hosting(cx, on);
        programs_run(cx, me, Waiting::default(), &["chat", RANK]);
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
    assert!(cx.has_text("Your node · a1a1 · this app's node"));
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

#[test]
fn what_an_app_asks_and_its_owner_never_allowed_there_is_allowed_by_running_it() {
    let on = Hosting {
        chat: Some(vec![Capability::Submit, Capability::Screen]),
        takes: CALLS_OUT.to_vec(),
        ..Hosting::default()
    };
    let mut cx = chat_on_a_node(false, on, false);
    let says = "Your node does not allow this app to see the screen. Running it there allows that, for every app on that node.";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    let allow = halo::Op::ChangeAllowed {
        node: HERE.to_vec(),
        add: vec![Capability::Screen],
        remove: Vec::new(),
    };
    let place = halo::Op::PlaceOn {
        node: HERE.to_vec(),
        program: "chat".into(),
        folder: None,
    };
    assert_eq!(cx.host().requests::<Submit<Halo>>(), vec![allow, place]);
}

#[test]
fn a_halo_that_reads_no_change_is_sent_all_its_node_allows_as_an_app_is_run_there() {
    let on = Hosting {
        chat: Some(vec![Capability::Submit, Capability::Screen]),
        takes: CALLS_OUT.to_vec(),
        halo_reads_no_change: true,
        ..Hosting::default()
    };
    let mut cx = chat_on_a_node(false, on, false);
    cx.simulate_click(&press_id());
    cx.run_until_parked();
    let allow = halo::Op::Allow {
        node: HERE.to_vec(),
        grants: vec![Capability::Http, Capability::Submit, Capability::Screen],
    };
    let place = halo::Op::PlaceOn {
        node: HERE.to_vec(),
        program: "chat".into(),
        folder: None,
    };
    assert_eq!(cx.host().requests::<Submit<Halo>>(), vec![allow, place]);
}

#[test]
fn an_app_the_computer_does_not_accept_says_what_to_change_there() {
    let on = Hosting {
        chat: Some(vec![Capability::Submit, Capability::Screen]),
        takes: CALLS_OUT.to_vec(),
        barred: vec![Capability::Screen],
        ..Hosting::default()
    };
    let cx = chat_on_a_node(false, on, false);
    let says = "Your node's computer does not accept what this app asks for. To run it there, add screen to accepts in that computer's halo-node.toml and start it again.";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    assert!(cx.find(&press_id()).is_none(), "{:?}", cx.texts());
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

fn states_calling_out_and_the_screen(cx: &TestAppContext) {
    let stated = requires::Stated {
        halo: Some(requires::StatedHalo {
            grants: CALLS_OUT.to_vec(),
            targets: vec!["blobs".into()],
            optional: vec![Capability::Screen],
        }),
        ..requires::Stated::default()
    };
    cx.host().handle::<BlobSection>(move |asked| {
        assert_eq!(asked.name, requires::SECTION);
        Ok(Some(Sectioned {
            section: Some(requires::write(&stated)),
        }))
    });
}

fn voted_to_add_rank(on: Hosting) -> Vec<valset::Op> {
    let mut cx = opened_where(true, Some(Holder::Account(21)), false, |cx| {
        hosting(cx, on);
        states_calling_out_and_the_screen(cx);
    });
    cx.simulate_click("app-ducktape-industries/rank");
    cx.run_until_parked();
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    let votes = cx.host().requests::<Submit<Valset>>();
    let bulks = cx.host().requests::<OpBulk>().len();
    assert_eq!(bulks, votes.len() / 2, "several votes go as one op");
    votes
}

fn rows_voted(program: &str) -> [valset::Op; 2] {
    let rows = [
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
    ];
    rows.map(|row| valset::Op::Vote(hosting_view::motion(&row)))
}

#[test]
fn an_app_that_runs_is_allowed_from_here_what_its_code_states_and_the_network_lacks() {
    let rows = rows_voted("chat");
    let before = Some(CALLS_OUT.to_vec());
    let cases = [
        (None, "Call out to the web", &rows[..]),
        (before, "Not allowed on a node yet", &rows[1..]),
    ];
    for (chat, asks, voted) in cases {
        let on = Hosting {
            chat,
            takes: CALLS_OUT.to_vec(),
            ..Hosting::default()
        };
        for votes in [false, true] {
            let mut cx = opened_where(votes, Some(Holder::Account(21)), false, |cx| {
                hosting(cx, on.clone());
                states_calling_out_and_the_screen(cx);
            });
            cx.simulate_click("app-chat");
            cx.run_until_parked();
            for line in [
                "Not allowed on a node yet",
                "See the screen, only where its owner also allows it",
                asks,
            ] {
                assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
            }
            assert_eq!(cx.find("apps-allow").is_some(), votes);
            if votes {
                cx.simulate_click("apps-allow");
                cx.run_until_parked();
                assert_eq!(cx.host().requests::<Submit<Valset>>(), voted);
                assert_eq!(cx.host().requests::<OpBulk>().len(), voted.len() / 2);
                assert!(!cx.has_text("Not every change was taken."));
            }
        }
    }
}

#[test]
fn an_app_added_is_first_voted_each_row_its_code_states_that_the_network_lacks() {
    let voted = rows_voted("ducktape-industries/rank");
    assert_eq!(voted_to_add_rank(Hosting::default()), voted);
    let granted = Hosting {
        rank: Some(CALLS_OUT.to_vec()),
        ..Hosting::default()
    };
    assert_eq!(voted_to_add_rank(granted), voted[1..]);
}

#[test]
fn a_halo_that_reads_no_change_is_voted_each_row_whole() {
    let rank = "ducktape-industries/rank";
    let grants = |grants: Vec<Capability>| halo::Op::Grants {
        program: rank.into(),
        grants: Some(halo::Grants {
            grants,
            targets: vec!["blobs".into()],
        }),
    };
    let optional = halo::Op::Optional {
        program: rank.into(),
        grants: vec![Capability::Screen],
    };
    let voted = |row: &halo::Op| valset::Op::Vote(hosting_view::motion(row));
    let on = |rank| Hosting {
        rank,
        halo_reads_no_change: true,
        ..Hosting::default()
    };
    let both = [voted(&grants(CALLS_OUT.to_vec())), voted(&optional)];
    assert_eq!(voted_to_add_rank(on(None)), both);
    assert_eq!(voted_to_add_rank(on(Some(CALLS_OUT.to_vec()))), both[1..]);
    let kept = vec![Capability::Submit, Capability::Secrets];
    let whole = [&kept[..], &[Capability::Http]].concat();
    let beside_what_it_keeps = [voted(&grants(whole)), voted(&optional)];
    assert_eq!(voted_to_add_rank(on(Some(kept))), beside_what_it_keeps);
}

#[test]
fn votes_still_being_counted_stop_the_install_and_go_out_in_one_op_each_time() {
    let mut cx = opened_where(true, Some(Holder::Account(21)), false, |cx| {
        hosting(cx, Hosting::default());
        states_calling_out_and_the_screen(cx);
        let counted = valset::Voted::Counted {
            votes: 1,
            needed: 3,
        };
        cx.host()
            .handle::<ChainTx>(move |_| Ok(Some(vote_that(&counted))));
    });
    cx.simulate_click("app-ducktape-industries/rank");
    cx.run_until_parked();
    for pressed in 1..3 {
        cx.simulate_click("apps-add");
        cx.run_until_parked();
        assert!(cx.has_text("Vote counted, 1 of 3"), "{:?}", cx.texts());
        assert_eq!(cx.host().requests::<OpBulk>().len(), pressed);
        assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    }
}

fn passed_vote() -> Located {
    vote_that(&valset::Voted::Enacted)
}

fn vote_that(became: &valset::Voted) -> Located {
    let vote = Receipt {
        program: valset::PROGRAM.into(),
        outcome: Outcome::Applied {
            output: abi::encode(became),
        },
        events: vec![],
        nested: vec![],
    };
    let of_a_bulk = Receipt {
        nested: vec![vote.clone(); 2],
        ..vote
    };
    Located {
        tx: Tx {
            target: valset::PROGRAM.into(),
            receipt: Some(of_a_bulk),
            ..Tx::default()
        },
        ..Located::default()
    }
}

fn valset_answers(cx: &TestAppContext, voices: bool, became: valset::Outcome) {
    cx.host().handle::<Asked<Valset>>(move |query| {
        Ok(match query {
            valset::Query::Voices { .. } => valset::Reply::Voices(match voices {
                true => vec![vec![9; 32]],
                false => Vec::new(),
            }),
            valset::Query::Decision { .. } => valset::Reply::Decision(Some(valset::Decision {
                height: 1,
                outcome: became.clone(),
            })),
            valset::Query::Waiting { .. } => valset::Reply::Waiting {
                needed: 1,
                page: valset::PageResponse {
                    height: HEIGHT,
                    items: Vec::new(),
                    next: None,
                },
            },
            valset::Query::ProtocolStart => {
                valset::Reply::ProtocolStart(Some(Start::Created(Founding {
                    genesis: [0; 32],
                    epoch_length: 64,
                    version: abi::version::Version::Bulk as u64,
                })))
            }
            valset::Query::Upgrades { .. } => valset::Reply::Upgrades(valset::PageResponse {
                height: HEIGHT,
                items: Vec::new(),
                next: None,
            }),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

#[test]
fn a_refused_dependency_stops_the_install_and_reports_the_programs_reason() {
    let mut cx = opened(true, Some(Holder::Account(21)), false);
    let refused = valset::Outcome::Refused {
        code: "changed".into(),
        why: "code moved".into(),
    };
    valset_answers(&cx, true, refused);
    cx.simulate_click("app-ducktape-industries/town");
    cx.run_until_parked();
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    assert!(cx.texts().iter().any(|text| text.contains("code moved")));
}

#[test]
fn an_app_whose_code_took_longer_to_put_than_its_press_lasts_is_added_by_the_next() {
    let mut cx = opened(false, None, false);
    cx.simulate_click("app-ducktape-industries/rank");
    cx.run_until_parked();
    cx.host().spends_the_press();
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    let texts = cx.texts();
    assert!(
        cx.has_text("Everything is ready. Press once more to go on."),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|text| text.contains("Not sent")));
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    let rank = offered("ducktape-industries/rank", &[], &[], false);
    let adds = op(change(&rank, &[]).unwrap(), Way::Held);
    let sent = cx.host().requests::<Submit<Programs>>();
    assert_eq!(sent, [adds.clone(), adds], "refused once, then taken");
}

fn added_by_name(namespace: Option<Holder>, app: &str) -> Vec<programs::Op> {
    let mut cx = opened(false, namespace, false);
    cx.simulate_click(&format!("app-{app}"));
    cx.run_until_parked();
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    cx.host().requests::<Submit<Programs>>()
}

#[test]
fn a_free_name_in_a_namespace_is_set_by_the_reader_and_a_new_bare_name_waits_for_founding() {
    let rank = offered("ducktape-industries/rank", &[], &[], false);
    assert_eq!(
        added_by_name(None, "ducktape-industries/rank"),
        vec![op(change(&rank, &[]).unwrap(), Way::Held)]
    );
    let mut cx = opened(true, None, false);
    cx.simulate_click("app-explorer");
    cx.run_until_parked();
    assert!(cx.has_text("Nobody now"), "{:?}", cx.texts());
    assert!(cx.find("apps-add").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_name_held_by_a_key_with_no_account_is_the_votes_whomever_the_key_acts_as() {
    let held_by_a_key = |voices| {
        let mut cx = opened(voices, Some(Holder::Key(vec![5; 32])), false);
        cx.simulate_click("app-ducktape-industries/rank");
        cx.run_until_parked();
        cx
    };
    let cx = held_by_a_key(false);
    assert!(cx.find("apps-add").is_none(), "{:?}", cx.texts());
    let mut cx = held_by_a_key(true);
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    assert_eq!(cx.host().requests::<Submit<Valset>>().len(), 1);
}

fn opened(voices: bool, namespace: Option<Holder>, touch: bool) -> TestAppContext {
    opened_where(voices, namespace, touch, |_| {})
}

fn opened_where(
    voices: bool,
    namespace: Option<Holder>,
    touch: bool,
    answers: impl FnOnce(&TestAppContext),
) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    node(&cx, voices, namespace);
    answers(&cx);
    cx.open::<Apps>();
    session.send(Session {
        connected: true,
        signer: KEY.into(),
        account: Some(21),
        ..Session::default()
    });
    cx.simulate_touch(touch);
    cx.run_until_parked();
    cx
}

#[test]
fn a_founder_adds_town_with_the_sessions_it_needs_by_name_and_by_vote() {
    let mut cx = opened(true, Some(Holder::Account(21)), false);
    cx.simulate_click("app-ducktape-industries/town");
    cx.run_until_parked();
    cx.simulate_click("apps-code");
    cx.run_until_parked();
    for line in [
        "Running",
        "To add",
        "Views",
        "2 apps",
        "Add sessions and town",
        &format!("sha256:{}", "07".repeat(32)),
    ] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    let code = NewBlob {
        kind: "program".into(),
        body: BlobBody::Offered {
            blob: format!("sha256:{}", "07".repeat(32)),
            len: 9,
        },
    };
    let put = PutBlobs {
        blobs: vec![code.clone(), code],
    };
    assert_eq!(cx.host().requests::<OpPut>(), vec![put]);
    let town = offered("ducktape-industries/town", &["sessions"], &[], false);
    let sessions = offered("sessions", &[], &["sessions"], false);
    assert_eq!(
        cx.host().requests::<Submit<Programs>>(),
        vec![op(change(&town, &[]).unwrap(), Way::Held)]
    );
    let voted = valset::Op::Vote(Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&op(change(&sessions, &[]).unwrap(), Way::Vote)),
    });
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![voted]);
    let asked = cx.host().requests::<ChainCatalog>();
    assert!(asked.iter().all(|ask| ask.limit == PAGE), "{asked:?}");
}

fn seat(cx: &mut TestAppContext, account: Option<u64>) {
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        signer: KEY.into(),
        account,
        ..Session::default()
    });
    cx.run_until_parked();
}

#[test]
fn what_one_account_began_is_never_signed_by_the_next_nor_is_its_page_pressed_by_them() {
    let mut cx = opened_where(true, Some(Holder::Account(21)), false, |_| {});
    cx.host().never::<HostMethods>();
    cx.simulate_click("app-ducktape-industries/town");
    cx.run_until_parked();
    let asked = |cx: &TestAppContext| cx.host().requests::<HostMethods>().len();
    let before = asked(&cx);
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    assert!(asked(&cx) > before, "the add waits for what the app takes");
    cx.host().never::<Asked<Programs>>();
    seat(&mut cx, Some(22));
    assert!(cx.find("apps-add").is_none(), "{:?}", cx.texts());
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
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

#[test]
fn why_an_add_was_refused_waits_for_its_account_and_is_never_told_to_another() {
    let mut cx = opened(true, Some(Holder::Account(21)), false);
    let refused = valset::Outcome::Refused {
        code: "changed".into(),
        why: "code moved".into(),
    };
    valset_answers(&cx, true, refused);
    cx.simulate_click("app-ducktape-industries/town");
    cx.run_until_parked();
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    seat(&mut cx, None);
    for (account, is_told) in [(21, true), (22, false)] {
        seat(&mut cx, Some(account));
        let says = cx.texts().iter().any(|text| text.contains("code moved"));
        assert_eq!(says, is_told, "{account}: {:?}", cx.texts());
    }
}

#[test]
fn a_reader_who_holds_neither_name_nor_vote_reads_whose_it_is_to_add() {
    let mut cx = opened(false, Some(Holder::Account(99)), false);
    cx.simulate_click("app-ducktape-industries/rank");
    cx.run_until_parked();
    assert!(cx.has_text("Not you"), "{:?}", cx.texts());
    assert!(cx.find("apps-add").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_app_whose_need_runs_by_another_name_waits_until_both_names_are_the_same() {
    let chat = "ducktape-industries/chat";
    let mut cx = opened_where(true, Some(Holder::Account(21)), false, |cx| {
        cx.host().handle::<ChainCatalog>(move |_| {
            Ok(CatalogPage {
                offered: vec![
                    offered(chat, &[], &["chat"], false),
                    offered("ducktape-industries/town", &[chat], &[], false),
                ],
                next: None,
            })
        });
    });
    cx.simulate_click("app-ducktape-industries/town");
    cx.run_until_parked();
    let why = "It needs chat as ducktape-industries/chat, and this network runs that as chat. It can be added once both names are the same.";
    for line in [why, "not by the name it asks for"] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    assert!(cx.find("apps-add").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_phone_opens_an_app_on_its_own_page_and_comes_back() {
    let mut cx = opened(true, Some(Holder::Account(21)), true);
    assert!(cx.find("apps-detail").is_none(), "{:?}", cx.texts());
    cx.simulate_click("app-ducktape-industries/rank");
    cx.run_until_parked();
    assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("Add rank"), "{:?}", cx.texts());
}

#[test]
fn an_app_that_is_added_says_when_it_starts_and_is_taken_back_until_then() {
    let mut cx = opened(true, Some(Holder::Account(21)), false);
    cx.simulate_click("app-ducktape-industries/rank");
    cx.run_until_parked();
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    for line in ["Adding", "Starts around 3:41 PM"] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    assert!(cx.find("apps-add").is_none(), "{:?}", cx.texts());
    cx.simulate_click("apps-take-back");
    cx.run_until_parked();
    let cancel = Op::Cancel {
        height: HEIGHT + NOTICE,
        program: "ducktape-industries/rank".into(),
    };
    let sent = cx.host().requests::<Submit<Programs>>();
    assert_eq!(sent.last(), Some(&cancel));
    assert_eq!(sent.len(), 2);
    assert!(cx.find("apps-take-back").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("Add rank"), "{:?}", cx.texts());
}

#[test]
fn an_app_whose_block_has_come_waits_to_start_and_is_not_added_again() {
    let rank = offered("ducktape-industries/rank", &[], &[], false);
    let waiting = Waiting::new(RefCell::new(vec![Pending {
        height: HEIGHT,
        change: change(&rank, &[]).unwrap(),
        by: Some(21),
    }]));
    let me = Some(Holder::Account(21));
    let mut cx = opened_where(true, me.clone(), false, |cx| {
        programs_answer(cx, me, waiting);
    });
    cx.simulate_click("app-ducktape-industries/rank");
    cx.run_until_parked();
    for line in ["Adding", "Starts once the network is ready for it"] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    assert!(cx.find("apps-add").is_none(), "{:?}", cx.texts());
    assert!(cx.find("apps-take-back").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_app_added_with_a_need_lists_both_until_each_starts() {
    let mut cx = opened(true, Some(Holder::Account(21)), false);
    cx.simulate_click("app-ducktape-industries/town");
    cx.run_until_parked();
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    for line in [
        "Starts around 3:41 PM",
        "starts around 3:40 PM",
        "sessions summary",
    ] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert_eq!(cx.host().requests::<Submit<Valset>>().len(), 1);
    cx.simulate_click("app-sessions");
    cx.run_until_parked();
    for line in ["Starts around 3:40 PM", "starts around 3:41 PM"] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}
