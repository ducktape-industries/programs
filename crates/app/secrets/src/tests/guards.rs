//! A secret whose maker has a guard: let somebody read it by that guard alone, and take it back by any key.

use super::*;

const FACE: &[u8] = b"alice's face";

#[test]
fn somebody_is_let_read_a_secret_by_its_makers_guard_alone_and_kept_from_it_by_any_key() {
    let world = World::new();
    world.create(ALICE, "wifi").unwrap();
    world.chain.hold(FACE.to_vec(), ALICE);
    identity_role::mock::guard(world.devices.rest.clone(), ALICE, FACE);

    let refused = world.send(ALICE, offer("wifi", vec![BOB])).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(
        refused.message.contains("checked that it's you"),
        "{refused}"
    );
    assert!(!world.may_read("wifi", BOB));

    world.signed(FACE, offer("wifi", vec![BOB])).unwrap();
    assert!(world.may_read("wifi", BOB));
    world.withdraw("wifi", BOB);
    assert!(!world.may_read("wifi", BOB));

    let label = "the shop's wifi".into();
    let name = "wifi".into();
    world.send(ALICE, Op::Relabel { name, label }).unwrap();
    let name = "wifi".into();
    world.send(ALICE, Op::Remove { name }).unwrap();
}
