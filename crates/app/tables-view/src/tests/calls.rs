//! A call at the table that is open: what starts one, who is said to be in it, and the window that joins
//! them.
use abi::open::Open;
use calls_trait::{Asked as OfCalls, Held};
use messaging_trait::{Address, Resource};
use view::methods::{LinkPlace, LinkVisit};

use super::*;

const CALLS: &str = "acme/calls";

/// `joined` talk at table 1 from now on; a call can be held at nothing else.
fn talk(cx: &mut TestAppContext, joined: &[u64]) {
    let joined = joined.to_vec();
    cx.host().handle::<Asked<OfCalls>>(move |asked| {
        let calls_trait::Query::At { places } = asked;
        let here = Address::of(Resource::new(PROGRAM, "table", "1"));
        let held = |at| {
            let path = vec!["at".to_owned(), "1".to_owned()];
            let joined = joined.clone();
            (at == here).then(|| Open::of(&Held { joined, path }))
        };
        let held = places.into_iter().map(held).collect();
        Ok(calls_trait::Reply::At(held))
    });
    cx.host().stand::<OfCalls>().moved();
    cx.run_until_parked();
}

fn joins(cx: &mut TestAppContext, control: &str) {
    let before = cx.host().visited(LinkPlace::Window).len();
    press(cx, control);
    let windows = cx.host().visited(LinkPlace::Window);
    let way = ducklink::mint("example#0a1b2c3d", CALLS, &["at", "1"]);
    assert_eq!(windows.get(before), way.as_ref(), "{control}");
}

#[test]
fn a_call_starts_at_a_table_and_whoever_opens_it_sees_who_talks_and_joins() {
    for (touch, says) in [(false, "Bo Rangi is in a huddle here"), (true, "Bo Rangi")] {
        let mut cx = opened(&Net::started(), "1");
        cx.simulate_touch(touch);
        cx.simulate_resize(if touch { 390. } else { 1400. }, 844.);
        cx.host().handle::<LinkVisit>(|_| Ok(()));
        cx.host().fills(calls_trait::NAME, Some(CALLS));
        talk(&mut cx, &[]);
        let label = cx.interactivity("call-here").aria.label.as_deref();
        assert_eq!(label, Some("Start a huddle"));
        assert!(cx.find("call-line").is_none(), "{:?}", cx.texts());
        joins(&mut cx, "call-here");

        talk(&mut cx, &[BO]);
        assert!(cx.has_text(says), "{:?}", cx.texts());
        joins(&mut cx, "call-enter");
    }
}
