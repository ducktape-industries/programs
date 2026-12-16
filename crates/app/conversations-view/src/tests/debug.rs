//! The same open conversation as the host turns debug mode on and off.
use super::*;
use view::methods::{HostDebug, LiveAnnounce, LiveMode, LiveTracks, Watching};

pub(super) fn debug(cx: &mut TestAppContext, on: bool) {
    cx.host().stream::<HostDebug>().send(on);
    cx.run_until_parked();
}

pub(super) fn with_agent(cx: &mut TestAppContext) {
    let mut agent = person(8, "ada");
    agent.control = identity::Control::Program {
        manager: 7,
        category: identity::Category::Agent,
        life: identity::Life::Active { keys: Vec::new() },
        script: None,
    };
    roster(cx, vec![person(7, "eddy"), agent]);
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
        view.read(|chat| {
            let cursor = chat.cursor(Pane::Timeline);
            assert_eq!(cursor.cell, 0);
            let height = |c: &Control| matches!(c, Control::Height(_));
            assert!(!cursor.controls.iter().any(height));
        });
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
    view.read(|chat| {
        let controls = chat.cursor(Pane::Timeline).controls_of("m3");
        assert!(controls.contains(&Control::Height("duck://explorer/block/1".into())));
    });
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "right");
    cx.run_until_parked();
    cx.simulate_key_down("chat-message-list", "right");
    cx.run_until_parked();
    view.read(|chat| {
        let cursor = chat.cursor(Pane::Timeline);
        let active = &cursor.controls[cursor.cell - 1];
        assert!(matches!(active, Control::Height(_)));
    });
    debug(&mut cx, false);
    normal(&cx);
    debug(&mut cx, true);
    cx.host().stream::<HostDebug>().refuse("unsupported", "off");
    cx.run_until_parked();
    normal(&cx);
}

#[test]
fn the_open_phone_sheet_joins_only_the_visible_metadata() {
    let (mut cx, _view, _) = opened();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    cx.simulate_aux_click("chat-message-m3-row");
    cx.run_until_parked();
    let caption = format!("eddy · {}", design::clock(0));
    let detailed = format!("{caption} · block 1");
    assert!(cx.has_text(&caption));
    debug(&mut cx, true);
    assert!(cx.has_text(&detailed));
    debug(&mut cx, false);
    assert!(cx.has_text(&caption));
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
        shows(&cx, "ada is answering…");
        debug(&mut cx, true);
        shows(&cx, "ada is answering here since block 42");
        let typing = LiveAnnounce {
            by: 8,
            name: "typing/8/device/foot".into(),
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
        assert!(cx.has_text("typing…"));
        assert!(!cx.texts().iter().any(|text| text.contains("block 42")));
    }
}
