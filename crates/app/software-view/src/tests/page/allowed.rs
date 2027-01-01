//! What an app does on a node: the vote that updates one that may run on none allows it that, and what one
//! that may run on some still lacks is allowed by a vote of its own, once their owners let it.
use super::*;

const BEFORE: &[Capability] = &[Capability::Http, Capability::Submit];
const AFTER: &[Capability] = &[Capability::Http, Capability::Submit, Capability::Lane];
const GAINS: &[Capability] = &[Capability::Lane];
/// All the new code of Accounts does there.
const NEEDS: &[Capability] = &[Capability::Submit, Capability::Lane];
const LATER: &[Capability] = &[Capability::Submit, Capability::Other(200)];
const UNNAMED: &str = "It asks for something this page is too old to name, so it is neither allowed nor run from here.";
const NEWLY: &str = "Newly allowed on a computer";
const CONNECTS: &str = "Connect to other computers, and take connections from them";
const ON_PEOPLES_COMPUTERS: &str = "On people's computers";
const SEES_THE_SCREEN: &str = "See the screen (it runs without this too)";
const ON_A_NODE: &str = "apps-head-on-a-node";
const UP_TO_DATE: &str = "Up to date with what the connected computer offers.";

fn lets(program: &str, does: &[Capability]) -> halo::Op {
    halo::Op::Permit {
        program: program.into(),
        add: row(does),
        optional: Vec::new(),
    }
}

fn gains(program: &str) -> halo::Op {
    lets(program, GAINS)
}

/// The vote for `steps` that allows `op` for the new code of Accounts too.
fn with_accounts(op: halo::Op, steps: Vec<Step>) -> Motion {
    let update = Update {
        powers: [("identity".to_owned(), op)].into(),
        ..update(steps)
    };
    update.motion().unwrap()
}

/// Accounts may run on no node, and its new code needs one.
fn new_accounts_runs_on_nodes() -> Network {
    Network {
        takes_connections: vec![IDENTITY],
        ..Network::default()
    }
}

#[test]
fn an_update_that_brings_an_app_to_nodes_says_so_and_the_same_vote_allows_it() {
    let (mut cx, chain) = on_chain(new_accounts_runs_on_nodes());
    press(&mut cx, "app-identity");
    has_none(&cx, &["apps-allow"]);
    press(&mut cx, "apps-update");
    reads(&cx, &[NEWLY, CONNECTS]);
    press(&mut cx, "apps-update-checked");
    let motion = with_accounts(lets("identity", NEEDS), both());
    let note = "Let identity run on computers and there write to the workspace, signed as that computer, connect to other computers, and take connections from them.";
    assert_eq!(started(&cx), [(motion, note.to_owned())]);
    agreed(&mut cx, &chain);
    assert_eq!(chain.borrow().waiting.len(), 2, "{:?}", cx.texts());
    assert_eq!(chain.borrow().row("identity"), Some(row(NEEDS)));
}

