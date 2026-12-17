//! The queued runs this node takes next: asked of compute's Claimable whenever the queue, this
//! node's offer or the runs it has yet to report on move, and taken with one landed Claim.
use abi::role::halo::{Event, FollowAsk, QUERY, QueryAsk};
use compute::{Op, PageRequest, Query, Reply};
use program::kernel::error_from;
use program::{Ctx, Error, wrong_state};

use crate::land;

pub(crate) const CLAIMS_FOLLOWED: u32 = halo_queue::PLACEMENTS_FOLLOWED + 1;

pub(crate) fn following(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: CLAIMS_FOLLOWED,
        program: program.to_owned(),
        prefixes: compute::claim_rows(node),
    }
}

pub(crate) fn moved(event: &Event) -> bool {
    matches!(
        event,
        Event::Seeded {
            id: CLAIMS_FOLLOWED,
            ..
        } | Event::Changed {
            id: CLAIMS_FOLLOWED,
            ..
        } | Event::Unanswered {
            id: CLAIMS_FOLLOWED,
            ..
        }
    )
}

pub(crate) async fn claimed(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let asked = Query::Claimable {
            node: node.to_vec(),
            page,
        };
        let asked = QueryAsk {
            program: ctx.env().program.clone(),
            query: abi::encode(&asked),
        };
        let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
        let reply: Reply = abi::decode(&answer).map_err(error_from)?;
        let Reply::Claimable(claimable) = reply else {
            return Err(wrong_state("compute answered Claimable with another reply"));
        };
        if !claimable.items.is_empty() {
            let claim = Op::Claim {
                ids: claimable.items,
            };
            return land(ctx, &claim).await.map(drop);
        }
        let Some(next) = claimable.next else {
            return Ok(());
        };
        after = Some(next);
    }
}
