//! What a node and a halo are told as: a node's programs by the names their code gives, and without what
//! an older node does not count.
use abi::open::{Later, Open};
use abi::role::halo::{HTTP_NEXT, HaloCounted, PlacedAsk, PlacedRuns};
use abi::spread::Spread;
use serde_json::{Value, json};

use super::health::counted as of_the_node;
use super::{Tallied, counted};
use crate::{Counted, Counts, Spreads, Told};

const HERE: &[u8] = &[0xa1];
const ME: &str = "a1";
const OTHER: &str = "b2";

fn health() -> Value {
    let ran = |program: &str| {
        json!({
            "program": program, "runs": 9, "own_us": 5, "state_us": 40, "blobs_us": 1,
            "queries_us": 700, "loading_us": 2, "parking_us": 0, "instances_us": 2,
        })
    };
    let op = |name: &str, call: &str| {
        let mut op = ran("acme/orders");
        op["name"] = name.into();
        op["call"] = call.into();
        op
    };
    json!({
        "node": ME,
        "build": { "commit": "c3", "started_ms": 700_000, "started_at": 400 },
        "now_ms": 1_000_000,
        "tip": { "height": 700, "time_ms": 999_000, "age_ms": 1_000, "epoch": 1 },
        "applied": {
            "blocks": 10, "total_us": 90_000, "programs": [ran("acme/orders")],
            "counted": {
                "runs": [op("place_order", "op"), op("orders", "query")],
                "tables": [{
                    "program": "acme/orders", "table": "order/", "gets": 1, "scans": 0,
                    "scanned": 0, "written": 12, "deleted": 3, "bytes": 90,
                }],
            },
        },
        "queries": [
            { "by": "account", "program": "acme/orders", "queries": 4, "ran_out": 1, "us": 80 },
            { "by": "halo", "program": "acme/orders", "queries": 2, "ran_out": 0, "us": 10 },
        ],
        "memory": [{ "program": "acme/orders", "most_bytes": 4096 }],
        "members": [{ "key": ME, "signed": 698 }, { "key": OTHER, "signed": null }],
        "blob_store": { "live_bytes": 70, "dead_bytes": 30 },
        "requests": [{ "route": "/v1/query", "open": 2 }, { "route": "/v1/state", "open": 1 }],
        "a list some later node adds": [1, 2, 3],
    })
}

fn tallied(health: &Value) -> Option<Tallied> {
    of_the_node(health.to_string().as_bytes(), HERE).unwrap()
}

fn counts(health: &Value) -> Option<Counts> {
    tallied(health).map(|tallied| tallied.counts)
}

fn spread(spreads: &[Spreads], of: Counted, part: Option<&str>) -> Vec<(u16, u64)> {
    let mut of_it = spreads
        .iter()
        .filter(|spread| (spread.of == of) & (spread.part.as_deref() == part));
    let one = of_it.next().map(|spread| spread.buckets.clone());
    assert_eq!(of_it.next(), None);
    one.unwrap_or_default()
}

fn read(health: &Value) -> Vec<Told> {
    counts(health).unwrap().told
}

fn total(told: &[Told], part: Option<&str>, of: Counted) -> Option<(u64, Option<u64>)> {
    let counts = told
        .iter()
        .filter(|told| told.part.as_deref() == part)
        .flat_map(|told| &told.counts);
    let mut of_it = counts.filter(|count| count.of == of);
    let one = of_it.next().map(|count| (count.total, count.per));
    assert_eq!(of_it.next(), None);
    one
}

#[test]
fn every_program_is_told_of_by_the_names_in_its_code() {
    let told = read(&health());
    let of = |part, of| total(&told, part, of);
    assert_eq!(of(Some("place_order"), Counted::Ops), Some((9, None)));
    assert_eq!(
        of(Some("place_order"), Counted::OpTime),
        Some((750, Some(9)))
    );
    assert_eq!(of(Some("orders"), Counted::Ops), None);
    assert_eq!(of(Some("order"), Counted::RowsWritten), Some((12, None)));
    assert_eq!(of(None, Counted::BlockTime), Some((750, None)));
    assert_eq!(of(None, Counted::Queries), Some((6, None)));
    assert_eq!(of(None, Counted::QueryTime), Some((90, Some(6))));
    assert_eq!(of(None, Counted::OpenAsks), Some((3, None)));
    assert_eq!(
        of(None, Counted::BlockPace),
        Some((18_000_000, Some(300_000)))
    );
    assert_eq!(of(Some(ME), Counted::SignedBehind), Some((2, None)));
    assert_eq!(of(Some(OTHER), Counted::SignedBehind), None);
}

