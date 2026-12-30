//! What is left of the key that opened screenshots: the op that gave it and the query that named it are
//! refused, and its rows go with an upgrade.
use contract::on_chain::NO_OPENER;

use super::*;

#[allow(deprecated)]
#[test]
fn no_computer_is_given_a_key_that_opens_screenshots_and_none_is_named() {
    let chain = chain();
    let gives = Op::Opener {
        node: NODE.to_vec(),
        key: [5; 32],
        sealed: b"sealed to the node".to_vec(),
    };
    for signer in [OWNER_KEY.to_vec(), NODE.to_vec()] {
        let signed = Origin::Signed(signer);
        let refused = chain.submit(signed, PROGRAM, &gives).unwrap_err();
        let said = (refused.code.as_str(), refused.message.as_str());
        assert_eq!(said, (code::INVALID_INPUT, NO_OPENER));
    }
    let named: Result<Reply, Error> = chain.query(PROGRAM, &Query::Opener);
    let refused = named.unwrap_err();
    assert!(refused.message.contains(NO_OPENER), "{refused}");
}

#[test]
fn an_upgrade_clears_the_key_that_opened_screenshots_and_each_computers_copy() {
    let chain = chain();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let copies: Map<Vec<u8>, ([u8; 32], Vec<u8>)> = Map::new("opener/");
    for node in [NODE, OTHER] {
        copies.put(&ctx, &node.to_vec(), &([5; 32], b"sealed".to_vec()));
    }
    Item::<[u8; 32]>::new("opener-key").put(&ctx, &[5; 32]);
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert!(ctx.scan(::program::Range::prefix("opener")).is_empty());
}
