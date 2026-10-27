use resources::{
    AssignState, Assignment, BeatRow, Isolation, KindRow, KindSpec, Offer as Offered, OfferId,
    OfferRow, OfferRule, OfferState, OfferView, Outcome, PageResponse, Query, Reach, Reason,
    Record, Reply, Run as Ran, Terms,
};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;

use super::*;

fn lat() -> OfferId {
    OfferId {
        provider: 69,
        name: "lat1".into(),
    }
}

fn kind(name: &str) -> KindRow {
    let spec = KindSpec {
        meters: Vec::new(),
        slot: "one pod".into(),
        lapse: None,
        notary: None,
        walk: 4,
    };
    KindRow {
        name: name.into(),
        owner: 17,
        spec,
        registered: 1,
    }
}

fn kinds(more: bool) -> Reply {
    Reply::Kinds(PageResponse {
        height: 100,
        items: vec![kind("compute")],
        next: more.then(|| vec![1]),
    })
}

fn offer(name: &str, state: OfferState) -> OfferView {
    sized(name, state, 1)
}

fn sized(name: &str, state: OfferState, capacity: u64) -> OfferView {
    let offer = Offered {
        name: name.into(),
        kind: "compute".into(),
        labels: Vec::new(),
        capacity,
        reach: Reach::Egress {
            service: "pods-lat".into(),
            node: Vec::new(),
        },
        terms: Terms {
            serves: None,
            notarizes: false,
        },
        isolation: Isolation::Container,
    };
    let row = OfferRow {
        provider: 69,
        offer,
        state,
        busy: 2,
        idle_since: None,
        since: 1,
    };
    let gib = 1u64 << 30;
    let readings = [
        ("node.lat-build-1.cpu_used_m", 12_500),
        ("node.lat-build-1.cpu_m", 64_000),
        ("node.lat-build-1.memory_used", 32 * gib),
        ("node.lat-build-1.memory", 256 * gib),
        ("window_5h_used_ppm", 7),
    ];
    let beat = BeatRow {
        height: 96,
        free: 0,
        readings: readings
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    };
    OfferView {
        offer: row,
        beat: Some(beat),
        admitted: true,
    }
}

fn offers(items: Vec<OfferView>) -> Reply {
    Reply::Offers(PageResponse {
        height: 100,
        items,
        next: None,
    })
}

fn held(request: u64, height: u64, state: AssignState) -> Assignment {
    let reason = Reason {
        class: String::new(),
        group: String::new(),
        group_used: 0,
        group_weight: 0,
        rule: OfferRule::MostRoom,
    };
    Assignment {
        request,
        attempt: 1,
        offer: lat(),
        notary: None,
        height,
        reason,
        state,
    }
}

fn ran(request: u64, by: u64, height: u64, state: AssignState, ended: Option<u64>) -> Ran {
    Ran {
        assignment: held(request, height, state),
        by,
        units: 1,
        ended,
    }
}

fn record() -> Reply {
    Reply::Record(Some(Record {
        assigned: 3,
        claimed: 3,
        declined: 0,
        missed: 1,
        lost: 0,
        ended: 1,
        disputed: 0,
    }))
}

fn runs() -> Reply {
    Reply::Runs(PageResponse {
        height: 100,
        items: vec![
            ran(42, 17, 91, AssignState::Claimed, None),
            ran(41, 21, 63, AssignState::Claimed, None),
            ran(40, 21, 20, AssignState::Ended(Outcome::Failed), Some(30)),
        ],
        next: None,
    })
}

fn answer(query: Query, more: bool) -> Result<Reply, Error> {
    match query {
        Query::Kinds { .. } => Ok(kinds(more)),
        Query::Offers { kind, .. } if kind == "compute" => Ok(Reply::Offers(PageResponse {
            height: 100,
            items: vec![
                offer("lat1", OfferState::Ready),
                offer("old", OfferState::Gone),
            ],
            next: more.then(|| vec![1]),
        })),
        Query::Record { offer } if offer == lat() => Ok(record()),
        Query::Runs { offer, .. } if offer == lat() => Ok(runs()),
        other => panic!("unexpected resources query: {other:?}"),
    }
}

fn opened(more: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Asked<Resources>>(move |query| answer(query, more));
    cx.open::<Compute>();
    cx.run_until_parked();
    cx
}

fn kind_limits(cx: &TestAppContext) -> Vec<Option<u64>> {
    let asked = cx.host().requests::<Asked<Resources>>();
    let limit = |query: &Query| match query {
        Query::Offers { page, .. } => Some(page.limit),
        _ => None,
    };
    asked.iter().filter_map(limit).collect()
}

