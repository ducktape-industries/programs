//! The compute view's screens for the design canvas: the board, refused and empty on a desktop,
//! a phone going from the board to a provider to a run, and a provider's History with kept beats.
use super::*;
use view::testing::{Screen, export_screens};

fn pressed(mut cx: TestAppContext, ids: &[&str]) -> TestAppContext {
    for id in ids {
        cx.simulate_click(id);
        cx.run_until_parked();
    }
    cx
}

fn beats(from: u64, to: u64, points: u64) -> Vec<resources::Logged> {
    let gib = 1u64 << 30;
    (0..points)
        .map(|index| {
            let height = from + (to - from) * index / points;
            let wave = (index * 7 + index / 3) % 11;
            let readings = [
                ("node.lat-build-1.cpu_used_m", 6_000 + wave * 3_500),
                ("node.lat-build-1.cpu_m", 64_000),
                ("node.lat-build-1.memory_used", (40 + wave * 6) * gib),
                ("node.lat-build-1.memory", 256 * gib),
                ("node.lat-build-1.disk_used", (300 + index % 40) * gib),
                ("node.lat-build-1.disk", 800 * gib),
                (
                    "node.lat-build-1.network_received",
                    height * 1_000 + index * index * 2_000,
                ),
                (
                    "node.lat-build-1.network_sent",
                    height * 250 + index * index * 500,
                ),
                ("run.41.1.cpu_used_m", 3_000 + wave * 400),
                ("run.41.1.node.lat-build-1", 1),
                ("run.42.1.cpu_used_m", 1_000 + (10 - wave) * 300),
                ("run.42.1.node.lat-build-1", 1),
            ];
            resources::Logged {
                height,
                time: height * 1_000,
                free: 0,
                readings: readings
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect(),
            }
        })
        .collect()
}

fn laid(mut cx: TestAppContext, width: f32) -> TestAppContext {
    for chart in ["cpu", "memory", "storage", "runs", "network"] {
        let sensor = format!("history-{chart}-sensor");
        if cx.find(&sensor).is_some() {
            cx.simulate_bounds(&sensor, (0., 0.), (width, 118.));
        }
    }
    cx.run_until_parked();
    cx
}

fn charted(touch: bool) -> TestAppContext {
    let runs = three();
    let held: Vec<Ran> = runs
        .iter()
        .filter(|run| run.ended.is_none())
        .cloned()
        .collect();
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<Resources>>(move |query| match query {
            Query::Offers { .. } => Ok(Reply::Offers(PageResponse {
                height: 1_000_000,
                items: vec![offer("lat1", OfferState::Ready)],
                next: None,
            })),
            Query::Beats {
                from, to, points, ..
            } => Ok(Reply::Beats(beats(from, to, points))),
            other => answer(other, false, &runs, &held),
        });
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(CARD.as_bytes().to_vec())));
    cx.open::<Compute>();
    cx.simulate_touch(touch);
    cx.run_until_parked();
    if !touch {
        cx.simulate_click("runs-all");
        cx.run_until_parked();
    }
    cx
}

fn open(state: &str) -> TestAppContext {
    match state {
        "board" => opened(false),
        "history" => laid(charted(false), 380.),
        "phone-history" => laid(pressed(charted(true), &["offer-69-lat1"]), 330.),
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
    tall(name, state, touch, width, height)
}

const fn tall(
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

const SCREENS: [Screen; 8] = [
    screen("desktop-board", "board", false),
    screen("desktop-refused", "refused", false),
    screen("desktop-empty", "empty", false),
    screen("phone-board", "phone-board", true),
    screen("phone-provider", "phone-provider", true),
    screen("phone-run", "phone-run", true),
    tall("desktop-history", "history", false, 1280, 1700),
    tall("phone-history", "phone-history", true, 390, 2400),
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
