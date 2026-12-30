//! What an op of identity's does, as whoever carries it for somebody is told: a block is its sender's.
use deeds_trait::{Deed, Deeds};

use super::*;

fn does(op: Op) -> Vec<Deed> {
    crate::Identity::deeds(
        &memory().query(env(Origin::Root, None, 100)),
        abi::encode(&op),
    )
    .unwrap()
}

#[test]
fn a_block_is_its_senders_and_a_name_is_the_accounts_it_is_given_to() {
    let block = Op::Block {
        account: 4,
        blocked: true,
    };
    let what = "whom an account blocks".to_owned();
    assert_eq!(does(block), [Deed::Sets { what }]);
    let what = "whose requests an account approves without being asked".to_owned();
    assert_eq!(does(Op::AskMeAgain), [Deed::Sets { what }]);
    let named = Op::SetName {
        account: 4,
        name: "Ada".into(),
    };
    assert_eq!(does(named), []);
}