#[test]
fn an_offer_shows_its_slots_beat_counts_and_runs_and_the_totals_over_its_runs() {
    let mut cx = opened(false);
    let lines = [
        "Compute",
        "2 of 1 busy · block 100",
        "compute",
        "lat1",
        "account 69 · via pods-lat · beat 4 blocks ago · says 0 free",
        "3 assigned · 1 ended · 1 declined, missed or lost",
        "lat-build-1",
        "CPU",
        "12.5 of 64.0 cores",
        "Memory",
        "32.0 of 256.0 GiB",
        "Slots busy",
        "Ready",
        "Busy now",
        "2 / 1",
        "Peak",
        "Runs",
        "1 failed, over the last 80 blocks",
        "Median run",
        "10 blocks",
        "lat1 · runs on its slots",
        "slot 1",
        "slot 2, over",
        "Request 42",
        "account 17 · lat1 · attempt 1 · running for 9 blocks",
        "Request 41",
        "account 21 · lat1 · attempt 1 · running for 37 blocks",
        "Request 40",
        "account 21 · lat1 · attempt 1 · took 10 blocks",
        "Failed",
    ];
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    for absent in ["old", "Gone", "Not admitted", "Show more"] {
        assert!(!cx.has_text(absent), "{absent}: {:?}", cx.texts());
    }
    let reads = kind_limits(&cx).len();
    cx.host().stream::<Changes<Resources>>().send(None);
    cx.run_until_parked();
    assert_eq!(kind_limits(&cx).len(), reads + 1);
}

#[test]
fn the_runs_filter_shows_the_running_or_the_failed_alone() {
    let mut cx = opened(false);
    cx.simulate_click("runs-failed");
    cx.run_until_parked();
    assert!(cx.has_text("Request 40"), "{:?}", cx.texts());
    assert!(!cx.has_text("Request 41"), "{:?}", cx.texts());
    cx.simulate_click("runs-running");
    cx.run_until_parked();
    assert!(cx.has_text("Request 41"), "{:?}", cx.texts());
    assert!(!cx.has_text("Request 40"), "{:?}", cx.texts());
}

#[test]
fn runs_share_a_lane_only_once_the_one_before_has_ended() {
    let run = |request, units, since, ended| Run {
        request,
        attempt: 1,
        state: "passed".into(),
        by: 21,
        units,
        since,
        ended,
    };
    let runs = [
        run(1, 1, 10, Some(20)),
        run(2, 1, 15, None),
        run(3, 1, 20, Some(25)),
        run(4, 2, 22, Some(30)),
    ];
    let laid: Vec<(u64, Vec<u64>)> = lanes(&runs, 100)
        .iter()
        .map(|lane| {
            (
                lane.slots,
                lane.runs.iter().map(|run| run.request).collect(),
            )
        })
        .collect();
    assert_eq!(laid, [(1, vec![1, 3]), (1, vec![2]), (2, vec![4])]);
    let handed_on = [run(7, 2, 10, Some(20)), run(8, 1, 20, None)];
    let widths: Vec<(u64, Vec<u64>)> = lanes(&handed_on, 100)
        .iter()
        .map(|lane| {
            (
                lane.slots,
                lane.runs.iter().map(|run| run.request).collect(),
            )
        })
        .collect();
    assert_eq!(widths, [(1, vec![7, 8]), (1, vec![7])]);
    let huge = [run(5, u64::MAX, 10, None), run(6, u64::MAX, 10, None)];
    assert_eq!(busy_at(&huge, 10), 2 * u128::from(u64::MAX));
    assert_eq!(lanes(&huge, 100).len(), 2);
    assert_eq!(busy_at(&runs, 16), 2);
    assert_eq!(busy_at(&runs, 20), 2);
    assert_eq!(busy_at(&runs, 23), 4);
    assert_eq!(busy_at(&runs, 30), 1);
}

#[test]
fn more_reads_a_page_longer_by_twenty() {
    let mut cx = opened(true);
    assert_eq!(kind_limits(&cx), [Some(PAGE)]);
    cx.simulate_click("more");
    cx.run_until_parked();
    assert_eq!(kind_limits(&cx), [Some(PAGE), Some(2 * PAGE)]);
}

