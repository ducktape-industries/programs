//! When a block comes, as the reader's clock would say it: an estimate counted from the tip a node
//! applied last at its network's own block time, since a chain keeps heights and no hours.
use serde::{Deserialize, Serialize};

use crate::prelude::*;

const MINUTE_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockClock {
    pub height: u64,
    pub time: u64,
    pub block_ms: u64,
}

impl BlockClock {
    /// The time is the newest block's own: `chain.status` says when the network was founded, which is
    /// the time of a chain that has no block yet.
    pub async fn read(host: &Host) -> Result<BlockClock, Error> {
        let newest = host.ask::<ChainFacts>(FactsAsk {
            before: None,
            limit: 1,
        });
        let (network, newest) = futures::try_join!(host.ask::<ChainStatus>(()), newest)?;
        let founded = (0, network.time);
        let tip = newest.blocks.first().map(|tip| (tip.height, tip.time));
        let (height, time) = tip.unwrap_or(founded);
        Ok(BlockClock {
            height,
            time,
            block_ms: network.block_time_ms,
        })
    }

    pub fn at(&self, block: u64) -> String {
        let comes = self.comes(block);
        let clock = design::clock(comes);
        let day = design::day(comes);
        match day == design::day(self.time) {
            true => clock,
            false => format!("{day}, {clock}"),
        }
    }

    pub fn came(&self, block: u64) -> u64 {
        let behind = self.height.saturating_sub(block);
        self.time
            .saturating_sub(behind.saturating_mul(self.block_ms))
    }

    pub fn takes(&self, blocks: u64) -> String {
        let minutes = blocks.saturating_mul(self.block_ms).div_ceil(MINUTE_MS);
        design::plural(minutes.max(1), "minute", "minutes")
    }

    /// The newest block came: it is the tip from here on once that moves by a minute, or to another day,
    /// when one of the `blocks` a view says a time of comes. Answers whether it did, so whether to draw.
    pub fn heard(&mut self, height: u64, time: u64, blocks: impl IntoIterator<Item = u64>) -> bool {
        let tip = BlockClock {
            height,
            time,
            ..*self
        };
        let mut blocks = blocks.into_iter();
        let corrects = blocks.any(|block| tip.corrects_by_a_minute_or_a_day(self, block));
        if corrects {
            *self = tip;
        }
        corrects
    }

    fn corrects_by_a_minute_or_a_day(&self, said: &BlockClock, block: u64) -> bool {
        let off = self.comes(block).abs_diff(said.comes(block)) >= MINUTE_MS;
        let turned = design::day(self.time) != design::day(said.time);
        off || turned
    }

    fn comes(&self, block: u64) -> u64 {
        let ahead = block.saturating_sub(self.height);
        self.time
            .saturating_add(ahead.saturating_mul(self.block_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: u64 = 1_800_000_000_000;

    fn tip(height: u64, time: u64) -> BlockClock {
        BlockClock {
            height,
            time,
            block_ms: 1_000,
        }
    }

    #[test]
    fn a_block_is_said_as_the_time_it_comes_and_the_day_when_that_is_another() {
        let clock = tip(100, NOON);
        assert_eq!(clock.at(160), design::clock(NOON + 60_000));
        assert_eq!(clock.at(40), design::clock(NOON), "it has come");
        let days = 3 * 86_400;
        let comes = NOON + days * 1_000;
        let another_day = format!("{}, {}", design::day(comes), design::clock(comes));
        assert_eq!(clock.at(100 + days), another_day);
    }

    #[test]
    fn a_block_that_has_come_came_as_long_ago_as_the_blocks_since_take() {
        let clock = tip(100, NOON);
        assert_eq!(clock.came(40), NOON - 60_000);
        assert_eq!(clock.came(100), NOON);
        assert_eq!(clock.came(160), NOON, "it is yet to come");
    }

    #[test]
    fn a_later_tip_corrects_a_time_only_once_it_is_a_minute_off() {
        let said = tip(100, NOON);
        let on_pace = tip(200, NOON + 100_000);
        assert!(!on_pace.corrects_by_a_minute_or_a_day(&said, 1_000));
        let seconds_late = tip(200, NOON + 159_000);
        assert!(!seconds_late.corrects_by_a_minute_or_a_day(&said, 1_000));
        let a_minute_late = tip(200, NOON + 160_000);
        assert!(a_minute_late.corrects_by_a_minute_or_a_day(&said, 1_000));
        let the_next_day = tip(86_500, NOON + 86_400_000);
        assert!(the_next_day.corrects_by_a_minute_or_a_day(&said, 200_000));
    }

    #[test]
    fn a_tip_is_kept_as_what_the_next_is_measured_against_only_where_it_corrects() {
        let mut clock = tip(100, NOON);
        assert!(!clock.heard(200, NOON + 159_000, [1_000]));
        assert_eq!(clock, tip(100, NOON));
        assert!(!clock.heard(200, NOON + 160_000, []), "no time is said");
        assert!(clock.heard(200, NOON + 160_000, [1_000]));
        assert_eq!(clock, tip(200, NOON + 160_000));
        assert!(!clock.heard(300, NOON + 260_000, [1_000]), "on pace again");
    }
}
