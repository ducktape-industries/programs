//! The compute view's screens for the design canvas: the board, refused and empty on a desktop, and
//! a phone going from the board to a node to a run.
use super::*;
use view::testing::{Screen, export_screens};

fn pressed(mut cx: TestAppContext, ids: &[&str]) -> TestAppContext {
    for id in ids {
        cx.simulate_click(id);
        cx.run_until_parked();
    }
    cx
}

/// Run 41 on its page as it ends.
fn ended(mut cx: TestAppContext, ids: &[&str]) -> TestAppContext {
    stands(&mut cx, &[(1, &[41]), (2, &[])], &[]);
    let mut cx = pressed(cx, ids);
    stands(&mut cx, &[(1, &[]), (2, &[])], &[]);
    cx
}

fn open(state: &str) -> TestAppContext {
    let offer = format!("offer-{SHORT}");
    match state {
        "board" => opened(false),
        "run" => pressed(opened(false), &["run-41"]),
        "ended" => ended(opened(false), &["run-41"]),
        "refused" => {
            let mut cx = TestAppContext::new();
            named(&cx);
            cx.host()
                .refuse::<Asked<compute::Compute>>("unavailable", "The node is away.");
            cx.open::<Compute>();
            cx.run_until_parked();
            cx
        }
        "empty" => opened_with(false, false, false),
        "phone-board" => opened_with(false, true, true),
        "phone-node" => pressed(opened_with(false, true, true), &[&offer]),
        "phone-run" => pressed(opened_with(false, true, true), &[&offer, "run-41"]),
        "phone-ended" => {
            let ids = ["offer-01010101", "run-41"];
            ended(opened_with(false, true, true), &ids)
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
    screen("desktop-board", "board", false),
    screen("desktop-run", "run", false),
    screen("desktop-ended", "ended", false),
    screen("desktop-refused", "refused", false),
    screen("desktop-empty", "empty", false),
    screen("phone-board", "phone-board", true),
    screen("phone-node", "phone-node", true),
    screen("phone-run", "phone-run", true),
    screen("phone-ended", "phone-ended", true),
];

#[test]
fn export_compute_screens() {
    export_screens(
        "COMPUTE_SCREEN_EXPORT",
        "compute-screens",
        &SCREENS,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
