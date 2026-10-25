//! Public activity stays distinct for overlapping conversations.
use super::*;

#[test]
fn overlapping_conversations_show_public_answers_and_tool_outcomes() {
    activity_in_shell(false);
    activity_in_shell(true);
}

fn activity_in_shell(phone: bool) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    let phase = std::rc::Rc::new(std::cell::Cell::new(0));
    let state = phase.clone();
    let standing = cx.host().stand::<harness::Harness>();
    let _ = cx.host().stand::<::chat::Chat>();
    cx.host().handle::<Ask<harness::Harness>>(move |_| {
        let items = [41, 42]
            .into_iter()
            .filter(|_| state.get() < 2)
            .map(|conversation| harness::Activity {
                conversation,
                agent: 8,
                place: harness::Place::Channel {
                    channel: "general".into(),
                },
                state: harness::ActivityState::Answering,
                text: format!(
                    "{} answer {conversation}",
                    if state.get() == 0 {
                        "public"
                    } else {
                        "updated"
                    }
                ),
                tools: harness::PageResponse {
                    height: 1,
                    next: None,
                    items: vec![harness::ActivityTool {
                        id: "read".into(),
                        name: "forge_read".into(),
                        state: harness::CallState::Done {
                            height: 1,
                            failed: conversation == 42,
                        },
                    }],
                },
            })
            .collect();
        Ok(harness::Reply::Activity(harness::PageResponse {
            height: 1,
            next: None,
            items,
        }))
    });
    let _view = cx.open::<Chat>();
    if phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    seat(&mut cx);
    cx.simulate_click(if phone {
        "chat-rooms-channel-general"
    } else {
        "chat-sidebar-channel-general"
    });
    cx.run_until_parked();
    assert!(cx.find("chat-activity-41").is_some());
    assert!(cx.find("chat-activity-42").is_some());
    assert!(cx.has_text("public answer 41"));
    assert!(cx.has_text("public answer 42"));
    assert!(cx.has_text("forge_read — completed"));
    assert!(cx.has_text("forge_read — failed"));
    assert!(standing.standing() > 0, "harness activity stands");
    phase.set(1);
    standing.moved();
    cx.run_until_parked();
    assert!(cx.has_text("updated answer 41"));
    assert!(cx.has_text("updated answer 42"));
    assert!(!cx.has_text("public answer 41"));
    phase.set(2);
    standing.moved();
    cx.run_until_parked();
    assert!(cx.find("chat-activity-41").is_none());
    assert!(cx.find("chat-activity-42").is_none());
}

#[test]
fn activity_failure_is_visible_without_claiming_preparation() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host()
        .refuse::<Ask<harness::Harness>>("offline", "activity read failed");
    let _view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains("activity read failed"))
    );
    assert!(!cx.texts().iter().any(|text| text.contains("Preparing")));
}

#[test]
fn unsupported_standing_activity_rereads_on_harness_changes() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host()
        .refuse::<view::methods::Watch<harness::Harness>>("unsupported", "no standing questions");
    let changed = cx.host().stream::<Changes<harness::Harness>>();
    let _view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    let reads = cx.host().requests::<Ask<harness::Harness>>().len();
    changed.send(block(4, vec![]));
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Ask<harness::Harness>>().len(),
        reads + 1
    );
}