#[test]
fn a_query_is_told_of_by_its_name_whoever_asked_it() {
    let mut health = health();
    let asked = |by: &str, name: &str, queries: u64, fuel: u64| {
        json!({
            "by": by, "program": "acme/orders", "name": name, "queries": queries,
            "ran_out": 0, "us": 10, "fuel": fuel,
        })
    };
    health["queries"] = json!([
        asked("account", "orders", 4, 800),
        asked("halo", "orders", 1, 200),
        asked("account", "order", 3, 30),
    ]);
    let told = read(&health);
    let of = |part, of| total(&told, part, of);
    assert_eq!(of(None, Counted::Queries), Some((8, None)));
    assert_eq!(of(None, Counted::QueryWork), None);
    assert_eq!(of(Some("orders"), Counted::QueriesByName), Some((5, None)));
    assert_eq!(
        of(Some("orders"), Counted::QueryWork),
        Some((1_000, Some(5)))
    );
    assert_eq!(of(Some("order"), Counted::QueryWork), Some((30, Some(3))));
}

#[test]
fn how_long_a_query_takes_leaves_out_what_programs_ask() {
    let mut health = health();
    let asked = |by: &str, queries: u64, us: u64, bucket: u16| {
        json!({
            "by": by, "program": "acme/orders", "name": "orders", "queries": queries,
            "ran_out": 0, "us": us, "fuel": us, "spread": [[bucket, queries]],
        })
    };
    let of_a_program = asked("program", 40, 36_000_000, 157);
    health["queries"] = json!([asked("account", 4, 80, 34), of_a_program]);
    let Tallied { counts, spreads } = tallied(&health).unwrap();
    let of = |part, of| total(&counts.told, part, of);
    assert_eq!(of(None, Counted::QueryTime), Some((80, Some(4))));
    assert_eq!(spread(&spreads, Counted::QueryTime, None), [(34, 4)]);
    assert_eq!(of(None, Counted::Queries), Some((44, None)));
    assert_eq!(
        of(Some("orders"), Counted::QueryWork),
        Some((36_000_080, Some(44))),
        "what it costs the computer is told, whoever asked"
    );
    health["queries"] = json!([of_a_program]);
    let Tallied { counts, spreads } = tallied(&health).unwrap();
    assert_eq!(total(&counts.told, None, Counted::QueryTime), None);
    assert_eq!(spread(&spreads, Counted::QueryTime, None), []);
}

#[test]
fn what_a_node_does_not_count_is_not_told() {
    let told = read(&health());
    let nothing = [
        Counted::OpsRefused,
        Counted::RowsAdded,
        Counted::Stored,
        Counted::QueriesByName,
    ];
    let mut counts = told.iter().flat_map(|told| &told.counts);
    assert!(!counts.any(|count| nothing.contains(&count.of)));
}

#[test]
fn what_a_newer_node_counts_too_is_told() {
    let mut health = health();
    health["stored"] = json!([{ "program": "acme/orders", "rows": 40, "bytes": 9_000 }]);
    let counted = &mut health["applied"]["counted"];
    counted["runs"][0]["refused"] = 2.into();
    counted["tables"][0]["added"] = 7.into();
    let told = read(&health);
    let of = |part, of| total(&told, part, of);
    assert_eq!(of(None, Counted::Stored), Some((9_000, None)));
    assert_eq!(of(None, Counted::Rows), Some((40, None)));
    assert_eq!(
        of(Some("place_order"), Counted::OpsRefused),
        Some((2, None))
    );
    assert_eq!(of(Some("order"), Counted::RowsAdded), Some((7, None)));
}

#[test]
fn how_a_mean_spreads_is_told_where_the_node_says_it() {
    let mut health = health();
    assert_eq!(tallied(&health).unwrap().spreads, []);
    health["applied"]["spread"] = json!([[90, 10]]);
    health["applied"]["counted"]["runs"][0]["spread"] = json!([[50, 8], [77, 1]]);
    health["applied"]["counted"]["runs"][1]["spread"] = json!([[40, 9]]);
    health["queries"][0]["spread"] = json!([[34, 3], [35, 1]]);
    health["queries"][1]["spread"] = json!([[35, 2]]);
    let told = tallied(&health).unwrap().spreads;
    let of = |of, part| spread(&told, of, part);
    assert_eq!(of(Counted::BlockWork, None), [(90, 10)]);
    assert_eq!(of(Counted::OpTime, Some("place_order")), [(50, 8), (77, 1)]);
    assert_eq!(of(Counted::QueryTime, None), [(34, 3), (35, 3)]);
    assert_eq!(
        told.len(),
        3,
        "how long a query runs in a block is no op's time"
    );
}

