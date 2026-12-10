//! Burst disclosure preserves original messages and their navigation.
use super::*;

fn failing_rows() -> Vec<MsgRow> {
    let mut failed = notice_row(1, 9);
    failed.time = 1;
    let mut passed = notice_row(2, 9);
    passed.time = 2;
    if let conversations::Block::Notice(notice) = &mut passed.blocks[0] {
        notice.status = conversations::message::Status::Passed;
        notice.detail = "all checks passed".into();
    }
    vec![failed, passed, row(3, 7, "human interruption")]
}

fn program_rows() -> Vec<MsgRow> {
    let mut rows = failing_rows();
    if let conversations::Block::Notice(notice) = &mut rows[0].blocks[0] {
        notice.status = conversations::message::Status::Running;
        notice.detail = "build started".into();
    }
    rows
}

fn install(cx: &mut TestAppContext, view: &Entity<Chat>, rows: Vec<MsgRow>) {
    cx.update(view, |chat, _, cx| {
        chat.names = Loadable::Ready(conversations::view::Names::from_roster([
            person(7, "eddy"),
            chat::Profile {
                number: 9,
                name: "gates".into(),
                kind: chat::Kind::System("gates".into()),
            },
        ]));
        chat.reads.boundary = 0;
        let room = chat.room.as_mut().unwrap();
        room.messages = super::ready(rows);
        room.has_older = false;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_burst_holding_a_failure_starts_open_and_closes_on_toggle() {
    let (mut cx, view) = opened();
    let rows = failing_rows();
    install(&mut cx, &view, rows.clone());
    assert!(cx.find("chat-burst-m1-toggle").is_some());
    assert!(cx.has_text("Hide messages"));
    assert!(cx.find("chat-message-m1-row").is_some());
    assert!(cx.find("chat-message-m2-row").is_some());
    assert!(cx.texts().iter().any(|text| text.contains("exit code 1")));
    assert!(cx.find("chat-message-m3-row").is_some());
    view.read(|chat| {
        assert_eq!(
            &**chat.room.as_ref().unwrap().messages.ready().unwrap(),
            &rows
        );
        assert_eq!(
            chat.messages(Pane::Timeline)
                .iter()
                .map(|row| row.seq)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
    });
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_none());
    assert!(!cx.texts().iter().any(|text| text.contains("exit code 1")));
    assert!(!cx.has_text("all checks passed"));
    assert!(cx.has_text("gates · 2 messages · 1 failed"));
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_some());
}

#[test]
fn a_burst_without_a_failure_starts_closed_and_opens_on_toggle() {
    let (mut cx, view) = opened();
    install(&mut cx, &view, program_rows());
    assert!(cx.find("chat-burst-m1-toggle").is_some());
    assert!(cx.has_text("gates · 2 messages"));
    assert!(cx.find("chat-message-m2-row").is_none());
    assert!(!cx.has_text("all checks passed"));
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m1-row").is_some());
    assert!(cx.find("chat-message-m2-row").is_some());
    assert!(cx.has_text("Hide messages"));
}

#[test]
fn keyboard_activation_expands_the_collapsed_group() {
    let (mut cx, view) = opened();
    install(&mut cx, &view, program_rows());
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "ctrl-home");
    cx.simulate_key_down("chat-message-list", "enter");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_some());
}

#[test]
fn phone_uses_the_same_disclosure() {
    let (mut cx, view) = phone::phone();
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    install(&mut cx, &view, program_rows());
    assert!(cx.find("chat-message-m2-row").is_none());
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_some());
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_none());
}

#[test]
fn human_thread_and_unread_boundaries_keep_original_rows_separate() {
    let (mut cx, view) = opened();
    let mut rows = program_rows();
    rows.swap(1, 2);
    install(&mut cx, &view, rows);
    assert!(cx.find("chat-burst-m1-toggle").is_none());
    install(&mut cx, &view, program_rows());
    cx.update(&view, |chat, _, cx| {
        chat.reads.boundary = 1;
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-burst-m1-toggle").is_none());
    assert!(cx.find("chat-unread-marker").is_some());
}

#[test]
fn revealing_a_target_opens_its_group_and_can_be_closed_again() {
    let (mut cx, view) = opened();
    install(&mut cx, &view, program_rows());
    cx.update(&view, |chat, _, cx| {
        chat.reveal_burst(Pane::Timeline, 2);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_some());
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_none());
}

#[test]
fn legacy_output_has_no_invented_status_and_expands_the_hidden_original() {
    let (mut cx, view) = opened();
    let rows = vec![
        row(1, 9, "first raw output"),
        row(2, 9, "latest raw output"),
    ];
    install(&mut cx, &view, rows);
    assert!(cx.find("chat-burst-m1-toggle").is_some());
    assert!(!cx.has_text("first raw output"));
    assert!(!cx.has_text("latest raw output"));
    assert!(cx.has_text("gates · 2 messages"));
    assert!(!cx.has_text("passed"));
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.has_text("first raw output"));
    assert!(cx.find("chat-message-m2-row").is_some());
}

#[test]
fn a_linked_target_expands_without_overriding_a_later_user_collapse() {
    let (mut cx, view) = opened();
    install(&mut cx, &view, program_rows());
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().focused = Some((Pane::Timeline, 2));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_some());
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_none());
}

#[test]
fn different_programs_deleted_rows_and_days_break_bursts() {
    let (mut cx, view) = opened();
    let variants = [
        {
            let mut rows = program_rows();
            rows[1].deleted = true;
            rows
        },
        {
            let mut rows = program_rows();
            rows[1].time = 172_800_000;
            rows
        },
        {
            let mut rows = program_rows();
            rows[1].author = Principal::Account(7);
            rows
        },
    ];
    for rows in variants {
        install(&mut cx, &view, rows);
        assert!(cx.find("chat-burst-m1-toggle").is_none());
    }
}

