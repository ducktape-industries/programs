//! The node-less screen export for the design canvas: the desktop's and the phone's pages over
//! the seeded network with the guide, each light and dark (`FILES_SCREEN_EXPORT=<dir>`).
use view::testing::{Screen, export_screens};

use super::*;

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

const SCREENS: [Screen; 10] = [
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
];

fn pressed(mut cx: TestAppContext, ids: &[&str]) -> TestAppContext {
    for id in ids {
        cx.simulate_click(id);
        cx.run_until_parked();
    }
    cx
}

fn open(state: &str) -> TestAppContext {
    let net = with_guide();
    let touch = state.starts_with("phone-");
    let mut cx = opened_as(&net, net.session(), touch);
    if !touch {
        cx.simulate_resize(1280., 800.);
        cx.run_until_parked();
    }
    let ids: &[&str] = match state {
        "open" | "phone-open" => &[],
        "folder" => &["files/side/home"],
        "file" => &["files/side/home", "files/entry/notes.txt"],
        "markdown" => &[
            "files/side/home",
            "files/entry/docs",
            "files/entry/guide.md",
        ],
        "history" => &["files/side/history"],
        "phone-folder" => &["files/place/home"],
        "phone-file" => &["files/place/home", "files/entry/notes.txt"],
        "phone-markdown" => &[
            "files/place/home",
            "files/entry/docs",
            "files/entry/guide.md",
        ],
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
