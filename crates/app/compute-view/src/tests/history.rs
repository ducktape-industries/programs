use super::*;
use resources::Logged;
use std::cell::Cell;
use std::rc::Rc;

fn kept(from: u64, to: u64, points: u64) -> Vec<Logged> {
    let gib = 1u64 << 30;
    (0..points)
        .map(|index| {
            let height = from + (to - from) * index / points;
            let readings = [
                ("node.lat-build-1.cpu_used_m", 16_000),
                ("node.lat-build-1.cpu_m", 64_000),
                ("node.lat-build-1.memory_used", 64 * gib),
                ("node.lat-build-1.memory", 256 * gib),
                ("node.lat-build-1.disk_used", 400 * gib),
                ("node.lat-build-1.disk", 800 * gib),
                ("run.41.1.cpu_used_m", 5_600),
                ("run.41.1.node.lat-build-1", 1),
                ("run.42.1.cpu_used_m", 2_000),
                ("run.42.1.node.lat-build-1", 1),
            ];
            Logged {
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

fn beats_asked(cx: &TestAppContext) -> Vec<(u64, u64, u64)> {
    let asked = cx.host().requests::<Asked<Resources>>();
    asked
        .iter()
        .filter_map(|query| match query {
            Query::Beats {
                from, to, points, ..
            } => Some((*from, *to, *points)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_history_charts_the_chosen_offers_kept_beats_above_its_node_bars_and_extends_as_the_chain_moves()
 {
    let tip = Rc::new(Cell::new(1_000_000u64));
    let mut cx = TestAppContext::new();
    named(&cx);
    let at = tip.clone();
    cx.host()
        .handle::<Asked<Resources>>(move |query| match query {
            Query::Offers { .. } => Ok(Reply::Offers(PageResponse {
                height: at.get(),
                items: vec![offer("lat1", OfferState::Ready)],
                next: None,
            })),
            Query::Beats {
                offer,
                from,
                to,
                points,
            } => {
                assert_eq!(offer, lat());
                Ok(Reply::Beats(kept(from, to, points)))
            }
            other => answer(other, false, &three(), &[]),
        });
    cx.host()
        .handle::<BlobGet>(|_| Ok(Some(CARD.as_bytes().to_vec())));
    cx.open::<Compute>();
    cx.run_until_parked();
    has(
        &cx,
        &[
            "History",
            "CPU",
            "25% now",
            "Memory",
            "Storage",
            "50% now",
            "Runs running",
            "2 now",
            "High 85%",
            "Nodes",
            "lat-build-1",
        ],
    );
    assert_eq!(beats_asked(&cx), [(1_000_000 - 86_400, 1_000_000, 240)]);

    cx.host().stream::<Changes<Resources>>().send(None);
    cx.run_until_parked();
    assert_eq!(
        beats_asked(&cx).len(),
        1,
        "nothing new is read before a stretch passes"
    );

    tip.set(1_000_000 + 360);
    cx.host().stream::<Changes<Resources>>().send(None);
    cx.run_until_parked();
    assert_eq!(beats_asked(&cx)[1], (1_000_000, 1_000_360, 1));

    cx.simulate_click("history-week");
    cx.run_until_parked();
    assert_eq!(beats_asked(&cx)[2], (1_000_360 - 604_800, 1_000_360, 240));
    has(&cx, &["25% now", "2 now"]);
}

#[test]
fn a_sample_counts_each_nodes_runs_and_its_share_in_use() {
    let sample = crate::history::sample_of(kept(0, 10, 1).remove(0));
    let all = crate::history::load(&sample, None);
    assert_eq!(all.cpu, Some(25.));
    assert_eq!(all.storage, Some(50.));
    assert_eq!(all.runs, 2);
    let other = crate::history::load(&sample, Some("lat-build-2"));
    assert_eq!((other.cpu, other.runs), (None, 0));
}
