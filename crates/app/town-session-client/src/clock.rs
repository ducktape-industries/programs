//! Town's presentation clock over verified session receipts.
//!
//! Receipt and display/input timestamps are the same host monotonic microsecond
//! clock. Session ticks are not wall time. Reset starts a new authority timeline;
//! ordinary updates never rewind a pose already sampled in that timeline.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    ZeroTickPeriod,
    NotReady,
    StaleTick,
    StaleReceipt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Origin {
    tick: u64,
    at_micros: u64,
    presented: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionClock {
    tick_micros: u64,
    origin: Option<Origin>,
}

impl SessionClock {
    pub fn new(tick_micros: u64) -> Result<Self, Error> {
        if tick_micros == 0 {
            return Err(Error::ZeroTickPeriod);
        }
        Ok(Self {
            tick_micros,
            origin: None,
        })
    }

    /// Every verified Reset replaces the timeline, even when its tick is lower.
    /// The caller separately clears prediction and invalidates old callbacks.
    pub fn reset(&mut self, tick: u64, at_micros: u64) {
        self.origin = Some(Origin {
            tick,
            at_micros,
            presented: tick,
        });
    }

    /// A verified ordinary Tick's receipt origin. Equal ticks/receipts are valid;
    /// same-tick input ordering is the stream's, not this presentation helper's.
    /// Failure leaves the clock unchanged. This does not verify signatures/roots.
    pub fn received(&mut self, tick: u64, at_micros: u64) -> Result<(), Error> {
        let current = self.origin.ok_or(Error::NotReady)?;
        if tick < current.tick {
            return Err(Error::StaleTick);
        }
        if at_micros < current.at_micros {
            return Err(Error::StaleReceipt);
        }
        self.origin = Some(Origin {
            tick,
            at_micros,
            presented: current.presented.max(tick),
        });
        Ok(())
    }

    /// Project from the receipt instant, not from the previous display frame.
    /// Fractional milliseconds are kept implicitly in the absolute delta, so
    /// frame partition never truncates them away. A late callback cannot rewind.
    pub fn at(&mut self, at_micros: u64) -> Result<u64, Error> {
        let origin = self.origin.as_mut().ok_or(Error::NotReady)?;
        let elapsed = at_micros.saturating_sub(origin.at_micros) / self.tick_micros;
        let projected = origin.tick.saturating_add(elapsed);
        origin.presented = origin.presented.max(projected);
        Ok(origin.presented)
    }

    /// Hiding/teardown invalidates this origin. A fresh Reset is required;
    /// returning to a view must not extrapolate its disconnected idle duration.
    pub fn clear(&mut self) {
        self.origin = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> SessionClock {
        SessionClock::new(1000).unwrap()
    }

    #[test]
    fn requires_a_nonzero_period_and_a_verified_origin() {
        assert_eq!(SessionClock::new(0), Err(Error::ZeroTickPeriod));
        let mut c = clock();
        assert_eq!(c.at(1000), Err(Error::NotReady));
        assert_eq!(c.received(1, 1000), Err(Error::NotReady));
    }

    #[test]
    fn first_peer_after_long_idle_is_not_charged_the_old_idle_gap() {
        let mut c = clock();
        c.reset(10, 10_000_000);
        assert_eq!(c.at(10_000_000), Ok(10));
        assert_eq!(c.at(10_005_000), Ok(15));
    }

    #[test]
    fn verification_delay_counts_from_receipt_not_callback_time() {
        let mut c = clock();
        c.reset(10, 1_000_000);
        assert_eq!(c.at(1_007_000), Ok(17));
        c.received(20, 1_009_000).unwrap();
        assert_eq!(c.at(1_015_000), Ok(26));
    }

    #[test]
    fn submillisecond_frame_partitions_keep_the_remainder() {
        for step in [1, 7, 333, 500, 999, 1000, 16667] {
            let mut c = clock();
            c.reset(3, 10_000);
            for dt in (0..100_000).step_by(step) {
                assert_eq!(c.at(10_000 + dt), Ok(3 + dt / 1000));
            }
            assert_eq!(c.at(110_000), Ok(103));
        }
    }

    #[test]
    fn ordinary_lagging_receipt_cannot_rewind_a_rendered_pose() {
        let mut c = clock();
        c.reset(0, 0);
        assert_eq!(c.at(100_000), Ok(100));
        c.received(80, 100_000).unwrap();
        assert_eq!(c.at(100_000), Ok(100));
        assert_eq!(c.at(119_000), Ok(100));
        assert_eq!(c.at(121_000), Ok(101));
    }

    #[test]
    fn a_newer_authoritative_tick_advances_the_floor() {
        let mut c = clock();
        c.reset(0, 0);
        assert_eq!(c.at(10_000), Ok(10));
        c.received(50, 20_000).unwrap();
        assert_eq!(c.at(20_000), Ok(50));
        assert_eq!(c.at(21_000), Ok(51));
    }

    #[test]
    fn same_tick_items_keep_stream_order_without_inventing_ticks() {
        let mut c = clock();
        c.reset(20, 1_000_000);
        c.received(20, 1_000_000).unwrap();
        c.received(20, 1_000_500).unwrap();
        assert_eq!(c.at(1_000_600), Ok(20));
        assert_eq!(c.at(1_001_500), Ok(21));
    }

    #[test]
    fn stale_items_fail_without_partially_updating_clock() {
        let mut c = clock();
        c.reset(10, 1000);
        let before = c;
        assert_eq!(c.received(9, 2000), Err(Error::StaleTick));
        assert_eq!(c, before);
        assert_eq!(c.received(11, 999), Err(Error::StaleReceipt));
        assert_eq!(c, before);
    }

    #[test]
    fn late_frame_timestamp_cannot_rewind_or_double_count() {
        let mut c = clock();
        c.reset(10, 10_000);
        assert_eq!(c.at(20_000), Ok(20));
        assert_eq!(c.at(15_000), Ok(20));
        assert_eq!(c.at(20_000), Ok(20));
        assert_eq!(c.at(21_000), Ok(21));
    }

    #[test]
    fn reset_replaces_old_tail_and_can_lower_tick() {
        let mut c = clock();
        c.reset(500, 0);
        assert_eq!(c.at(1_000_000), Ok(1500));
        c.reset(100, 1_000_000);
        assert_eq!(c.at(1_000_000), Ok(100));
        assert_eq!(c.at(1_005_000), Ok(105));
    }

    #[test]
    fn clear_never_resumes_hidden_interval_without_a_reset() {
        let mut c = clock();
        c.reset(10, 0);
        c.clear();
        assert_eq!(c.at(1_000_000), Err(Error::NotReady));
        c.reset(20, 1_000_000);
        assert_eq!(c.at(1_000_000), Ok(20));
    }

    #[test]
    fn enormous_host_times_and_tick_origins_never_wrap() {
        let mut c = clock();
        c.reset(u64::MAX - 2, 0);
        assert_eq!(c.at(u64::MAX), Ok(u64::MAX));
        c.reset(10, u64::MAX - 100);
        assert_eq!(c.at(u64::MAX), Ok(10));
        assert_eq!(c.at(0), Ok(10));
    }
}
