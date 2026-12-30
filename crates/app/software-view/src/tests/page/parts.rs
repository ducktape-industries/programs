//! The page where one of the parts it is made of cannot be read, or is read of a program that runs by
//! another name: what that costs, what stays, and what reads it again.
use super::allowed::running_files_waits;
use super::releases::{arrival, new_code, on_release, told, two_came};
use super::*;

const THEIR_RELEASE: &str = "mallard/release";
const ROOMS: &str = "x/rooms";

fn is_refused(cx: &TestAppContext, part: &str) -> bool {
    cx.find(&format!("{part}-refused")).is_some()
}

pub(super) fn is_read_again(cx: &TestAppContext, part: &str) -> bool {
    let retry = cx.interactivity(&format!("{part}-retry"));
    is_refused(cx, part) && retry.aria.busy && retry.on_click.is_none()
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
    reads(&cx, &["4 apps run · 2 to add"]);
    has_none(&cx, &["apps-update-all"]);
    press(&mut cx, "app-ducktape-industries/chat");
    assert!(cx.find("apps-add").is_some(), "{:?}", cx.texts());

    release_answers(&cx, chain);
    press(&mut cx, "apps-sent-retry");
    has_none(&cx, &["apps-sent-refused"]);
    reads(&cx, &["2 new versions"]);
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
    reads(&cx, &["2 new versions"]);

    release_answers(&cx, chain);
    press(&mut cx, "apps-followed-retry");
    has_none(&cx, &["apps-followed-refused"]);
    reads(&cx, &["2 new versions"]);
}

fn asks_for_both(cx: &mut TestAppContext) {
    press(cx, "apps-update-all");
    press(cx, "apps-update-checked");
    assert_eq!(asked(cx), [vote(both())]);
}

#[test]
fn what_came_goes_to_the_vote_while_what_the_node_offers_cannot_be_read() {
    let mut cx = network(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Tells<tells::Catalog>>("internal", "the node is busy");
        },
        ..on_release(two_came())
    });
    assert!(is_refused(&cx, "apps-offered"), "{:?}", cx.texts());
    reads(&cx, &["2 new versions"]);
    has_none(&cx, &["app-ducktape-industries/chat"]);
    asks_for_both(&mut cx);

    catalog(&cx, [NEW_PROGRAMS, NEEDS_NEWER, NEEDS_NEWER], Vec::new());
    press(&mut cx, "apps-offered-retry");
    has_none(&cx, &["apps-offered-refused"]);
    let chat = cx.find("app-ducktape-industries/chat");
    assert!(chat.is_some(), "{:?}", cx.texts());
}

#[test]
fn what_the_node_offers_is_read_by_itself_once_the_node_is_up() {
    let mut cx = network(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Tells<tells::Catalog>>(refusal::RPC_CLIENT, "no node was reached");
        },
        ..on_release(two_came())
    });
    assert!(is_refused(&cx, "apps-offered"), "{:?}", cx.texts());
    catalog(&cx, [NEW_PROGRAMS, NEEDS_NEWER, NEEDS_NEWER], Vec::new());
    for at in [HEIGHT + 1, HEIGHT + 2] {
        hears_of(&mut cx, at);
    }
    has_none(&cx, &["apps-offered-refused"]);
    let chat = cx.find("app-ducktape-industries/chat");
    assert!(chat.is_some(), "{:?}", cx.texts());
}

#[test]
fn what_the_node_does_not_tell_this_reader_is_said_with_nothing_to_try_again() {
    let (cx, _) = on_chain(Network {
        otherwise: |cx| {
            let (host, code) = (cx.host(), "unauthorized");
            host.refuse::<Tells<tells::Catalog>>(code, "not from this address");
            host.refuse::<Tells<tells::Pack>>(code, "not from this address");
            host.refuse::<Tells<tells::Core>>(code, "not from this address");
        },
        ..Network::default()
    });
    has_none(&cx, &["apps-offered-refused", "apps-core-refused"]);
    reads(
        &cx,
        &[
            "This node does not say what apps it offers.",
            "This node does not say whether this is the newest version.",
        ],
    );
    assert!(cx.find("app-identity").is_some(), "{:?}", cx.texts());
}

#[test]
fn what_came_goes_to_the_vote_from_a_node_that_offers_no_app() {
    let mut cx = network(Network {
        otherwise: |cx| {
            cx.host().handle::<Tells<tells::Catalog>>(|_| {
                let offered = Vec::new();
                Ok(CatalogPage {
                    offered,
                    next: None,
                })
            });
        },
        ..on_release(two_came())
    });
    reads(
        &cx,
        &[
            "The node this app is connected to offers no apps.",
            "2 new versions",
        ],
    );
    asks_for_both(&mut cx);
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
    reads(&cx, &["3 apps run · 2 to add", "Not checked"]);
    for app in ["app-identity", "app-ducktape-industries/chat"] {
        press(&mut cx, app);
        has_none(&cx, &["apps-update", "apps-update-all", "apps-add"]);
    }

    valset_answers(&cx, chain);
    press(&mut cx, "apps-planned-retry");
    has_none(&cx, &["apps-planned-refused"]);
    reads(&cx, &["2 new versions"]);
}

