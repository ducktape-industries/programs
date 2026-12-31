//! Another time for an event of somebody else: asked for in the talk, taken in the card of its link or in the
//! sheet the link opens.
use view::Given;
use view::methods::{FrameLayout, Framing, FramingGiven, HostRandom};

use super::made::{shown, whole, with};
use super::*;

const PROPOSED: &str = "1/1/1/to/2027-02-05T1000/Asia/Seoul";

/// A tasting that Jun asked Mina to.
fn tasting() -> Net {
    let tasting = shown("Tasting", "2027-02-04 15:00", "2027-02-04 16:30");
    let tasting = with(tasting, &[MINA, JUN]);
    let mut whole = whole(&tasting, Vec::new());
    let seats = whole.event.people.iter().filter_map(|seat| seat.read());
    let by_jun = seats.map(|seat| calendar_contract::Seat { by: JUN, ..seat });
    whole.event.people = by_jun.map(Open::from).collect();
    Net {
        whole: Some(whole),
        ..Net::of(vec![tasting])
    }
}

fn is_moved_to_one_in_the_morning(cx: &TestAppContext) {
    let sent = sent(cx);
    let [Op::Move { moves }] = sent.as_slice() else {
        panic!("one move is sent: {sent:?}");
    };
    let Moved {
        starts, ends, zone, ..
    } = &moves[0];
    assert_eq!(starts, "2027-02-05 01:00");
    assert_eq!(ends.as_deref(), Some("2027-02-05 02:30"));
    assert_eq!(zone.as_deref(), Some("Europe/London"));
}

#[test]
fn whoever_was_asked_to_come_proposes_another_time_in_the_talk() {
    let mut cx = opened(tasting(), "1/1/1");
    let host = cx.host();
    host.handle::<HostRandom>(|length| Ok(vec![7; length as usize]));
    host.handle::<Submit<messaging_trait::Asked>>(|_| Ok(applied(Vec::new())));
    press(&mut cx, "calendar-propose");
    says(&cx, "Another time for Tasting");
    types(&mut cx, "calendar-move-clock", "17:00");
    press(&mut cx, "calendar-propose-it");
    let posts = cx.host().requests::<Submit<messaging_trait::Asked>>();
    assert_eq!(posts.len(), 1);
    let post = format!("{posts:?}");
    for said in [
        "1-1-1",
        "How about this time instead?",
        "/1/1/1/to/2027-02-04T1700/Europe/London",
    ] {
        assert!(post.contains(said), "{said:?} is not in {post}");
    }
    assert!(sent(&cx).is_empty(), "nothing moves by itself");
    assert!(cx.find("calendar-move").is_none());
    says(&cx, "to Jun");
}

#[test]
fn whoever_made_it_proposes_nothing_to_themselves() {
    let tasting = shown("Tasting", "2027-02-04 15:00", "2027-02-04 16:30");
    let tasting = with(tasting, &[MINA, JUN]);
    let net = Net {
        whole: Some(whole(&tasting, Vec::new())),
        ..Net::of(vec![tasting])
    };
    let cx = opened(net, "1/1/1");
    assert!(cx.find("calendar-answers").is_some());
    assert!(cx.find("calendar-propose").is_none());
}

#[test]
fn the_link_of_a_proposal_opens_the_sheet_on_the_readers_own_clock() {
    let mut cx = opened(tasting(), PROPOSED);
    says(&cx, "Move Tasting to");
    is_at(&cx, "1/1/1");
    press(&mut cx, "calendar-move-it");
    is_moved_to_one_in_the_morning(&cx);
}

#[test]
fn a_proposal_that_was_taken_opens_the_event_alone() {
    let cx = opened(tasting(), "1/1/1/to/2027-02-05T0000/Asia/Seoul");
    assert!(cx.find("calendar-event").is_some());
    assert!(cx.find("calendar-move").is_none());
}

fn in_a_message(net: Net, route: &str) -> TestAppContext {
    let mut cx = handled(net);
    cx.simulate_resize(600., 700.);
    let frames = cx.host().stream::<FramingGiven>();
    cx.open::<Calendar>();
    let given = Given {
        inline: true,
        ..Given::default()
    };
    frames.send(Framing {
        given: given.to_bytes(),
        hears: false,
        layout: FrameLayout::Flow,
    });
    seat(&mut cx, route);
    cx
}

#[test]
fn the_card_of_a_proposal_says_both_times_and_takes_it_at_a_press() {
    let moves = Op::Move {
        moves: vec![Moved {
            event: 1,
            time: made::FIRST,
            starts: "2027-02-05 01:00".into(),
            ends: Some("2027-02-05 02:30".into()),
            zone: Some("Europe/London".into()),
        }],
    };
    let send = LinkOp {
        program: PROGRAM.into(),
        op: view::methods::encode(&moves),
    };
    let offers = vec![LinkAction {
        label: "Move it".into(),
        sends: vec![send],
    }];
    let net = Net {
        offers,
        ..tasting()
    };
    let mut cx = in_a_message(net, PROPOSED);
    says(&cx, "Friday 5 February");
    says(&cx, "Now ");
    press(&mut cx, "calendar-take-it");
    is_moved_to_one_in_the_morning(&cx);
}

#[test]
fn the_card_of_a_proposal_has_no_press_for_whoever_isnt_asked() {
    let cx = in_a_message(tasting(), PROPOSED);
    says(&cx, "Now ");
    assert!(cx.find("calendar-take-it").is_none());
}
