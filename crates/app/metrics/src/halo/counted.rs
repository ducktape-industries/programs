//! What a halo says it did, as metrics tells it: of itself and of each program placed on it.
use abi::role::halo::{HaloCounted, PlacedRuns};

use super::{count, mean, of};
use crate::{Counted, Counts, Told};

pub(super) fn counted(halo: HaloCounted) -> Counts {
    let mut itself = vec![
        count(Counted::Links, halo.links),
        count(Counted::LinksRelayed, halo.links_relayed),
        count(Counted::LinksLost, halo.links_ended),
        mean(Counted::WriteTime, halo.landing_us, halo.landed),
    ];
    let free = halo.disk_free;
    itself.extend(free.map(|bytes| count(Counted::DiskFree, bytes)));
    let runs = halo.runs.into_iter().map(ran);
    Counts {
        began: halo.began_ms,
        told: std::iter::once(Told::itself(itself)).chain(runs).collect(),
    }
}

fn ran(runs: PlacedRuns) -> Told {
    let counts = vec![
        count(Counted::PlacedRuns, runs.ended),
        count(Counted::PlacedRefused, runs.refused),
    ];
    of(runs.program, None, counts)
}
