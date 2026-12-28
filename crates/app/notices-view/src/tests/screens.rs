//! The list under the bell and in a phone's tab, on a team's morning, with a room's talk in one line
//! and unfolded, read to its end and empty, for the design canvas.
use view::Tint;
use view::testing::{Screen, export_screens};

use super::*;

fn of(program: &str, icon: &str, tint: Tint, notice: HeldNotice) -> HeldNotice {
    HeldNotice {
        name: program.into(),
        icon: format!("icons/{icon}.svg"),
        tint,
        ..notice
    }
}

fn said(id: u64, title: &str, body: &str, ago: u64) -> HeldNotice {
    HeldNotice {
        body: body.into(),
        ..notice(id, title, NOON - ago)
    }
}

fn a_morning() -> Vec<HeldNotice> {
    vec![
        of(
            "Chat",
            "messages-square",
            Tint::Blue,
            HeldNotice {
                count: 3,
                ..said(
                    6,
                    "Grace in #release",
                    "Shall we cut it this afternoon?",
                    140,
                )
            },
        ),
        of(
            "Tasks",
            "list-checks",
            Tint::Green,
            said(
                5,
                "Reviewer waits for your answer",
                "Which of the two drawings do we build?",
                22 * 60,
            ),
        ),
        of(
            "Pages",
            "file-text",
            Tint::Amber,
            read(said(
                4,
                "Ada commented on Spring roadmap",
                "The dates look right to me now.",
                3 * HOUR,
            )),
        ),
        of(
            "Forge",
            "hammer",
            Tint::Orange,
            read(said(
                3,
                "Change 1204 landed",
                "Keep a room's place as it is renamed",
                26 * HOUR,
            )),
        ),
        of(
            "Files",
            "folder",
            Tint::Amber,
            read(said(2, "Kevin shared Brand kit", "", 50 * HOUR)),
        ),
    ]
}

/// A morning on which three wrote in one room.
fn a_talk() -> Vec<HeldNotice> {
    let wrote = |id, body, ago| HeldNotice {
        item: "general-id".into(),
        item_title: "#general".into(),
        ..said(id, "#general", body, ago)
    };
    let talk = [
        wrote(9, "Mina: the build is green again", 2 * 60),
        wrote(8, "Theo replied: I can take the release", 14 * 60),
        read(wrote(7, "Ada replied: which branch?", 31 * 60)),
    ];
    let talk = talk.map(|notice| of("Chat", "messages-square", Tint::Blue, notice));
    talk.into_iter()
        .chain(a_morning().into_iter().skip(1))
        .collect()
}

fn drawn(state: &str) -> TestAppContext {
    let rows = match state {
        "talk" | "talk-open" | "phone-talk" | "phone-talk-open" => a_talk(),
        "empty" | "phone-empty" => Vec::new(),
        "read" => a_morning().into_iter().map(read).collect(),
        _ => a_morning(),
    };
    let unfolds = |mut cx: TestAppContext| {
        if state.ends_with("-open") {
            cx.simulate_click("notice-fold-9");
            cx.run_until_parked();
        }
        cx
    };
    if !state.starts_with("phone") {
        return unfolds(under_the_bell(&rows).0);
    }
    let (mut cx, device) = opened();
    device.framing.send(Framing::default());
    device.session.send(Session {
        connected: true,
        chain_id: "duckpond#725bcad1".into(),
        ..Session::default()
    });
    device.says(&mut cx, &rows, &[]);
    unfolds(cx)
}

const fn bell(name: &'static str, state: &'static str) -> Screen {
    Screen {
        name,
        state,
        width: 400,
        height: 560,
        touch: false,
    }
}

const fn phone(name: &'static str, state: &'static str, width: u32) -> Screen {
    Screen {
        name,
        state,
        width,
        height: 760,
        touch: true,
    }
}

const SCREENS: [Screen; 10] = [
    bell("bell", "morning"),
    bell("bell-talk", "talk"),
    bell("bell-talk-open", "talk-open"),
    bell("bell-read", "read"),
    bell("bell-empty", "empty"),
    phone("phone", "phone", 390),
    phone("phone-talk", "phone-talk", 390),
    phone("phone-talk-open", "phone-talk-open", 390),
    phone("phone-narrow", "phone", 320),
    phone("phone-empty", "phone-empty", 390),
];

#[test]
fn the_design_canvas_shows_the_list_under_the_bell_and_on_a_phone() {
    export_screens(
        "NOTICES_SCREEN_EXPORT",
        "notices",
        &SCREENS,
        drawn,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
