//! What a halo says it did, as metrics tells it: of itself, of each program placed on it and of each thing
//! those programs ask of it. What an older halo does not count is not told.
use abi::open::Open;
use abi::role::halo::{HaloCounted, PlacedAsk, PlacedRuns};

use super::{Tallied, count, mean, of, spreads};
use crate::{Counted, Counts, Told};

/// `head` is when the newest block the halo knows was made.
pub(super) fn counted(halo: HaloCounted, head: u64) -> Tallied {
    let mut itself = vec![
        count(Counted::Links, halo.links),
        count(Counted::LinksRelayed, halo.links_relayed),
        count(Counted::LinksLost, halo.links_ended),
        mean(Counted::WriteTime, halo.landing_us, halo.landed),
    ];
    itself.extend([
        count(Counted::HaloBehind, head),
        count(Counted::HaloStarted, halo.began_ms),
    ]);
    let where_known = [
        (Counted::DiskFree, halo.disk_free),
        (Counted::LinksBroken, halo.links_broken.0),
        (Counted::BytesReceived, halo.bytes_received.0),
        (Counted::BytesSent, halo.bytes_sent.0),
        (Counted::RoundTrip, halo.round_trip_us.0),
        (Counted::HeadsBegun, halo.heads_begun.0),
        (Counted::MemoryUsed, halo.memory_used.0),
        (Counted::MemoryLeft, halo.memory_left.0),
    ];
    let where_known = where_known.into_iter();
    itself.extend(where_known.filter_map(|(of, total)| Some(count(of, total?))));
    let runs = halo.runs.into_iter().map(ran);
    let asks = halo.asks.0.unwrap_or_default();
    let asks: Vec<PlacedAsk> = asks.iter().filter_map(Open::read).collect();
    let landings = halo.landing_spread.0;
    let landings = spreads(Counted::WriteTime, None, None, landings.buckets().to_vec());
    let of_asks = asks.iter().filter_map(|asks| {
        let (program, ask) = (asks.program.clone(), asks.ask.clone());
        let took = asks.spread.0.buckets().to_vec();
        spreads(Counted::PlacedAskTime, Some(program), Some(ask), took)
    });
    let spreads = landings.into_iter().chain(of_asks).collect();
    let of_programs = runs.chain(asks.into_iter().map(asked));
    let counts = Counts {
        began: halo.began_ms,
        told: std::iter::once(Told::itself(itself))
            .chain(of_programs)
            .collect(),
    };
    Tallied { counts, spreads }
}

fn asked(asks: PlacedAsk) -> Told {
    let counts = vec![
        count(Counted::PlacedAsks, asks.answered),
        count(Counted::PlacedAsksRefused, asks.refused),
        mean(Counted::PlacedAskTime, asks.took_us, asks.answered),
        count(Counted::PlacedAsksWaiting, asks.waiting),
        count(Counted::PlacedAskLongest, asks.longest_us),
    ];
    of(asks.program, Some(asks.ask), counts)
}

fn ran(runs: PlacedRuns) -> Told {
    let counts = vec![
        count(Counted::PlacedRuns, runs.ended),
        count(Counted::PlacedRefused, runs.refused),
    ];
    of(runs.program, None, counts)
}
