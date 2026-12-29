//! Nodes under a finger: the list as the root page and the one picked as its own page with Back,
//! a vote that enacts asked first, a vote's outcome on the page it was pressed on, and the width
//! sweep at 360, 390 and 430.
use super::voting::{joined, one_vote_for_the_resident, sheet, submitted};
use super::*;
use valset::{Motion, Voted};
use view::methods::Submit;
use view::testing;

fn phone(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
}

fn voter() -> TestAppContext {
    let mut cx = sheet(&THIS, 2, one_vote_for_the_resident());
    phone(&mut cx);
    cx
}

#[test]
fn the_list_is_the_root_page_with_the_networks_numbers_and_every_member() {
    let (mut cx, _) = ready();
    phone(&mut cx);
    for text in [
        "Nodes",
        "Height",
        "4,200",
        "Block time",
        "1.0 s",
        "mean of blocks 4,101–4,200",
        "Epoch 42",
        "1 / 100",
        "2 of 3",
        "Workshop",
        "Validators",
        "Residents",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    for index in 0..4 {
        assert!(
            cx.find(&format!("nodes-row-{index}")).is_some(),
            "row {index}"
        );
    }
    assert!(cx.find("nodes-health").is_none(), "no pane beside the list");
    assert_eq!(cx.back_handler(), None, "nothing to go back to");
}

#[test]
fn a_row_opens_its_page_and_back_returns_to_the_list() {
    let (mut cx, _) = ready();
    phone(&mut cx);
    click(&mut cx, "nodes-row-1");
    assert!(cx.has_text("9c1e") && cx.has_text("Validator"));
    assert!(cx.find("nodes-peer").is_some() && cx.find("nodes-list").is_none());
    assert!(cx.back_handler().is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("nodes-list").is_some());
    assert_eq!(cx.back_handler(), None);
    click(&mut cx, "nodes-network");
    assert!(cx.find("nodes-health").is_some() && cx.has_text("Network"));
    click(&mut cx, "nodes-picked-back");
    assert!(cx.find("nodes-list").is_some());
}

#[test]
fn a_vote_that_enacts_asks_first_and_back_sends_nothing() {
    let mut cx = voter();
    click(&mut cx, "nodes-row-3");
    click(&mut cx, "nodes-promote");
    assert!(cx.has_text(say!(your_vote_reaches_quorum_this)));
    assert!(cx.back_handler().is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("nodes-confirm").is_none() && submitted(&cx).is_empty());
    assert!(
        cx.find("nodes-peer").is_some(),
        "Back took the question, not the page"
    );
    click(&mut cx, "nodes-promote");
    click(&mut cx, "nodes-confirm-yes");
    let promote = Motion::Promote {
        key: RESIDENT.to_vec(),
    };
    assert_eq!(submitted(&cx), [joined(promote)]);
}

#[test]
fn a_landed_vote_says_so_on_the_page_it_was_pressed_on_only() {
    let mut cx = voter();
    cx.host()
        .handle::<Submit<Valset>>(|_| Ok(testing::applied(abi::encode(&Voted::Enacted))));
    click(&mut cx, "nodes-row-1");
    click(&mut cx, "nodes-demote");
    assert!(cx.has_text("Enacted"));
    assert!(cx.lies_over_content("nodes-outcome"));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("nodes-outcome").is_none(), "gone with its page");
    click(&mut cx, "nodes-row-1");
    assert!(
        cx.find("nodes-outcome").is_none(),
        "and not back on a new one"
    );
}

#[test]
fn every_screen_fits_a_phone_360_390_and_430_wide() {
    let mut cx = voter();
    testing::sweep(&mut cx, |cx| {
        assert_eq!(cx.back_handler(), None, "nothing to go back to");
        assert!(cx.find("nodes-row-0").is_some(), "the members");
        click(cx, "nodes-network");
        assert!(cx.find("nodes-health").is_some(), "the network's page");
        cx.simulate_back();
        cx.run_until_parked();
        click(cx, "nodes-row-0");
        assert!(cx.find("nodes-this").is_some(), "this node's page");
        cx.simulate_back();
        cx.run_until_parked();
        click(cx, "nodes-row-1");
        assert!(cx.find("nodes-remove").is_some(), "a validator's page");
        cx.simulate_back();
        cx.run_until_parked();
        click(cx, "nodes-row-3");
        assert!(cx.find("nodes-promote").is_some(), "a resident's page");
        cx.simulate_back();
        cx.run_until_parked();
        assert!(cx.find("nodes-list").is_some(), "back on the list");
    });
}
