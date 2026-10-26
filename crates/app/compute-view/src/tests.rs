use resources::{
    AssignState, Assignment, BeatRow, Isolation, KindRow, KindSpec, Needs, Offer as Offered,
    OfferId, OfferRow, OfferRule, OfferState, OfferView, OnLoss, PageResponse, Query, Reach,
    Reason, Reply, RequestRow, RequestState, RequestView, Spec, Terms,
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
    let beat = BeatRow {
        height: 96,
        free: 0,
        readings: Vec::new(),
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

fn asked(id: u64, by: u64) -> Reply {
    let spec = Spec {
        kind: "compute".into(),
        needs: Needs {
            units: 1,
            labels: Vec::new(),
            pin: None,
            isolation: Isolation::None,
            notarized: false,
        },
        class: String::new(),
        on_loss: OnLoss::Park,
        notify: None,
    };
    let request = RequestRow {
        id,
        by,
        via: None,
        spec,
        made: 60,
    };
    Reply::Request(Some(RequestView {
        request,
        attempt: 1,
        state: RequestState::Placed,
    }))
}

fn answer(query: Query, more: bool) -> Result<Reply, Error> {
    match query {
        Query::Kinds { .. } => Ok(kinds(more)),
        Query::Offers { kind, .. } if kind == "compute" => Ok(offers(vec![
            offer("lat1", OfferState::Ready),
            offer("old", OfferState::Gone),
        ])),
        Query::Holds { offer, .. } if offer == lat() => Ok(Reply::Assignments(PageResponse {
            height: 100,
            items: vec![
                held(41, 63, AssignState::Claimed),
                held(42, 91, AssignState::Claimed),
            ],
            next: None,
        })),
        Query::Request { id: 41 } => Ok(asked(41, 21)),
        Query::Request { id: 42 } => Ok(asked(42, 17)),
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
        Query::Kinds { page } => Some(page.limit),
        _ => None,
    };
    asked.iter().filter_map(limit).collect()
}

#[test]
fn an_offer_shows_its_slots_past_capacity_its_beat_and_the_runs_it_holds() {
    let mut cx = opened(false);
    let tag = resources::tag_of(69, "lat1");
    let reached = format!("account 69 · tag {tag} · via pods-lat");
    let lines = [
        "Compute",
        "2 of 1 busy · block 100",
        "compute",
        "2 of 1 busy",
        "lat1",
        "2 of 1 busy · beat 4 blocks ago",
        reached.as_str(),
        "Ready",
        "Request 41",
        "account 21 · attempt 1 · 37 blocks",
        "Request 42",
        "account 17 · attempt 1 · 9 blocks",
        "Claimed",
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
    let line = "account 21 · attempt 1 · 37 blocks";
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
fn totals_past_one_offers_most_slots_read_whole() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Asked<Resources>>(|query| match query {
        Query::Kinds { .. } => Ok(Reply::Kinds(PageResponse {
            height: 100,
            items: vec![kind("compute"), kind("gpu")],
            next: None,
        })),
        Query::Offers { kind, .. } if kind == "compute" => Ok(offers(vec![
            sized("lat1", OfferState::Ready, u64::MAX),
            sized("zk1", OfferState::Ready, 1),
        ])),
        Query::Offers { .. } => Ok(offers(vec![sized("big", OfferState::Ready, u64::MAX)])),
        Query::Holds { .. } => Ok(Reply::Assignments(PageResponse {
            height: 100,
            items: Vec::new(),
            next: None,
        })),
        other => panic!("unexpected resources query: {other:?}"),
    });
    cx.open::<Compute>();
    cx.run_until_parked();
    let lines = [
        "6 of 36893488147419103231 busy · block 100",
        "4 of 18446744073709551616 busy",
        "2 of 18,446,744,073,709,551,615 busy",
        "2 of 18,446,744,073,709,551,615 busy · beat 4 blocks ago",
        "2 of 1 busy · beat 4 blocks ago",
    ];
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}
