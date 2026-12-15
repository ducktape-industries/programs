//! The turn's older rows: RetireTurns lets them go a bounded page a block, booking the next page
//! itself, and once none is left lets the owed counter go and books nothing more.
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
fn retire_turns_lets_every_older_row_go_a_page_a_block_and_then_stops() {
    let chain = chain();
    {
        let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
        for seq in 1..=3 {
            TURNS.put(&ctx, &(GENERAL.to_owned(), seq), &vec![4]);
        }
        LAST_RESPONDERS.put(&ctx, &(GENERAL.to_owned(), None), &(4, 3));
        let at = (GENERAL.to_owned(), GENERAL.to_owned(), 3, 4);
        OWED_AT.put(&ctx, &at, &1);
        ANSWERING.put(&ctx, &(GENERAL.to_owned(), Some(1), 4), &7);
        OWED_NEXT.put(&ctx, &2);
    }
    let retire = Op::RetireTurns { limit: 2 };
    chain
        .submit(Origin::Signed(ADA.to_vec()), crate::PROGRAM, &retire)
        .unwrap();
    assert_eq!(
        rows_left(&chain),
        (1, 1, 1, 1, Some(2)),
        "one page of two rows a block"
    );
    for height in 1..8 {
        chain.at(height, 0);
    }
    assert_eq!(rows_left(&chain), (0, 0, 0, 0, None));
}

#[test]
fn retire_turns_refuses_a_page_of_nothing() {
    let chain = chain();
    let retire = Op::RetireTurns { limit: 0 };
    assert!(
        chain
            .submit(Origin::Signed(ADA.to_vec()), crate::PROGRAM, &retire)
            .is_err()
    );
}
