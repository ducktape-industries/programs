//! A go of somebody who has a guard: by that guard alone, and what takes it back by any key of theirs.

use super::*;
use crate::counts;

const FACE: &[u8] = b"the ring account's face";

#[test]
fn whoever_has_a_guard_lets_an_arrived_release_in_by_it_alone() {
    let host = host();
    host.guarded_identity(who_is_here(), RING, FACE);
    follow(&host, STABLE, true);
    let released = released(STABLE, chat(NEW, Params::Kept));
    arrive(&host, &peer(THEIRS), released).unwrap();
    let by_the_face = || base().signed(FACE.to_vec(), Some(RING));
    let go = || Op::Go { arrival: 1 };

    run(&host, signed(RING), Op::Withdraw { arrival: 1 }).unwrap();
    for op in [go(), Op::GoLatest { after: None }] {
        assert!(counts(&op), "{op:?}");
        let refused = run(&host, signed(RING), op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        assert!(refused.message.contains("your face"), "{refused}");
    }
    assert_eq!(arrival(&host, 1).state, State::Withdrawn);

    run(&host, by_the_face(), go()).unwrap();
    assert_eq!(arrival(&host, 1).state, State::Requesting);
}
