//! What an op of chat's does, as whoever carries it for somebody is told: a seat taken is its sender's.
use deeds_trait::{Deed, Deeds};

use super::*;

fn does(op: Op) -> Vec<Deed> {
    let chat = Chat::default();
    crate::Chat::deeds(&chat.reads(), abi::encode(&op)).unwrap()
}

#[test]
fn a_seat_is_taken_for_whoever_sends_it_and_no_other_op_sets_anything_of_its_sender() {
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    let what = "an account's seat in a room".to_owned();
    assert_eq!(does(join), [Deed::Sets { what }]);
    let rename = Op::RenameChannel {
        channel_id: "general".into(),
        name: "Town hall".into(),
    };
    assert_eq!(does(rename), []);
}