#[test]
fn a_halo_is_told_of_itself_and_of_what_is_placed_on_it() {
    let halo = HaloCounted {
        runs: vec![PlacedRuns {
            program: "acme/orders".to_owned(),
            ended: 30,
            refused: 4,
        }],
        landed: 10,
        landing_us: 5_000,
        links: 3,
        links_relayed: 1,
        links_ended: 6,
        began_ms: 7,
        ..HaloCounted::default()
    };
    let Tallied { counts, spreads } = counted::counted(halo, 90);
    let Counts { began, told } = counts;
    assert_eq!(spreads, [], "an older halo says of none");
    assert_eq!(began, 7);
    let of = |of| total(&told, None, of);
    assert_eq!(of(Counted::PlacedRuns), Some((30, None)));
    assert_eq!(of(Counted::PlacedRefused), Some((4, None)));
    assert_eq!(of(Counted::WriteTime), Some((5_000, Some(10))));
    assert_eq!(of(Counted::LinksLost), Some((6, None)));
    assert_eq!(of(Counted::HaloBehind), Some((90, None)));
    assert_eq!(of(Counted::HaloStarted), Some((7, None)));
    assert_eq!(
        (told[0].program.as_deref(), told[1].program.as_deref()),
        (None, Some("acme/orders"))
    );
    let nothing_an_older_halo_counts = [
        Counted::DiskFree,
        Counted::LinksBroken,
        Counted::BytesReceived,
        Counted::BytesSent,
        Counted::RoundTrip,
        Counted::HeadsBegun,
        Counted::MemoryUsed,
        Counted::MemoryLeft,
    ];
    assert_eq!(nothing_an_older_halo_counts.map(of), [None; 8]);
    assert_eq!(told.len(), 2, "nor is anything told of what programs ask");
}

#[test]
fn what_a_program_asks_of_a_halo_is_told_by_what_it_asked_and_what_waits_with_it() {
    let spread_of = |values: &[u64]| {
        let mut spread = Spread::default();
        values.iter().for_each(|value| spread.count(*value));
        Later(spread)
    };
    let asks = PlacedAsk {
        program: "acme/orders".to_owned(),
        ask: HTTP_NEXT.to_owned(),
        answered: 40,
        refused: 2,
        took_us: 8_000,
        waiting: 1,
        longest_us: 900_000_000,
        spread: spread_of(&[2, 2, 1_000]),
    };
    let halo = HaloCounted {
        asks: Later(Some(vec![Open::of(&asks)])),
        links_broken: Later(Some(0)),
        bytes_received: Later(Some(70)),
        bytes_sent: Later(Some(30)),
        round_trip_us: Later(None),
        heads_begun: Later(Some(1)),
        memory_used: Later(Some(6_000)),
        memory_left: Later(Some(0)),
        landing_spread: spread_of(&[1_000]),
        ..HaloCounted::default()
    };
    let Tallied { counts, spreads } = counted::counted(halo, 90);
    assert_eq!(spread(&spreads, Counted::WriteTime, None), [(80, 1)]);
    let next = Some(HTTP_NEXT);
    let took = spread(&spreads, Counted::PlacedAskTime, next);
    assert_eq!(took, [(8, 2), (80, 1)]);
    let told = counts.told;
    let of = |part, of| total(&told, part, of);
    assert_eq!(of(next, Counted::PlacedAsks), Some((40, None)));
    assert_eq!(of(next, Counted::PlacedAsksRefused), Some((2, None)));
    assert_eq!(of(next, Counted::PlacedAskTime), Some((8_000, Some(40))));
    assert_eq!(of(next, Counted::PlacedAsksWaiting), Some((1, None)));
    assert_eq!(
        of(next, Counted::PlacedAskLongest),
        Some((900_000_000, None))
    );
    assert_eq!(of(None, Counted::LinksBroken), Some((0, None)));
    assert_eq!(of(None, Counted::BytesReceived), Some((70, None)));
    assert_eq!(of(None, Counted::HeadsBegun), Some((1, None)));
    assert_eq!(of(None, Counted::MemoryUsed), Some((6_000, None)));
    assert_eq!(
        of(None, Counted::MemoryLeft),
        Some((0, None)),
        "nothing left is told, unlike what was not measured"
    );
    assert_eq!(
        of(None, Counted::RoundTrip),
        None,
        "it goes through no member now"
    );
}

#[test]
fn a_node_is_told_of_since_it_started() {
    let mut health = health();
    assert_eq!(counts(&health).unwrap().began, 700_000);
    health["build"] = json!({ "commit": "c3" });
    assert_eq!(counts(&health), None, "an older node does not say when");
}
