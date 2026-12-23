//! When a block comes, as the reader's clock would say it: counted from the tip this node applied
//! last, at the network's block time (README).
use serde::{Deserialize, Serialize};
use view::methods::ChainStatus;
use view::prelude::*;

const MINUTE_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clock {
    pub height: u64,
    pub time: u64,
    pub block_ms: u64,
}

pub async fn read(host: &Host) -> Result<Clock, Error> {
    let tip = host.ask::<ChainStatus>(()).await?;
    Ok(Clock {
        height: tip.height,
        time: tip.time,
        block_ms: tip.block_time_ms,
    })
}

impl Clock {
    pub fn at(&self, block: u64) -> String {
        let ahead = block.saturating_sub(self.height);
        let comes = self
            .time
            .saturating_add(ahead.saturating_mul(self.block_ms));
        let clock = design::clock(comes);
        let day = design::day(comes);
        match day == design::day(self.time) {
            true => clock,
            false => format!("{day}, {clock}"),
        }
    }

    pub fn takes(&self, blocks: u64) -> String {
        let minutes = blocks.saturating_mul(self.block_ms).div_ceil(MINUTE_MS);
        design::plural(minutes.max(1), "minute", "minutes")
    }
}
