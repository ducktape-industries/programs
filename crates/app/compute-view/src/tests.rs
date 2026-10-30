use resources::{
    AssignState, Assignment, BeatRow, BlobId, Isolation, Needs, Offer as Offered, OfferId,
    OfferRow, OfferRule, OfferState, OfferView, OnLoss, Outcome, PageResponse, Query, Reach,
    Reason, Record, Reply, RequestRow, RequestState, RequestView, Run as Ran, Spec, Terms,
};
use std::sync::{Arc, Mutex};
use view::methods::{BlobGet, ChainFacts, Facts, FactsAsk, FactsPage};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;

use super::*;

mod history;
mod screens;

const CARD: &str = r#"{"pod":"lat1-cce2-41","node":"lat-build-1","requester":"21","notify":{"channel":"j-566","thread":"736"},"inputs":[{"path":"/work","forge":{"repo":"core","commit":"3f6bca3d99a360f1"}}],"containers":[{"name":"run","image":"img","command":["sleep","infinity"],"args":[],"workdir":null,"env":["TOKEN"]},{"name":"out","image":"pods","command":[],"args":[],"workdir":null,"env":[]}],"created":"2026-10-27T15:00:00Z"}"#;

fn lat() -> OfferId {
    OfferId {
        provider: 69,
        name: "lat1".into(),
    }
}

