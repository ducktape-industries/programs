use super::*;

#[test]
fn a_validator_can_publish_its_first_direct_address_after_genesis() {
    let store = MockHost::default();
    let mut founder = member(1);
    founder.halo.clear();
    let genesis = abi::encode(&Genesis {
        validators: vec![founder, member(2)],
        member_cap: 2,
        queries: QueryPolicy::Signed,
    });
    Valset::init(&store.exec(env(Origin::Root)), &genesis).unwrap();
    assert_eq!(validators(&store), [key(1), key(2)]);
    assert!(held(&store, 1).unwrap().halo.is_empty());
    assert_eq!(held(&store, 2), Some(membership(2, Role::Validator)));
    assert_eq!(halo_cleared(&store), [key(1)]);
    let empty = Op::SetHalo {
        halo: String::new(),
    };
    assert_eq!(refused(&store, 1, empty), code::INVALID_INPUT);
    assert_eq!(halo_cleared(&store), [key(1)]);
    run(&store, 1, Op::SetHalo { halo: halo(1) }).unwrap();
    assert_eq!(held(&store, 1), Some(membership(1, Role::Validator)));
    assert!(halo_cleared(&store).is_empty());
}
