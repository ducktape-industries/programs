//! Which writes harness awaits the answer of: a rank ask is awaited whether the agent names rank by
//! the id it had before its rename or by its new id.

use programs_contract::renames::Renames;

use crate::calls::answered_whole;

fn asking() -> Vec<u8> {
    let ask = rank::Ask {
        question: "which job touched halo".into(),
        limit: 5,
        ranker: None,
        skip_status: None,
        items: Vec::new(),
    };
    abi::encode(&rank::Op::Rank { ask, wait: None })
}

#[test]
fn a_rank_ask_is_awaited_by_either_name_rank_has_had() {
    let old = "rank";
    let renamed = Renames::of(old, rank::PROGRAM);
    for target in [old, rank::PROGRAM] {
        let awaited = answered_whole(&renamed, None, target, &asking());
        assert!(awaited, "{target}");
    }
    let unrenamed = Renames::default();
    assert!(answered_whole(&unrenamed, None, rank::PROGRAM, &asking()));
    assert!(!answered_whole(&unrenamed, None, old, &asking()));
    let expiring = abi::encode(&rank::Op::Expire { id: 1 });
    assert!(!answered_whole(&renamed, None, rank::PROGRAM, &expiring));
}