#[test]
fn the_thread_root_and_its_replies_are_not_one_burst() {
    let (mut cx, view) = opened();
    install(&mut cx, &view, program_rows());
    cx.update(&view, |chat, _, cx| {
        let mut replies = program_rows();
        replies.remove(0);
        replies[0].thread = Some(1);
        chat.room.as_mut().unwrap().threads.insert(
            1,
            crate::Thread {
                root: 1,
                replies: super::ready(replies),
                ..Default::default()
            },
        );
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| assert!(chat.burst_projection(Pane::Thread(1)).groups.is_empty()));
}

#[test]
fn a_closed_group_includes_new_output_and_preserves_its_disclosure_choice() {
    let (mut cx, view) = opened();
    install(&mut cx, &view, program_rows());
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        let rows = chat.room.as_mut().unwrap().messages.ready_mut().unwrap();
        rows.insert(2, row(4, 9, "next output"));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-message-m4-row").is_some());
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m4-row").is_none());
    assert!(!cx.has_text("next output"));
    assert!(cx.has_text("gates · 3 messages"));
}

#[test]
fn find_reveals_the_hidden_original_match() {
    let (mut cx, view) = opened();
    install(&mut cx, &view, program_rows());
    assert!(cx.find("chat-message-m2-row").is_none());
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "ctrl-f");
    cx.simulate_focus("chat-find");
    cx.simulate_input("chat-find", "all checks passed");
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_some());
    view.read(|chat| assert_eq!(chat.find_current(), Some(2)));
}

#[test]
fn the_original_message_link_reveals_the_exact_middle_target() {
    let (mut cx, view) = opened();
    let rows = program_rows();
    install(&mut cx, &view, rows.clone());
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Talk(conversations::Query::MessagesAroundAt { .. }) => {
                    Answer::Talk(conversations::Reply::Messages(rows.clone()))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("general/2".into());
    cx.run_until_parked();
    assert!(cx.find("chat-message-m2-row").is_some());
    assert_eq!(
        cx.interactivity("chat-message-m2-row")
            .aria
            .description
            .as_deref(),
        Some("Linked message")
    );
}

#[test]
fn notices_with_body_count_failures_before_a_later_result() {
    let (mut cx, view) = opened();
    let mut rows = failing_rows();
    rows[0]
        .blocks
        .push(conversations::Block::paragraph("failure context"));
    rows[1]
        .blocks
        .push(conversations::Block::paragraph("result context"));
    install(&mut cx, &view, rows);
    assert!(cx.find("chat-burst-m1-toggle").is_some());
    assert!(cx.has_text("Hide messages"));
    assert!(cx.find("chat-message-m1-row").is_some());
    assert!(cx.find("chat-message-m2-row").is_some());
    assert!(cx.texts().iter().any(|text| text.contains("exit code 1")));
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.has_text("gates · 2 messages · 1 failed"));
    assert!(!cx.has_text("failure context"));
    assert!(!cx.has_text("all checks passed"));
}

#[test]
fn long_program_messages_collapse_without_copied_bodies_on_phone() {
    let (mut cx, view) = phone::phone();
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    let review = "Review on programs#735: chat-view: collapse consecutive program messages into expandable originals — comment by read-only reviewer [92bf344]. Ready for independent correctness review.";
    let merged = "Merged programs#735: chat-view: collapse consecutive program messages into expandable originals (j-626/program-bursts into dev). Original rows, links and actions remain available.";
    let mut rows = vec![notice_row(1, 9), notice_row(2, 9)];
    for (row, subject) in rows.iter_mut().zip([review, merged]) {
        if let conversations::Block::Notice(notice) = &mut row.blocks[0] {
            notice.kind = "review".into();
            notice.group = "programs735".into();
            notice.subject = subject.into();
            notice.status = conversations::message::Status::Note;
            notice.link = Some("duck://duckpond-725bcad1/forge/programs/change/735".into());
            notice.detail.clear();
        }
    }
    install(&mut cx, &view, rows);
    cx.update(&view, |chat, _, cx| {
        chat.names = Loadable::Ready(conversations::view::Names::from_roster([
            person(7, "eddy"),
            chat::Profile {
                number: 9,
                name: "forge-chat".into(),
                kind: chat::Kind::System("forge-chat".into()),
            },
        ]));
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("forge-chat · 2 messages"));
    assert!(!cx.texts().iter().any(|text| text.contains(review)));
    assert!(!cx.texts().iter().any(|text| text.contains(merged)));
    assert!(cx.find("chat-burst-m1-results").is_none());
    let out = ::view::testing::screens("CHAT_SCREEN_EXPORT", "chat/fixtures");
    if let Some(out) = &out {
        std::fs::write(
            out.join("bursts-phone-closed.json"),
            serde_json::to_vec(&cx.whole_frame()).unwrap(),
        )
        .unwrap();
    }
    cx.simulate_click("chat-burst-m1-toggle");
    cx.run_until_parked();
    assert!(cx.texts().iter().any(|text| text.contains(review)));
    assert!(cx.texts().iter().any(|text| text.contains(merged)));
    assert!(cx.has_text("Hide messages"));
    if let Some(out) = &out {
        std::fs::write(
            out.join("bursts-phone-open.json"),
            serde_json::to_vec(&cx.whole_frame()).unwrap(),
        )
        .unwrap();
    }
}
