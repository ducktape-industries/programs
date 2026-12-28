//! A view of this build beside a host of a later one: an event it
//! cannot read is dropped and the rest of the tick runs, and `host.methods`
//! says what the host answers, or nothing on a host before it.
use super::*;
use crate::methods::{Capability, HostMethods, HostRandom, Hosted, Method};
use crate::testing::TestAppContext;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::rc::Rc;

type Seen = Rc<RefCell<Option<Option<Hosted>>>>;

#[derive(Default, Serialize, Deserialize)]
struct Asks {
    #[serde(skip)]
    pressed: u32,
    #[serde(skip)]
    hosted: Seen,
}
impl View for Asks {
    const NAME: &'static str = "Asks";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let hosted = Seen::default();
        let kept = hosted.clone();
        let asked = cx.host().hosted();
        cx.spawn(async move |_, _| {
            *kept.borrow_mut() = Some(asked.await);
        })
        .detach();
        Self { pressed: 0, hosted }
    }
}
impl Render for Asks {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("press")
            .role(Role::Button)
            .focusable()
            .aria_label("Press")
            .on_click(cx.listener(|view, _, _, _| view.pressed += 1))
    }
}

fn press_route(node: &wire::Node) -> Option<u32> {
    if let wire::Node::Container(wire::ContainerNode {
        interactivity: Some(interactivity),
        id,
        ..
    }) = node
        && id.as_ref().and_then(wire::ElementIdWire::name) == Some("press")
    {
        return interactivity.on_click;
    }
    node.children().iter().find_map(press_route)
}

const OLDER: &str = "This app is older than this view. Update the app to see everything.";
const DISMISS: &str = "Dismiss";
const CLOSED_FOR: &str = "view-sdk/older-host-closed-for";

#[derive(Default, Serialize, Deserialize)]
struct Draws;
impl View for Draws {
    const NAME: &'static str = "Draws";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Draws {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("draw")
            .role(Role::Button)
            .focusable()
            .aria_label("Draw")
            .on_click(cx.listener(|_, _, _, cx| {
                let drawn = cx.host().ask::<HostRandom>(4);
                cx.spawn(async move |_, _| drawn.await).detach();
            }))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Keeps;
impl View for Keeps {
    const NAME: &'static str = "Keeps";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Store];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self
    }
}
impl Render for Keeps {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("draw")
            .role(Role::Button)
            .focusable()
            .aria_label("Draw")
            .on_click(cx.listener(|_, _, _, cx| {
                let drawn = cx.host().ask::<HostRandom>(4);
                cx.spawn(async move |_, _| drawn.await).detach();
            }))
    }
}

