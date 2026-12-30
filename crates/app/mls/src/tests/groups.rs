//! The group of an account's devices: the first founds it, one that is in it lets the others in, and
//! whatever changes it carries the key into the epoch it makes.
use super::*;

#[test]
fn a_laptop_makes_the_key_and_lets_a_phone_in_that_opens_the_same_epoch() {
    let world = world();
    let mut laptop = world.installs(LAPTOP);
    assert_eq!((world.group().seats, world.key()), (None, None));
    world.founds(&mut laptop, 0, next(1, None));
    assert_eq!(world.key(), Some(1));
    assert_eq!(world.at_epoch(0, 0), [by(LAPTOP, 1, secret(1))]);

    let mut phone = world.installs_on_a_new(PHONE);
    let waits: Vec<Vec<u8>> = (world.group().devices.into_iter())
        .map(|offering| offering.device)
        .collect();
    assert_eq!(waits, [LAPTOP.to_vec(), PHONE.to_vec()]);
    assert_eq!(world.leaves(), [Some((LAPTOP.to_vec(), true))]);

    world.commits(&mut laptop, &[], &mut [&mut phone], same(1));
    let both = [LAPTOP, PHONE].map(|device| Some((device.to_vec(), true)));
    assert_eq!(world.leaves(), both);
    let exported = laptop.held.export(EPOCH_LABEL);
    assert_eq!(phone.held.export(EPOCH_LABEL), exported);
    let seats = world.seats();
    assert_eq!((seats.generation, seats.epoch), (0, 1));
    assert_eq!(world.at_epoch(0, 1), [by(LAPTOP, 1, secret(1))]);
    let newest = Newest {
        version: 1,
        is_live: true,
    };
    assert_eq!((world.group().newest, world.key()), (Some(newest), Some(1)));
}

#[test]
fn a_device_is_added_by_a_package_taken_once_and_by_the_last_resort_when_none_is_left() {
    let world = world();
    let (_laptop, phone) = world.laptop_and_phone();
    let has_one_time: Vec<bool> = (world.group().devices.into_iter())
        .map(|offering| offering.has_one_time)
        .collect();
    assert_eq!(has_one_time, [true, false]);
    let asked = Query::Packages {
        devices: vec![PHONE.to_vec(), TABLET.to_vec()],
    };
    let Reply::Packages(packages) = world.ask(asked) else {
        panic!("Packages answers packages");
    };
    assert_eq!(packages, [Some(bytes(&phone.last_resort)), None]);
}

#[test]
fn of_two_devices_that_found_at_once_the_first_stands_and_the_other_waits_to_be_added() {
    let world = world();
    let mut laptop = world.installs(LAPTOP);
    let mut phone = world.installs_on_a_new(PHONE);
    world.founds(&mut laptop, 0, next(1, None));
    let late = Op::Found {
        generation: 0,
        key: next(1, None),
    };
    world.refuses(PHONE, &late, "is generation 1");
    world.commits(&mut laptop, &[], &mut [&mut phone], same(1));
    assert_eq!((world.leaves().len(), world.key()), (2, Some(1)));
}

#[test]
fn of_two_commits_for_one_epoch_the_first_lands_and_the_other_device_ends_where_it_did() {
    let world = world();
    let (mut laptop, mut phone) = world.laptop_and_phone();
    let mut tablet = world.installs_on_a_new(TABLET);
    let late = commit(&mut phone, &[], &[&tablet.one_time], same(1));
    world.commits(&mut laptop, &[], &mut [&mut tablet], same(1));
    world.refuses(PHONE, &late, "commit on the current epoch");

    phone.held.clear();
    let asked = Query::Commits {
        account: world.alice,
        generation: 0,
        from: 1,
        limit: 10,
    };
    let Reply::Commits(commits) = world.ask(asked) else {
        panic!("Commits answers commits");
    };
    let [(1, first)] = commits.as_slice() else {
        panic!("one commit was made at epoch 1");
    };
    phone.held.hear(first).unwrap();
    let exported = laptop.held.export(EPOCH_LABEL);
    for device in [&phone, &tablet] {
        assert_eq!(device.held.export(EPOCH_LABEL), exported);
    }
}

#[test]
fn an_app_installed_anew_is_added_again_and_its_old_leaf_goes_out_with_no_new_key() {
    let world = world();
    let (mut laptop, _wiped) = world.laptop_and_phone();
    let mut phone = world.installs(PHONE);
    assert_eq!(world.leaves()[1], Some((PHONE.to_vec(), false)));
    assert_eq!(world.key(), Some(1));

    let mut tablet = world.installs_on_a_new(TABLET);
    let leaves_it_in = commit(&mut laptop, &[], &[&tablet.one_time], same(1));
    world.refuses(LAPTOP, &leaves_it_in, "leaf 1");
    laptop.held.clear();

    world.commits(&mut laptop, &[1], &mut [&mut phone, &mut tablet], same(1));
    assert!(
        world
            .leaves()
            .into_iter()
            .flatten()
            .all(|(_, counts)| counts)
    );
    assert_eq!((world.leaves().len(), world.key()), (3, Some(1)));
    assert_eq!(
        phone.held.export(EPOCH_LABEL),
        laptop.held.export(EPOCH_LABEL)
    );
}

#[test]
fn a_group_started_anew_leaves_the_one_before_readable_to_the_device_that_slept() {
    let world = world();
    let (_off, mut phone) = world.laptop_and_phone();
    let mut tablet = world.installs_on_a_new(TABLET);
    world.founds(&mut tablet, 1, next(2, None));
    assert_eq!((world.key(), world.seats().generation), (Some(2), 1));
    assert_eq!(world.stands(&[1, 2]), [Stand::Replaced, Stand::Live]);
    assert_eq!(world.at_epoch(0, 1), [by(LAPTOP, 1, secret(1))]);
    let welcome = Query::Welcome {
        account: world.alice,
        generation: 0,
        epoch: 0,
    };
    let Reply::Welcome(Some(_)) = world.ask(welcome) else {
        panic!("the welcome of the ended group stays");
    };

    let brings_the_first = Op::Seal {
        version: 1,
        under: Under::Version(2),
        sealed: secret(1),
    };
    world.refuses(PHONE, &brings_the_first, "not in its account's group");
    world.offers_again(&mut phone);
    world.commits(&mut tablet, &[], &mut [&mut phone], same(2));
    assert!(
        world.versions(PageRequest::default()).items[1]
            .under
            .is_empty()
    );
    world.sends(PHONE, &brings_the_first).unwrap();
    let below = world.versions(PageRequest::default()).items.remove(1);
    let brought = UnderLater {
        later: 2,
        device: PHONE.to_vec(),
        sealed: secret(1),
    };
    assert_eq!((below.key.version, below.under), (1, vec![brought]));
}
