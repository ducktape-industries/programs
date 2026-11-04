use super::*;
use crate::resident_seats::{self as seats, Geometry, Place, Status};
use std::collections::BTreeMap;

fn manifest(owner: u64, seat: Option<SeatId>) -> Manifest {
    Manifest {
        format_version: 1,
        owner,
        role: Role::Resident,
        mode: Mode::Still,
        rig: RIG.into(),
        idle_down: FrameRef {
            sha256: "ab".repeat(32),
            bytes: 100,
        },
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
fn strict_schema_rejects_wrong_roles_modes_rigs_extra_authority_and_oversize() {
    let m = manifest(21, None);
    let value = serde_json::to_value(&m).unwrap();
    for (key, value) in [
        ("format_version", serde_json::json!(2)),
        ("owner", serde_json::json!(17)),
        ("role", serde_json::json!("walker")),
        ("mode", serde_json::json!("animation")),
        ("rig", serde_json::json!("unknown")),
        ("seat", serde_json::json!("account-21")),
        ("manager", serde_json::json!(17)),
        ("route", serde_json::json!("duck://bad")),
        ("frames", serde_json::json!([])),
        ("x", serde_json::json!(100)),
    ] {
        let mut v = serde_json::to_value(&m).unwrap();
        v[key] = value;
        assert!(
            Manifest::parse(&serde_json::to_vec(&v).unwrap(), 21).is_err(),
            "{key}"
        );
    }
    assert!(Manifest::parse(&serde_json::to_vec(&value).unwrap(), 21).is_ok());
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
    let rows = BTreeMap::from([
        (98, Status::Valid(&high)),
        (9, Status::Valid(&low)),
        (17, Status::Generic),
    ]);
    let plan = seats::plan(&rows, &geometry);
    assert_eq!(plan.placements[&9].place, Place::Landmark(SeatId::Workshop));
    assert_eq!(plan.placements[&17].place, Place::Generic(0));
    assert_eq!(plan.placements[&98].place, Place::Generic(1));
    let reverse: BTreeMap<_, _> = rows.iter().rev().map(|(a, s)| (*a, *s)).collect();
    assert_eq!(plan, seats::plan(&reverse, &geometry));
    let pending = BTreeMap::from([(9, Status::Unresolved), (98, Status::Valid(&high))]);
    let plan = seats::plan(&pending, &geometry);
    assert!(plan.provisional());
    assert_eq!(plan.unresolved.into_iter().collect::<Vec<_>>(), vec![9]);
    assert_eq!(
        plan.placements[&98].place,
        Place::Landmark(SeatId::Workshop)
    );
    let invalid = BTreeMap::from([(9, Status::Generic), (98, Status::Valid(&high))]);
    assert!(!seats::plan(&invalid, &geometry).provisional());
}
#[test]
fn placement_is_geometry_and_overflow_is_explicit() {
    let map = still(12345, SeatId::MapTable);
    let geometry = Geometry::default();
    let mut rows: BTreeMap<_, _> = (1..=35).map(|a| (a, Status::Generic)).collect();
    rows.insert(12345, Status::Valid(&map));
    let plan = seats::plan(&rows, &geometry);
    assert_eq!(plan.placements[&12345].slot.feet, (600, 1000));
    assert_eq!(
        plan.overflow.into_iter().collect::<Vec<_>>(),
        vec![31, 32, 33, 34, 35]
    );
    // The same validated payload under another account cannot claim its seat.
    assert_eq!(
        seats::plan(&BTreeMap::from([(98, Status::Valid(&map))]), &geometry).placements[&98].place,
        Place::Generic(0)
    );
}