fn lacking_random_at(cx: &TestAppContext, level: u32) {
    cx.host().handle::<HostMethods>(move |_| {
        Ok(Hosted {
            level,
            ..hosting_without(HostRandom::KIND)
        })
    });
    cx.host().refuse::<HostRandom>(
        methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.random`",
    );
}

#[test]
fn a_body_the_host_could_not_read_is_the_apps_age_only_on_a_host_that_reads_other_bodies() {
    let reads_these = [wire::BODIES_LEVEL, wire::WIRE_LEVEL - 1, wire::WIRE_LEVEL];
    let hosts = reads_these.map(|level| (level, false));
    for (level, older) in hosts.into_iter().chain([(wire::BODIES_LEVEL - 1, true)]) {
        let mut cx = TestAppContext::new();
        cx.host().handle::<HostMethods>(move |_| {
            Ok(Hosted {
                level,
                ..hosting_without("")
            })
        });
        cx.host().refuse::<HostRandom>(
            methods::refusal::MALFORMED_REQUEST,
            "the bytes end inside a value",
        );
        cx.open::<Draws>();
        cx.simulate_click("Draw");
        assert_eq!(cx.has_text(OLDER), older, "{level}: {:?}", cx.texts());
    }
}

#[test]
fn the_person_closes_the_line_and_the_same_app_and_view_keep_it_closed() {
    let mut cx = TestAppContext::new();
    lacking_random_at(&cx, HostRandom::SINCE - 1);
    cx.open::<Keeps>();
    cx.simulate_click("Draw");
    assert!(cx.has_text(OLDER), "{:?}", cx.texts());
    assert_eq!(cx.interactivity("older-host").role, Some(Role::Status));
    cx.simulate_click(DISMISS);
    assert!(!cx.has_text(OLDER), "{:?}", cx.texts());
    cx.simulate_click("Draw");
    assert!(!cx.has_text(OLDER), "{:?}", cx.texts());
    cx.open::<Keeps>();
    cx.simulate_click("Draw");
    assert!(
        !cx.has_text(OLDER),
        "the same app opens the same view again: {:?}",
        cx.texts()
    );
}

#[test]
fn a_line_closed_for_one_app_level_shows_again_for_another() {
    let mut closed = TestAppContext::new();
    lacking_random_at(&closed, HostRandom::SINCE - 1);
    closed.open::<Keeps>();
    closed.simulate_click("Draw");
    closed.simulate_click(DISMISS);
    assert!(!closed.has_text(OLDER), "{:?}", closed.texts());
    let mut cx = TestAppContext::new();
    cx.host().share_store(&closed.host());
    lacking_random_at(&cx, HostRandom::SINCE - 2);
    cx.open::<Keeps>();
    cx.simulate_click("Draw");
    assert!(cx.has_text(OLDER), "{:?}", cx.texts());
}

#[test]
fn a_line_closed_for_another_view_level_shows_again() {
    let mut cx = TestAppContext::new();
    let host_level = HostRandom::SINCE - 1;
    cx.host()
        .keep(CLOSED_FOR, &(Some(host_level), wire::WIRE_LEVEL - 1));
    lacking_random_at(&cx, host_level);
    cx.open::<Keeps>();
    cx.simulate_click("Draw");
    assert!(cx.has_text(OLDER), "{:?}", cx.texts());
}

#[test]
fn a_view_that_declares_no_store_keeps_the_line_closed_for_its_run() {
    let mut cx = TestAppContext::new();
    lacking_random_at(&cx, HostRandom::SINCE - 1);
    cx.open::<Draws>();
    cx.simulate_click("Draw");
    cx.simulate_click(DISMISS);
    assert!(!cx.has_text(OLDER), "{:?}", cx.texts());
    cx.simulate_click("Draw");
    assert!(!cx.has_text(OLDER), "{:?}", cx.texts());
    cx.open::<Draws>();
    cx.simulate_click("Draw");
    assert!(
        cx.has_text(OLDER),
        "a run that kept nothing draws it again: {:?}",
        cx.texts()
    );
}

fn hosting_without(lacked: &str) -> Hosted {
    Hosted {
        level: HostRandom::SINCE - 1,
        kinds: methods::ALL
            .iter()
            .filter(|kind| **kind != lacked)
            .map(|kind| (*kind).to_owned())
            .collect(),
    }
}

#[test]
fn a_host_that_says_nothing_of_what_it_answers_is_told_to_update() {
    let mut cx = TestAppContext::new();
    cx.host().refuse::<HostMethods>(
        methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.methods`",
    );
    cx.host().refuse::<HostRandom>(
        methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.random`",
    );
    cx.open::<Draws>();
    assert!(!cx.has_text(OLDER), "nothing refused yet: {:?}", cx.texts());
    assert!(cx.host().requests::<HostMethods>().is_empty());
    cx.simulate_click("Draw");
    assert!(cx.has_text(OLDER), "{:?}", cx.texts());
    assert_eq!(cx.interactivity("older-host").role, Some(Role::Status));
    assert_eq!(cx.host().requests::<HostMethods>().len(), 1);
    cx.simulate_click("Draw");
    assert_eq!(cx.host().requests::<HostMethods>().len(), 1);
}

#[test]
fn a_kind_the_host_does_not_list_refused_as_unknown_is_told_to_update() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<HostMethods>(|_| Ok(hosting_without(HostRandom::KIND)));
    cx.host().refuse::<HostRandom>(
        methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.random`",
    );
    cx.open::<Draws>();
    assert!(
        !cx.has_text(OLDER),
        "a host from before a kind says nothing while the view asks for nothing it lacks: {:?}",
        cx.texts()
    );
    cx.simulate_click("Draw");
    assert!(cx.has_text(OLDER), "{:?}", cx.texts());
    cx.simulate_click("Draw");
    assert!(cx.has_text(OLDER), "{:?}", cx.texts());
}

#[test]
fn a_kind_no_newer_than_the_host_and_not_listed_is_one_its_device_has_none_of() {
    for level in [HostRandom::SINCE, wire::WIRE_LEVEL - 1, wire::WIRE_LEVEL] {
        let mut cx = TestAppContext::new();
        lacking_random_at(&cx, level);
        cx.open::<Draws>();
        cx.simulate_click("Draw");
        assert_eq!(cx.host().requests::<HostMethods>().len(), 1);
        assert!(!cx.has_text(OLDER), "{level}: {:?}", cx.texts());
        cx.simulate_click("Draw");
        assert!(!cx.has_text(OLDER), "{level}: {:?}", cx.texts());
    }
}

#[test]
fn under_touch_the_line_clears_the_controls_an_older_host_floats() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<HostMethods>(|_| {
        Ok(Hosted {
            level: wire::TITLE_ROW_LEVEL - 1,
            ..hosting_without("")
        })
    });
    cx.host().refuse::<HostRandom>(
        methods::refusal::MALFORMED_REQUEST,
        "the bytes end inside a value",
    );
    cx.open::<Draws>();
    cx.simulate_click("Draw");
    let clearance = |cx: &TestAppContext| cx.style("older-host").padding.right;
    assert_ne!(clearance(&cx), Some(crate::design::FLOATED_CONTROLS.into()));
    cx.simulate_touch(true);
    assert!(cx.has_text(OLDER), "{:?}", cx.texts());
    assert_eq!(clearance(&cx), Some(crate::design::FLOATED_CONTROLS.into()));
}

