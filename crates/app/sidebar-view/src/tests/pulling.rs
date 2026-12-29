//! A place pulled down by a finger: it opens what its magnifier does, once the field that comes down
//! over it stands whole, and goes back short of that.
use super::groups::tidied_into;
use super::phone::{hold, on_desk, phone, row, tap, turned_to};
use super::*;
use view::methods::{Haptic, HostHaptic, HostMethods, Hosted, Method as _, WatchSlotRail};
use view::wire::gpui::{AbsoluteLength, DefiniteLength, Length, Overflow};
use view::wire::{self, Pans};
use view::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, px};

const PLACES: [&str; 3] = ["desk", "workspace", "resources"];
const PULLED: &str = "sidebar-pull";
const OVER: &str = "sidebar-pull-over";
const FIELD: &str = "sidebar-find-field";

fn pull(cx: &mut TestAppContext, touch_phase: TouchPhase, by: f32) {
    let event = ScrollEvent {
        delta: ScrollDelta::Pixels(view::Point {
            x: px(0.),
            y: px(by),
        }),
        touch_phase,
        source: ScrollSource::Touch,
        ..Default::default()
    };
    cx.simulate_scroll_wheel(PULLED, event);
    cx.run_until_parked();
}

/// How often the field was felt to stand whole; a press is felt too, as another.
fn caught(cx: &TestAppContext) -> usize {
    let felt = cx.host().requests::<HostHaptic>();
    felt.iter().filter(|felt| **felt == Haptic::Catch).count()
}

fn is_finding(cx: &TestAppContext) -> bool {
    cx.find("sidebar-find-text").is_some()
}

fn field_name(cx: &TestAppContext) -> Option<String> {
    cx.find(FIELD)?;
    let motion = cx.interactivity(FIELD).motion.as_ref()?;
    motion.moves.as_ref()?.name.clone()
}

fn glides(cx: &TestAppContext) -> bool {
    let column = cx.interactivity("phone-column");
    (column.motion.as_ref()).is_some_and(|motion| motion.change.is_some())
}

fn rems(length: Option<impl Into<Length>>) -> f32 {
    match length.map(Into::into) {
        Some(Length::Definite(DefiniteLength::Absolute(AbsoluteLength::Rems(rems)))) => rems.0,
        other => panic!("{other:?}"),
    }
}

/// How far down the page stands and how much of the field shows, which comes out from where the
/// title stands at rest.
fn stands(cx: &TestAppContext) -> (f32, f32) {
    let title = cx.node("sidebar-title").children();
    assert_eq!(title.last().and_then(|node| node.key()), Some(OVER));
    let down = rems(cx.style("phone-column").padding.top);
    let over = cx.style(OVER);
    assert_eq!(rems(over.inset.top), -down);
    assert_eq!(over.overflow.y, Some(Overflow::Hidden));
    (down, rems(over.size.height))
}

#[test]
fn every_place_pulled_down_until_the_field_stands_whole_opens_what_its_magnifier_does() {
    let Workspace { mut cx, .. } = phone();
    for (at, place) in PLACES.into_iter().enumerate() {
        turned_to(&mut cx, place);
        let hears = cx.interactivity(PULLED);
        assert!(hears.on_scroll_wheel.is_some());
        assert_eq!(hears.pans, Some(Pans::Down));
        pull(&mut cx, TouchPhase::Started, 40.);
        let (down, shows) = stands(&cx);
        assert!(
            (down > 0.) & (shows == down),
            "the field comes with the page"
        );
        assert_eq!(caught(&cx), at, "it does not stand whole yet");
        pull(&mut cx, TouchPhase::Moved, 80.);
        pull(&mut cx, TouchPhase::Moved, 20.);
        assert_eq!(caught(&cx), at + 1, "once, as it comes to stand");
        assert!(!is_finding(&cx), "the finger is still down");
        let (down, shows) = stands(&cx);
        assert!(down > shows, "the page goes on under the whole field");
        let pulled = field_name(&cx);
        assert!(pulled.is_some());
        pull(&mut cx, TouchPhase::Ended, 0.);
        assert!(is_finding(&cx), "{place}: {:?}", cx.texts());
        assert_eq!(field_name(&cx), pulled, "it is the field that was pulled");
        assert!(cx.find(PULLED).is_none());
        cx.simulate_back();
        cx.run_until_parked();
        assert!(!is_finding(&cx));
        assert!(cx.find(OVER).is_none());
        tap(&mut cx, "sidebar-find");
        assert_eq!(field_name(&cx), None, "it comes out of the magnifier");
        cx.simulate_back();
        cx.run_until_parked();
    }
}