#[test]
fn a_part_tried_again_keeps_its_words_until_it_is_read_or_refused_once_more() {
    let mut cx = network(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Asked<Valset>>("internal", "valset is behind");
        },
        ..Network::default()
    });
    cx.host().never::<Asked<Valset>>();
    press(&mut cx, "apps-planned-retry");
    assert!(is_read_again(&cx, "apps-planned"), "{:?}", cx.texts());
    assert!(cx.find("app-identity").is_some(), "{:?}", cx.texts());

    cx.host()
        .refuse::<Asked<Valset>>("internal", "valset is behind");
    cx.host().answer_held::<Asked<Valset>>();
    cx.run_until_parked();
    assert!(is_refused(&cx, "apps-planned"), "{:?}", cx.texts());
    assert!(!is_read_again(&cx, "apps-planned"), "{:?}", cx.texts());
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

        valset_answers(&cx, chain);
        let retry = match touch {
            true => "apps-plan-retry",
            false => "apps-planned-retry",
        };
        press(&mut cx, retry);
        has_none(&cx, &["apps-plan-refused", "apps-planned-refused"]);
        assert!(cx.find("apps-update").is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn what_is_read_of_an_app_by_itself_stands_under_what_is_known_already_and_all_at_once() {
    let (mut cx, chain) = on_chain(running_files_waits());
    let does = Network::default().does;
    for app in ["app-files", "app-identity"] {
        cx.host().never::<Asked<Halo>>();
        press(&mut cx, app);
        assert!(cx.find("apps-node-reading").is_some(), "{:?}", cx.texts());
        has_none(&cx, &["apps-code"]);
        halo_answers(
            &cx,
            chain.clone(),
            vec![LIVE],
            (does.clone(), Vec::new()),
            Vec::new(),
        );
        cx.host().answer_held::<Asked<Halo>>();
        cx.run_until_parked();
        has_none(&cx, &["apps-node-reading"]);
        assert!(cx.find("apps-code").is_some(), "{:?}", cx.texts());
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
    for part in ["apps-node", "apps-nodes"] {
        press(&mut cx, &format!("{part}-retry"));
        assert!(is_read_again(&cx, part), "{part}: {:?}", cx.texts());
    }

    let does = Network::default().does;
    halo_answers(&cx, chain, vec![LIVE], (does, Vec::new()), Vec::new());
    cx.host().answer_held::<Asked<Halo>>();
    cx.run_until_parked();
    has_none(&cx, &["apps-node-refused", "apps-nodes-refused"]);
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
    has_none(&cx, &["app-identity"]);

    programs_answer(&cx, chain);
    press(&mut cx, "apps-retry");
    reads(&cx, &["2 new versions"]);
    has_none(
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
fn what_the_node_offers_is_read_again_as_the_page_comes_back_into_sight_and_not_as_what_runs_changes()
 {
    let (mut cx, chain) = on_chain(Network::default());
    let asked = |cx: &TestAppContext| {
        let apps = cx.host().requests::<Tells<tells::Catalog>>().len();
        (apps, cx.host().requests::<Tells<tells::Core>>().len())
    };
    let before = asked(&cx);
    let mut held = chain.borrow_mut();
    held.runs.retain(|runs| runs.program != "files");
    drop(held);
    let moved = cx.host().stand::<Programs>().moved();
    assert!(!moved.is_empty());
    cx.run_until_parked();
    reads(&cx, &["2 apps run · 3 to add"]);
    assert_eq!(asked(&cx).0, before.0);
    let before = asked(&cx);

    let rooms = offered(ROOMS, "Rooms", LIVE);
    catalog(&cx, [NEW_PROGRAMS, IDENTITY, NEW_CROSSPOND], vec![rooms]);
    let sight = cx.host().stream::<HostVisible>();
    for (is_in_sight, reads) in [(true, 0), (false, 0), (true, 1), (true, 1)] {
        sight.send(is_in_sight);
        cx.run_until_parked();
        assert_eq!(asked(&cx), (before.0 + reads, before.1 + reads));
    }
    assert!(cx.find("app-x/rooms").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_core_that_cannot_be_read_costs_its_own_pane_until_it_is_tried_again() {
    let (mut cx, chain) = on_chain(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Asked<Halo>>("internal", "halo is behind");
        },
        ..Network::default()
    });
    assert!(is_refused(&cx, "apps-core"), "{:?}", cx.texts());
    reads(&cx, &["Not read", "2 new versions"]);

    let does = Network::default().does;
    halo_answers(&cx, chain, Vec::new(), (does, Vec::new()), Vec::new());
    press(&mut cx, "apps-core-retry");
    has_none(&cx, &["apps-core-refused"]);
    reads(&cx, &["Every validator runs the newest version."]);
}

#[test]
fn a_new_version_that_is_being_brought_here_is_stopped_alone_and_can_be_brought_again() {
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
    let mut cx = network(on_release(being_fetched(READER)));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-stop-fetching");
    let stopped = release::Op::Withdraw { arrival: 1 };
    assert_eq!(told(&cx), std::slice::from_ref(&stopped));
    reads(&cx, &["Fetching"]);
    has_none(&cx, &["apps-stop-fetching", "apps-update"]);
    press(&mut cx, "apps-fetch");
    assert_eq!(told(&cx), [stopped, release::Op::Go { arrival: 1 }]);

    let mut cx = network(on_release(being_fetched(15)));
    press(&mut cx, "app-identity");
    has_none(&cx, &["apps-stop-fetching"]);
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
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-fetch");
    let sent = cx.host().requests::<NamedSubmit>().into_iter();
    let sent = sent.filter(|sent| sent.target == THEIR_RELEASE);
    let sent: Vec<release::Op> = sent.map(|sent| abi::decode(&sent.body).unwrap()).collect();
    assert_eq!(sent, [release::Op::Go { arrival: 1 }]);
}
