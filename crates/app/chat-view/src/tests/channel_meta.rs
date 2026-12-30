//! Descriptions and canonical agent instructions on desktop and phone channel details.
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

pub(super) fn details(
    touch: bool,
    owner: u64,
) -> (TestAppContext, Entity<Chat>, Rc<RefCell<ChannelInfo>>) {
    details_in(TestAppContext::new(), touch, owner)
}

pub(super) fn details_after(
    quit: &TestAppContext,
    touch: bool,
) -> (TestAppContext, Entity<Chat>, Rc<RefCell<ChannelInfo>>) {
    let cx = TestAppContext::new();
    cx.host().share_store(&quit.host());
    details_in(cx, touch, 7)
}

fn details_in(
    mut cx: TestAppContext,
    touch: bool,
    owner: u64,
) -> (TestAppContext, Entity<Chat>, Rc<RefCell<ChannelInfo>>) {
    configure(&mut cx);
    let mut info = channel("general", "General", 3);
    info.channel.owner = Principal::Account(owner);
    let held = Rc::new(RefCell::new(info));
    let read = held.clone();
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(vec![read.borrow().clone()])),
            query => chat_reply(query),
        })
    });
    let write = held.clone();
    cx.host().handle::<Submit<::chat::Chat>>(move |op| {
        match op {
            Op::SetChannelMetaOver { key, value, .. } => {
                let meta = &mut write.borrow_mut().meta;
                match value {
                    Some(value) => meta.insert(key, value),
                    None => meta.remove(&key),
                };
            }
            op => panic!("unexpected op {op:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    if touch {
        cx.simulate_resize(390., 844.);
    }
    seat(&mut cx);
    cx.simulate_click(if touch {
        "chat-rooms-channel-general"
    } else {
        "chat-sidebar-channel-general"
    });
    cx.run_until_parked();
    cx.simulate_click(if touch {
        "Channel details"
    } else {
        "chat-room-details"
    });
    cx.run_until_parked();
    (cx, view, held)
}

#[test]
fn separate_description_and_instructions_can_be_set_and_cleared_on_both_shells() {
    for touch in [false, true] {
        let (mut cx, _view, held) = details(touch, 7);
        assert!(cx.has_text("Description"));
        assert!(cx.has_text("Agent instructions"));
        for empty in ["No description", "No agent instructions"] {
            assert!(!cx.has_text(empty), "the empty field says it");
        }
        cx.simulate_input("chat-details-description", " Project discussion ");
        cx.simulate_click("chat-details-set-description");
        cx.run_until_parked();
        assert_eq!(
            held.borrow().meta.get("description").map(String::as_str),
            Some("Project discussion")
        );
        cx.simulate_input("chat-details-rules", "Be brief.\nReport evidence.");
        cx.simulate_click("chat-details-set-rules");
        cx.run_until_parked();
        assert_eq!(
            held.borrow().meta.get("rules").map(String::as_str),
            Some("Be brief.\nReport evidence.")
        );
        let said = |cx: &TestAppContext, words: &str| {
            (cx.texts().iter()).filter(|text| *text == words).count()
        };
        let details = said(&cx, "Project discussion");
        cx.simulate_input("chat-details-description", "");
        assert_eq!(said(&cx, "Project discussion") + 1, details, "said once");
        cx.simulate_click("chat-details-set-description");
        cx.run_until_parked();
        assert!(!held.borrow().meta.contains_key("description"));
        assert!(held.borrow().meta.contains_key("rules"));
        cx.simulate_input("chat-details-rules", "");
        cx.simulate_click("chat-details-set-rules");
        cx.run_until_parked();
        assert!(!held.borrow().meta.contains_key("rules"));
    }
}

#[test]
fn the_room_header_shows_the_descriptions_first_line_under_the_title() {
    let (mut cx, _view, _held) = details(false, 7);
    assert!(cx.find("chat-room-description").is_none());
    cx.simulate_input(
        "chat-details-description",
        "Project discussion\nSecond line",
    );
    cx.simulate_click("chat-details-set-description");
    cx.run_until_parked();
    assert!(cx.find("chat-room-description").is_some());
    assert!(cx.has_text("Project discussion"));
    cx.simulate_input("chat-details-description", "");
    cx.simulate_click("chat-details-set-description");
    cx.run_until_parked();
    assert!(cx.find("chat-room-description").is_none());
}

#[test]
fn readers_see_empty_fields_without_metadata_edit_controls() {
    for touch in [false, true] {
        let (cx, _view, _) = details(touch, 10);
        assert!(cx.has_text("No description"));
        assert!(cx.has_text("No agent instructions"));
        assert!(cx.find("chat-details-description").is_none());
        assert!(cx.find("chat-details-rules").is_none());
    }
}

#[test]
fn a_refused_save_keeps_the_draft_and_says_why() {
    for touch in [false, true] {
        let (mut cx, _view, held) = details(touch, 7);
        cx.host().handle::<Submit<::chat::Chat>>(|_| {
            Err(view::host::Error::new("refused", "Not permitted"))
        });
        cx.simulate_input("chat-details-description", "Keep this draft");
        cx.simulate_click("chat-details-set-description");
        cx.run_until_parked();
        assert!(!held.borrow().meta.contains_key("description"));
        assert!(cx.has_text("That didn’t go through: Not permitted"));
        assert!(cx.has_text("Keep this draft"));
    }
}

#[test]
fn a_rooms_unsaved_text_outlives_its_details_and_the_app_until_it_is_saved() {
    let written = "Answer in Korean.";
    for touch in [false, true] {
        let (mut cx, _view, _held) = details(touch, 7);
        cx.simulate_input("chat-details-rules", written);
        cx.run_until_parked();
        if !touch {
            cx.simulate_click("chat-room-details");
            cx.run_until_parked();
            assert!(!cx.has_text(written));
            cx.simulate_click("chat-room-details");
            cx.run_until_parked();
            assert!(cx.has_text(written));
        }

        let (mut later, _view, held) = details_after(&cx, touch);
        assert!(later.has_text(written));
        later.simulate_click("chat-details-set-rules");
        later.run_until_parked();
        assert_eq!(
            held.borrow().meta.get("rules").map(String::as_str),
            Some(written)
        );

        let (last, _view, _held) = details_after(&later, touch);
        assert!(!last.has_text(written));
    }
}

#[test]
fn a_rooms_text_an_older_view_left_outlives_the_pane_it_was_opened_in_once() {
    let written = "Answer in Korean.";
    let (mut older, _view, _held) = details(false, 7);
    older.simulate_input("chat-details-rules", written);
    older.run_until_parked();
    let left = older.snapshot().unwrap();
    let mut once = TestAppContext::new();
    configure(&mut once);
    once.restore_dressed::<Chat>(&left, |chat| chat.unsaved = Default::default())
        .unwrap();
    once.run_until_parked();
    let (cx, _view, _held) = details_after(&once, false);
    assert!(cx.has_text(written));
}

#[test]
fn channel_metadata_frames() {
    let Some(out) = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/channel-meta") else {
        return;
    };
    let mut manifest = Vec::new();
    for touch in [false, true] {
        let (cx, _view, _) = details(touch, 7);
        let name = if touch {
            "channel-meta-phone"
        } else {
            "channel-meta-desktop"
        };
        std::fs::write(
            out.join(format!("{name}.json")),
            serde_json::to_vec(&cx.whole_frame()).unwrap(),
        )
        .unwrap();
        let (width, height) = cx.viewport();
        manifest.push(serde_json::json!({
            "name": name,
            "width": width as u32,
            "height": height as u32,
            "touch": touch,
        }));
    }
    let listed = serde_json::to_vec_pretty(&manifest).unwrap();
    std::fs::write(out.join("channel-meta-manifest.json"), listed).unwrap();
}

#[test]
fn pending_metadata_saves_cannot_be_duplicated_and_a_refused_clear_keeps_the_value() {
    for touch in [false, true] {
        let (mut cx, _view, held) = details(touch, 7);
        cx.host().never::<Submit<::chat::Chat>>();
        cx.simulate_input("chat-details-description", "Purpose");
        let before = cx.host().requests::<Submit<::chat::Chat>>().len();
        cx.simulate_click("chat-details-set-description");
        cx.run_until_parked();
        assert_eq!(
            cx.host().requests::<Submit<::chat::Chat>>().len(),
            before + 1
        );
        cx.simulate_input("chat-details-rules", "Instructions");
        assert!(
            cx.interactivity("chat-details-set-rules")
                .on_click
                .is_none()
        );
        assert_eq!(
            cx.host().requests::<Submit<::chat::Chat>>().len(),
            before + 1
        );
        let write = held.clone();
        cx.host().handle::<Submit<::chat::Chat>>(move |op| {
            if let Op::SetChannelMetaOver {
                key,
                value: Some(value),
                ..
            } = op
            {
                write.borrow_mut().meta.insert(key, value);
            }
            Ok(view::testing::applied(Vec::new()))
        });
        cx.host().answer_held::<Submit<::chat::Chat>>();
        cx.run_until_parked();
        assert!(cx.has_text("Purpose"));
        cx.host().handle::<Submit<::chat::Chat>>(|_| {
            Err(view::host::Error::new("refused", "Not permitted"))
        });
        cx.simulate_input("chat-details-description", "");
        cx.simulate_click("chat-details-set-description");
        cx.run_until_parked();
        assert!(cx.has_text("That didn’t go through: Not permitted"));
        assert!(held.borrow().meta.contains_key("description"));
    }
}

#[test]
fn policy_admission_allows_a_nonowner_to_edit_both_fields() {
    let (mut cx, view, _) = details(false, 10);
    let policy = a_policy(
        3,
        10,
        "Team",
        ownership_role::Writers::Listed(vec![ownership_role::Party::Account(7)]),
    );
    owned(&cx, chat::owned_key("general"), 10, policy, Vec::new());
    cx.simulate_click("chat-details-close");
    cx.run_until_parked();
    cx.simulate_click("chat-room-details");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.may_change_room(), "policy did not admit"));
    assert!(cx.find("chat-details-description").is_some());
    assert!(cx.find("chat-details-rules").is_some());
}