#[test]
fn the_host_log_names_each_kind_the_host_lacks() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<HostMethods>(|_| Ok(hosting_without(HostRandom::KIND)));
    cx.host().refuse::<HostRandom>(
        methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.random`",
    );
    cx.open::<Draws>();
    cx.simulate_click("Draw");
    let named: Vec<String> = cx
        .host()
        .requests::<crate::methods::HostLog>()
        .into_iter()
        .filter(|line| line.contains(HostRandom::KIND))
        .collect();
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].starts_with(OLDER), "{named:?}");
}

#[test]
fn a_kind_the_host_lists_refused_as_unknown_is_that_requests_own() {
    let mut cx = TestAppContext::new();
    cx.host().refuse::<HostRandom>(
        methods::refusal::UNKNOWN_REQUEST,
        "this device has no random source",
    );
    cx.open::<Draws>();
    cx.simulate_click("Draw");
    assert!(!cx.has_text(OLDER), "{:?}", cx.texts());
}

#[test]
fn an_event_this_build_cannot_read_is_dropped_and_the_tick_goes_on() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<Asks>();
    let handler = press_route(cx.root()).expect("a press route");
    cx.tick(vec![
        wire::Event::Unknown {
            what: "Event: a later host's".into(),
        },
        wire::Event::Click {
            handler,
            event: (&gpui::ClickEvent::default()).into(),
        },
    ]);
    assert_eq!(view.read(|view| view.pressed), 1);
}

#[test]
fn a_view_asks_its_host_what_it_answers() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<Asks>();
    cx.tick(vec![]);
    let seen = view.read(|view| view.hosted.borrow().clone());
    let hosted = seen.expect("asked").expect("answered");
    assert_eq!(hosted.level, wire::WIRE_LEVEL);
    assert!(hosted.has("link.window") && hosted.has(HostMethods::KIND));
    assert!(!hosted.has("link.teleport"));
}

#[test]
fn a_host_before_host_methods_says_nothing_of_what_it_answers() {
    let mut cx = TestAppContext::new();
    cx.host().refuse::<HostMethods>(
        methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.methods`",
    );
    let view = cx.open::<Asks>();
    cx.tick(vec![]);
    assert_eq!(view.read(|view| view.hosted.borrow().clone()), Some(None));
}

#[derive(Default, Serialize, Deserialize)]
struct Backs {
    #[serde(skip)]
    backed: u32,
}
impl View for Backs {
    const NAME: &'static str = "Backs";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
}
impl Render for Backs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("backs")
            .on_back(cx.listener(|view, _, _, _| view.backed += 1))
            .child(
                div()
                    .id("draw")
                    .role(Role::Button)
                    .focusable()
                    .aria_label("Draw")
                    .on_click(cx.listener(|_, _, _, cx| {
                        let drawn = cx.host().ask::<HostRandom>(4);
                        cx.spawn(async move |_, _| drawn.await).detach();
                    })),
            )
    }
}

#[test]
fn under_the_update_line_the_views_back_stays_at_the_root() {
    let mut cx = TestAppContext::new();
    cx.host().refuse::<HostMethods>(
        methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.methods`",
    );
    cx.host().refuse::<HostRandom>(
        methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.random`",
    );
    let view = cx.open::<Backs>();
    cx.simulate_click("Draw");
    assert!(cx.has_text(OLDER), "{:?}", cx.texts());
    cx.simulate_back();
    assert_eq!(cx.update(&view, |view, _, _| view.backed), 1);
}

#[test]
fn a_host_without_framing_still_hands_a_frame_its_bytes_and_layout() {
    use methods::former::{FrameGiven, Framed};
    use methods::{FrameLayout, Framing, FramingGiven};
    let mut cx = TestAppContext::new();
    cx.host().refuse::<FramingGiven>(
        methods::refusal::UNKNOWN_REQUEST,
        "unknown request `host.framing`",
    );
    let old = cx.host().stream::<FrameGiven>();
    let view = cx.open::<Asks>();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let items = heard.clone();
    cx.update(&view, |_, _, cx| {
        cx.follow_framing(move |_, item, _| items.borrow_mut().push(item.unwrap()))
            .detach();
    });
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<FramingGiven>().len(), 1);
    for flows in [false, true] {
        old.send(Framed {
            given: vec![7],
            hears: true,
            flows,
        });
        cx.run_until_parked();
    }
    let expected = [FrameLayout::Fill, FrameLayout::Flow].map(|layout| Framing {
        given: vec![7],
        hears: true,
        layout,
    });
    assert_eq!(*heard.borrow(), expected);
}
