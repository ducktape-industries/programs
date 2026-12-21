use programs::{Holder, Programs};
use release::Release;
use valset::{Motion, Valset};
use view::methods::catalog::{CatalogCode, CatalogPage, CatalogPut, Offered};
use view::methods::{ChainCatalog, HostSession, OpCatalogPut, Session, Submit};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;

use super::*;

const KEY: &str = "ab";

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

#[test]
fn a_role_app_is_published_a_view_set_as_a_view_and_the_rest_set() {
    let code = abi::BlobId::Sha256([7; 32]);
    let role = change(&offered("sessions", &[], &["sessions"], false)).unwrap();
    let Change::Publish { entry, roles } = role else {
        panic!("{role:?}");
    };
    assert_eq!(
        (entry.code, entry.params, roles),
        (code, vec![1, 2], vec!["sessions".to_owned()])
    );
    let view = change(&offered("explorer", &[], &[], true)).unwrap();
    assert_eq!(
        view,
        Change::SetView(programs::View {
            name: "explorer".into(),
            view: code
        })
    );
    let set = change(&offered("ducktape-industries/town", &[], &[], false)).unwrap();
    assert!(matches!(set, Change::Set(entry) if entry.program == "ducktape-industries/town"));
    let mut unnamed = offered("town", &[], &[], false);
    unnamed.code = "md5:00".into();
    assert_eq!(change(&unnamed), None);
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
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| match query {
            identity::Query::OfKey { key } if key == [5; 32] => {
                Ok(identity::Reply::Number(Some(21)))
            }
            _ => Ok(identity::Reply::Number(None)),
        });
    cx.host()
        .handle::<Submit<Programs>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<Submit<Valset>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<ChainTx>(|_| Ok(Some(vote_result(Outcome::Applied { output: vec![] }))));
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
fn a_name_a_key_holds_is_the_account_that_key_acts_as() {
    let wake = offered("ducktape-industries/wake", &[], &[], false);
    let ours = Some(Holder::Key(vec![5; 32]));
    assert_eq!(
        added_by_name(ours, "ducktape-industries/wake"),
        vec![op(change(&wake).unwrap(), Way::Held)]
    );
    let cx = opened(false, Some(Holder::Key(vec![6; 32])), false);
    let mut cx = cx;
    cx.simulate_click("app-ducktape-industries/wake");
    cx.run_until_parked();
    assert!(cx.find("apps-add").is_none(), "{:?}", cx.texts());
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

fn released(n: u64, app: &str, state: release::State) -> release::Arrival {
    release::Arrival {
        n,
        link: 3,
        released: release::Released {
            channel: "stable".into(),
            n: 40 + n,
            what: release::What::Program {
                name: app.into(),
                code: release::Code {
                    blob: abi::BlobId::Sha256([7; 32]),
                    len: 9,
                },
                params: release::Params::Kept,
            },
            note: format!("{app} keeps a draft per thread."),
            source: None,
            tag: None,
        },
        height: 9,
        fetches: Vec::new(),
        state,
        revision: 1,
    }
}

fn with_updates(cx: &TestAppContext, ring: u64) {
    cx.host().handle::<Asked<Programs>>(move |query| {
        let entry = |program: &str| programs::Entry {
            program: program.into(),
            code: abi::BlobId::Sha256([1; 32]),
            params: Vec::new(),
        };
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: 10,
                programs: vec![
                    entry("chat"),
                    entry("ducktape-industries/wake"),
                    entry(release::PROGRAM),
                ],
                views: Vec::new(),
            },
            programs::Query::Scheduled { .. } => {
                programs::Reply::Scheduled(programs::PageResponse {
                    height: 10,
                    items: Vec::new(),
                    next: None,
                })
            }
            programs::Query::Owner(_) => programs::Reply::Owner {
                height: 10,
                holder: Some(Holder::Account(99)),
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<Asked<Release>>(move |query| {
        let release::Query::Latest { asker, .. } = query else {
            panic!("unexpected release query: {query:?}");
        };
        let gives_go = asker == Some(ring);
        let newest = |arrival: release::Arrival, waits_for_go| release::Newest {
            arrival,
            waits_for_go,
            gives_go,
        };
        Ok(release::Reply::Latest(release::PageResponse {
            height: 10,
            items: vec![
                newest(released(1, "chat", release::State::Announced), true),
                newest(
                    released(
                        2,
                        "ducktape-industries/wake",
                        release::State::Review {
                            why: "! op::Remind: a field moved".into(),
                            over: abi::BlobId::Sha256([1; 32]),
                        },
                    ),
                    false,
                ),
            ],
            next: None,
        }))
    });
    let pages = std::sync::atomic::AtomicU64::new(0);
    cx.host().handle::<Submit<Release>>(move |_| {
        let page = pages.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let next = (page == 0).then(|| "program:chat".to_owned());
        Ok(view::testing::applied(abi::encode(&next)))
    });
}

fn opened_with_updates(ring: u64, touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    node(&cx, false, None);
    with_updates(&cx, ring);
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
fn update_all_says_go_page_by_page_and_leaves_the_update_in_review_to_its_agent() {
    for touch in [false, true] {
        let mut cx = opened_with_updates(21, touch);
        for line in [
            "Update",
            "In review",
            "Update all · 1",
            "1 update breaks what runs now, so an agent reviews it first.",
        ] {
            assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
        }
        cx.simulate_click("apps-update-all");
        cx.run_until_parked();
        assert_eq!(
            cx.host().requests::<Submit<Release>>(),
            vec![
                release::Op::GoLatest { after: None },
                release::Op::GoLatest {
                    after: Some("program:chat".into())
                },
            ]
        );
    }
}

#[test]
fn an_update_shows_its_release_and_where_it_stands_beside_the_app() {
    let mut cx = opened_with_updates(21, false);
    cx.simulate_click("app-ducktape-industries/wake");
    cx.run_until_parked();
    for line in [
        "Updating wake",
        "ducktape-industries/wake keeps a draft per thread.",
        "stable · release 42",
        "held for an agent's review, not applied: ! op::Remind: a field moved",
    ] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

#[test]
fn a_reader_the_release_channel_does_not_tell_reads_whose_updates_they_are() {
    let cx = opened_with_updates(15, false);
    assert!(cx.find("apps-update-all").is_none(), "{:?}", cx.texts());
    assert!(
        cx.has_text(
            "Updates are applied by the account the release channel tells, or by whoever holds release's name."
        ),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_network_that_runs_no_release_shows_no_updates() {
    let cx = opened(true, Some(Holder::Account(21)), false);
    assert!(cx.find("apps-update-all").is_none(), "{:?}", cx.texts());
    assert!(cx.host().requests::<Asked<Release>>().is_empty());
}
