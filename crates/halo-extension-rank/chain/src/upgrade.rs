//! What an upgrade does before anyone meets the new code: the rankers earlier builds kept as each
//! node owner's offer go into the one network pool, a page a run.
use ::program::{Error, ExecCtx};
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use moves::Move;
use store::Map;

use crate::{Kept, ON_NODE, Op, POOL, State, Wire, config, readied};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Offered {
    pub(crate) name: String,
    pub(crate) url: String,
    pub(crate) model: String,
    pub(crate) sealed: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct OwnersOffer {
    pub(crate) owner: AccountNumber,
    pub(crate) rankers: Vec<Offered>,
}

pub(crate) const OFFERS: Map<Vec<u8>, OwnersOffer> = Map::new("offers/");

pub(crate) const MOVES: &[Move] = &[Move::new("offers into the pool", |ctx, after| {
    into_the_pool_page(ctx, moves::row(after), 20)
})
.out_of(&[OFFERS.prefix()])];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}

pub(crate) fn into_the_pool_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = OFFERS.batch(ctx, after.as_deref(), limit)?;
    if walked.rows.is_empty() {
        return Ok(None);
    }
    let endpoints = config(ctx)?.endpoints;
    for (node, made) in walked.rows {
        OFFERS.remove(ctx, &node);
        let its_owner_still_offers = halo_queue::claimed_owner(ctx, &node)? == Some(made.owner);
        if !its_owner_still_offers {
            continue;
        }
        for ranker in made.rankers {
            let name_is_free = POOL.get(ctx, &ranker.name)?.is_none();
            if name_is_free && endpoints.contains(&ranker.url) {
                into_the_pool(ctx, &node, made.owner, ranker);
            }
        }
    }
    Ok(walked.next)
}

fn into_the_pool(ctx: &ExecCtx, node: &[u8], owner: AccountNumber, ranker: Offered) {
    let name = ranker.name;
    let kept = Kept {
        node: node.to_vec(),
        url: ranker.url,
        model: ranker.model,
        sealed: ranker.sealed,
        owner,
        state: State::Ready,
        wire: Later(Wire::Jev),
    };
    POOL.put(ctx, &name, &kept);
    ON_NODE.insert(ctx, &(node.to_vec(), name.clone()));
    readied(ctx, node, &name);
}
