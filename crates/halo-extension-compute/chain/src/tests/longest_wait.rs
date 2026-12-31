//! What a reading of the longest wait sees as runs join, leave and come back.
use super::*;
use crate::waiting::{BY_TIME, JOINED};

fn waits(chain: &MockChain) -> Vec<LongestWait> {
    let Reply::LongestWaits(waits) = chain.query(PROGRAM, &Query::LongestWaits).unwrap() else {
        panic!("LongestWaits answers once per turn")
    };
    waits
}

fn wait(turn: &str, id: Option<u64>, since: u64) -> LongestWait {
    LongestWait {
        turn: turn.to_owned(),
        id,
        since,
    }
}

#[test]
fn a_build_others_wait_on_waits_for_a_place_not_for_its_own_end() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    chain.at(2, 1000);
    run_asking(&chain, agent, FIRST_TURN, &[], None, None);
    run_asking(&chain, agent, LAST_TURN, &[], None, None);
    chain.at(3, 6000);
    let ahead = br#"{"command":["true"],"ahead":true}"#;
    run_asking(&chain, agent, ahead, &[], None, None);
    chain.at(4, 8200);
    run_asking(&chain, agent, FIRST_TURN, &[], None, None);
    run_asking(&chain, agent, FIRST_TURN, &[], None, None);
    chain.at(5, 908_200);
    assert_eq!(
        waits(&chain),
        [
            wait("first", Some(4), 8200),
            wait("ahead", Some(3), 6000),
            wait("usual", None, 908_200),
            wait("last", Some(2), 1000),
        ]
    );
    ask(&chain, agent, Op::Cancel { id: 4 });
    assert_eq!(waits(&chain)[0], wait("first", Some(5), 8200));
    ends(&chain, 1);
    assert_eq!(handed(&chain, 5), Some(NODE));
    chain.at(6, 930_000);
    assert_eq!(waits(&chain)[0], wait("first", None, 930_000));
}

#[test]
fn a_run_given_back_keeps_its_earlier_number_but_not_an_earlier_wait() {
    let World { chain, agent } = world();
    chain.at(2, 400);
    run(&chain, agent, &[]);
    chain.at(3, 600);
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE));
    at_once(&chain, OWNER_KEY, NODE, Some(0)).unwrap();
    chain.at(4, 900);
    run(&chain, agent, &[]);
    chain.at(5, 1400);
    from_the_node(
        &chain,
        &Op::Requeue {
            id: 1,
            why: "restarted".into(),
        },
    )
    .unwrap();
    assert_eq!(waits(&chain)[2], wait("usual", Some(2), 900));
    ask(&chain, agent, Op::Cancel { id: 2 });
    assert_eq!(waits(&chain)[2], wait("usual", Some(1), 1400));
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE));
    assert_eq!(waits(&chain)[2], wait("usual", None, 1400));
}

#[test]
fn a_wait_from_before_times_were_kept_neither_hides_a_timed_one_nor_gets_a_time() {
    let World { chain, agent } = world();
    chain.at(2, 1200);
    run(&chain, agent, &[]);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    waiting::JOINED.remove(&ctx, &1);
    waiting::BY_TIME.remove(&ctx, &("usual".into(), 1200, 1));
    chain.at(3, 2300);
    assert_eq!(waits(&chain)[2], wait("usual", None, 2300));
    run_waiting(&chain, agent, &[], None, Some(3));
    assert_eq!(waits(&chain)[2], wait("usual", Some(2), 2300));
    ask(&chain, agent, Op::Cancel { id: 1 });
    chain.at(8, 9100);
    assert_eq!(state(&chain, 2), None);
    assert_eq!(waits(&chain)[2], wait("usual", None, 9100));
    assert!(waiting::JOINED.all(&ctx).unwrap().is_empty());
}

#[test]
fn a_time_left_over_from_before_older_code_ran_is_dropped_as_this_code_is_taken_again() {
    let World { chain, .. } = world();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    JOINED.put(&ctx, &7, &400);
    BY_TIME.insert(&ctx, &("first".to_owned(), 400, 7));
    let older = ::program::BlobId::Sha256([0; 32]);
    chain.upgrade(PROGRAM, older).unwrap();
    for _ in 0..20 {
        let anyone = Origin::Signed(OTHER_KEY.to_vec());
        chain.submit(anyone, PROGRAM, &Op::CarryOn).unwrap();
    }
    assert!(moves::are_done(&ctx, crate::upgrade::MOVES).unwrap());
    chain.at(2, 1000);
    assert_eq!(waits(&chain)[0], wait("first", None, 1000));
    assert_eq!(JOINED.get(&ctx, &7).unwrap(), None);
}
