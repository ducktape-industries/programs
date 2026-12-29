//! Which key an account's copies are sealed to: one its own live MLS key signed, and none once a key
//! that could open it left.
use super::*;

fn keys(world: &World, accounts: &[u64]) -> Vec<Option<AccountKey>> {
    let accounts = accounts.to_vec();
    match world.ask(Query::Keys { accounts }) {
        Reply::Keys(keys) => (keys.into_iter())
            .map(|key| key.map(|key| key.account_key))
            .collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_key_is_taken_only_from_the_accounts_live_mls_key_and_with_its_signature() {
    let world = World::new();
    let set = world.set_key(BOB, 1);
    let no_group = world.send(BOB, set.clone()).unwrap_err();
    assert_eq!(no_group.code, code::WRONG_STATE);
    world.founds(BOB, 1);
    let earlier = world.send(BOB, world.set_key(BOB, 2)).unwrap_err();
    assert_eq!(earlier.code, code::WRONG_STATE);
    let Op::SetKey {
        account_key,
        signature,
        public,
    } = set.clone()
    else {
        panic!("set_key sets a key");
    };
    let swapped = Op::SetKey {
        account_key,
        signature: signature.clone(),
        public: vec![9; SEALING_KEY],
    };
    let swapped = world.send(BOB, swapped).unwrap_err();
    assert_eq!(
        swapped.code,
        code::INVALID_INPUT,
        "another key in its place"
    );
    let short = Op::SetKey {
        account_key,
        signature,
        public: public[1..].to_vec(),
    };
    let short = world.send(BOB, short).unwrap_err();
    assert_eq!(short.code, code::INVALID_INPUT);
    let of_bob = world.send(CAROL, set.clone()).unwrap_err();
    assert_eq!(of_bob.code, code::WRONG_STATE);
    assert_eq!(keys(&world, &[BOB, CAROL]), [None, None]);
    world.send(BOB, set).unwrap();
    assert_eq!(keys(&world, &[CAROL, BOB]), [None, Some(account_key)]);
}

#[test]
fn a_key_is_answered_until_one_that_opens_it_leaves_and_again_once_it_is_set_anew() {
    let world = World::new();
    world.keyed(BOB, 1);
    world.leaves(BOB, 1);
    assert_eq!(keys(&world, &[BOB]), [None]);
    world.founds(BOB, 2);
    assert_eq!(keys(&world, &[BOB]), [None], "the one set is the earlier");
    world.send(BOB, world.set_key(BOB, 2)).unwrap();
    assert_eq!(keys(&world, &[BOB]), [Some(account_key(BOB, 2))]);
}

#[test]
fn an_accounts_groups_stay_under_the_name_the_program_first_had() {
    let mut world = World::new();
    world.keyed(BOB, 1);
    let named = "ducktape-industries/keeps";
    world.chain.rename(PROGRAM, named).unwrap();
    let rows = world.chain.host(PROGRAM).borrow().state.clone();
    let host = world.chain.seat::<Secrets>(named);
    host.borrow_mut().state = rows;
    let accounts = vec![BOB];
    let keys: Reply = world.chain.query(named, &Query::Keys { accounts }).unwrap();
    assert!(matches!(keys, Reply::Keys(keys) if keys[0].is_some()));
    let kept_as: Reply = world.chain.query(named, &Query::KeptAs).unwrap();
    assert_eq!(kept_as, Reply::KeptAs(PROGRAM.into()));
}
