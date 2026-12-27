//! The node-less screen export for the design canvas: the desktop's and the phone's pages over
//! the seeded network with the guide, each light and dark (`FILES_SCREEN_EXPORT=<dir>`).
use view::testing::{Screen, export_screens};

use super::*;
use crate::finding::FIELD;

const fn screen(
    name: &'static str,
    state: &'static str,
    touch: bool,
    width: u32,
    height: u32,
) -> Screen {
    Screen {
        name,
        state,
        width,
        height,
        touch,
    }
}

const SCREENS: [Screen; 18] = [
    screen("desktop-open", "open", false, 1100, 760),
    screen("desktop-folder", "folder", false, 1100, 760),
    screen("desktop-file", "file", false, 1280, 800),
    screen("desktop-markdown", "markdown", false, 1280, 800),
    screen("desktop-history", "history", false, 1100, 760),
    screen("phone-open", "phone-open", true, 390, 844),
    screen("phone-folder", "phone-folder", true, 390, 844),
    screen("phone-file", "phone-file", true, 390, 844),
    screen("phone-markdown", "phone-markdown", true, 390, 844),
    screen("phone-history", "phone-history", true, 390, 844),
    screen("desktop-find", "find", false, 1280, 800),
    screen("desktop-found", "found", false, 1280, 800),
    screen(
        "desktop-found-everywhere",
        "found-everywhere",
        false,
        1280,
        800,
    ),
    screen("desktop-found-file", "found-file", false, 1280, 800),
    screen("desktop-found-none", "found-none", false, 1280, 800),
    screen("phone-find", "phone-find", true, 390, 844),
    screen("phone-found", "phone-found", true, 390, 844),
    screen("phone-found-none", "phone-found-none", true, 390, 844),
];

fn pressed(mut cx: TestAppContext, ids: &[&str]) -> TestAppContext {
    for id in ids {
        cx.simulate_click(id);
        cx.run_until_parked();
    }
    cx
}

fn finding(state: &str) -> Option<TestAppContext> {
    let (touch, state) = match state.strip_prefix("phone-") {
        Some(state) => (true, state),
        None => (false, state),
    };
    let typed = match state {
        "find" => "",
        "found" | "found-everywhere" | "found-file" => "1224",
        "found-none" => "invoice",
        _ => return None,
    };
    let net = finding::with_shots();
    let mut cx = opened_as(&net, net.session(), touch);
    if !touch {
        cx.simulate_resize(1280., 800.);
        cx.run_until_parked();
    }
    let mut cx = pressed(cx, &["files/place/shared", "files/entry/screens"]);
    if !typed.is_empty() {
        cx.simulate_input(FIELD, typed);
        cx.run_until_parked();
    }
    Some(match state {
        "found-everywhere" => pressed(cx, &["files/find/everywhere"]),
        "found-file" => pressed(cx, &[finding::A_SHOT]),
        _ => cx,
    })
}

fn open(state: &str) -> TestAppContext {
    if let Some(cx) = finding(state) {
        return cx;
    }
    let net = with_guide();
    let touch = state.starts_with("phone-");
    let mut cx = opened_as(&net, net.session(), touch);
    if !touch {
        cx.simulate_resize(1280., 800.);
        cx.run_until_parked();
    }
    let ids: &[&str] = match state {
        "open" | "phone-open" => &[],
        "folder" | "phone-folder" => &["files/place/home"],
        "file" | "phone-file" => &["files/place/home", "files/entry/notes.txt"],
        "markdown" | "phone-markdown" => &[
            "files/place/home",
            "files/entry/docs",
            "files/entry/guide.md",
        ],
        "history" => &["files/tab/history"],
        "phone-history" => &["files/place/history"],
        other => panic!("no screen named {other}"),
    };
    pressed(cx, ids)
}

#[test]
fn export_files_screens() {
    export_screens(
        "FILES_SCREEN_EXPORT",
        "files-screens",
        &SCREENS,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
