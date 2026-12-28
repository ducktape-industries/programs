//! Both screens drawn from their own code, for the design canvas and a person's eye: the lists and
//! each kind of pane on a desktop and on a phone, light and dark.
use programs::{Change, Entry, Step};
use valset::{Asked, Motion, Part, QueryPolicy, Setting, WebUpdate};
use view::testing::{Screen, TestAppContext, export_screens};

use super::host::*;
use super::passed;

const TWO_SECONDS: Motion = Motion::Setting(Setting::BlockTime { millis: 2000 });

fn network(touch: bool) -> Net {
    Net {
        releases: Some(Releases::follows_sealpond()),
        web: Some(Web::on()),
        has_a_logo: true,
        touch,
        ..Net::default()
    }
}

fn installs_by_itself(touch: bool) -> Net {
    let releases = Releases {
        follows: vec![follow(SEALPOND, true)],
        has_asked: true,
        may_update: Some(true),
        ..Releases::follows_sealpond()
    };
    Net {
        releases: Some(releases),
        ..network(touch)
    }
}

fn is_not_linked_yet(touch: bool) -> Net {
    let releases = Releases {
        wanted: vec![wanted(HARBOR, true)],
        linked: Some(Vec::new()),
        has_asked: true,
        may_update: Some(true),
        ..Releases::default()
    };
    Net {
        releases: Some(releases),
        ..network(touch)
    }
}

fn update() -> Motion {
    let step = |program: &str| Step {
        change: Change::Set(Entry {
            program: format!("ducktape-industries/{program}"),
            code: blob(9),
            params: Vec::new(),
        }),
        expected: Some(blob(1)),
        after: Vec::new(),
    };
    let programs = programs::Op::ScheduleTogether {
        blocks: 60,
        changes: ["chat", "files", "pages"].map(step).into(),
    };
    let web = WebUpdate {
        previous: None,
        archive: blob(8),
    };
    Motion::Together(vec![
        new_core(),
        Part::Web(web),
        part(abi::role::PROGRAMS, abi::encode(&programs)),
    ])
}

fn voting(touch: bool) -> Net {
    let update = update();
    let brings = "Pages open faster.\nVoice messages play while they download.";
    Net {
        waiting: vec![
            waits(&update, vec![node_key(1)]),
            waits(&TWO_SECONDS, vec![node_key(0), node_key(1)]),
        ],
        asked: vec![
            Asked {
                note: brings.into(),
                declined: vec![4],
                ..request(&update, 2, &[READER, 3, 5])
            },
            request(&TWO_SECONDS, READER, &[3, 4, 5]),
        ],
        ..network(touch)
    }
}

fn read_by(policy: QueryPolicy, touch: bool) -> Net {
    Net {
        protocol: CLOSED,
        reading: policy,
        ..network(touch)
    }
}

fn pressed(net: Net, id: &str) -> TestAppContext {
    let mut cx = settings(net);
    press(&mut cx, id);
    cx
}

fn shown(state: &str) -> TestAppContext {
    let (touch, state) = match state.strip_prefix("phone-") {
        Some(state) => (true, state),
        None => (false, state),
    };
    let to = |motion: &Motion| Net {
        route: Some(format!("vote/{}", id(motion))),
        ..voting(touch)
    };
    match state {
        "votes" => open(voting(touch)),
        "vote" => open(to(&update())),
        "own" => open(to(&TWO_SECONDS)),
        "left-out" => passed::in_part(touch),
        "none" => open(network(touch)),
        "settings" => settings(network(touch)),
        "start" => pressed(network(touch), "block-time"),
        "in-a-vote" => pressed(voting(touch), "block-time"),
        "follows" => pressed(network(touch), "updates-from"),
        "installs-by-itself" => pressed(installs_by_itself(touch), "updates-from"),
        "is-not-linked-yet" => pressed(is_not_linked_yet(touch), "updates-from"),
        "reading" => pressed(read_by(QueryPolicy::Signed, touch), "reading"),
        "only-people-here" => pressed(read_by(QueryPolicy::Closed, touch), "reading"),
        "web" => pressed(network(touch), "web-access"),
        other => panic!("no screen {other}"),
    }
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

const SCREENS: [Screen; 26] = [
    screen("vote", false, 780),
    screen("own", false, 780),
    screen("left-out", false, 780),
    screen("none", false, 780),
    screen("start", false, 780),
    screen("in-a-vote", false, 780),
    screen("follows", false, 780),
    screen("installs-by-itself", false, 780),
    screen("is-not-linked-yet", false, 780),
    screen("reading", false, 780),
    screen("only-people-here", false, 780),
    screen("web", false, 780),
    screen("phone-votes", true, 844),
    screen("phone-vote", true, 844),
    screen("phone-own", true, 844),
    screen("phone-left-out", true, 844),
    screen("phone-none", true, 844),
    screen("phone-settings", true, 844),
    screen("phone-start", true, 844),
    screen("phone-in-a-vote", true, 844),
    screen("phone-follows", true, 844),
    screen("phone-installs-by-itself", true, 844),
    screen("phone-is-not-linked-yet", true, 844),
    screen("phone-reading", true, 844),
    screen("phone-only-people-here", true, 844),
    screen("phone-web", true, 844),
];

#[test]
fn export_operations_screens() {
    export_screens(
        "OPERATIONS_SCREEN_EXPORT",
        "operations-screens",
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
