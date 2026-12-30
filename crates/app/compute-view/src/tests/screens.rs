//! The compute view's screens for the design canvas: the board, what is in use of a computer against a
//! limit and without one, refused and empty on a desktop, and a phone going from the board to a computer
//! to a run.
use super::measured::{in_use, kept, limited, press, read_on, seen};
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

/// A day that begins quiet, breaks off for a while and grows busy.
fn a_day() -> Vec<Option<u64>> {
    let busy = |at: u64| 900 + (at * 7919) % 900;
    let of = |at: u64| match at {
        0..90 => Some(0),
        90..150 => Some(busy(at) / 2),
        150..180 => None,
        _ => Some(busy(at)),
    };
    (0..288).map(of).collect()
}

/// The charts, drawn as wide as their plots stand.
fn drawn(mut cx: TestAppContext, ids: &[&str]) -> TestAppContext {
    kept(&cx, a_day());
    read_on(&mut cx, 1);
    for id in ids {
        press(&mut cx, id);
    }
    for kind in ["cpus", "memory", "disk"] {
        let sensor = format!("used-{kind}-sensor");
        cx.simulate_bounds(&sensor, (0., 0.), (170., 96.));
    }
    cx.run_until_parked();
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
        "used" => drawn(limited(false), &[]),
        "no-limit" => drawn(seen(Share::default(), in_use(), false), &[]),
        "unkept" => limited(false),
        "ran-out" => pressed(limited(false), &["run-40"]),
        "phone-used" => drawn(limited(true), &[&offer]),
        "phone-ran-out" => pressed(limited(true), &[&offer, "run-40"]),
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

/// As high as all that is in use of a computer stands, so that a still shows it to its end.
const fn whole(name: &'static str, state: &'static str, touch: bool) -> Screen {
    Screen {
        height: if touch { 1500 } else { 900 },
        ..screen(name, state, touch)
    }
}

const SCREENS: [Screen; 15] = [
    screen("desktop-board", "board", false),
    screen("desktop-run", "run", false),
    screen("desktop-ended", "ended", false),
    screen("desktop-refused", "refused", false),
    screen("desktop-empty", "empty", false),
    whole("desktop-used", "used", false),
    whole("desktop-no-limit", "no-limit", false),
    whole("desktop-unkept", "unkept", false),
    screen("desktop-ran-out", "ran-out", false),
    whole("phone-used", "phone-used", true),
    screen("phone-ran-out", "phone-ran-out", true),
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
