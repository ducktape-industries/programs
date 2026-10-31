use super::*;

fn fact(height: u64, time: u64, txs: u32) -> Facts {
    Facts {
        height,
        time,
        txs,
        id: [height as u8; 32],
        parent: [height.saturating_sub(1) as u8; 32],
        ..Facts::default()
    }
}

#[test]
fn unordered_history_has_intervals_only_after_its_first_block() {
    let history = samples(&[fact(12, 4000, 3), fact(10, 1000, 2), fact(11, 2000, 4)]);
    assert_eq!(
        history.iter().map(|point| point.height).collect::<Vec<_>>(),
        vec![10, 11, 12]
    );
    assert_eq!(history[0].interval_ms, None);
    assert_eq!(history[0].transactions_per_second(), None);
    assert_eq!(history[1].interval_ms, Some(1000));
    assert_eq!(history[1].transactions_per_second(), Some(4.));
    assert_eq!(history[2].transactions_per_second(), Some(1.5));
}

#[test]
fn a_missing_block_does_not_become_a_long_measured_interval() {
    let history = samples(&[fact(10, 1000, 1), fact(12, 4000, 0), fact(13, 5000, 0)]);
    assert_eq!(history[1].interval_ms, None);
    assert_eq!(history[1].transactions_per_second(), None);
    assert_eq!(history[2].transactions_per_second(), Some(0.));
}

#[test]
fn mismatched_ancestry_and_nonincreasing_times_are_unknown() {
    for time in [1000, 500] {
        assert_eq!(
            samples(&[fact(10, 1000, 0), fact(11, time, 1)])[1].interval_ms,
            None
        );
    }
    let mut unlinked = fact(11, 2000, 1);
    unlinked.parent = [99; 32];
    assert_eq!(samples(&[fact(10, 1000, 0), unlinked])[1].interval_ms, None);
}
