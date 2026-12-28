//! Nonoverlapping writer phases; block age and nested recording details never stack twice.
use node_wire::tells::{SlowBlock, SlowBlocksPage};
use serde::{Deserialize, Serialize};

/// What the node remembers of the blocks it was slow to apply.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Processing {
    pub(crate) observed_at_ms: u64,
    pub(crate) node_started_at_ms: u64,
    pub(crate) node_started_at_height: u64,
    pub(crate) block_time_ms: u64,
    pub(crate) oldest_remembered: Option<u64>,
    pub(crate) blocks: Vec<SlowBlock>,
}

impl From<SlowBlocksPage> for Processing {
    fn from(page: SlowBlocksPage) -> Self {
        Self {
            observed_at_ms: page.observed_at_ms,
            node_started_at_ms: page.node_started_at_ms,
            node_started_at_height: page.node_started_at_height,
            block_time_ms: page.block_time_ms,
            oldest_remembered: page.oldest_remembered,
            blocks: page
                .blocks
                .iter()
                .filter_map(|block| block.read())
                .collect(),
        }
    }
}

pub(crate) fn phases(block: &SlowBlock) -> Option<[(&'static str, u64); 9]> {
    let mut parts = [
        (say!(executing), block.executing_ms),
        (say!(committing), block.committing_ms),
        (say!(verifying), block.verifying_ms),
        (say!(publishing), block.publishing_ms),
        (say!(recording), block.recording_ms),
        (say!(receipting), block.receipting_ms),
        (say!(seating), block.seating_ms),
        (say!(snapshot), block.snapshot_ms),
        (say!(other_rounding), 0),
    ];
    let measured = parts
        .iter()
        .try_fold(0u64, |sum, (_, ms)| sum.checked_add(*ms))?;
    parts[8].1 = block.total_ms.checked_sub(measured)?;
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_age_commands_and_nested_recording_details_are_not_added_again() {
        let block = SlowBlock {
            total_ms: 100,
            executing_ms: 20,
            committing_ms: 15,
            verifying_ms: 5,
            recording_ms: 30,
            proposer_ms: 15,
            history_ms: 15,
            behind_ms: 1000,
            commands_ms: 500,
            ..Default::default()
        };
        let parts = phases(&block).unwrap();
        assert_eq!(parts.iter().map(|(_, ms)| *ms).sum::<u64>(), 100);
        assert_eq!(parts.last().unwrap().1, 30);
    }

    #[test]
    fn inconsistent_or_overflowing_phases_are_not_drawn_as_a_valid_stack() {
        let block = SlowBlock {
            total_ms: 5,
            executing_ms: 6,
            ..Default::default()
        };
        assert!(phases(&block).is_none());
        let block = SlowBlock {
            total_ms: u64::MAX,
            executing_ms: u64::MAX,
            committing_ms: 1,
            ..Default::default()
        };
        assert!(phases(&block).is_none());
    }
}
