//! How a value stands to each of its readers, whether it should be changed where it is used, and
//! which copies an account's devices are to seal.
use super::*;

fn states(world: &World) -> Vec<(u64, CopyState, bool)> {
    let standing = world.standing("deploy");
    let each = [standing.owner].into_iter().chain(standing.readers.items);
    each.map(|reader| (reader.account, reader.state, reader.key_left))
        .collect()
}

fn owed(world: &World, account: u64) -> Vec<(String, u64)> {
    let mut after = None;
    let mut owed = Vec::new();
    loop {
        let page = PageRequest {
            after,
            limit: Some(2),
        };
        let Reply::Owed(read) = world.ask(Query::Owed { account, page }) else {
            panic!("Owed answers a page");
        };
        owed.extend(read.items.into_iter().map(|owed| (owed.name, owed.reader)));
        match read.next {
            Some(next) => after = Some(next),
            None => return owed,
        }
    }
}

fn owed_at(world: &World, account: u64) -> Option<u64> {
    match world.ask(Query::OwedAt { account }) {
        Reply::OwedAt(height) => height,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_account_is_told_to_look_again_as_a_reader_of_its_secrets_comes_to_lack_a_copy() {
    let world = World::new();
    let now = || Some(world.env().height);
    world.create(ALICE, "deploy").unwrap();
    world.keyed(ALICE, 1);
    world.blocks(1);
    assert_eq!(owed_at(&world, ALICE), None);
    world.put("deploy", None, &[ALICE], "one");
    assert_eq!(owed_at(&world, ALICE), now());
    world.blocks(1);
    world.offer("deploy", &[BOB]);
    let let_in = now();
    world.blocks(1);
    assert_eq!(owed_at(&world, ALICE), let_in);
    world.keyed(BOB, 1);
    let keyed = Some(world.env().height + 1);
    world.next_block_ends();
    assert_eq!(owed_at(&world, ALICE), keyed);
    let value = world.standing("deploy").value.unwrap().number;
    let copy = world.copy(BOB, 1, "one");
    world.hand(ALICE, "deploy", value, copy).unwrap();
    world.blocks(1);
    assert_eq!(
        owed_at(&world, ALICE),
        keyed,
        "a copy that came owes nothing"
    );
    assert_eq!(owed_at(&world, BOB), None);
}

#[test]
fn a_reader_goes_from_no_key_to_no_copy_to_one_it_opens() {
    use CopyState::*;
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    world.keyed(ALICE, 1);
    world.offer("deploy", &[BOB]);
    assert_eq!(
        states(&world),
        [(ALICE, NoValue, false), (BOB, NoValue, false)]
    );
    world.put("deploy", None, &[ALICE], "one");
    assert_eq!(states(&world), [(ALICE, Opens, false), (BOB, NoKey, false)]);
    assert_eq!(owed(&world, ALICE), []);
    world.keyed(BOB, 1);
    assert_eq!(
        states(&world),
        [(ALICE, Opens, false), (BOB, NoCopy, false)]
    );
    assert_eq!(owed(&world, ALICE), [("deploy".to_owned(), BOB)]);
    assert_eq!(owed(&world, BOB), [], "it has none to open itself");
    let value = world.standing("deploy").value.unwrap();
    assert_eq!(value.put, Some(1_800_000_000_000));
    assert!(!value.was_in_vault);
    let copy = world.copy(BOB, 1, "one");
    world.hand(ALICE, "deploy", value.number, copy).unwrap();
    assert_eq!(states(&world), [(ALICE, Opens, false), (BOB, Opens, false)]);
    assert_eq!(owed(&world, ALICE), []);
}

#[test]
fn a_reader_taken_off_is_named_until_a_new_value_is_put() {
    use CopyState::*;
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    world.keyed(ALICE, 1);
    world.keyed(BOB, 1);
    world.offer("deploy", &[BOB, CAROL]);
    world.put("deploy", None, &[ALICE, BOB], "one");
    world.withdraw("deploy", BOB);
    world.withdraw("deploy", CAROL);
    assert_eq!(
        states(&world),
        [(ALICE, Opens, false), (BOB, TakenOff, false)],
        "carol had no copy to have seen"
    );
    let number = world.standing("deploy").value.unwrap().number;
    world.put("deploy", Some(number), &[ALICE], "two");
    assert_eq!(states(&world), [(ALICE, Opens, false)]);
}

#[test]
fn a_key_that_left_shows_until_a_new_value_is_put_though_the_copy_is_sealed_anew() {
    use CopyState::*;
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    world.keyed(ALICE, 1);
    world.keyed(BOB, 1);
    world.offer("deploy", &[BOB]);
    world.leaves(CAROL, 1);
    world.put("deploy", None, &[ALICE, BOB], "one");
    world.blocks(1);
    world.leaves(BOB, 1);
    assert_eq!(
        states(&world),
        [(ALICE, Opens, false), (BOB, UnderEarlierKey, true)]
    );
    world.keyed(BOB, 2);
    assert_eq!(owed(&world, BOB), [("deploy".to_owned(), BOB)]);
    assert_eq!(owed(&world, ALICE), [("deploy".to_owned(), BOB)]);
    let value = world.standing("deploy").value.unwrap().number;
    world
        .hand(BOB, "deploy", value, world.copy(BOB, 2, "one"))
        .unwrap();
    assert_eq!(states(&world), [(ALICE, Opens, false), (BOB, Opens, true)]);
    world.blocks(1);
    let copies = vec![world.copy(ALICE, 1, "two"), world.copy(BOB, 2, "two")];
    let put = Op::Put {
        name: "deploy".into(),
        over: Some(value),
        copies,
    };
    world.send(ALICE, put).unwrap();
    assert_eq!(states(&world), [(ALICE, Opens, false), (BOB, Opens, false)]);
}

#[test]
fn a_key_that_left_before_the_value_was_sealed_exposes_nothing() {
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    world.keyed(ALICE, 1);
    world.leaves(ALICE, 1);
    world.keyed(ALICE, 2);
    world.blocks(1);
    let copies = vec![world.copy(ALICE, 2, "one")];
    let put = Op::Put {
        name: "deploy".into(),
        over: None,
        copies,
    };
    world.send(ALICE, put).unwrap();
    assert_eq!(states(&world), [(ALICE, CopyState::Opens, false)]);
}

#[test]
fn what_an_account_owes_is_read_a_page_at_a_time_over_what_it_made_and_was_let_read() {
    let world = World::new();
    world.keyed(ALICE, 1);
    world.keyed(BOB, 1);
    for name in ["a", "b", "c"] {
        world.create(ALICE, name).unwrap();
        world.offer(name, &[BOB, CAROL]);
        world.put(name, None, &[ALICE, BOB], name);
    }
    world.keyed(CAROL, 1);
    world.leaves(BOB, 1);
    world.keyed(BOB, 2);
    let named = |name: &str, reader| (name.to_owned(), reader);
    let all = ["a", "b", "c"].map(|name| [named(name, BOB), named(name, CAROL)]);
    assert_eq!(owed(&world, ALICE), all.concat());
    assert_eq!(
        owed(&world, BOB),
        ["a", "b", "c"].map(|name| named(name, BOB))
    );
}
