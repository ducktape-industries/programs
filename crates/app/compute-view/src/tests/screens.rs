//! The compute view's screens for the design canvas: the board, refused and empty on a desktop,
//! and a phone going from the board to a provider to a run.
use super::*;
use view::testing::{Screen, export_screens};

fn pressed(mut cx: TestAppContext, ids: &[&str]) -> TestAppContext {
    for id in ids {
        cx.simulate_click(id);
        cx.run_until_parked();
    }
    cx
}

fn open(state: &str) -> TestAppContext {
    match state {
        "board" => opened(false),
        "refused" => {
            let mut cx = TestAppContext::new();
            named(&cx);
            cx.host()
                .refuse::<Asked<Resources>>("unavailable", "The node is away.");
            cx.open::<Compute>();
            cx.run_until_parked();
            cx
        }
        "empty" => {
            let mut cx = TestAppContext::new();
            cx.host().handle::<Asked<Resources>>(|query| match query {
                Query::Offers { .. } => Ok(offers(vec![offer("old", OfferState::Gone)], false)),
                other => panic!("a gone offer is not read further: {other:?}"),
            });
            cx.open::<Compute>();
            cx.run_until_parked();
            cx
        }
        "phone-board" => opened_with(false, three(), true),
        "phone-provider" => pressed(opened_with(false, three(), true), &["offer-69-lat1"]),
        "phone-run" => pressed(
            opened_with(false, three(), true),
            &["offer-69-lat1", "run-41-1"],
        ),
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

const SCREENS: [Screen; 6] = [
    screen("desktop-board", "board", false),
    screen("desktop-refused", "refused", false),
    screen("desktop-empty", "empty", false),
    screen("phone-board", "phone-board", true),
    screen("phone-provider", "phone-provider", true),
    screen("phone-run", "phone-run", true),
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
