//! Where a press or a link leads: beside the list on a wide window, on a page of its own on a phone.
use super::*;

const PAGE: &str = "crosspond-page";

fn back_of(page: &str) -> String {
    format!("{page}-back")
}

fn holds_the_keys(cx: &TestAppContext, key: &str) -> bool {
    let held = cx.focused().and_then(view::wire::Node::identity);
    held.is_some() && held == cx.node(key).identity()
}

fn two() -> World {
    world(vec![
        harbor(&[MESSAGES], &[MESSAGES]),
        Connection {
            network: COVE,
            name: "cove".into(),
            link: Some(OVER + 1),
            ..harbor(&[], &[])
        },
    ])
}

#[test]
fn beside_the_list_the_first_network_shows_until_another_is_picked() {
    let (mut cx, _) = opened(two());
    assert!(is_on(&cx, &row(HARBOR)));
    assert!(is_on(&cx, &app(MESSAGES)));
    has_none(&cx, &[&back_of(PAGE)]);
    press(&mut cx, &row(COVE));
    assert!(is_on(&cx, &row(COVE)));
    assert!(!is_on(&cx, &app(MESSAGES)));
    reads(&cx, &["Nothing is on for it"]);
    press(&mut cx, "crosspond-door");
    assert!(cx.find("crosspond-positions").is_some());
    assert!(!is_on(&cx, &row(COVE)));
}

#[test]
fn the_network_shown_stays_while_another_comes_before_it() {
    let (mut cx, net) = opened(world(vec![harbor(&[MESSAGES], &[MESSAGES])]));
    lands(&mut cx, &net, |world| {
        let asks = stranger(&[MESSAGES]);
        world.networks.push(Connection {
            network: COVE,
            name: "cove".into(),
            ..asks
        });
    });
    reads(&cx, &["Asking to connect", "cove"]);
    assert!(is_on(&cx, &row(HARBOR)), "nothing jumps under a press");
}

#[test]
fn on_a_phone_a_network_opens_on_its_page_and_back_leads_to_the_list() {
    let (mut cx, _) = on_a_phone(two());
    assert_eq!(cx.back_handler(), None);
    has_none(&cx, &[&app(MESSAGES)]);
    press(&mut cx, &row(HARBOR));
    assert!(is_on(&cx, &app(MESSAGES)));
    has_none(&cx, &[&row(COVE)]);
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find(&row(COVE)).is_some());
}

#[test]
fn back_closes_what_lies_over_the_page_before_it_leaves_it() {
    let (mut cx, _) = on_a_phone(two());
    press(&mut cx, &row(HARBOR));
    press(&mut cx, "crosspond-keep-out");
    assert!(cx.find("crosspond-keep-out-yes").is_some());
    cx.simulate_back();
    cx.run_until_parked();
    has_none(&cx, &["crosspond-keep-out-yes"]);
    assert!(is_on(&cx, &app(MESSAGES)), "its page stays");
}

#[test]
fn larger_letters_give_the_keys_to_the_page_and_back_to_the_row() {
    let (mut cx, _, _) = opened_as((567., 700.), two(), Votes::of_five());
    cx.simulate_focus(&row(HARBOR));
    press(&mut cx, &row(HARBOR));
    assert!(holds_the_keys(&cx, &back_of(PAGE)));
    press(&mut cx, &back_of(PAGE));
    assert!(holds_the_keys(&cx, &row(HARBOR)));
}

#[test]
fn a_link_opens_the_network_the_door_or_what_is_on_its_way_and_nothing_else() {
    let (mut cx, _) = opened(two());
    goes_to(&mut cx, &format!("network/{}", abi::hex(&COVE)));
    assert!(is_on(&cx, &row(COVE)));
    goes_to(&mut cx, "door");
    assert!(cx.find("crosspond-positions").is_some());
    goes_to(&mut cx, &format!("link/{OVER}"));
    reads(&cx, &["On its way to harbor"]);
    cx.simulate_link_to_nothing("ports/chat");
}

#[test]
fn a_wide_window_of_larger_networks_reads_the_rest_when_asked() {
    let many = (1..=65u8).map(|n| Connection {
        network: [n; 32],
        name: format!("network {n}"),
        ..harbor(&[], &[])
    });
    let (mut cx, _) = opened(world(many.collect()));
    has_none(&cx, &[&row([65; 32])]);
    press(&mut cx, "crosspond-networks-more");
    assert!(cx.find(&row([65; 32])).is_some());
}
