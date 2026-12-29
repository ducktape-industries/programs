//! A resident before a vote seats it: what its own node said, why a vote for it is refused, that the
//! network then stops with one computer away, and the wait for its word once the votes are in.
use super::voting::{Network, joined, promotes, sheet_of, submitted, voted};
use super::*;
use abi::open::Open;
use valset::{Motion, Op, Seating, Waiting};
use view::testing;
use vote_view::ui::{WAITS_FOR_ITS_COMPUTER, stops_with};

fn page_of_the_resident(network: Network) -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let (mut cx, _) = sheet_of(cx, &THIS, network);
    let resident = network_row(&cx);
    click(&mut cx, &resident);
    cx
}

fn network_row(cx: &TestAppContext) -> String {
    let named = design::short_hex(&abi::hex(&RESIDENT));
    let mut rows = (0..4).map(|row| format!("nodes-row-{row}"));
    let its = rows.find(|row| cx.find(row).is_some() && texts_of(cx, row).contains(&named));
    its.expect("the resident's row")
}

fn alone(seating: Seating) -> Network {
    Network {
        validators: vec![THIS],
        needed: 1,
        seating: Some(seating),
        ..Network::default()
    }
}

fn votes_of(voters: &[[u8; 2]]) -> Vec<Open<Waiting>> {
    vec![Open::of(&Waiting {
        motion: Open::of(&promotes()),
        voters: voters.iter().map(|voter| voter.to_vec()).collect(),
    })]
}

fn follows(caught_up: u64, awaited: Option<u64>) -> Seating {
    Seating {
        refused: None,
        caught_up: Some(caught_up),
        awaited,
    }
}

fn is_offered(cx: &TestAppContext) -> bool {
    cx.interactivity("nodes-promote").on_click.is_some()
}

#[test]
fn whoever_seats_a_second_validator_hears_first_that_the_network_stops_with_one_away() {
    let mut cx = page_of_the_resident(alone(follows(4100, None)));
    click(&mut cx, "nodes-promote");
    let stops = stops_with(2);
    let asks = texts_of(&cx, "nodes-confirm");
    assert!(asks.contains(&stops), "{asks:?}");
    assert!(submitted(&cx).is_empty());
    click(&mut cx, "nodes-confirm-yes");
    assert_eq!(submitted(&cx), [voted(promotes())]);
}

#[test]
fn a_vote_that_leaves_two_validators_says_so_first_though_others_have_still_to_vote() {
    let key = OTHER.to_vec();
    let out = halo_contract::Op::TakeOut { node: key.clone() };
    for (press, motion) in [
        ("nodes-demote", Motion::Demote { key }),
        ("nodes-remove", hosting_view::motion(&out)),
    ] {
        let mut cx = TestAppContext::new();
        node(&mut cx);
        let (mut cx, _) = sheet_of(cx, &THIS, Network::default());
        click(&mut cx, "nodes-row-1");
        click(&mut cx, press);
        let asks = texts_of(&cx, "nodes-confirm");
        assert!(asks.contains(&stops_with(2)), "{press}: {asks:?}");
        let enacts = say!(your_vote_reaches_quorum_this).to_owned();
        assert!(!asks.contains(&enacts), "{asks:?}");
        assert!(asks.contains(&say!(vote).to_owned()));
        click(&mut cx, "nodes-confirm-yes");
        assert_eq!(submitted(&cx), [voted(motion)]);
    }
}

#[test]
fn what_its_node_said_stands_beside_the_press() {
    for (seating, says) in [
        (
            follows(4100, None),
            "It said at block 4,100 that it was on and caught up. A vote asks it again.",
        ),
        (
            follows(4100, Some(4150)),
            "It hasn't answered this vote yet. It becomes a validator only once it does.",
        ),
        (
            follows(4151, Some(4150)),
            "It answered at block 4,151: on, and caught up.",
        ),
    ] {
        let cx = page_of_the_resident(Network {
            seating: Some(seating),
            ..Network::default()
        });
        assert_eq!(texts_of(&cx, "nodes-seat"), [says]);
        assert!(is_offered(&cx));
    }
}

#[test]
fn a_computer_valset_refuses_is_offered_no_vote_and_says_why() {
    let cx = page_of_the_resident(alone(Seating {
        refused: Some("this computer hasn't said yet that it follows this network".into()),
        caught_up: None,
        awaited: None,
    }));
    let why = "This computer hasn't said yet that it follows this network.";
    assert_eq!(texts_of(&cx, "nodes-seat"), [why]);
    assert!(!is_offered(&cx));
}

#[test]
fn a_valset_from_before_it_told_takes_the_vote_as_ever() {
    let cx = page_of_the_resident(Network {
        seating: None,
        ..Network::default()
    });
    assert!(cx.find("nodes-seat").is_none());
    assert!(is_offered(&cx));
}

#[test]
fn a_computer_with_its_votes_is_waited_for_and_whoever_voted_takes_it_back() {
    let waits = |voters: &[[u8; 2]]| Network {
        waiting: votes_of(voters),
        ..alone(follows(4100, Some(4150)))
    };
    let mut cx = page_of_the_resident(waits(&[THIS]));
    assert_eq!(texts_of(&cx, "nodes-seat"), [WAITS_FOR_ITS_COMPUTER.said()]);
    assert!(cx.find("nodes-promote").is_none());
    click(&mut cx, "nodes-take-back");
    assert_eq!(submitted(&cx), [Op::Unvote(promotes())]);
    assert!(
        cx.has_text(say!(your_vote_is_taken_back)),
        "{:?}",
        cx.texts()
    );
    let cx = page_of_the_resident(waits(&[OTHER]));
    assert_eq!(texts_of(&cx, "nodes-seat"), [WAITS_FOR_ITS_COMPUTER.said()]);
    assert!(cx.find("nodes-take-back").is_none(), "nobody else's vote");
}

#[test]
fn a_vote_others_still_have_to_join_is_offered_and_joined() {
    let mut cx = page_of_the_resident(Network {
        waiting: votes_of(&[OTHER]),
        ..Network::default()
    });
    click(&mut cx, "nodes-promote");
    assert_eq!(submitted(&cx), [joined(promotes())]);
}

#[test]
fn the_wait_and_the_question_fit_a_phone_360_390_and_430_wide() {
    let phone = |network: Network| {
        let mut cx = page_of_the_resident(network);
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        cx
    };
    let mut cx = phone(Network {
        waiting: votes_of(&[THIS]),
        ..alone(follows(4100, Some(4150)))
    });
    testing::sweep(&mut cx, |cx| {
        assert!(cx.find("nodes-take-back").is_some(), "{:?}", cx.texts());
    });
    let mut cx = phone(alone(follows(4100, None)));
    click(&mut cx, "nodes-promote");
    testing::sweep(&mut cx, |cx| {
        assert!(cx.find("nodes-confirm-yes").is_some(), "{:?}", cx.texts());
    });
}
