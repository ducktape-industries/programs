//! What an op of ownership's does, as whoever carries it for somebody is told (the trait `deeds`): a
//! default is its sender's.
use ::program::within::Sealed;
use deeds_trait::{Deed, Query as Asked, Reply as Told};

use super::*;

fn does(op: &Op) -> Vec<Deed> {
    let op = abi::encode(op);
    let asked = Sealed::of::<deeds_trait::Op>(&Asked::Of { op });
    match chain().query(PROGRAM, &asked).unwrap() {
        Told::Of(deeds) => deeds,
        other => panic!("Of answers deeds: {other:?}"),
    }
}

#[test]
fn a_default_is_its_senders_and_a_retired_policy_is_everyones_under_it() {
    let starts_on = Op::SetDefault {
        scope: Scope::Global,
        policy: Some(3),
    };
    let what = "the policy an account's new things start on".to_owned();
    assert_eq!(does(&starts_on), [Deed::Sets { what }]);
    assert_eq!(does(&Op::Retire { policy: 3 }), []);
}