#[test]
fn what_an_update_newly_allows_is_shown_where_another_it_needs_lands_already() {
    let crosspond = to(CROSSPOND, NEW_CROSSPOND, 6).change;
    let mut cx = network(Network {
        waiting: vec![to_come(crosspond, None)],
        ..new_accounts_runs_on_nodes()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    reads(&cx, &[NEWLY, CONNECTS]);
    press(&mut cx, "apps-update-checked");
    let goes = vec![after(&[CROSSPOND], to("identity", IDENTITY, 5))];
    assert_eq!(asked(&cx), [with_accounts(lets("identity", NEEDS), goes)]);
}

#[test]
fn a_vote_allows_nothing_the_check_did_not_show() {
    let (mut cx, chain) = on_chain(Network {
        rows: vec![("identity", row(AFTER))],
        ..new_accounts_runs_on_nodes()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    assert!(!cx.has_text(NEWLY), "{:?}", cx.texts());
    chain.borrow_mut().rows = Vec::new();
    press(&mut cx, "apps-update-checked");
    assert_eq!(asked(&cx), [vote(both())]);
}

#[test]
fn a_network_whose_program_for_its_computers_leaves_that_out_is_asked_for_the_new_code_alone() {
    let mut cx = network(Network {
        otherwise: takes_no_such_op,
        ..new_accounts_runs_on_nodes()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    press(&mut cx, "apps-update-checked");
    assert_eq!(asked(&cx), [vote(both())]);
}

#[test]
fn an_update_that_newly_does_what_this_page_cannot_name_goes_without_allowing_it() {
    for (is_said, rows) in [(true, Vec::new()), (false, vec![("identity", row(BEFORE))])] {
        let (mut cx, chain) = on_chain(Network {
            does: LATER.to_vec(),
            rows,
            ..new_accounts_runs_on_nodes()
        });
        let before = chain.borrow().row("identity");
        press(&mut cx, "app-identity");
        press(&mut cx, "apps-update");
        assert_eq!(cx.has_text(UNNAMED), is_said, "{:?}", cx.texts());
        press(&mut cx, "apps-update-checked");
        assert_eq!(asked(&cx), [vote(both())]);
        agreed(&mut cx, &chain);
        assert_eq!(chain.borrow().row("identity"), before);
    }
}

#[test]
fn an_update_lets_an_app_do_nothing_more_where_it_runs_and_that_waits_to_be_allowed() {
    for more in [Capability::Process, Capability::Lane] {
        let (mut cx, chain) = on_chain(Network {
            does: [BEFORE, &[more]].concat(),
            rows: vec![("identity", row(BEFORE))],
            ..new_accounts_runs_on_nodes()
        });
        press(&mut cx, "app-identity");
        press(&mut cx, "apps-update");
        assert!(!cx.has_text(NEWLY), "{:?}", cx.texts());
        press(&mut cx, "apps-update-checked");
        assert_eq!(asked(&cx), [vote(both())]);
        agreed(&mut cx, &chain);
        let at = chain.borrow().waiting[0].height;
        comes(&mut cx, &chain, at);
        cx.run_until_parked();
        assert_eq!(chain.borrow().row("identity"), Some(row(BEFORE)));
        reads(&cx, &["Not allowed on a computer yet"]);
        assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn a_running_app_still_waits_where_its_update_asks_for_nothing_more() {
    let (mut cx, chain) = on_chain(Network {
        takes_connections: vec![LIVE],
        rows: vec![
            ("identity", row(AFTER)),
            (CROSSPOND, row(BEFORE)),
            ("files", row(AFTER)),
        ],
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/crosspond");
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
    press(&mut cx, "apps-update");
    agreed(&mut cx, &chain);
    reads(
        &cx,
        &["Updates around 3:41 PM", "Not allowed on a computer yet"],
    );
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_apps_that_need_nothing_are_said_to_run_too_under_the_ones_that_wait() {
    let cx = network(Network {
        takes_connections: vec![LIVE],
        rows: vec![
            ("identity", row(AFTER)),
            (CROSSPOND, row(AFTER)),
            ("files", row(AFTER)),
        ],
        ..Network::default()
    });
    reads(&cx, &["New versions", "Also running"]);
}

pub(super) fn running_files_waits() -> Network {
    Network {
        takes_connections: vec![LIVE],
        rows: vec![
            ("identity", row(AFTER)),
            (CROSSPOND, row(AFTER)),
            ("files", row(BEFORE)),
        ],
        ..Network::default()
    }
}

const ONE_WAITS: &str = "3 apps run, 1 of them not allowed yet · 2 to add";

#[test]
fn an_app_that_waits_stands_among_those_that_do_from_the_first_the_list_is_seen() {
    let (mut cx, chain) = on_chain(Network {
        otherwise: |cx| cx.host().never::<Asked<Halo>>(),
        ..running_files_waits()
    });
    has_none(&cx, &["app-files"]);
    let does = Network::default().does;
    halo_answers(&cx, chain, vec![LIVE], (does, Vec::new()));
    cx.host().answer_held::<Asked<Halo>>();
    cx.run_until_parked();
    reads(&cx, &[ONE_WAITS, "Not allowed yet"]);
}

#[test]
fn a_list_kept_from_before_still_has_the_app_that_waits_where_it_stood() {
    let mut cx = network(running_files_waits());
    let left = cx.snapshot().unwrap();
    cx.host().never::<Asked<Halo>>();
    cx.restore::<Software>(&left).unwrap();
    cx.run_until_parked();
    reads(&cx, &[ONE_WAITS, "Not allowed yet"]);
}

#[test]
fn what_a_running_app_does_on_a_node_is_said_though_this_node_offers_no_such_app() {
    let apps = ["identity", CROSSPOND, "files", BOARD];
    let mut cx = network(Network {
        runs: [Network::default().runs, vec![(BOARD, 8)]].concat(),
        takes_connections: vec![LIVE],
        rows: apps.map(|app| (app, row(AFTER))).to_vec(),
        ..Network::default()
    });
    press(&mut cx, &format!("app-{BOARD}"));
    assert!(cx.find(ON_A_NODE).is_some(), "{:?}", cx.texts());
    reads(&cx, &[CONNECTS]);
}

#[test]
fn the_sidebar_name_of_an_unlisted_app_goes_with_its_address_from_search_to_the_vote() {
    let charts = "harbour-authority/heights";
    let tides = "harbour-authority/tide-watch";
    for (touch, width) in [(true, 390.), (false, 1440.)] {
        let mut cx = network(Network {
            touch,
            runs: vec![(charts, 5), (tides, 6)],
            ran: vec![(charts, WITH_CHARTS, LIVE), (tides, READS_TIDES, LIVE)],
            takes_connections: vec![WITH_CHARTS],
            rows: vec![(charts, row(BEFORE))],
            ..Network::default()
        });
        cx.simulate_resize(width, 844.);
        cx.run_until_parked();
        reads(
            &cx,
            &[
                "Charts",
                "Shows the tide.",
                "Tide watch",
                "Reads the harbour gauges.",
            ],
        );
        let row = cx.node("app-harbour-authority/heights");
        let cut = view::testing::cut(row, cx.styles());
        assert!(!cut.iter().any(|text| text == "Charts"), "{cut:?}");
        assert!(!says(&cx, "Ask it for a port"));
        types(&mut cx, "apps-search", "gauges");
        has_none(&cx, &["app-harbour-authority/heights"]);
        assert!(cx.find("app-harbour-authority/tide-watch").is_some());
        types(&mut cx, "apps-search", "charts");
        has_none(&cx, &["app-harbour-authority/tide-watch"]);
        press(&mut cx, "app-harbour-authority/heights");
        reads(&cx, &["Charts", charts, "Shows the tide."]);
        press(&mut cx, "apps-allow");
        let votes = started(&cx);
        assert_eq!(votes.len(), 1);
        assert_eq!(votes[0].0, computers_view::motion(&gains(charts)));
        let title = "Charts (harbour-authority/heights)";
        assert!(votes[0].1.starts_with(title), "{votes:?}");
    }
}

#[test]
fn a_running_app_that_lacks_something_on_a_node_is_allowed_by_a_vote_one_press_starts() {
    for touch in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            touch,
            ..running_files_waits()
        });
        reads(&cx, &[ONE_WAITS]);
        press(&mut cx, "app-files");
        reads(
            &cx,
            &["Not allowed yet", "Not allowed on a computer yet", CONNECTS],
        );
        press(&mut cx, "apps-allow");
        let motion = computers_view::motion(&gains("files"));
        let note = "Files runs already, and needs this to do its work.\nLet files run on computers and there connect to other computers, and take connections from them.";
        assert_eq!(started(&cx), [(motion, note.to_owned())]);
        reads(&cx, &["Waiting for approval", "0 of 1 approved"]);
        has_none(&cx, &["apps-allow"]);

        agreed(&mut cx, &chain);
        assert_eq!(chain.borrow().row("files"), Some(row(AFTER)));
        reads(
            &cx,
            &["Up to date with what the connected computer offers."],
        );
    }
}

#[test]
fn the_press_that_starts_a_vote_stays_pressed_until_the_vote_stands_there() {
    let (mut cx, chain) = on_chain(running_files_waits());
    press(&mut cx, "app-files");
    cx.host().never::<Submit<Valset>>();
    press(&mut cx, "apps-allow");
    assert!(is_busy(&cx, "apps-allow"), "{:?}", cx.texts());
    takes_submits(&cx, &chain);
    cx.host().never::<Asked<Valset>>();
    cx.host().answer_held::<Submit<Valset>>();
    cx.run_until_parked();
    assert_eq!(chain.borrow().asked.len(), 1);
    assert!(is_busy(&cx, "apps-allow"), "{:?}", cx.texts());
    valset_answers(&cx, chain);
    cx.host().answer_held::<Asked<Valset>>();
    cx.run_until_parked();
    reads(&cx, &["Waiting for approval", "0 of 1 approved"]);
    has_none(&cx, &["apps-allow"]);
}

#[test]
fn what_a_running_app_asks_for_on_a_node_is_said_once() {
    for is_allowed in [false, true] {
        let mut rows = vec![("identity", row(AFTER)), (CROSSPOND, row(AFTER))];
        rows.extend(is_allowed.then(|| ("files", row(AFTER))));
        let mut cx = network(Network {
            rows,
            ..running_files_waits()
        });
        press(&mut cx, "app-files");
        let texts = cx.texts();
        let said = texts.iter().filter(|text| *text == CONNECTS);
        assert_eq!(said.count(), 1, "{texts:?}");
        assert_eq!(cx.find(ON_A_NODE).is_some(), is_allowed, "{texts:?}");
        assert_eq!(cx.find("apps-allow").is_some(), !is_allowed, "{texts:?}");
    }
}

#[test]
fn what_a_running_app_does_its_work_without_is_offered_and_holds_nothing_up() {
    let (mut cx, chain) = on_chain(Network {
        works_without: vec![Capability::Screen],
        rows: vec![
            ("identity", row(AFTER)),
            (CROSSPOND, row(AFTER)),
            ("files", row(AFTER)),
        ],
        ..running_files_waits()
    });
    reads(&cx, &["3 apps run · 2 to add"]);
    assert!(!cx.has_text("Not allowed yet"), "{:?}", cx.texts());
    press(&mut cx, "app-files");
    reads(&cx, &[UP_TO_DATE, ON_PEOPLES_COMPUTERS]);
    let texts = cx.texts();
    let said = texts.iter().filter(|text| *text == SEES_THE_SCREEN);
    assert_eq!(said.count(), 2, "over the button and among all it asks for");
    has_none(&cx, &["apps-allow"]);
    press(&mut cx, "apps-by-itself");
    let op = halo::Op::Permit {
        program: "files".into(),
        add: Grants::default(),
        optional: vec![Capability::Screen],
    };
    let note = "Files runs already, and works without this.\nLet files, on a computer whose owner also allows it, see the screen.";
    assert_eq!(
        started(&cx),
        [(computers_view::motion(&op), note.to_owned())]
    );

    agreed(&mut cx, &chain);
    reads(&cx, &[UP_TO_DATE]);
    assert!(!cx.has_text(ON_PEOPLES_COMPUTERS), "{:?}", cx.texts());
}

#[test]
fn a_running_app_that_does_what_this_page_cannot_name_is_not_allowed_from_here() {
    let mut cx = network(Network {
        does: LATER.to_vec(),
        ..running_files_waits()
    });
    press(&mut cx, "app-files");
    reads(&cx, &["Not allowed on a computer yet", UNNAMED]);
    has_none(&cx, &["apps-allow"]);
}

#[test]
fn what_a_press_was_refused_for_stands_in_the_pane_it_was_pressed_in() {
    let mut cx = network(running_files_waits());
    let why = "request stands already";
    let refusal = format!("one {why}");
    cx.host().refuse::<Submit<Valset>>("wrong_state", &refusal);
    press(&mut cx, "app-files");
    press(&mut cx, "apps-allow");
    assert!(says(&cx, why), "{:?}", cx.texts());
    let felt = cx.host().requests::<view::methods::HostHaptic>();
    assert_eq!(felt, [view::methods::Haptic::Failed]);
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
    press(&mut cx, "app-identity");
    assert!(!says(&cx, why), "{:?}", cx.texts());
    press(&mut cx, "app-files");
    assert!(says(&cx, why), "{:?}", cx.texts());
}

#[test]
fn what_stopped_a_check_stands_in_the_pane_it_was_pressed_in_whatever_was_picked_meanwhile() {
    let mut cx = network(Network {
        holds_at_once: false,
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    press(&mut cx, "app-files");
    let puts = cx.host().stream::<OpPut>();
    let why = "the archive is gone";
    puts.end_refused("node_failed", why);
    cx.run_until_parked();
    assert!(!says(&cx, why), "{:?}", cx.texts());
    press(&mut cx, "app-identity");
    assert!(says(&cx, why), "{:?}", cx.texts());
}
