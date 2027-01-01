//! A huddle on something that is no room: an order of a shop's own program, which knows nothing of
//! huddles. The link its screen opens starts one or leads into the one on, and whoever is rung reads
//! what it is on and opens that from the call.
use resource_trait::{Address, Label, Resource};
use view::methods::{HostTitle, LinkVisit};

use super::*;
use crate::tests::{disabled, mic_key, status};

const SHOP: &str = "garage/orders";
const LINK: &str = "at/@garage/orders/order/482";

struct Orders;

impl Program for Orders {
    const NAME: &'static str = SHOP;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Orders: resource_trait));

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Resources for Orders {
    fn access(_: &QueryCtx, _: &str, id: &str) -> Result<Option<Access>, Error> {
        Ok((id == "482").then_some(Access::OPEN))
    }

    fn describe(_: &QueryCtx, _: What) -> Result<Option<Described>, Error> {
        Ok(Some(Described {
            at: order(),
            seq: None,
            label: Some(Label {
                title: "Winter tyres".into(),
                path: vec!["482".into()],
            }),
        }))
    }
}

fn order() -> Address {
    Address::of(Resource::new(SHOP, "order", "482"))
}

fn shop(touch: bool) -> Line {
    let line = line(touch);
    line.chain.sibling::<Orders>(SHOP, &MockHost::default());
    line
}

fn started_by_ada(line: &mut Line, invited: &[u64]) {
    let started = Op::StartAt {
        call: ADAS.into(),
        at: order(),
        invited: invited.to_vec(),
    };
    line.block(ADA, started);
}

fn title(line: &Line) -> Option<String> {
    line.cx.host().requests::<HostTitle>().last().cloned()
}

#[test]
fn a_things_link_starts_a_huddle_on_it_that_rings_nobody_and_posts_nothing() {
    for touch in [false, true] {
        let mut line = shop(touch);
        line.route.send(LINK.into());
        line.cx.run_until_parked();
        assert!(line.cx.has_text("Start a huddle on Winter tyres"));
        let known = "No one is rung. Whoever opens it sees the huddle and can join.";
        assert!(line.cx.has_text(known), "{:?}", line.cx.texts());
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        let started = Op::StartAt {
            call: MINTED.into(),
            at: order(),
            invited: vec![],
        };
        assert_eq!(line.sent.borrow().as_slice(), [started, joined(MINTED)]);
        assert!(line.posted.borrow().is_empty(), "the order shows the call");
        let name = "Winter tyres \u{b7} just you";
        assert_eq!(title(&line).as_deref(), Some(name));
    }
}

#[test]
fn the_thing_and_the_controls_are_in_place_before_the_call_has_an_id() {
    for touch in [false, true] {
        let mut line = shop(touch);
        line.route.send(LINK.into());
        line.cx.run_until_parked();
        line.cx.host().never::<HostRandom>();
        if touch {
            line.cx.simulate_click("huddle-join");
        } else {
            let mic = mic_key(&line.cx);
            line.cx
                .simulate_media_state(mic, status(MediaStatus::NoDevice));
            line.cx.simulate_click("huddle-microphone-without");
        }
        line.cx.run_until_parked();
        let check = |line: &Line, pending| {
            assert!(line.cx.has_text("Winter tyres"), "{:?}", line.cx.texts());
            assert!(line.cx.find("huddle-held-on").is_some());
            assert_eq!(title(line).as_deref(), Some("Winter tyres · just you"));
            assert_eq!(disabled(&line.cx, "huddle-copy-link"), pending);
            if !touch {
                assert_eq!(disabled(&line.cx, "huddle-pin"), pending);
            }
        };
        check(&line, true);
        line.cx.host().mints(1);
        line.cx.host().answer_held::<HostRandom>();
        line.cx.run_until_parked();
        check(&line, false);
    }
}

#[test]
fn a_refused_start_takes_the_name_and_the_pin_back() {
    let mut line = shop(false);
    line.route.send(LINK.into());
    line.cx.run_until_parked();
    line.cx.host().never::<Submit<Calls>>();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-held-on").is_some());
    assert!(disabled(&line.cx, "huddle-pin"));
    line.cx
        .host()
        .refuse::<Submit<Calls>>("unavailable", "the node is away");
    line.cx.host().answer_held::<Submit<Calls>>();
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-held-on").is_none());
    assert!(line.cx.find("huddle-pin").is_none());
    assert_eq!(title(&line).as_deref(), Some("Just you"));
}

#[test]
fn a_things_link_leads_into_the_huddle_on_there() {
    let mut line = shop(false);
    started_by_ada(&mut line, &[]);
    line.route.send(LINK.into());
    line.cx.run_until_parked();
    assert!(line.cx.has_text("Join the huddle on Winter tyres"));
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert_eq!(line.sent.borrow().as_slice(), [joined(ADAS)]);
    assert_eq!(title(&line).as_deref(), Some("Winter tyres \u{b7} 2"));
}

#[test]
fn whoever_is_rung_reads_what_it_is_on_and_opens_that_from_the_call() {
    for touch in [false, true] {
        let mut line = shop(touch);
        started_by_ada(&mut line, &[ME]);
        assert!(line.cx.has_text("ada is calling"));
        assert!(line.cx.has_text("Winter tyres"), "{:?}", line.cx.texts());
        let answer = match touch {
            true => "huddle-answer".to_owned(),
            false => format!("huddle-answer-{ADAS}"),
        };
        line.cx.simulate_click(&answer);
        line.cx.run_until_parked();
        line.cx.simulate_click("huddle-held-on");
        line.cx.run_until_parked();
        let visits = line.cx.host().requests::<LinkVisit>();
        let opened = visits.last().map(|visit| visit.link.as_str());
        let order = "duck://lab-0a1b2c3d/@garage/orders/482";
        assert_eq!(opened, Some(order));
    }
}

#[test]
fn a_link_to_where_no_huddle_can_be_held_says_so() {
    let mut line = shop(false);
    line.route.send("at/@garage/orders/order/9".into());
    line.cx.run_until_parked();
    assert!(line.cx.has_text("No huddle can be held there now."));
    assert!(line.sent.borrow().is_empty());
}
