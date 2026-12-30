//! The same open conversation as the host turns debug mode on and off: it adds how an agent wrote its
//! posts, and never the block a message was written in.
use super::*;
use view::methods::{HostDebug, LiveAnnounce, LiveMode, LiveTracks, Watching};

pub(super) fn debug(cx: &mut TestAppContext, on: bool) {
    cx.host().stream::<HostDebug>().send(on);
    cx.run_until_parked();
}

pub(super) fn with_agent(cx: &mut TestAppContext) {
    roster(cx, vec![person(7, "eddy"), agent()]);
}

pub(super) fn agent() -> identity::Account {
    let mut agent = person(8, "ada");
    agent.control = identity::Control::Program {
        manager: 7,
        category: identity::Category::Agent,
        life: identity::Life::Active { keys: Vec::new() },
        script: None,
    };
    agent
}

fn says_the_same_in_debug_mode(cx: &mut TestAppContext) {
    let said = cx.texts();
    debug(cx, true);
    assert_eq!(cx.texts(), said);
    debug(cx, false);
    assert_eq!(cx.texts(), said);
}

#[test]
fn a_message_says_no_block_in_debug_mode_either() {
    let (mut cx, view, _) = open_on(Talk::new(), with_agent);
    assert!(cx.has_text(&design::clock(0)));
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "right");
    cx.run_until_parked();
    let cell = |view: &Entity<Conversation>| view.read(|chat| chat.cursor(Pane::Timeline).cell);
    let stands = cell(&view);
    assert_ne!(stands, 0, "the arrows are on a control");
    says_the_same_in_debug_mode(&mut cx);
    assert_eq!(cell(&view), stands, "no control came or went");
}

#[test]
fn what_a_held_message_is_about_heads_the_rest_under_more() {
    let (mut cx, _view, _) = opened();
    lifted::held(&mut cx, "m3");
    lifted::laid(&mut cx);
    let about = format!("eddy · {}", design::clock(0));
    assert!(!cx.has_text(&about), "only under More");
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    assert!(cx.has_text(&about), "{:?}", cx.texts());
    says_the_same_in_debug_mode(&mut cx);
}

#[test]
fn a_hold_keeps_its_status_and_break_action_alone_and_beside_typing() {
    for phone in [false, true] {
        let mut talk = Talk::new();
        talk.busy = Some(conversations::Holder {
            principal: Principal::Account(8),
            kind: conversations::Holding::Draft,
            height: 42,
        });
        let (mut cx, _view, _) = open_on(talk, |_| {});
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 640.);
            cx.run_until_parked();
        }
        let shows = |cx: &TestAppContext, text: &str| {
            assert!(cx.has_text(text), "{:?}", cx.texts());
            assert!(cx.find("chat-busy-timeline-break").is_some());
        };
        shows(&cx, "ada is answering");
        says_the_same_in_debug_mode(&mut cx);
        let typing = LiveAnnounce {
            by: 8,
            name: format!("typing/8/device/{}foot", conversations::typing_part(&at())),
            mode: LiveMode::Datagram,
            up: true,
        };
        cx.host()
            .stream::<LiveTracks>()
            .send(Watching::Announce(typing));
        cx.run_until_parked();
        shows(&cx, "Answering here");
        assert!(cx.has_text("typing"));
        says_the_same_in_debug_mode(&mut cx);
    }
}
