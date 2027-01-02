//! The page drawn from its own code, for a person's eye: what came from a followed network, the one
//! vote for all of it, each kind of pane, and the apps the network made itself, on a desktop and on a
//! phone, light and dark.
use view::testing::{Screen, export_screens};

use super::core::sent_core;
use super::releases::{RELEASE_RUNS, new_code, noted, on_release, web_app};
use super::*;

const READY: release::State = release::State::ReadyToSet;

fn sent(touch: bool) -> Network {
    let accounts = noted(3, new_code("identity", IDENTITY), "A name can be changed.");
    let crosspond = noted(
        4,
        new_code(CROSSPOND, NEW_CROSSPOND),
        "Links come back by themselves.",
    );
    let computers = Computers {
        validators: 4,
        nodes: vec![computers::runs(Some(computers::OLD_CORE), 1); 5],
        halos: vec![computers::halo(
            computers::node_key(5),
            computers::runs(Some(computers::OLD_CORE + 1), 1).unwrap(),
        )],
        ..Computers::default()
    };
    Network {
        needed: 3,
        offers: vec![offered(release::PROGRAM, "Releases", RELEASE_RUNS)],
        computers,
        touch,
        ..on_release(Releases {
            arrivals: vec![
                sent_core(READY, RUNNING, computers::NEW_CORE),
                noted(5, web_app(), "Pages open faster."),
                accounts,
                crosspond,
            ],
            ..Releases::default()
        })
    }
}

fn after_presses(network: Network, ids: &[&str]) -> TestAppContext {
    let mut cx = super::network(network);
    for id in ids {
        press(&mut cx, id);
    }
    cx
}

fn shown(state: &str) -> TestAppContext {
    let (touch, state) = match state.strip_prefix("phone-") {
        Some(state) => (true, state),
        None => (false, state),
    };
    let network = match state {
        "left-out" => Network {
            refused: vec![("identity", IDENTITY, "its code does not load")],
            touch,
            ..Network::default()
        },
        "own-add" | "own-adding" => Network {
            touch,
            ..own::with_gifts()
        },
        state if state.starts_with("own") => Network {
            touch,
            ..own::with_a_new_stock()
        },
        _ => sent(touch),
    };
    let presses: &[&str] = match state {
        "list" | "own-list" => &[],
        "core" => &["the-core"],
        "halo" => &["the-halo"],
        "app" | "left-out" => &["app-identity"],
        "all" => &["apps-update-all"],
        "in-a-vote" => &["the-core"],
        "app-in-a-vote" => &["app-identity"],
        "own" => &["app-cornershop/stock"],
        "own-file" => &["app-cornershop/stock", "apps-choose-file"],
        "own-anothers" => &["app-cornershop/shifts"],
        "own-add" => &["apps-add-own"],
        "own-adding" => &["apps-add-own", "apps-choose-file"],
        other => panic!("no screen {other}"),
    };
    let is_in_a_vote = state.ends_with("in-a-vote");
    let starts: &[&str] = match (is_in_a_vote, touch) {
        (false, _) => &[],
        (true, false) => &["apps-update-all", "apps-update-checked"],
        (true, true) => &[
            "apps-update-all",
            "apps-update-checked",
            "apps-app-page-back",
        ],
    };
    after_presses(network, &[starts, presses].concat())
}

const fn screen(name: &'static str, touch: bool, height: u32) -> Screen {
    let width = if touch { 390 } else { 960 };
    Screen {
        name,
        state: name,
        width,
        height,
        touch,
    }
}

const SCREENS: &[Screen] = &[
    screen("core", false, 780),
    screen("halo", false, 780),
    screen("app", false, 780),
    screen("left-out", false, 780),
    screen("all", false, 780),
    screen("in-a-vote", false, 780),
    screen("app-in-a-vote", false, 780),
    screen("phone-list", true, 844),
    screen("phone-core", true, 844),
    screen("phone-halo", true, 844),
    screen("phone-app", true, 844),
    screen("phone-left-out", true, 844),
    screen("phone-all", true, 844),
    screen("phone-in-a-vote", true, 844),
    screen("phone-app-in-a-vote", true, 844),
    screen("own", false, 780),
    screen("own-file", false, 780),
    screen("own-anothers", false, 780),
    screen("own-add", false, 780),
    screen("own-adding", false, 780),
    screen("phone-own-list", true, 844),
    screen("phone-own", true, 844),
    screen("phone-own-file", true, 844),
    screen("phone-own-add", true, 844),
    screen("phone-own-adding", true, 844),
];

#[test]
fn export_software_screens() {
    export_screens("software-screens", SCREENS, shown);
}

#[test]
fn every_screen_opens() {
    for screen in SCREENS {
        assert!(!shown(screen.state).texts().is_empty(), "{}", screen.name);
    }
}