fn offer(name: &str, state: OfferState) -> OfferView {
    let offer = Offered {
        name: name.into(),
        kind: "compute".into(),
        labels: Vec::new(),
        capacity: 1,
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
        ("node.lat-build-1.disk_used", 100 * gib),
        ("node.lat-build-1.disk", 800 * gib),
        ("run.41.1.cpu_used_m", 5_600),
        ("run.41.1.memory_used", 22 * gib),
        ("run.41.1.disk_used", 50 * gib),
        ("run.41.1.node.lat-build-1", 1),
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

fn offers(items: Vec<OfferView>, more: bool) -> Reply {
    Reply::Offers(PageResponse {
        height: 100,
        items,
        next: more.then(|| vec![1]),
    })
}

fn ran(request: u64, by: u64, height: u64, state: AssignState, ended: Option<u64>) -> Ran {
    let reason = Reason {
        class: String::new(),
        group: String::new(),
        group_used: 0,
        group_weight: 0,
        rule: OfferRule::Took,
    };
    let assignment = Assignment {
        request,
        attempt: 1,
        offer: lat(),
        notary: None,
        height,
        reason,
        state,
    };
    Ran {
        assignment,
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

fn three() -> Vec<Ran> {
    vec![
        ran(42, 17, 91, AssignState::Claimed, None),
        ran(41, 21, 63, AssignState::Claimed, None),
        ran(40, 21, 20, AssignState::Ended(Outcome::Failed), Some(30)),
    ]
}

fn request_of(run: &Ran) -> RequestView {
    RequestView {
        request: RequestRow {
            id: run.assignment.request,
            by: run.by,
            via: None,
            spec: Spec {
                kind: "compute".into(),
                needs: Needs {
                    units: run.units,
                    labels: Vec::new(),
                    pin: None,
                    isolation: Isolation::Container,
                    notarized: false,
                },
                class: String::new(),
                on_loss: OnLoss::Retry,
                notify: None,
            },
            made: run.assignment.height,
        },
        attempt: run.assignment.attempt,
        state: RequestState::Placed,
    }
}

fn answer(query: Query, more: bool, runs: &[Ran], held: &[Ran]) -> Result<Reply, Error> {
    match query {
        Query::Offers { kind, .. } if kind == "compute" => Ok(offers(
            vec![
                offer("lat1", OfferState::Ready),
                offer("old", OfferState::Gone),
            ],
            more,
        )),
        Query::Record { offer } if offer == lat() => Ok(record()),
        Query::Runs { offer, page } if offer == lat() => {
            let from = page.after.map_or(0, |after| usize::from(after[0]));
            let limit = page.limit.unwrap_or(20) as usize;
            let items: Vec<Ran> = runs.iter().skip(from).take(limit).cloned().collect();
            let next = (from + limit < runs.len()).then(|| vec![(from + limit) as u8]);
            Ok(Reply::Runs(PageResponse {
                height: 100,
                items,
                next,
            }))
        }
        Query::Holds { offer, .. } if offer == lat() => Ok(Reply::Assignments(PageResponse {
            height: 100,
            items: held.iter().map(|run| run.assignment.clone()).collect(),
            next: None,
        })),
        Query::Request { id } => Ok(Reply::Request(
            held.iter()
                .find(|run| run.assignment.request == id)
                .map(request_of),
        )),
        Query::Card { request: 41, .. } => Ok(Reply::Card(Some(BlobId::Sha256([7; 32])))),
        Query::Card { .. } => Ok(Reply::Card(None)),
        Query::Beats { .. } => Ok(Reply::Beats(Vec::new())),
        Query::Usage { request: 40, .. } => Ok(Reply::Usage(Some(used_by_40()))),
        Query::Usage { .. } => Ok(Reply::Usage(None)),
        other => panic!("unexpected resources query: {other:?}"),
    }
}

fn opened_with(more: bool, runs: Vec<Ran>, touch: bool) -> TestAppContext {
    let held: Vec<Ran> = runs
        .iter()
        .filter(|run| run.ended.is_none())
        .cloned()
        .collect();
    opened_holding(more, runs, held, touch)
}

fn named(cx: &TestAppContext) {
    timed(cx);
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| match query {
            identity::Query::Profile { number: 21 } => {
                Ok(identity::Reply::Profile(Some(identity::Profile {
                    number: 21,
                    name: "tech".into(),
                    kind: identity::Kind::User,
                })))
            }
            _ => Ok(identity::Reply::Profile(None)),
        });
}

fn timed(cx: &TestAppContext) {
    cx.host().handle::<ChainFacts>(|ask| {
        let end = ask.before.unwrap_or(u64::MAX);
        Ok(FactsPage {
            blocks: (end.saturating_sub(u64::from(ask.limit))..end)
                .rev()
                .map(|height| Facts {
                    height,
                    time: height * 1000,
                    ..Facts::default()
                })
                .collect(),
            listed_from: Some(0),
        })
    });
}

const CREATED_MS: u64 = 1_793_113_200_000;

fn windowed(cx: &TestAppContext, lowest: u64) -> Arc<Mutex<Vec<FactsAsk>>> {
    let asks = Arc::new(Mutex::new(Vec::new()));
    let seen = asks.clone();
    cx.host().handle::<ChainFacts>(move |ask| {
        seen.lock().unwrap().push(ask.clone());
        let end = ask.before.unwrap_or(u64::MAX);
        let start = end.saturating_sub(u64::from(ask.limit)).max(lowest);
        Ok(FactsPage {
            blocks: (start..end)
                .rev()
                .map(|height| Facts {
                    height,
                    time: CREATED_MS - 63_000 + height * 1000,
                    ..Facts::default()
                })
                .collect(),
            listed_from: Some(lowest),
        })
    });
    asks
}

fn used_by_40() -> resources::Usage {
    let readings = [
        ("wall_ms", 312_000),
        ("cpu_ms", 12_400),
        ("memory_peak", 1 << 31),
        ("cache_compiled", 3),
    ];
    resources::Usage {
        provider: readings
            .iter()
            .map(|(name, value)| (name.to_string(), *value))
            .collect(),
        provider_at: Some(30),
        evidence: None,
        requester: Vec::new(),
        requester_at: None,
        chain: Vec::new(),
        standing: resources::Standing::Attested,
    }
}

#[test]
fn an_ended_run_shows_its_wall_cpu_seconds_and_units_built_from_its_usage() {
    let cx = opened(false);
    has(&cx, &["Wall", "Cache", "12 CPU-s", "5m 12s", "3 built"]);
    let used = used_of(&used_by_40().provider).unwrap();
    assert_eq!((used.cpu_ms, used.disk_written), (Some(12_400), None));
    assert_eq!(used_of(&[]), None);
}

#[test]
fn who_asked_is_the_cards_vouched_requester_over_the_route_account() {
    let run = Run {
        by: 87,
        ..Run::default()
    };
    let card = Card {
        requester: Some("21".into()),
        ..Card::default()
    };
    assert_eq!(asker(&run, Some(&Carded::Held(Box::new(card)))), 21);
    assert_eq!(asker(&run, Some(&Carded::Missing)), 87);
    assert_eq!(asker(&run, None), 87);
}

fn opened_holding(more: bool, runs: Vec<Ran>, held: Vec<Ran>, touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<Resources>>(move |query| answer(query, more, &runs, &held));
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

fn opened(more: bool) -> TestAppContext {
    opened_with(more, three(), false)
}

fn offer_limits(cx: &TestAppContext) -> Vec<Option<u64>> {
    let asked = cx.host().requests::<Asked<Resources>>();
    let limit = |query: &Query| match query {
        Query::Offers { page, .. } => Some(page.limit),
        _ => None,
    };
    asked.iter().filter_map(limit).collect()
}

fn cards_asked(cx: &TestAppContext, request: u64) -> usize {
    let asked = cx.host().requests::<Asked<Resources>>();
    asked
        .iter()
        .filter(|query| matches!(query, Query::Card { request: of, .. } if *of == request))
        .count()
}

fn runs_limits(cx: &TestAppContext) -> Vec<Option<u64>> {
    let asked = cx.host().requests::<Asked<Resources>>();
    let limit = |query: &Query| match query {
        Query::Runs { page, .. } => Some(page.limit),
        _ => None,
    };
    asked.iter().filter_map(limit).collect()
}

fn ended(requests: std::ops::RangeInclusive<u64>) -> Vec<Ran> {
    requests
        .rev()
        .map(|request| {
            ran(
                request,
                21,
                request,
                AssignState::Ended(Outcome::Passed),
                Some(request + 1),
            )
        })
        .collect()
}

fn has(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn lacks(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(!cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

#[test]
fn a_desktop_shows_providers_beside_the_chosen_ones_load_nodes_and_runs() {
    let cx = opened(false);
    has(
        &cx,
        &[
            "Compute",
            "2 running · block 100",
            "Providers",
            "lat1",
            "account 69 · pods-lat · 1 node · 2 running",
            "12.5 of 64.0 cores",
            "20% in use",
            "Nodes",
            "lat-build-1",
            "#41",
            "Running 2",
            "Ended",
            "All",
            "Page 1",
            "j-566 · thread 736",
            "no notice",
            "5.6 cores",
            "tech · account 21",
            "Age",
            "37s",
            "1m 20s",
            "Failed",
        ],
    );
    lacks(&cx, &["old", "Gone", "slot 1", "Show more", "Next"]);
}

#[test]
fn the_view_opens_on_running_with_each_requester_by_name() {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<Resources>>(|query| answer(query, false, &three(), &three()[..2]));
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(CARD.as_bytes().to_vec())));
    cx.open::<Compute>();
    cx.run_until_parked();
    has(&cx, &["#42", "#41", "tech · account 21", "account 17"]);
    lacks(&cx, &["#40", "Page 1"]);
}

#[test]
fn a_name_identity_refused_is_asked_again_on_the_next_change() {
    let mut cx = TestAppContext::new();
    timed(&cx);
    cx.host()
        .refuse::<Asked<identity::Identity>>("unavailable", "identity is away");
    cx.host()
        .handle::<Asked<Resources>>(|query| answer(query, false, &three(), &three()[..2]));
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(CARD.as_bytes().to_vec())));
    cx.open::<Compute>();
    cx.run_until_parked();
    has(&cx, &["account 21"]);
    named(&cx);
    cx.host().stream::<Changes<Resources>>().send(None);
    cx.run_until_parked();
    has(&cx, &["tech · account 21"]);
}

#[test]
fn the_board_is_read_again_whenever_resources_writes() {
    let mut cx = opened(false);
    let reads = offer_limits(&cx).len();
    cx.host().stream::<Changes<Resources>>().send(None);
    cx.run_until_parked();
    assert_eq!(offer_limits(&cx).len(), reads + 1);
}

#[test]
fn the_runs_filter_shows_the_running_or_the_ended_alone() {
    let mut cx = opened(false);
    cx.simulate_click("runs-ended");
    cx.run_until_parked();
    has(&cx, &["1m 20s"]);
    lacks(&cx, &["37s"]);
    cx.simulate_click("runs-running");
    cx.run_until_parked();
    has(&cx, &["37s"]);
    lacks(&cx, &["1m 20s", "Page 1"]);
}

#[test]
fn pressing_a_run_opens_what_it_uses_who_asked_and_what_it_runs_and_close_puts_it_away() {
    let mut cx = opened(false);
    cx.simulate_click("run-41-1");
    cx.run_until_parked();
    has(
        &cx,
        &[
            "Request 41",
            "Using now",
            "5.6 cores",
            "Who asked",
            "tech · account 21",
            "j-566 · thread 736",
            "Took · the provider started it and told resources",
            "What it runs",
            "lat1-cce2-41",
            "img",
            "sleep infinity",
            "TOKEN · names only",
            "forge core @ 3f6bca3d → /work",
            "Time",
        ],
    );
    lacks(&cx, &["pods"]);
    cx.simulate_click("run-close");
    cx.run_until_parked();
    lacks(&cx, &["Who asked"]);
    cx.simulate_click("run-42-1");
    cx.run_until_parked();
    has(&cx, &["Its provider has not described it."]);
}

#[test]
fn the_runs_table_reads_a_page_of_twenty_five_at_the_cursor_before_it() {
    let mut cx = opened_with(false, ended(1..=30), false);
    has(&cx, &["Page 1", "#30", "#6"]);
    lacks(&cx, &["#5", "Previous"]);
    cx.simulate_click("runs-next");
    cx.run_until_parked();
    has(&cx, &["Page 2", "#5", "#1"]);
    lacks(&cx, &["#6", "Next"]);
    cx.simulate_click("runs-back");
    cx.run_until_parked();
    has(&cx, &["Page 1", "#30"]);
    cx.simulate_click("runs-ended");
    cx.run_until_parked();
    cx.simulate_click("runs-next");
    cx.run_until_parked();
    has(&cx, &["Page 2", "#5"]);
    let limits = runs_limits(&cx);
    assert!(
        limits.iter().all(|limit| *limit == Some(TABLE_PAGE)),
        "every page asks 25 runs, never a longer first page: {limits:?}"
    );
    assert!(offer_limits(&cx).iter().all(|limit| *limit == Some(PAGE)));
}

#[test]
fn a_cursor_goes_only_to_the_offer_it_came_from() {
    let mut cx = opened_with(false, ended(1..=30), false);
    cx.simulate_click("runs-next");
    cx.run_until_parked();
    has(&cx, &["Page 2"]);
    let runs = ended(1..=30);
    let first = OfferId {
        provider: 69,
        name: "lat0".into(),
    };
    cx.host()
        .handle::<Asked<Resources>>(move |query| match query {
            Query::Offers { .. } => Ok(offers(
                vec![
                    offer("lat0", OfferState::Ready),
                    offer("lat1", OfferState::Ready),
                ],
                false,
            )),
            Query::Record { offer } if offer == first => Ok(record()),
            Query::Holds { offer, .. } if offer == first => Ok(Reply::Assignments(PageResponse {
                height: 100,
                items: Vec::new(),
                next: None,
            })),
            Query::Runs { offer, page } if offer == first => {
                assert!(page.after.is_none(), "lat1's cursor was sent to lat0");
                Ok(Reply::Runs(PageResponse {
                    height: 100,
                    items: Vec::new(),
                    next: None,
                }))
            }
            other => answer(other, false, &runs, &[]),
        });
    cx.host().stream::<Changes<Resources>>().send(None);
    cx.run_until_parked();
    has(&cx, &["lat0", "Page 1"]);
    lacks(&cx, &["Page 2", "Retry"]);
}

#[test]
fn running_is_every_run_the_offer_holds_however_old() {
    let held = vec![ran(7, 33, 5, AssignState::Claimed, None)];
    let mut cx = opened_holding(false, ended(101..=130), held, false);
    has(
        &cx,
        &[
            "1 running · block 100",
            "account 69 · pods-lat · 1 node · 1 running",
            "Running 1",
        ],
    );
    lacks(&cx, &["#7"]);
    cx.simulate_click("runs-running");
    cx.run_until_parked();
    has(&cx, &["#7", "account 33"]);
}

#[test]
fn a_missing_card_is_asked_again_on_a_change_only_while_its_run_runs() {
    let mut cx = opened(false);
    let (running, ended) = (cards_asked(&cx, 42), cards_asked(&cx, 40));
    assert_eq!((running, ended), (1, 1));
    cx.host().stream::<Changes<Resources>>().send(None);
    cx.run_until_parked();
    assert_eq!(
        cards_asked(&cx, 42),
        2,
        "a running run may be described yet"
    );
    assert_eq!(cards_asked(&cx, 40), 1, "an ended run's card stays missing");
}

#[test]
fn a_card_not_read_is_read_again_on_the_next_change() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Asked<Resources>>(|query| answer(query, false, &three(), &three()[..2]));
    named(&cx);
    cx.host().handle::<BlobGet>(|_| Ok(None));
    cx.open::<Compute>();
    cx.run_until_parked();
    cx.simulate_click("run-41-1");
    cx.run_until_parked();
    has(&cx, &["Its card was not read: its card's blob is not held"]);
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(CARD.as_bytes().to_vec())));
    cx.host().stream::<Changes<Resources>>().send(None);
    cx.run_until_parked();
    has(&cx, &["lat1-cce2-41"]);
}