#[test]
fn a_refusal_is_shown_and_retried() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<Asked<Resources>>("unavailable", "The node is away.");
    cx.open::<Compute>();
    cx.run_until_parked();
    assert!(cx.has_text("The node is away."), "{:?}", cx.texts());
    cx.host()
        .handle::<Asked<Resources>>(|query| answer(query, false));
    cx.simulate_click("compute-retry");
    cx.run_until_parked();
    let line = "account 21 · lat1 · attempt 1 · running for 37 blocks";
    assert!(cx.has_text(line), "{:?}", cx.texts());
}

#[test]
fn a_board_of_gone_offers_says_how_compute_appears() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Asked<Resources>>(|query| match query {
        Query::Kinds { .. } => Ok(kinds(false)),
        Query::Offers { .. } => Ok(offers(vec![offer("old", OfferState::Gone)])),
        other => panic!("a gone offer is not read further: {other:?}"),
    });
    cx.open::<Compute>();
    cx.run_until_parked();
    assert!(cx.has_text("No compute offered"), "{:?}", cx.texts());
    assert!(!cx.has_text("compute"), "{:?}", cx.texts());
}

#[test]
fn only_compute_is_read_however_many_kinds_resources_holds() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Asked<Resources>>(|query| match query {
        Query::Offers { kind, .. } if kind == KIND => Ok(offers(vec![
            sized("lat1", OfferState::Ready, u64::MAX),
            sized("zk1", OfferState::Ready, 1),
        ])),
        Query::Record { .. } => Ok(Reply::Record(None)),
        Query::Runs { .. } => Ok(Reply::Runs(PageResponse {
            height: 100,
            items: Vec::new(),
            next: None,
        })),
        other => panic!("only compute's offers are read: {other:?}"),
    });
    cx.open::<Compute>();
    cx.run_until_parked();
    let lines = [
        "4 of 18446744073709551616 busy · block 100",
        "4 of 18446744073709551616 busy",
        "2 of 18,446,744,073,709,551,615",
        "2 of 1",
    ];
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

#[test]
fn rows_keep_their_height_say_which_is_picked_and_a_phone_fits_them() {
    let mut cx = opened(false);
    cx.simulate_resize(634., 300.);
    cx.run_until_parked();
    for key in ["offer-69-lat1", "offer-69-lat1-run-41-1"] {
        assert_eq!(cx.style(key).flex_shrink, Some(0.), "{key} never shrinks");
    }
    assert_eq!(
        cx.interactivity("offer-69-lat1").aria.toggled,
        Some(view::Toggled::True),
        "the picked row says so"
    );
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    let dense = cx.dense().to_vec();
    view::testing::assert_fits(cx.root(), cx.styles(), &dense, 390., &design::TOUCH);
}

#[test]
fn each_meter_fills_with_its_own_reading() {
    let cx = opened(false);
    let fill = |meter: &str| cx.style(&format!("offer-69-lat1-{meter}-fill")).flex_grow;
    assert_eq!(fill("node-lat-build-1-cpu"), Some(12_500. / 64_000.));
    assert_eq!(fill("node-lat-build-1-memory"), Some(32. / 256.));
    assert_eq!(fill("busy"), Some(1.));
}

#[test]
fn a_beats_node_readings_read_as_each_nodes_load_and_other_readings_are_left_out() {
    let readings: Vec<(String, u64)> = [
        ("node.b.cpu_m", 8),
        ("node.a.memory", 4),
        ("node.a.cpu_used_m", 2),
        ("node.a.disk", 9),
        ("node.c.disk", 9),
        ("window_5h_used_ppm", 7),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect();
    let nodes = crate::nodes_of(&readings);
    let read: Vec<(&str, u64, u64, u64)> = nodes
        .iter()
        .map(|node| (node.name.as_str(), node.cpu_used_m, node.cpu_m, node.memory))
        .collect();
    assert_eq!(read, [("a", 2, 0, 4), ("b", 0, 8, 0)]);
}

#[test]
fn the_slots_show_the_stretch_of_work_since_the_offer_last_stood_idle() {
    let run = |since: u64, ended: Option<u64>| Run {
        request: since,
        attempt: 1,
        state: "passed".to_owned(),
        by: 21,
        units: 1,
        since,
        ended,
    };
    let runs = [
        run(10, Some(137)),
        run(900, Some(960)),
        run(950, None),
        run(955, Some(1000)),
    ];
    assert_eq!(crate::stretch(&runs, 1200), 900);
    let idle = [run(10, Some(137)), run(900, Some(960))];
    assert_eq!(crate::stretch(&idle, 1200), 900);
    assert_eq!(crate::stretch(&[], 1200), 1200);
    let touching = [run(100, Some(200)), run(200, Some(300))];
    assert_eq!(crate::stretch(&touching, 400), 100);
}
