//! Deterministic placement from authenticated, structurally valid metadata.
//! No image reads, account-name fallback, or insertion history.
use crate::resident::{Manifest, SeatId};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub feet: (i32, i32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Landmark(SeatId),
    Generic(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub place: Place,
    pub slot: Slot,
}
#[derive(Clone, Copy)]
pub enum Status<'a> {
    /// Metadata has not finished checking.
    Unresolved,
    /// Missing, malformed or refused metadata.
    Generic,
    Valid(&'a Manifest),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub placements: BTreeMap<u64, Placement>,
    pub overflow: BTreeSet<u64>,
    pub unresolved: BTreeSet<u64>,
}
impl Plan {
    pub fn provisional(&self) -> bool {
        !self.unresolved.is_empty()
    }
}
#[derive(Clone)]
pub struct Geometry {
    pub landmarks: BTreeMap<SeatId, Slot>,
    pub generic: Vec<Slot>,
}
impl Default for Geometry {
    fn default() -> Self {
        use SeatId::*;
        let landmarks = [
            (PondGuide, (787, 609)),
            (Workshop, (1360, 672)),
            (ReviewBench, (1145, 590)),
            (ReadingCourt, (1120, 840)),
            (Noticeboard, (797, 1030)),
            (MapTable, (600, 1000)),
        ]
        .into_iter()
        .map(|(id, feet)| (id, Slot { feet }))
        .collect();
        let generic = [
            (260, 150),
            (480, 150),
            (700, 150),
            (920, 150),
            (1140, 150),
            (1360, 150),
            (1580, 150),
            (1800, 150),
            (940, 355),
            (1160, 355),
            (180, 390),
            (180, 590),
            (180, 790),
            (180, 990),
            (180, 1190),
            (410, 690),
            (630, 690),
            (1800, 650),
            (1800, 850),
            (1800, 1050),
            (1800, 1230),
            (1180, 1025),
            (1400, 1025),
            (1620, 1025),
            (1180, 1210),
            (1400, 1210),
            (1620, 1210),
            (420, 1190),
            (640, 1190),
            (820, 1190),
        ]
        .into_iter()
        .map(|feet| Slot { feet })
        .collect();
        Self { landmarks, generic }
    }
}
pub fn plan(rows: &BTreeMap<u64, Status<'_>>, geometry: &Geometry) -> Plan {
    let mut result = Plan::default();
    let mut winners = BTreeSet::new();
    for (&account, status) in rows.iter().filter(|(account, _)| **account != 0) {
        if matches!(status, Status::Unresolved) {
            result.unresolved.insert(account);
        }
        if let Status::Valid(manifest) = status {
            // Prevent callers from accidentally associating validated metadata
            // with a different directory row.
            if manifest.owner != account {
                continue;
            }
            if let Some(id) = manifest.seat
                && let Some(slot) = geometry.landmarks.get(&id)
                && winners.insert(id)
            {
                result.placements.insert(
                    account,
                    Placement {
                        place: Place::Landmark(id),
                        slot: *slot,
                    },
                );
            }
        }
    }
    let mut generic = geometry.generic.iter().enumerate();
    for &account in rows.keys().filter(|a| **a != 0) {
        if result.placements.contains_key(&account) {
            continue;
        }
        if let Some((index, slot)) = generic.next() {
            result.placements.insert(
                account,
                Placement {
                    place: Place::Generic(index),
                    slot: *slot,
                },
            );
        } else {
            result.overflow.insert(account);
        }
    }
    result
}