#[test]
fn more_reads_a_page_longer_by_twenty() {
    let mut cx = opened(true);
    assert_eq!(offer_limits(&cx), [Some(PAGE)]);
    cx.simulate_click("more");
    cx.run_until_parked();
    assert_eq!(offer_limits(&cx), [Some(PAGE), Some(2 * PAGE)]);
}

#[test]
fn a_refusal_is_shown_and_retried() {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .refuse::<Asked<Resources>>("unavailable", "The node is away.");
    cx.open::<Compute>();
    cx.run_until_parked();
    has(&cx, &["The node is away."]);
    cx.host()
        .handle::<Asked<Resources>>(|query| answer(query, false, &three(), &three()[..2]));
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(CARD.as_bytes().to_vec())));
    cx.simulate_click("compute-retry");
    cx.run_until_parked();
    has(&cx, &["37s"]);
}

#[test]
fn a_board_of_gone_offers_says_how_compute_appears() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Asked<Resources>>(|query| match query {
        Query::Offers { .. } => Ok(offers(vec![offer("old", OfferState::Gone)], false)),
        other => panic!("a gone offer is not read further: {other:?}"),
    });
    cx.open::<Compute>();
    cx.run_until_parked();
    has(&cx, &["No compute offered"]);
}

#[test]
fn a_phone_goes_from_compute_to_a_provider_to_a_run_and_every_page_fits() {
    let mut cx = opened_with(false, three(), true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    has(&cx, &["Load, all providers", "lat1"]);
    let fits = |cx: &TestAppContext| {
        let dense = cx.dense().to_vec();
        view::testing::assert_fits(cx.root(), cx.styles(), &dense, 390., &design::TOUCH);
    };
    fits(&cx);
    cx.simulate_click("offer-69-lat1");
    cx.run_until_parked();
    has(
        &cx,
        &[
            "Nodes",
            "Tap a run in a bar to open it.",
            "#41 · tech · account 21",
        ],
    );
    fits(&cx);
    cx.simulate_click("run-41-1");
    cx.run_until_parked();
    has(&cx, &["Request 41", "Who asked"]);
    fits(&cx);
}

#[test]
fn the_provider_row_says_which_is_picked() {
    let cx = opened(false);
    assert_eq!(
        cx.interactivity("offer-69-lat1").aria.toggled,
        Some(view::Toggled::True),
    );
    assert_eq!(cx.style("offer-69-lat1").flex_shrink, Some(0.));
}

#[test]
fn a_beats_node_readings_read_as_each_nodes_load_and_other_readings_are_left_out() {
    let readings: Vec<(String, u64)> = [
        ("node.b.cpu_m", 8),
        ("node.a.memory", 4),
        ("node.a.cpu_used_m", 2),
        ("node.a.disk", 9),
        ("node.a.disk_used", 3),
        ("node.a.gpu", 9),
        ("run.4.1.cpu_used_m", 9),
        ("window_5h_used_ppm", 7),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect();
    let read: Vec<(String, u64, u64, u64, u64, u64)> = crate::nodes_of(&readings)
        .into_iter()
        .map(|node| {
            (
                node.name,
                node.cpu_used_m,
                node.cpu_m,
                node.memory,
                node.disk_used,
                node.disk,
            )
        })
        .collect();
    assert_eq!(
        read,
        [("a".into(), 2, 0, 4, 3, 9), ("b".into(), 0, 8, 0, 0, 0)]
    );
}

#[test]
fn a_beats_run_readings_read_as_each_runs_load_and_node_whatever_dots_the_node_name_holds() {
    let readings: Vec<(String, u64)> = [
        ("run.12.1.cpu_used_m", 2500),
        ("run.12.1.memory_used", 5),
        ("run.12.1.disk_used", 6),
        ("run.12.1.node.x.pod.y", 1),
        ("run.13.2.cpu_used_m", 1),
        ("run.bad.1.cpu_used_m", 1),
        ("node.a.cpu_m", 8),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect();
    let loads = crate::loads_of(&readings);
    let load = Load {
        cpu_used_m: 2500,
        memory_used: 5,
        disk_used: 6,
    };
    assert_eq!(
        loads.get(&(12, 1)),
        Some(&(Some("x.pod.y".to_owned()), load))
    );
    assert_eq!(
        loads.get(&(13, 2)).map(|(node, _)| node.clone()),
        Some(None)
    );
    assert_eq!(loads.len(), 2);
}

#[test]
fn a_run_placed_before_the_nodes_window_takes_its_age_from_its_card() {
    let mut cx = TestAppContext::new();
    named(&cx);
    let asks = windowed(&cx, 70);
    cx.host()
        .handle::<Asked<Resources>>(|query| answer(query, false, &three(), &three()[..2]));
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(CARD.as_bytes().to_vec())));
    cx.open::<Compute>();
    cx.run_until_parked();
    cx.simulate_click("runs-all");
    cx.run_until_parked();
    has(&cx, &["9s", "37s", "—"]);
    lacks(&cx, &["1m 20s"]);
    cx.host().stream::<Changes<Resources>>().send(None);
    cx.run_until_parked();
    assert_eq!(asks.lock().unwrap().len(), 1);
}

#[test]
fn a_refused_chain_facts_keeps_the_board_and_leaves_the_ages_unsaid() {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .refuse::<ChainFacts>("unavailable", "the node is away");
    cx.host()
        .handle::<Asked<Resources>>(|query| answer(query, false, &three(), &three()[..2]));
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(CARD.as_bytes().to_vec())));
    cx.open::<Compute>();
    cx.run_until_parked();
    has(&cx, &["#42", "#41", "Age", "—"]);
    lacks(&cx, &["the node is away", "37s"]);
}

#[test]
fn an_age_reads_as_elapsed_time_from_the_blocks_own_times() {
    assert_eq!(elapsed(37_000), "37s");
    assert_eq!(elapsed(134_000), "2m 14s");
    assert_eq!(elapsed(3 * 3_600_000 + 5 * 60_000), "3h 5m");
    assert_eq!(elapsed(2 * 86_400_000 + 4 * 3_600_000), "2d 4h");
    let run = Run {
        since: 100,
        started_ms: Some(5_000),
        now_ms: Some(139_000),
        ..Run::default()
    };
    assert_eq!(age_ms(&run, Some(1_000)), Some(134_000));
    let unlisted = Run {
        started_ms: None,
        ..run.clone()
    };
    assert_eq!(age_ms(&unlisted, Some(9_000)), Some(130_000));
    assert_eq!(age_ms(&unlisted, None), None);
    assert_eq!(created_ms("2026-10-27T15:00:00Z"), Some(CREATED_MS));
    assert_eq!(created_ms("1970-01-01T00:00:00.5Z"), Some(0));
    assert_eq!(created_ms("2024-02-29T00:00:01Z"), Some(1_709_164_801_000));
    assert_eq!(created_ms("yesterday"), None);
}
