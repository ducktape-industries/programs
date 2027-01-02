//! What is said about the canvas, on it and beside it.
use canvas_contract::{NODE, talk_id};
use messaging_trait::{
    Address, Asked, Head, Part, Principal, Query as Asks, Reply as Told, Resource,
};
use view::methods::Session;

use super::edits::{MIDDLE, boxed, drags_on};
use super::*;

const TALK: &str = "canvas/talk-title";

/// The canvas on the screen of somebody in a network whose talk another program keeps, with something
/// said at each of these spots.
fn talked_about(route: &str, said: &'static [&'static str]) -> TestAppContext {
    let mut cx = TestAppContext::new();
    holds(&mut cx, MAIN, Some(file(&boxed())));
    cx.host().fills(messaging_trait::NAME, Some("talks"));
    cx.host().handle::<Query<Asked>>(move |asked| match asked {
        Asks::Heads { .. } => {
            let heads = said.iter().map(|id| {
                let resource = Resource::new("canvas", "canvas", &talk_id(MAIN));
                let mut head = Head::at(Address::at(resource, vec![Part::new(NODE, &talk_id(id))]));
                head.shown = Some(1);
                head.into()
            });
            Ok(Told::Heads(PageResponse {
                height: 1,
                items: heads.collect(),
                next: None,
            }))
        }
        Asks::Speakers { .. } => {
            let first = messaging_trait::Speaker {
                who: Principal::Account(24),
                first: 1,
            };
            Ok(Told::Speakers(messaging_trait::PageRows {
                items: vec![first.into()],
                next: None,
            }))
        }
        other => panic!("unexpected query: {other:?}"),
    });
    cx.host().handle::<Query<identity_role::Contract>>(|query| {
        let ada = identity_role::Profile {
            number: 24,
            name: "Ada".into(),
            kind: identity_role::Kind::User,
        };
        let answer = identity_role::mock::found(&[ada.into()], &query);
        Ok(answer.unwrap_or_else(|| panic!("unexpected query: {query:?}")))
    });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Canvas>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(24),
        chain_id: "example#0a1b2c3d".into(),
        connected: true,
        ..Session::default()
    });
    cx.run_until_parked();
    routes.send(route.to_owned());
    cx.run_until_parked();
    laid_out(&mut cx);
    cx
}

fn talks_at(cx: &TestAppContext, spot: &str) -> bool {
    cx.find(TALK).is_some() && format!("{:?}", cx.root()).contains(&format!("canvas/talk:{spot}"))
}

#[test]
fn a_pin_stands_where_something_was_said_and_opens_what_was() {
    let mut cx = talked_about(MAIN, &["r", "gone"]);
    assert!(cx.find("canvas/pin:node:r").is_some());
    assert!(
        cx.find("canvas/pin:node:gone").is_none(),
        "what is no longer on the canvas has no place to mark"
    );
    assert!(cx.find(TALK).is_none());
    cx.simulate_click("canvas/pin:node:r");
    cx.run_until_parked();
    assert!(talks_at(&cx, "node:r"));
    assert!(cx.has_text("Box"), "{:?}", cx.texts());
    cx.simulate_click("canvas/talk-shut");
    cx.run_until_parked();
    assert!(cx.find(TALK).is_none());
}

#[test]
fn a_press_on_the_paper_takes_hold_of_a_thing_and_another_of_what_lies_behind_it() {
    let mut cx = talked_about(MAIN, &[]);
    cx.simulate_click("canvas/talk");
    cx.run_until_parked();
    assert!(talks_at(&cx, ""), "all of it is talked about at first");
    drags_on(&mut cx, PAPER, MIDDLE, (0., 0.));
    assert!(talks_at(&cx, "node:r"));
    drags_on(&mut cx, PAPER, MIDDLE, (0., 0.));
    assert!(talks_at(&cx, "node:one"));
}

#[test]
fn a_drag_takes_hold_of_an_area_that_goes_with_its_frame() {
    let mut cx = talked_about(MAIN, &[]);
    cx.simulate_click("canvas/talk");
    cx.run_until_parked();
    drags_on(&mut cx, PAPER, MIDDLE, (60., 40.));
    assert!(talks_at(&cx, "area:one:200,100,"), "{:?}", cx.texts());
    assert!(cx.has_text("An area of One"), "{:?}", cx.texts());
}

#[test]
fn a_link_to_a_thing_opens_what_is_said_there_with_its_frame_in_sight() {
    let cx = talked_about(&format!("node{MAIN}/r"), &[]);
    assert!(talks_at(&cx, "node:r"));
    assert!(cx.has_text("1 of 1 · One"), "{:?}", cx.texts());
}

#[test]
fn a_frame_link_opens_the_frame_and_a_comment_link_opens_the_talk_on_it() {
    let cx = talked_about(&format!("{MAIN}/one"), &[]);
    assert!(cx.find(TALK).is_none());
    let cx = talked_about(&format!("node{MAIN}/one"), &[]);
    assert!(talks_at(&cx, "node:one"));
    let cx = talked_about(&format!("area{MAIN}/one:1,2,3,4"), &[]);
    assert!(talks_at(&cx, "area:one:1,2,3,4"));
}

#[test]
fn the_talk_stands_beside_the_paper_only_where_both_fit() {
    let mut cx = talked_about(MAIN, &["r"]);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_click("canvas/pin:node:r");
    cx.run_until_parked();
    for (touch, width, below) in [
        (true, 390., true),
        (false, 600., true),
        (false, 1440., false),
    ] {
        cx.simulate_touch(touch);
        cx.simulate_resize(width, 844.);
        cx.run_until_parked();
        assert!(talks_at(&cx, "node:r"));
        let laid = view::testing::laid::laid_within(cx.root(), cx.styles(), (width, 844.));
        let paper = laid.place(aloud::DRAWN).unwrap();
        let title = laid.place(TALK).unwrap();
        assert!(paper.width() >= 320., "{paper:?}");
        assert_eq!(title.top >= paper.bottom, below, "{paper:?} {title:?}");
        assert_eq!(title.left >= paper.right, !below, "{paper:?} {title:?}");
    }
}
