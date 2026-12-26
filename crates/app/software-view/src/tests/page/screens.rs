//! The page drawn from its own code, for a person's eye: what came from a followed network, the one
//! vote for all of it, and each kind of pane, on a desktop and on a phone, light and dark.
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
        halos: vec![halo::Running {
            node: computers::node_key(5),
            runs: Open::of(&computers::runs(Some(computers::OLD_CORE + 1), 1).unwrap()),
        }],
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
        _ => sent(touch),
    };
    let presses: &[&str] = match state {
        "list" => &[],
        "core" => &["the-core"],
        "halo" => &["the-halo"],
        "app" | "left-out" => &["app-identity"],
        "all" => &["apps-update-all"],
        "in-a-vote" => &["the-core"],
        "app-in-a-vote" => &["app-identity"],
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

const SCREENS: [Screen; 15] = [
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
];

#[test]
fn export_software_screens() {
    export_screens(
        "SOFTWARE_SCREEN_EXPORT",
        "software-screens",
        &SCREENS,
        shown,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}

#[test]
fn every_screen_opens() {
    for screen in SCREENS {
        assert!(!shown(screen.state).texts().is_empty(), "{}", screen.name);
    }
}
