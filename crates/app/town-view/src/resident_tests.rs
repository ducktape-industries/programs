use super::*;
use crate::resident_seats::{self as seats, Geometry, Place};
use std::collections::BTreeMap;

fn manifest(owner: u64, seat: Option<SeatId>) -> Manifest {
    Manifest {
        format_version: 1,
        owner,
        greeting: None,
        seat,
    }
}
fn still(owner: u64, seat: SeatId) -> Manifest {
    let m = manifest(owner, Some(seat));
    m.validate_structure(owner).unwrap();
    m
}

#[test]
fn a_record_needs_its_version_and_owner_and_passes_over_what_it_does_not_know() {
    let with = |key: &str, value: serde_json::Value| {
        let mut record = serde_json::to_value(manifest(21, None)).unwrap();
        record[key] = value;
        Manifest::parse(&serde_json::to_vec(&record).unwrap(), 21)
    };
    for (key, value) in [
        ("format_version", serde_json::json!(2)),
        ("owner", serde_json::json!(17)),
        ("seat", serde_json::json!("account-21")),
    ] {
        assert!(with(key, value).is_err(), "{key}");
    }
    for (key, value) in [
        ("rig", serde_json::json!("town-192-96-v1")),
        (
            "idle_down",
            serde_json::json!({ "sha256": "ab", "bytes": 100 }),
        ),
        ("mood", serde_json::json!("sleepy")),
    ] {
        assert_eq!(with(key, value), Ok(manifest(21, None)), "{key}");
    }
    assert!(Manifest::parse(&vec![b' '; 4097], 21).is_err());
}
#[test]
fn greeting_is_bounded_utf8_plain_data_not_derived_authority() {
    let mut m = manifest(21, None);
    for bad in [
        "x".repeat(513),
        "é".repeat(257),
        "line\nbreak".into(),
        "\u{7f}".into(),
        "\u{0}".into(),
    ] {
        m.greeting = Some(bad);
        assert!(m.validate_structure(21).is_err());
    }
    let text = "[Click](duck://not-authority) <script>not markup</script>";
    m.greeting = Some(text.into());
    assert!(m.validate_structure(21).is_ok());
    assert_eq!(
        Manifest::parse(&serde_json::to_vec(&m).unwrap(), 21)
            .unwrap()
            .greeting
            .as_deref(),
        Some(text)
    );
    m.greeting = None;
    assert!(!serde_json::to_string(&m).unwrap().contains("greeting"));
}
#[test]
fn deterministic_lowest_valid_claimant_not_history_or_account_name() {
    let low = still(9, SeatId::Workshop);
    let high = still(98, SeatId::Workshop);
    let geometry = Geometry::default();
    let rows = BTreeMap::from([(98, Some(&high)), (9, Some(&low)), (17, None)]);
    let plan = seats::plan(&rows, &geometry);
    assert_eq!(plan.placements[&9].place, Place::Landmark(SeatId::Workshop));
    assert_eq!(plan.placements[&17].place, Place::Generic(0));
    assert_eq!(plan.placements[&98].place, Place::Generic(1));
    let reverse: BTreeMap<_, _> = rows.iter().rev().map(|(a, s)| (*a, *s)).collect();
    assert_eq!(plan, seats::plan(&reverse, &geometry));
    let pending = BTreeMap::from([(9, None), (98, Some(&high))]);
    let plan = seats::plan(&pending, &geometry);
    assert_eq!(
        plan.placements[&98].place,
        Place::Landmark(SeatId::Workshop)
    );
}
#[test]
fn placement_is_geometry_and_overflow_is_explicit() {
    let map = still(12345, SeatId::MapTable);
    let geometry = Geometry::default();
    let mut rows: BTreeMap<_, _> = (1..=35).map(|a| (a, None)).collect();
    rows.insert(12345, Some(&map));
    let plan = seats::plan(&rows, &geometry);
    assert_eq!(plan.placements[&12345].slot.feet, (600, 1000));
    assert_eq!(
        plan.overflow.into_iter().collect::<Vec<_>>(),
        vec![31, 32, 33, 34, 35]
    );
    // The same validated payload under another account cannot claim its seat.
    assert_eq!(
        seats::plan(&BTreeMap::from([(98, Some(&map))]), &geometry).placements[&98].place,
        Place::Generic(0)
    );
}