#[test]
fn a_place_let_go_short_of_it_or_taken_from_the_finger_goes_back() {
    let Workspace { mut cx, .. } = phone();
    let ends = [
        (TouchPhase::Ended, 0., 0),
        (TouchPhase::Ended, 60., 1),
        (TouchPhase::Cancelled, 60., 1),
    ];
    let mut catches = 0;
    for (ends, further, more) in ends {
        pull(&mut cx, TouchPhase::Started, 80.);
        assert!(!glides(&cx), "the page is where the finger has it");
        pull(&mut cx, TouchPhase::Moved, further);
        if ends == TouchPhase::Ended {
            pull(&mut cx, TouchPhase::Moved, -further);
        }
        pull(&mut cx, ends, 0.);
        catches += more;
        assert_eq!(caught(&cx), catches);
        assert!(!is_finding(&cx), "{ends:?} after {further}");
        assert!(glides(&cx));
        assert!(cx.find(OVER).is_none());
        assert_eq!(rems(cx.style("phone-column").padding.top), 0.);
        pull(&mut cx, TouchPhase::Moved, 200.);
        assert!(cx.find(OVER).is_none(), "what glides on pulls nothing");
    }
    pull(&mut cx, TouchPhase::Started, -30.);
    pull(&mut cx, TouchPhase::Moved, 30.);
    assert!(cx.find(OVER).is_none(), "the finger is back where it began");
}

/// Whether what stands on Desk under `key` slides where it is laid elsewhere, or is there at once.
fn slides(cx: &TestAppContext, key: &str) -> bool {
    let motion = cx.interactivity(key).motion.as_ref();
    let moves = motion.and_then(|motion| motion.moves.as_ref());
    let moves = moves.unwrap_or_else(|| panic!("{key} is followed from place to place"));
    moves.timing.duration_ms > 0
}

#[test]
fn desks_rows_go_with_a_page_that_is_pulled_and_slide_again_once_others_stand_there() {
    let mut held = phone();
    on_desk(&mut held, &["notes", "general", "plans", "later"]);
    tidied_into(&mut held.cx, &held.view, "Release", &["plans"]);
    let mut cx = held.cx;
    hold(&mut cx, &row("notes"));
    tap(&mut cx, "sidebar-menu/star");
    let all_slide = |cx: &TestAppContext, slide: bool, when: &str| {
        let rows = ["notes", "general", "plans", "later"].map(row);
        let others = ["desk-stars-end", "desk-group-Release"].map(str::to_owned);
        for key in rows
            .iter()
            .chain(&others)
            .filter(|key| cx.find(key).is_some())
        {
            assert_eq!(slides(cx, key), slide, "{key} {when}");
        }
    };
    all_slide(&cx, true, "before any finger");
    for others_come in [false, true] {
        pull(&mut cx, TouchPhase::Started, 40.);
        all_slide(&cx, false, "under the finger");
        pull(&mut cx, TouchPhase::Moved, 10.);
        all_slide(&cx, false, "as it goes on");
        pull(&mut cx, TouchPhase::Ended, 0.);
        assert!(glides(&cx));
        all_slide(&cx, false, "on the way back");
        if others_come {
            tap(&mut cx, &format!("remove-{}", open_key("chat", "general")));
            assert!(cx.find(&row("general")).is_none());
            all_slide(&cx, true, "as one leaves the page that is back");
            tap(&mut cx, &format!("remove-{}", open_key("chat", "later")));
            all_slide(&cx, true, "from then on");
        }
    }
}

#[test]
fn a_place_turned_to_while_another_is_pulled_stands() {
    let Workspace { mut cx, .. } = phone();
    pull(&mut cx, TouchPhase::Started, 200.);
    turned_to(&mut cx, "resources");
    assert!(cx.find(OVER).is_none());
    pull(&mut cx, TouchPhase::Ended, 0.);
    assert!(!is_finding(&cx));
}

#[test]
fn a_programs_list_and_a_host_that_pulls_nothing_down_hear_no_pull() {
    let Workspace { mut cx, .. } = phone();
    Network::of(&cx, &["chat"], &[]).lists("chat", rooms(&["general"]));
    turned_to(&mut cx, "resources");
    tap(&mut cx, "app-chat");
    assert!(cx.find("phone-list").is_some());
    assert!(cx.find(PULLED).is_none());

    let mut cx = TestAppContext::new();
    cx.host().handle::<HostMethods>(|()| {
        Ok(Hosted {
            level: wire::PULL_DOWN_LEVEL - 1,
            kinds: vec![WatchSlotRail::KIND.to_owned()],
        })
    });
    shared(&cx, &Rc::new(Tree::default()));
    cx.open::<Sidebar>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    let hears = cx.interactivity(PULLED);
    assert!(hears.on_scroll_wheel.is_none());
    assert_eq!(hears.pans, None);
}
