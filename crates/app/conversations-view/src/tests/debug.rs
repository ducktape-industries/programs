//! The same open conversation as the host turns debug mode on and off.
use super::*;
use view::methods::{HostDebug, LiveAnnounce, LiveMode, LiveTracks, Watching};

pub(super) fn debug(cx: &mut TestAppContext, on: bool) {
    cx.host().stream::<HostDebug>().send(on);
    cx.run_until_parked();
}

fn controls_of_the_newest(cx: &mut TestAppContext, view: &Entity<Conversation>) -> Vec<Control> {
    cx.update(view, |chat, _, _| {
        let messages = chat.messages(Pane::Timeline);
        let newest = messages.last().expect("a message is held");
        crate::ui::message::controls(chat, newest, Pane::Timeline)
    })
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

#[test]
fn block_links_follow_debug_even_without_agent_diagnostics() {
    let talk = Talk::new();
    talk.rows.borrow_mut()[0].height = 0;
    talk.rows.borrow_mut()[1].height = 42;
    let (mut cx, view, _) = open_on(talk, with_agent);
    let time = design::clock(0);
    let normal = |cx: &TestAppContext| {
        assert!(cx.has_text(&time));
        assert!(!cx.has_text(&format!("{time} ·")));
        assert!(cx.find("chat-message-m2-height").is_none());
        assert!(cx.find("chat-message-m3-height").is_none());
        assert_eq!(view.read(|chat| chat.cursor(Pane::Timeline).cell), 0);
    };
    normal(&cx);
    debug(&mut cx, true);
    assert!(cx.find("chat-message-m1-height").is_none());
    assert!(cx.has_text(&time));
    assert!(cx.has_text(&format!("{time} ·")));
    assert!(cx.has_text("block 42"));
    assert!(cx.has_text("block 1"));
    assert!(cx.find("chat-message-m2-height").is_some());
    assert!(cx.find("chat-message-m3-height").is_some());
    assert!(cx.find("chat-message-m2-debug").is_none());
    let height = Control::Height("duck://explorer/block/1".into());
    assert!(controls_of_the_newest(&mut cx, &view).contains(&height));
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "right");
    cx.run_until_parked();
    cx.simulate_key_down("chat-message-list", "right");
    cx.run_until_parked();
    let cell = view.read(|chat| chat.cursor(Pane::Timeline).cell);
    assert_eq!(controls_of_the_newest(&mut cx, &view)[cell - 1], height);
    debug(&mut cx, false);
    normal(&cx);
    debug(&mut cx, true);
    cx.host().stream::<HostDebug>().refuse("unsupported", "off");
    cx.run_until_parked();
    normal(&cx);
}

#[test]
fn a_post_on_its_way_has_the_line_its_block_will_stand_on() {
    let talk = Talk::new();
    talk.rows.borrow_mut()[0].height = 0;
    let (mut cx, _view, _) = open_on(talk, with_agent);
    let line = |cx: &TestAppContext| cx.style("chat-message-m1-header").min_size.height;
    assert_eq!(line(&cx), None);
    debug(&mut cx, true);
    assert!(cx.find("chat-message-m1-height").is_none());
    assert_eq!(line(&cx), Some(design::POINTER.hit.into()));
}

#[test]
fn what_a_held_message_is_about_heads_the_rest_under_more() {
    let (mut cx, _view, _) = opened();
    lifted::held(&mut cx, "m3");
    lifted::laid(&mut cx);
    let about = format!("eddy · {}", design::clock(0));
    let detailed = format!("{about} · block 1");
    assert!(!cx.has_text(&about), "only under More");
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    assert!(cx.has_text(&about), "{:?}", cx.texts());
    debug(&mut cx, true);
    assert!(cx.has_text(&detailed), "{:?}", cx.texts());
    debug(&mut cx, false);
    assert!(cx.has_text(&about));
    assert!(!cx.has_text(&detailed));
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
        debug(&mut cx, true);
        shows(&cx, "ada is answering here since block 42");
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
        shows(&cx, "since block 42");
        debug(&mut cx, false);
        shows(&cx, "Answering here");
        assert!(cx.has_text("typing"));
        assert!(!cx.texts().iter().any(|text| text.contains("block 42")));
    }
}
