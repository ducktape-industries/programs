//! When a change takes effect and since when something stands, as a card says them: a length of time and a
//! day, never a number of blocks.
use chrono::DateTime;

use crate::Fact;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60;
const DAY: u64 = 24 * HOUR;

/// How long so many blocks take, in milliseconds, at what the network keeps between two.
pub fn in_blocks(blocks: u64, block_time: Option<u64>) -> Option<u64> {
    block_time.map(|millis| blocks.saturating_mul(millis))
}

/// When a change takes effect that waits `millis` from the block that takes it in: that of the op, or
/// where others approve it first, that of the last approval. None where nobody can say how long.
pub fn takes_effect(millis: Option<u64>, once_approved: bool) -> Fact {
    let when = match (millis.map(length), once_approved) {
        (None, true) => say!(soon_after_the_approval).to_owned(),
        (None, false) => say!(soon).to_owned(),
        (Some(None), true) => say!(right_after_the_approval).to_owned(),
        (Some(None), false) => say!(right_away).to_owned(),
        (Some(Some(length)), true) => say!(length_after_the_approval, length),
        (Some(Some(length)), false) => say!(in_length, length),
    };
    Fact::new(say!(takes_effect), when)
}

/// The same of a change for one moment, `millis` from now, whenever it is approved.
pub fn takes_effect_by(millis: Option<u64>, once_approved: bool) -> Fact {
    let Fact { label, value } = takes_effect(millis, false);
    let value = match once_approved {
        true => say!(when_if_approved_by_then, when = value),
        false => value,
    };
    Fact { label, value }
}

/// A length of time as somebody would say it; none for one too short to say.
fn length(millis: u64) -> Option<String> {
    let minutes = nearest(millis, MINUTE);
    if minutes == 0 {
        return None;
    }
    Some(match (nearest(minutes, HOUR), nearest(minutes, DAY)) {
        (..=1, _) => say!(about_n_minutes, n = minutes),
        (hours @ ..=47, _) => say!(about_n_hours, n = hours),
        (_, days) => say!(about_n_days, n = days),
    })
}

fn nearest(length: u64, unit: u64) -> u64 {
    length.saturating_add(unit / 2) / unit
}

/// The day a moment is on, in UTC, written alike in every language.
pub fn utc_day(millis: u64) -> String {
    let moment = i64::try_from(millis).ok();
    let moment = moment.and_then(DateTime::from_timestamp_millis);
    moment.map_or_else(String::new, |moment| moment.date_naive().to_string())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::{takes_effect, takes_effect_by, utc_day};

    fn after(millis: u64, once_approved: bool) -> String {
        takes_effect(Some(millis), once_approved).value
    }

    #[test]
    fn a_change_says_how_long_it_waits_and_never_in_blocks() {
        assert_eq!(after(1_000, false), "Right away");
        assert_eq!(after(1_000, true), "Right after the approval");
        assert_eq!(after(60_000, true), "About a minute after the approval");
        assert_eq!(after(300_000, false), "In about 5 minutes");
        assert_eq!(after(7_200_000, true), "About 2 hours after the approval");
        assert_eq!(after(3 * 86_400_000, false), "In about 3 days");
        assert_eq!(takes_effect(None, true).value, "Soon after the approval");
        assert_eq!(
            takes_effect_by(Some(300_000), true).value,
            "In about 5 minutes, if it is approved by then"
        );
    }

    #[test]
    fn a_day_is_written_alike_in_every_language() {
        assert_eq!(utc_day(1_798_400_000_000), "2026-12-27");
    }
}
