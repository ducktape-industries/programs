//! The page where one of the parts it is made of cannot be read, or is read of a program that runs by
//! another name: what that costs, what stays, and what reads it again.
use super::releases::{AT, arrival, new_code, on_release, told, two_came, votes};
use super::*;

const THEIR_RELEASE: &str = "mallard/release";
const ROOMS: &str = "x/rooms";

fn is_refused(cx: &TestAppContext, part: &str) -> bool {
    cx.find(&format!("{part}-refused")).is_some()
}

fn shows_none(cx: &TestAppContext, ids: &[&str]) {
    for id in ids {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
}

#[test]
fn what_others_sent_that_cannot_be_read_costs_only_itself_until_it_is_tried_again() {
    let (mut cx, chain) = on_chain(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Asked<Release>>("internal", "release is behind");
        },
        ..on_release(two_came())
    });
    assert!(is_refused(&cx, "apps-sent"), "{:?}", cx.texts());
    reads(&cx, &["3 running · 2 to add · you hold a validator vote"]);
    shows_none(&cx, &["apps-update-all"]);
    press(&mut cx, "app-ducktape-industries/chat");
    assert!(cx.find("apps-add").is_some(), "{:?}", cx.texts());

    release_answers(&cx, chain);
    press(&mut cx, "apps-sent-retry");
    shows_none(&cx, &["apps-sent-refused"]);
    reads(&cx, &["Update all · 2"]);
}

#[test]
fn whose_updates_come_that_cannot_be_read_costs_only_their_names() {
    let (mut cx, chain) = on_chain(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Asked<Crosspond>>("internal", "crosspond is behind");
        },
        ..on_release(two_came())
    });
    assert!(is_refused(&cx, "apps-followed"), "{:?}", cx.texts());
    reads(&cx, &["Update all · 2"]);

    release_answers(&cx, chain);
    press(&mut cx, "apps-followed-retry");
    shows_none(&cx, &["apps-followed-refused"]);
    reads(&cx, &["Update all · 2"]);
}

fn puts_on_both(cx: &mut TestAppContext) {
    press(cx, "apps-update-all");
    let both = [
        over("identity", IDENTITY, 5, AT),
        over(CROSSPOND, NEW_CROSSPOND, 6, AT),
    ];
    assert_eq!(votes(cx), both.map(|update| voted(&update)));
}

#[test]
fn what_came_is_put_on_while_what_the_node_offers_cannot_be_read() {
    let mut cx = network(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<ChainCatalog>("internal", "the node is busy");
        },
        ..on_release(two_came())
    });
    assert!(is_refused(&cx, "apps-offered"), "{:?}", cx.texts());
    reads(
        &cx,
        &["2 updates · you hold a validator vote", "Update all · 2"],
    );
    shows_none(&cx, &["app-files"]);
    puts_on_both(&mut cx);

    catalog(&cx, NEEDS_NEWER, NEEDS_NEWER, Vec::new());
    press(&mut cx, "apps-offered-retry");
    shows_none(&cx, &["apps-offered-refused"]);
    assert!(cx.find("app-files").is_some(), "{:?}", cx.texts());
}

#[test]
fn what_came_is_put_on_from_a_node_that_offers_no_app() {
    let mut cx = network(Network {
        otherwise: |cx| {
            cx.host()
                .handle::<ChainCatalog>(|_| Ok(CatalogPage::default()));
        },
        ..on_release(two_came())
    });
    reads(
        &cx,
        &[
            "The node this app is connected to offers no apps.",
            "Update all · 2",
        ],
    );
    assert!(!cx.has_text("No catalog here"), "{:?}", cx.texts());
    puts_on_both(&mut cx);
}

#[test]
fn without_what_is_planned_the_apps_stay_listed_and_none_is_changed_from_here() {
    let (mut cx, chain) = on_chain(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Asked<Valset>>("internal", "valset is behind");
        },
        ..Network::default()
    });
    assert!(is_refused(&cx, "apps-planned"), "{:?}", cx.texts());
    reads(&cx, &["3 running · 2 to add", "Not checked"]);
    for app in ["app-identity", "app-ducktape-industries/chat"] {
        press(&mut cx, app);
        shows_none(&cx, &["apps-update", "apps-update-all", "apps-add"]);
    }

    let bulks = Version::Bulk as u64;
    valset_answers(&cx, bulks, true, 1, Vec::new(), chain);
    press(&mut cx, "apps-planned-retry");
    shows_none(&cx, &["apps-planned-refused"]);
    reads(&cx, &["Update all · 2"]);
}

#[test]
fn a_part_tried_again_says_it_is_being_read_until_it_is_refused_once_more() {
    let mut cx = network(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Asked<Valset>>("internal", "valset is behind");
        },
        ..Network::default()
    });
    cx.host().never::<Asked<Valset>>();
    press(&mut cx, "apps-planned-retry");
    assert!(
        cx.find("apps-planned-reading").is_some(),
        "{:?}",
        cx.texts()
    );
    shows_none(&cx, &["apps-planned-refused"]);
    assert!(cx.find("app-identity").is_some(), "{:?}", cx.texts());

    cx.host()
        .refuse::<Asked<Valset>>("internal", "valset is behind");
    cx.host().answer_held::<Asked<Valset>>();
    cx.run_until_parked();
    assert!(is_refused(&cx, "apps-planned"), "{:?}", cx.texts());
    shows_none(&cx, &["apps-planned-reading"]);
}

