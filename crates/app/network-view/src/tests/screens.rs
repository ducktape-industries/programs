//! Network settings drawn from its own code, for the design canvas and a person's eye: the list and
//! each kind of pane on a desktop and on a phone, light and dark.
use valset::protocol::{Away, Failed, Turns};
use valset::{Motion, Setting};
use view::testing::{Screen, TestAppContext, export_screens};

use super::host::*;
use super::software::{first_jump, hears_no_node, offered_core, rules_beside_a_core};

const TWO_SECONDS: Motion = Motion::Setting(Setting::BlockTime { millis: 2000 });

fn network(touch: bool) -> Net {
    Net {
        core: Software {
            nodes: vec![runs(Some(NEW_CORE), 2); 11],
            voted: Some(core(NEW_CORE)),
            ..Software::default()
        },
        releases: Some(Releases::follows_sealpond()),
        web: Some(Web::on()),
        has_a_logo: true,
        touch,
        ..Net::default()
    }
}

fn agrees(touch: bool) -> Net {
    Net {
        waiting: vec![waits(&TWO_SECONDS, vec![node_key(1), node_key(2)])],
        ..network(touch)
    }
}

fn moves(touch: bool, turns: Turns, moved: usize) -> Net {
    let mut nodes = vec![runs(Some(NEW_CORE), 2); moved];
    nodes.resize(11, runs(Some(OLD_CORE), 1));
    Net {
        protocol: RUNNING,
        core: Software {
            nodes,
            voted: Some(core(NEW_CORE)),
            turns: Some(turns),
            ..Software::default()
        },
        ..network(touch)
    }
}

fn turns() -> Turns {
    Turns {
        decision: DECISIONS,
        version: RUNNING,
        signed: false,
        failed: None,
        away: Vec::new(),
        source: None,
    }
}

fn follows() -> Turns {
    Turns {
        signed: true,
        away: vec![Away {
            key: node_key(4),
            decision: DECISIONS,
        }],
        ..turns()
    }
}

fn fails() -> Turns {
    Turns {
        failed: Some(Failed {
            key: node_key(0),
            why: "it ended before it signed".into(),
        }),
        ..turns()
    }
}

fn updates(net: Net) -> Net {
    let nodes = vec![runs(Some(OLD_CORE), 1); net.validators + net.residents];
    Net {
        core: Software {
            nodes,
            ..Software::default()
        },
        ..net
    }
}

fn asked(mut net: Net) -> Net {
    net.asks(&offered_core(), String::new());
    net
}

fn decided_alone(touch: bool) -> Net {
    let Net {
        validators,
        residents,
        needed,
        ..
    } = Net::alone();
    Net {
        validators,
        residents,
        needed,
        ..network(touch)
    }
}

fn vouches(touch: bool) -> Net {
    let motion = Motion::UpgradeVouched(first_jump());
    Net {
        validators: 4,
        needed: 3,
        waiting: vec![waits(&motion, vec![node_key(3)])],
        touch,
        ..hears_no_node(vec![7; 32])
    }
}

fn pressed(net: Net, id: &str) -> TestAppContext {
    let mut cx = open(net);
    press(&mut cx, id);
    cx
}

fn shown(state: &str) -> TestAppContext {
    let (touch, state) = match state.strip_prefix("phone-") {
        Some(state) => (true, state),
        None => (false, state),
    };
    match state {
        "list" => open(network(touch)),
        "software" => pressed(network(touch), "software"),
        "propose" => pressed(network(touch), "block-time"),
        "agree" => pressed(agrees(touch), "block-time"),
        "moving" => pressed(moves(touch, follows(), 4), "software"),
        "update" => pressed(updates(network(touch)), "software"),
        "asked" => pressed(asked(updates(network(touch))), "software"),
        "asked-one" => pressed(asked(updates(decided_alone(touch))), "software"),
        "beside" => pressed(rules_beside_a_core(updates(network(touch))), "software"),
        "failed" => pressed(moves(touch, fails(), 0), "software"),
        "command" => pressed(vouches(touch), "software"),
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

const SCREENS: [Screen; 21] = [
    screen("software", false, 760),
    screen("propose", false, 760),
    screen("agree", false, 760),
    screen("moving", false, 760),
    screen("update", false, 760),
    screen("asked", false, 760),
    screen("asked-one", false, 760),
    screen("beside", false, 760),
    screen("failed", false, 760),
    screen("command", false, 760),
    screen("phone-list", true, 844),
    screen("phone-software", true, 844),
    screen("phone-propose", true, 844),
    screen("phone-agree", true, 844),
    screen("phone-moving", true, 844),
    screen("phone-update", true, 844),
    screen("phone-asked", true, 844),
    screen("phone-asked-one", true, 844),
    screen("phone-beside", true, 844),
    screen("phone-failed", true, 844),
    screen("phone-command", true, 844),
];

#[test]
fn export_network_settings_screens() {
    export_screens(
        "NETWORK_SCREEN_EXPORT",
        "network-screens",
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
