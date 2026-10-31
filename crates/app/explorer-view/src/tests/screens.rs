//! The explorer's screens for the design canvas: its overview, each tab, a block and a
//! transaction, and loading, on a desktop, and its overview on a phone.
use super::*;
use view::testing::{Screen, export_screens};

fn pressed(ids: &[&str]) -> TestAppContext {
    let (mut cx, _) = ready();
    for id in ids {
        cx.simulate_click(id);
        cx.run_until_parked();
    }
    cx
}

fn open(state: &str) -> TestAppContext {
    match state {
        "overview" => pressed(&[]),
        "blocks" => pressed(&["explorer-tab-blocks"]),
        "block" => pressed(&["explorer-block-11"]),
        "tx" => pressed(&["explorer-block-11", "explorer-tx-11-0"]),
        "transactions" => pressed(&["explorer-tab-transactions"]),
        "accounts" => pressed(&["explorer-tab-accounts"]),
        "programs" => pressed(&["explorer-tab-programs"]),
        "loading" => {
            let mut cx = TestAppContext::new();
            quiet_host(&cx);
            cx.open::<Explorer>();
            cx.run_until_parked();
            cx
        }
        other => panic!("no screen {other}"),
    }
}

const fn screen(name: &'static str, state: &'static str, touch: bool) -> Screen {
    let (width, height) = if touch { (390, 844) } else { (1100, 680) };
    Screen {
        name,
        state,
        width,
        height,
        touch,
    }
}

const SCREENS: [Screen; 9] = [
    screen("desktop-overview", "overview", false),
    screen("desktop-blocks", "blocks", false),
    screen("desktop-block", "block", false),
    screen("desktop-tx", "tx", false),
    screen("desktop-transactions", "transactions", false),
    screen("desktop-accounts", "accounts", false),
    screen("desktop-programs", "programs", false),
    screen("desktop-loading", "loading", false),
    screen("phone-overview", "overview", true),
];

#[test]
fn export_explorer_screens() {
    export_screens(
        "EXPLORER_SCREEN_EXPORT",
        "explorer-screens",
        &SCREENS,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