#[test]
fn an_app_on_a_page_of_its_own_is_read_again_from_that_page() {
    for touch in [true, false] {
        let (mut cx, chain) = on_chain(Network {
            touch,
            otherwise: |cx| {
                cx.host()
                    .refuse::<Asked<Valset>>("internal", "valset is behind");
            },
            ..Network::default()
        });
        press(&mut cx, "app-identity");
        assert_eq!(is_refused(&cx, "apps-plan"), touch, "{:?}", cx.texts());
        assert_eq!(is_refused(&cx, "apps-planned"), !touch, "{:?}", cx.texts());

        let bulks = Version::Bulk as u64;
        valset_answers(&cx, bulks, true, 1, Vec::new(), chain);
        let retry = match touch {
            true => "apps-plan-retry",
            false => "apps-planned-retry",
        };
        press(&mut cx, retry);
        shows_none(&cx, &["apps-plan-refused", "apps-planned-refused"]);
        assert!(cx.find("apps-update").is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn what_an_app_does_on_a_node_is_read_again_where_it_could_not_be_read() {
    let (mut cx, chain) = on_chain(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Asked<Halo>>("internal", "halo is behind");
        },
        ..running_files_waits()
    });
    press(&mut cx, "app-files");
    for part in ["apps-nodes", "apps-node"] {
        assert!(is_refused(&cx, part), "{part}: {:?}", cx.texts());
    }
    cx.host().never::<Asked<Halo>>();
    press(&mut cx, "apps-node-retry");
    assert!(cx.find("apps-node-reading").is_some(), "{:?}", cx.texts());

    let does = Network::default().does;
    halo_answers(&cx, chain, vec![LIVE], does);
    cx.host().answer_held::<Asked<Halo>>();
    cx.run_until_parked();
    shows_none(&cx, &["apps-node-refused", "apps-node-reading"]);
    press(&mut cx, "apps-nodes-retry");
    shows_none(&cx, &["apps-nodes-refused"]);
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
}

#[test]
fn what_runs_that_cannot_be_read_leaves_no_list_until_it_is_tried_again() {
    let (mut cx, chain) = on_chain(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Asked<Programs>>("internal", "programs is behind");
        },
        ..Network::default()
    });
    assert!(is_refused(&cx, "apps"), "{:?}", cx.texts());
    shows_none(&cx, &["app-identity"]);

    programs_answer(&cx, Rc::new(Cell::new(HEIGHT)), Vec::new(), chain);
    press(&mut cx, "apps-retry");
    reads(&cx, &["Update all · 2"]);
    shows_none(
        &cx,
        &[
            "apps-refused",
            "apps-offered-refused",
            "apps-sent-refused",
            "apps-planned-refused",
        ],
    );
}

#[test]
fn what_the_node_offers_is_read_again_as_the_link_comes_back_and_not_as_what_runs_changes() {
    let (mut cx, chain) = on_chain(Network::default());
    let asked = |cx: &TestAppContext| cx.host().requests::<ChainCatalog>().len();
    let before = asked(&cx);
    let mut held = chain.borrow_mut();
    held.runs.retain(|runs| runs.program != "files");
    drop(held);
    let moved = cx.host().stand::<Programs>().moved();
    assert!(!moved.is_empty());
    cx.run_until_parked();
    reads(
        &cx,
        &["2 running · 3 to add · 2 updates · you hold a validator vote"],
    );
    assert_eq!(asked(&cx), before);

    let rooms = offered(ROOMS, "Rooms", LIVE);
    catalog(&cx, IDENTITY, NEW_CROSSPOND, vec![rooms]);
    let sessions = cx.host().stream::<HostSession>();
    for connected in [false, true] {
        sessions.send(Session {
            connected,
            ..seated()
        });
        cx.run_until_parked();
    }
    assert_eq!(asked(&cx), before + 1);
    assert!(cx.find("app-x/rooms").is_some(), "{:?}", cx.texts());
}

#[test]
fn one_update_that_is_being_fetched_is_stopped_alone_and_can_be_fetched_again() {
    let being_fetched = |ring| Releases {
        arrivals: vec![
            arrival(
                1,
                new_code("identity", IDENTITY),
                release::State::Requesting,
            ),
            arrival(
                2,
                new_code(CROSSPOND, NEW_CROSSPOND),
                release::State::Requesting,
            ),
        ],
        ring,
        ..Releases::default()
    };
    let mut cx = network(on_release(being_fetched(21)));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-stop-fetching");
    let stopped = release::Op::Withdraw { arrival: 1 };
    assert_eq!(told(&cx), vec![stopped.clone()]);
    reads(&cx, &["Fetching", "Update all · 1"]);
    shows_none(&cx, &["apps-stop-fetching"]);
    press(&mut cx, "apps-update");
    assert_eq!(told(&cx), vec![stopped, release::Op::Go { arrival: 1 }]);

    let mut cx = network(Network {
        voice: false,
        ..on_release(being_fetched(15))
    });
    press(&mut cx, "app-identity");
    shows_none(&cx, &["apps-stop-fetching"]);
}

#[test]
fn release_is_asked_and_told_by_its_role_whatever_name_it_runs_by() {
    let failed = release::State::Failed {
        why: "the link was away".into(),
    };
    let mut cx = network(Network {
        runs: vec![
            ("identity", 5),
            (CROSSPOND, 6),
            ("files", 7),
            (THEIR_RELEASE, 8),
        ],
        ..on_release(Releases {
            program: THEIR_RELEASE,
            arrivals: vec![arrival(1, new_code("identity", IDENTITY), failed)],
            ..Releases::default()
        })
    });
    press(&mut cx, "apps-update-all");
    let sent = cx.host().requests::<NamedSubmit>().into_iter();
    let sent = sent.filter(|sent| sent.target == THEIR_RELEASE);
    let sent: Vec<release::Op> = sent.map(|sent| abi::decode(&sent.body).unwrap()).collect();
    assert_eq!(sent, vec![release::Op::Go { arrival: 1 }]);
}
