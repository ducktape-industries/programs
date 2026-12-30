//! A key that leaves the account. From that very op its versions stand as left, with identity's word of
//! it still to come, until a commit takes the leaf out and brings the next version.
use super::*;

/// Nothing here lets a block go by, so mls was told of nothing that identity did.
#[test]
fn a_phone_lost_reads_nothing_that_is_sealed_from_the_same_block_on() {
    let world = world();
    let (mut laptop, _phone) = world.laptop_and_phone();
    let mut tablet = world.installs_on_a_new(TABLET);
    world.commits(&mut laptop, &[], &mut [&mut tablet], same(1));
    let mut watch = world.installs_on_a_new(b"alice-watch");
    let made_before = commit(&mut tablet, &[], &[&watch.one_time], same(1));
    assert_eq!(
        (world.key(), world.stands(&[1])),
        (Some(1), vec![Stand::Live])
    );

    world.is_lost(PHONE);
    assert_eq!((world.key(), world.stands(&[1])), (None, vec![Stand::Left]));
    assert_eq!(world.leaves()[1], Some((PHONE.to_vec(), false)));
    let at_the_epoch = Op::Seal {
        version: 1,
        under: Under::Epoch {
            generation: 0,
            epoch: 2,
        },
        sealed: secret(1),
    };
    world.refuses(PHONE, &at_the_epoch, "this frame holds none");
    world.refuses(TABLET, &made_before, "bring the next version");
    world.refuses(TABLET, &at_the_epoch, "Commit the next version first");
    let still_the_first = commit(&mut laptop, &[1], &[], same(1));
    world.refuses(LAPTOP, &still_the_first, "bring the next version");
    laptop.held.clear();
    let leaves_it_in = commit(
        &mut laptop,
        &[],
        &[&watch.one_time],
        Carried::Next(next(2, Some(1))),
    );
    world.refuses(LAPTOP, &leaves_it_in, "leaf 1");
    laptop.held.clear();
    assert_eq!((world.key(), world.stands(&[1])), (None, vec![Stand::Left]));

    let brings_the_next = Carried::Next(next(2, Some(1)));
    world.commits(&mut laptop, &[1], &mut [&mut watch], brings_the_next);
    assert_eq!(world.key(), Some(2));
    assert_eq!(world.stands(&[1, 2]), [Stand::Left, Stand::Live]);
    assert_eq!(world.at_epoch(0, 3), [by(LAPTOP, 2, secret(2))]);
    assert!(
        world
            .leaves()
            .into_iter()
            .flatten()
            .all(|(_, counts)| counts)
    );
}

#[test]
fn every_version_before_a_loss_is_left_also_one_the_lost_phone_never_had() {
    let world = world();
    let (mut laptop, _phone) = world.laptop_and_phone();
    world.founds(&mut laptop, 1, next(2, Some(1)));
    assert_eq!(world.stands(&[1, 2]), [Stand::Replaced, Stand::Live]);
    world.is_lost(PHONE);
    assert_eq!(world.stands(&[1, 2]), [Stand::Left, Stand::Left]);
    assert_eq!(world.key(), None);
}

#[test]
fn a_phone_taken_off_and_added_back_between_two_asks_still_left() {
    let world = world();
    let (mut laptop, _phone) = world.laptop_and_phone();
    world.is_lost(PHONE);
    world.joins(PHONE);
    assert_eq!((world.key(), world.stands(&[1])), (None, vec![Stand::Left]));
    let still_the_first = commit(&mut laptop, &[], &[], same(1));
    world.refuses(LAPTOP, &still_the_first, "bring the next version");
    laptop.held.clear();
    world.commits(&mut laptop, &[], &mut [], Carried::Next(next(2, Some(1))));
    assert_eq!(world.stands(&[1, 2]), [Stand::Left, Stand::Live]);
}

#[test]
fn a_device_that_recovery_words_let_in_and_that_never_was_in_the_group_counts_as_it_leaves() {
    let world = world();
    world.laptop_and_phone();
    world.joins(TABLET);
    assert_eq!(world.stands(&[1]), [Stand::Live]);
    world.is_lost(TABLET);
    assert_eq!(world.stands(&[1]), [Stand::Left]);
}

#[test]
fn an_app_installed_anew_and_a_device_that_comes_change_no_key() {
    let world = world();
    let (mut laptop, _wiped) = world.laptop_and_phone();
    world.installs(PHONE);
    world.installs_on_a_new(TABLET);
    assert_eq!(
        (world.key(), world.stands(&[1])),
        (Some(1), vec![Stand::Live])
    );
    let nobody_left = commit(&mut laptop, &[1], &[], Carried::Next(next(2, Some(1))));
    world.refuses(LAPTOP, &nobody_left, "no key has left");
}

#[test]
fn a_version_that_never_was_and_an_account_without_a_key_stand_as_left() {
    let world = world();
    world.laptop_and_phone();
    assert_eq!(world.stands(&[0, 2]), [Stand::Left, Stand::Left]);
    let asked = Query::Stand {
        keys: vec![(world.bob, 1)],
    };
    let Reply::Stand(stands) = world.ask(asked) else {
        panic!("Stand answers stands");
    };
    assert_eq!(stands, [Stand::Left]);
}

#[test]
fn an_only_device_lost_leaves_the_next_to_start_without_what_was_before() {
    let world = world();
    let mut laptop = world.installs(LAPTOP);
    world.founds(&mut laptop, 0, next(1, None));
    world.joins(TABLET);
    let mut tablet = world.installs(TABLET);
    let itself = identity::Op::RemoveKey {
        account: world.alice,
        key: LAPTOP.to_vec(),
    };
    world.signs(LAPTOP, &itself);
    assert_eq!(world.leaves(), [Some((LAPTOP.to_vec(), false))]);
    world.founds(&mut tablet, 1, next(2, None));
    assert_eq!(world.key(), Some(2));
    assert_eq!(world.stands(&[1, 2]), [Stand::Left, Stand::Live]);
}
