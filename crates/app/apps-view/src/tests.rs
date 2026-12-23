use halo::Capability;
use halo_contract::Contract as Halo;
use programs::{Holder, Programs};
use schedule_view::{PAGE, adds as change};
use valset::{Motion, Valset};
use view::methods::catalog::{CatalogCode, CatalogPage, CatalogPut, Offered};
use view::methods::{
    BlobSection, ChainCatalog, ChainStatus, HostSession, NodeStatus, OpCatalogPut, Sectioned,
    Session, Submit,
};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;

use super::*;
use ::program::requires;

const KEY: &str = "ab";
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
        offered("ducktape-industries/wake", &[], &[], false),
    ]
}

#[test]
fn an_app_is_added_with_the_needs_it_finds_missing_in_catalog_order() {
    let catalog = [
        offered("sessions", &[], &["sessions"], false),
        offered("ducktape-industries/town", &["sessions"], &[], false),
        offered("actions", &["actions-pods"], &[], false),
        offered("actions-pods", &["actions"], &[], false),
    ];
    let ids =
        |added: Vec<&Offered>| -> Vec<String> { added.iter().map(|app| app.id.clone()).collect() };
    let added = adding(&catalog, &[], "ducktape-industries/town").unwrap();
    assert_eq!(ids(added), ["sessions", "ducktape-industries/town"]);
    let running = ["sessions".to_owned()];
    let added = adding(&catalog, &running, "ducktape-industries/town").unwrap();
    assert_eq!(ids(added), ["ducktape-industries/town"]);
    let added = adding(&catalog, &[], "actions-pods").unwrap();
    assert_eq!(ids(added), ["actions", "actions-pods"]);
    assert!(adding(&catalog, &[], "board").is_none());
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
    cx.host().handle::<OpCatalogPut>(|_| Ok(()));
    cx.host().handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: 10,
                programs: vec![programs::Entry {
                    program: "chat".into(),
                    code: abi::BlobId::Sha256([1; 32]),
                    params: Vec::new(),
                }],
                views: Vec::new(),
            },
            programs::Query::Scheduled { .. } => {
                programs::Reply::Scheduled(programs::PageResponse {
                    height: 10,
                    items: Vec::new(),
                    next: None,
                })
            }
            programs::Query::Owner(name) => programs::Reply::Owner {
                height: 10,
                holder: (name == "sessions").then_some(Holder::Vote),
            },
            programs::Query::Namespace(_) => programs::Reply::Namespace {
                height: 10,
                holder: namespace.clone(),
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<Asked<Valset>>(move |query| {
        Ok(match query {
            valset::Query::Voices { .. } => valset::Reply::Voices(match voices {
                true => vec![vec![9; 32]],
                false => Vec::new(),
            }),
            valset::Query::Motions { .. } => valset::Reply::Motions {
                needed: 1,
                page: valset::PageResponse {
                    height: 10,
                    items: Vec::new(),
                    next: None,
                },
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    hosting(cx, Hosting::default());
    cx.host()
        .handle::<BlobSection>(|_| Ok(Some(Sectioned { section: None })));
    cx.host().handle::<ChainStatus>(|_| {
        Ok(NodeStatus {
            identity: HERE.to_vec(),
            ..NodeStatus::default()
        })
    });
    cx.host()
        .handle::<Submit<Halo>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<Submit<Programs>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<Submit<Valset>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<ChainTx>(|_| Ok(Some(vote_result(Outcome::Applied { output: vec![] }))));
}

#[derive(Clone, Default)]
struct Hosting {
    chat: Option<Vec<Capability>>,
    wake: Option<Vec<Capability>>,
    takes: Vec<Capability>,
    chain_places: bool,
    slot: Option<Vec<u64>>,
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
            "ducktape-industries/wake" => hosting.wake.clone()?,
            _ => return None,
        };
        Some(halo::Grants {
            grants,
            targets: vec!["blobs".into()],
        })
    };
    let on_a_slot = hosting.slot.is_some();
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
                nodes: (owner == 21).then(|| node.clone()).into_iter().collect(),
                next: None,
            },
            Query::Hosting { .. } => Reply::Hosting(Some(halo::Hosting {
                node: node.clone(),
                chain_places: hosting.chain_places,
                allowed: hosting.takes.clone(),
                takes: hosting.takes.clone(),
            })),
            Query::Terms { .. } => Reply::Terms(Some(halo::Terms {
                callers: hosting.slot.clone(),
                ..halo::Terms::default()
            })),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().stand::<halo::Contract>().moved();
}

fn chat_on_a_node(voices: bool, on: Hosting, touch: bool) -> TestAppContext {
    let mut cx = opened(voices, Some(Holder::Account(21)), false);
    hosting(&cx, on);
    cx.simulate_touch(touch);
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
fn an_app_that_asks_for_what_the_node_does_not_take_has_no_button() {
    let on = Hosting {
        chat: Some(vec![Capability::Submit, Capability::Screen]),
        takes: CALLS_OUT.to_vec(),
        ..Hosting::default()
    };
    let cx = chat_on_a_node(false, on, false);
    let refused = "Your node does not allow this app to see the screen.";
    assert!(cx.has_text(refused), "{:?}", cx.texts());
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
        programs: Vec::new(),
        halo: Some(requires::StatedHalo {
            grants: CALLS_OUT.to_vec(),
            targets: vec!["blobs".into()],
            optional: vec![Capability::Screen],
        }),
    };
    cx.host().handle::<BlobSection>(move |asked| {
        assert_eq!(asked.name, requires::SECTION);
        Ok(Some(Sectioned {
            section: Some(requires::write(&stated)),
        }))
    });
}

fn voted_to_add_wake(on: Hosting) -> Vec<valset::Op> {
    let mut cx = opened(true, Some(Holder::Account(21)), false);
    hosting(&cx, on);
    states_calling_out_and_the_screen(&cx);
    cx.simulate_click("app-ducktape-industries/wake");
    cx.run_until_parked();
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    cx.host().requests::<Submit<Valset>>()
}

fn rows_voted(program: &str) -> [valset::Op; 2] {
    let rows = [
        halo::Op::Grants {
            program: program.to_owned(),
            grants: Some(halo::Grants {
                grants: CALLS_OUT.to_vec(),
                targets: vec!["blobs".into()],
            }),
        },
        halo::Op::Optional {
            program: program.to_owned(),
            grants: vec![Capability::Screen],
        },
    ];
    rows.map(|row| valset::Op::Vote(hosting_view::motion(&row)))
}

#[test]
fn an_app_that_runs_is_allowed_from_here_what_its_code_states_and_the_network_lacks() {
    let rows = rows_voted("chat");
    let before = Some(CALLS_OUT.to_vec());
    let cases = [
        (
            None,
            "The validators' vote has not allowed it on a node here yet.",
            &rows[..],
        ),
        (
            before,
            "The validators' vote has not allowed all of this here yet.",
            &rows[1..],
        ),
    ];
    for (chat, why, voted) in cases {
        let on = Hosting {
            chat,
            takes: CALLS_OUT.to_vec(),
            ..Hosting::default()
        };
        for votes in [false, true] {
            let mut cx = opened(votes, Some(Holder::Account(21)), false);
            hosting(&cx, on.clone());
            states_calling_out_and_the_screen(&cx);
            cx.simulate_click("app-chat");
            cx.run_until_parked();
            let screen = "See the screen, only where its owner also allows it";
            assert!(cx.has_text(screen), "{:?}", cx.texts());
            assert!(cx.has_text(why), "{:?}", cx.texts());
            assert_eq!(cx.find("on-node-allow").is_some(), votes);
            if votes {
                cx.simulate_click("on-node-allow");
                cx.run_until_parked();
                assert_eq!(cx.host().requests::<Submit<Valset>>(), voted);
            }
        }
    }
}

#[test]
fn an_app_added_is_first_voted_each_row_its_code_states_that_the_network_lacks() {
    let voted = rows_voted("ducktape-industries/wake");
    assert_eq!(voted_to_add_wake(Hosting::default()), voted);
    let granted = Hosting {
        wake: Some(CALLS_OUT.to_vec()),
        ..Hosting::default()
    };
    assert_eq!(voted_to_add_wake(granted), voted[1..]);
}

fn vote_result(change: Outcome) -> Located {
    let reply = Receipt {
        program: valset::PROGRAM.into(),
        outcome: Outcome::Applied { output: vec![] },
        events: vec![],
        nested: vec![],
    };
    let role = Receipt {
        program: programs::PROGRAM.into(),
        outcome: change,
        ..reply.clone()
    };
    let vote = Receipt {
        program: valset::PROGRAM.into(),
        outcome: Outcome::Applied {
            output: abi::encode(&valset::Voted::Enacted),
        },
        events: vec![],
        nested: vec![role, reply],
    };
    Located {
        tx: Tx {
            target: valset::PROGRAM.into(),
            receipt: Some(vote),
            ..Tx::default()
        },
        ..Located::default()
    }
}

#[test]
fn a_refused_dependency_stops_the_install_and_reports_the_programs_reason() {
    let mut cx = opened(true, Some(Holder::Account(21)), false);
    cx.host().handle::<ChainTx>(|_| {
        Ok(Some(vote_result(Outcome::Rejected(Error::new(
            "changed",
            "code moved",
        )))))
    });
    cx.simulate_click("app-ducktape-industries/town");
    cx.run_until_parked();
    cx.simulate_click("apps-add");
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    assert!(cx.texts().iter().any(|text| text.contains("code moved")));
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
    let wake = offered("ducktape-industries/wake", &[], &[], false);
    assert_eq!(
        added_by_name(None, "ducktape-industries/wake"),
        vec![op(change(&wake).unwrap(), Way::Held)]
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
        cx.simulate_click("app-ducktape-industries/wake");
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
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    node(&cx, voices, namespace);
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
    assert!(cx.has_text("Add sessions"), "{:?}", cx.texts());
    cx.simulate_click("app-ducktape-industries/town");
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
    let code = CatalogCode {
        code: format!("sha256:{}", "07".repeat(32)),
        len: 9,
    };
    let put = CatalogPut {
        codes: vec![code.clone(), code],
    };
    assert_eq!(cx.host().requests::<OpCatalogPut>(), vec![put]);
    let town = offered("ducktape-industries/town", &["sessions"], &[], false);
    let sessions = offered("sessions", &[], &["sessions"], false);
    assert_eq!(
        cx.host().requests::<Submit<Programs>>(),
        vec![op(change(&town).unwrap(), Way::Held)]
    );
    let voted = valset::Op::Vote(Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&op(change(&sessions).unwrap(), Way::Vote)),
    });
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![voted]);
    let asked = cx.host().requests::<ChainCatalog>();
    assert!(asked.iter().all(|ask| ask.limit == PAGE), "{asked:?}");
}

#[test]
fn a_reader_who_holds_neither_name_nor_vote_reads_whose_it_is_to_add() {
    let cx = opened(false, Some(Holder::Account(99)), false);
    assert!(cx.has_text("Not you"), "{:?}", cx.texts());
    assert!(cx.find("apps-add").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_phone_opens_an_app_on_its_own_page_and_comes_back() {
    let mut cx = opened(true, Some(Holder::Account(21)), true);
    assert!(cx.find("apps-detail").is_none(), "{:?}", cx.texts());
    cx.simulate_click("app-ducktape-industries/wake");
    cx.run_until_parked();
    assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("Add wake"), "{:?}", cx.texts());
}
