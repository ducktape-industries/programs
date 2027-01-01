//! A storage the network has yet to list: shown to everybody with whom it waits for, and, once everybody declined it, to
//! whoever set its place, who asks for it again or gives it up.
use super::*;

const AGAIN: &str = "storage-ask-again-r2";
const GIVE_UP: &str = "storage-give-up-r2";

fn listing_r2() -> Motion {
    motion_of([lists("r2", node_key())])
}

fn waited_for(world: World) -> (TestAppContext, Shared, Held) {
    opened(world, waits_for(listing_r2(), asker()), |_| {})
}

fn declined(world: World) -> (TestAppContext, Shared, Held) {
    let votes = Votes {
        declined: vec![READER],
        ..waits_for(listing_r2(), asker())
    };
    opened(world, votes, |_| {})
}

#[test]
fn a_storage_that_was_asked_for_says_whom_it_waits_for_and_keeps_its_computer() {
    let (mut cx, _, _) = waited_for(unlisted());
    reads(&cx, &[say!(vote_gathering), &vote_view::ui::agreed(0, 1)]);
    let waits = format!("Waiting for {APPROVER} to approve.");
    assert!(shows(&cx, &waits), "{:?}", cx.texts());
    has_none(&cx, &[AGAIN, GIVE_UP]);
    press(&mut cx, "storage-add");
    reads(&cx, &[say!(none_of_your_nodes_can)]);
}

#[test]
fn everybody_sees_a_storage_that_is_asked_for() {
    let nobody = Votes {
        account: None,
        ..Votes::alone()
    };
    let (cx, _, _) = opened(empty(), waits_for(listing_r2(), nobody), |_| {});
    let key = design::short_hex(&abi::hex(&node_key()));
    let run_by = format!("Bucket (R2, S3), run by computer {key}");
    reads(&cx, &["r2", say!(vote_gathering), &run_by]);
}

#[test]
fn a_storage_that_was_declined_is_asked_for_again_as_things_are_by_now() {
    let mut world = unlisted();
    world.network.copies = 1;
    let (mut cx, _, votes) = declined(world);
    reads(&cx, &[&say!(who_declined_storage, who = APPROVER)]);
    votes.borrow_mut().declined.clear();
    press(&mut cx, AGAIN);
    assert_eq!(asks(&cx), [vec![lists("r2", node_key())]]);
    let rule = say!(deleting_stays_as_copies_now, copies = 1u32);
    assert!(note(&cx).contains(&rule), "{}", note(&cx));
    assert_eq!(texts_of(&cx, "storage-asked-r2"), [say!(vote_gathering)]);
    has_none(&cx, &[AGAIN, GIVE_UP]);
}

#[test]
fn a_storage_that_was_declined_is_given_up_with_its_place() {
    let (mut cx, world, _) = declined(unlisted());
    press(&mut cx, GIVE_UP);
    lands(&mut cx);
    let said = said(&cx);
    assert!(matches!(said.as_slice(), [Said::Drop { .. }]), "{said:?}");
    assert!(world.borrow().places.is_empty() & asked(&cx).is_empty());
    has_none(&cx, &["storage-asked-r2"]);
}

#[test]
fn a_name_that_was_asked_for_is_taken_until_the_vote_ends() {
    let (mut cx, _, _) = waited_for(World {
        nodes: vec![SEED, SECOND],
        ..unlisted()
    });
    add(&mut cx);
    let problem = say!(name_is_taken_by_another, name = "r2");
    assert_eq!(texts_of(&cx, "storage-name-problem"), [problem]);
    assert!(said(&cx).is_empty() & asked(&cx).is_empty());
}

#[test]
fn a_storage_that_was_declined_is_not_asked_for_under_a_name_another_has_by_now() {
    let mut world = unlisted();
    let another = storage("r2", OTHER_LABEL);
    world.network.storages = vec![(Open::of(&another), None)];
    let (cx, _, _) = declined(world);
    let why = say!(declined_storage_lost_its_name, name = "r2");
    reads(&cx, &[&why]);
    has_none(&cx, &[AGAIN]);
    assert!(cx.find(GIVE_UP).is_some(), "{:?}", cx.texts());
}

#[test]
fn a_storage_that_was_declined_is_shown_to_whoever_set_its_place_alone() {
    let mut world = unlisted();
    let mut places = world.places.values_mut();
    places.next().expect("one place").by = ASKER + 1;
    let (cx, _, _) = declined(world);
    assert!(!cx.has_text(say!(declined)), "{:?}", cx.texts());
    has_none(&cx, &[GIVE_UP, "storage-asked-r2"]);
}

#[test]
fn a_change_that_is_asked_for_stands_on_the_list_and_in_place_of_its_press() {
    let bring_back = motion_of([BlobsOp::Copies { copies: 0 }]);
    let votes = waits_for(bring_back, asker());
    let (mut cx, _, _) = opened(listing(1, 10, 10), votes, |_| {});
    reads(&cx, &[&words::rule(0)]);
    pick(&mut cx, "storage-copies", 0);
    reads(&cx, &[&vote_view::ui::agreed(0, 1)]);
    has_none(&cx, &["storage-yes"]);
}
