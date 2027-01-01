//! Who can connect at all, and the networks that are kept out.
use super::*;

const SAVE: &str = "crosspond-door-save";

fn at_the_door(world: World) -> (TestAppContext, Net) {
    let (mut cx, net) = opened(world);
    press(&mut cx, "crosspond-door");
    (cx, net)
}

fn sets(door: Position) -> Call {
    crosspond(Op::SetDoor { door })
}

#[test]
fn a_pick_changes_nothing_until_it_is_saved() {
    let (mut cx, net) = at_the_door(world(Vec::new()));
    assert!(is_on(&cx, "crosspond-position-1"));
    has_none(&cx, &[SAVE]);
    press(&mut cx, "crosspond-position-0");
    assert!(is_on(&cx, "crosspond-position-0"));
    assert_eq!(sent(&cx), []);
    press(&mut cx, "crosspond-door-cancel");
    assert!(is_on(&cx, "crosspond-position-1"));
    has_none(&cx, &[SAVE]);

    press(&mut cx, "crosspond-position-0");
    press(&mut cx, SAVE);
    assert_eq!(sent(&cx), [sets(Position::Shut)]);
    lands(&mut cx, &net, |world| world.position = Position::Shut);
    assert!(is_on(&cx, "crosspond-position-0"));
    has_none(&cx, &[SAVE]);
    reads(&cx, &["Nobody"]);
}

#[test]
fn anyone_who_comes_in_gets_the_apps_that_are_ticked_and_at_least_one() {
    let (mut cx, _) = at_the_door(world(Vec::new()));
    press(&mut cx, "crosspond-position-2");
    press(&mut cx, &format!("crosspond-door-{MESSAGES}"));
    reads(&cx, &["Tick at least one app."]);
    assert!(is_shut(&cx, SAVE));
    press(&mut cx, &format!("crosspond-door-{RELEASE}"));
    press(&mut cx, SAVE);
    let open = Position::Open {
        roles: vec![RELEASE.into()],
        greeting: None,
    };
    assert_eq!(sent(&cx), [sets(open)]);
}

#[test]
fn an_app_that_is_unticked_and_ticked_again_leaves_nothing_to_save() {
    let open = Position::Open {
        roles: vec![MESSAGES.into(), RELEASE.into()],
        greeting: None,
    };
    let (mut cx, _) = at_the_door(World {
        position: open,
        ..world(Vec::new())
    });
    let messages = format!("crosspond-door-{MESSAGES}");
    press(&mut cx, &messages);
    assert!(cx.find(SAVE).is_some());
    press(&mut cx, &messages);
    has_none(&cx, &[SAVE]);
}

#[test]
fn a_change_of_it_that_is_voted_on_stands_under_the_picks() {
    let world = World {
        holder: Holder::Vote,
        ..world(Vec::new())
    };
    let votes = Votes::waits_for(voted("crosspond", sets(Position::Shut)));
    let (mut cx, _, _) = opened_as(DESKTOP, world, votes);
    press(&mut cx, "crosspond-door");
    reads(&cx, &["Let no workspace connect or ask by itself"]);
}

#[test]
fn a_network_that_is_kept_out_is_let_ask_again_here_and_on_its_own_page() {
    let (mut cx, net) = at_the_door(World {
        kept_out: vec![(COVE, "cove".into()), (HARBOR, "harbor".into())],
        ..world(Vec::new())
    });
    reads(&cx, &["Kept out", "cove", "harbor"]);
    let ask_again = format!("crosspond-ask-again-{}", abi::hex(&HARBOR));
    press(&mut cx, &ask_again);
    assert_eq!(sent(&cx), [decided(Decision::Part)]);

    goes_to(&mut cx, &format!("network/{}", abi::hex(&HARBOR)));
    reads(&cx, &["You keep harbor out"]);
    assert!(cx.find(&ask_again).is_some());
    lands(&mut cx, &net, |world| world.kept_out.clear());
    reads(&cx, &["No workspace is connected"]);
}

#[test]
fn this_networks_own_id_is_there_to_read_aloud_and_to_copy() {
    let (mut cx, _) = at_the_door(world(Vec::new()));
    reads(&cx, &["wasabi’s whole id", &["7272"; 8].join(" ")]);
    press(&mut cx, "crosspond-own-id");
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["72".repeat(32)]);
}
