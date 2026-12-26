//! The turn's older rows: the upgrade's walk lets them go a bounded page a block, with the owed counter,
//! and books nothing more once none is left.
use ::program::{MockChain, Origin};

use crate::Op;
use crate::retired::{ANSWERING, LAST_RESPONDERS, OWED_AT, OWED_NEXT, TURNS};

const ADA: &[u8] = b"ada-key";
const GENERAL: &str = "chat room general";

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.register(crate::PROGRAM, 900);
    identity_contract::mock::answer_identity(&chain);
    chain.hold(ADA.to_vec(), 1);
    chain
}

fn rows_left(chain: &MockChain) -> (usize, usize, usize, usize, Option<u64>) {
    let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    (
        TURNS.all(&ctx).unwrap().len(),
        LAST_RESPONDERS.all(&ctx).unwrap().len(),
        OWED_AT.all(&ctx).unwrap().len(),
        ANSWERING.all(&ctx).unwrap().len(),
        OWED_NEXT.get(&ctx).unwrap(),
    )
}

#[test]
fn an_upgrade_lets_every_older_row_go_a_page_a_block_and_then_stops() {
    let chain = chain();
    {
        let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
        for seq in 1..=30 {
            TURNS.put(&ctx, &(GENERAL.to_owned(), seq), &vec![4]);
        }
        LAST_RESPONDERS.put(&ctx, &(GENERAL.to_owned(), None), &(4, 3));
        let at = (GENERAL.to_owned(), GENERAL.to_owned(), 3, 4);
        OWED_AT.put(&ctx, &at, &1);
        ANSWERING.put(&ctx, &(GENERAL.to_owned(), Some(1), 4), &7);
        OWED_NEXT.put(&ctx, &2);
    }
    chain
        .submit(Origin::Signed(ADA.to_vec()), crate::PROGRAM, &Op::CarryOn)
        .unwrap();
    let blocks = crate::upgrade::MOVES.len() as u64 + 2;
    for height in 1..blocks {
        chain.at(height, 0);
    }
    assert_eq!(rows_left(&chain), (0, 0, 0, 0, None));
}
