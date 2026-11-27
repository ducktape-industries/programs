//! A reply posted also in the channel: the timeline shows it once chat says it is there, its link
//! opens its thread, and a thread's reply box offers the channel tick, which rides a send, stays
//! with a refused one and clears once one lands.
use super::*;

fn reply(seq: u64, text: &str) -> MsgRow {
    MsgRow {
        thread: Some(1),
        ..row(seq, 8, text)
    }
}

fn root() -> MsgRow {
    MsgRow {
        reply_count: 2,
        last_reply_seq: Some(3),
        ..row(1, 7, "Shipping the thread checkbox today")
    }
}

fn serve(cx: &TestAppContext) {
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Talk(conversations::Query::Roots {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) if channel_id == "general" => {
                    Answer::Talk(conversations::Reply::Roots(page(vec![
                        reply(3, "Deploy is at 3pm, everyone"),
                        root(),
                    ])))
                }
                Asked::Talk(conversations::Query::InTimeline { seqs, .. }) => {
                    Answer::Talk(conversations::Reply::InTimeline(
                        seqs.into_iter().filter(|seq| *seq == 3).collect(),
                    ))
                }
                Asked::Talk(conversations::Query::Thread { .. }) => {
                    Answer::Talk(conversations::Reply::Thread {
                        root: Some(root()),
                        replies: page(vec![
                            reply(2, "Checked it on my phone"),
                            reply(3, "Deploy is at 3pm, everyone"),
                        ]),
                    })
                }
                query => chat_reply(query),
            })
        }),
    );
}

fn desk() -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    serve(&cx);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    (cx, view)
}

fn shown(view: &Entity<Chat>) -> Vec<u64> {
    view.read(|chat| chat.shown(Pane::Timeline).map(|row| row.seq).collect())
}

fn placements(cx: &TestAppContext) -> Vec<Vec<u64>> {
    let asked = cx
        .host()
        .requests::<Ask<::conversations::Conversations>>()
        .into_iter();
    asked
        .filter_map(|query| match query {
            conversations::Query::InTimeline { seqs, .. } => Some(seqs),
            _ => None,
        })
        .collect()
}

fn open_root(view: &Entity<Chat>) -> Option<u64> {
    view.read(|chat| {
        chat.room
            .as_ref()?
            .thread
            .as_ref()
            .map(|thread| thread.root)
    })
}

#[test]
fn a_reply_shows_in_the_timeline_once_chat_says_it_is_there() {
    let (cx, view) = desk();
    assert_eq!(shown(&view), vec![1, 3]);
    assert_eq!(placements(&cx), vec![vec![3]], "asked once, for the reply");
    assert!(cx.has_text("Replied in a thread"));
}

#[test]
fn the_timeline_link_opens_the_replys_thread() {
    let (mut cx, view) = desk();
    cx.simulate_click("chat-message-m3-in-thread");
    cx.run_until_parked();
    assert_eq!(open_root(&view), Some(1));
}

#[test]
fn the_channel_tick_rides_a_reply_stays_with_a_refusal_and_clears_once_one_lands() {
    let (mut cx, view) = desk();
    thread(&mut cx, &view, 1);
    let (editor, tick) = ("draft-general/1/editor", "draft-general/1/to-channel");
    assert!(
        cx.find("draft-general/to-channel").is_none(),
        "the room's own box has none"
    );
    assert_eq!(
        cx.interactivity(tick).aria.toggled,
        Some(view::Toggled::False)
    );
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host()
        .refuse::<Submit<::conversations::Conversations>>("unauthorized", "not a member");
    cx.simulate_click(tick);
    cx.run_until_parked();
    assert_eq!(
        cx.interactivity(tick).aria.toggled,
        Some(view::Toggled::True)
    );
    cx.simulate_focus(editor);
    cx.simulate_input(editor, "look here");
    cx.simulate_field_key(editor, "enter");
    cx.run_until_parked();
    view.read(|chat| {
        let draft = &chat.drafts["draft-general/1"];
        assert!(draft.to_channel, "a refused send keeps the tick");
        let unsent = draft.failed_send.as_ref().map(|send| send.body.as_str());
        assert_eq!(unsent, Some("look here"));
    });
    cx.host()
        .handle::<Submit<::conversations::Conversations>>(|_| {
            Ok(view::testing::applied(Vec::new()))
        });
    cx.simulate_input(editor, "again");
    cx.simulate_field_key(editor, "enter");
    cx.run_until_parked();
    let sent = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    let last = sent.last();
    assert!(
        matches!(
            last,
            Some(conversations::Op::Post {
                in_timeline: true,
                ..
            })
        ),
        "{sent:?}"
    );
    view.read(|chat| {
        let draft = &chat.drafts["draft-general/1"];
        assert!(!draft.to_channel, "a send that lands clears the tick");
    });
}

#[test]
fn the_phone_thread_offers_the_channel_tick() {
    let (mut cx, view) = desk();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    thread(&mut cx, &view, 1);
    let tick = cx.interactivity("draft-general/1/to-channel");
    assert_eq!(tick.role, Some(view::Role::CheckBox));
}

#[test]
fn export_in_channel_screens() {
    use view::testing::Screen;
    let shown = [
        Screen {
            name: "in-channel-desk",
            state: "thread",
            width: 1100,
            height: 760,
            touch: false,
        },
        Screen {
            name: "in-channel-desk-narrow",
            state: "thread",
            width: 856,
            height: 760,
            touch: false,
        },
        Screen {
            name: "in-channel-phone-thread",
            state: "thread",
            width: 390,
            height: 844,
            touch: true,
        },
        Screen {
            name: "in-channel-phone-room",
            state: "room",
            width: 390,
            height: 844,
            touch: true,
        },
    ];
    let open = |state: &str| {
        let (mut cx, view) = desk();
        if state == "thread" {
            thread(&mut cx, &view, 1);
            let editor = "draft-general/1/editor";
            cx.simulate_click("draft-general/1/to-channel");
            cx.simulate_focus(editor);
            cx.simulate_input(editor, "Rolling it out now");
            cx.run_until_parked();
        }
        cx
    };
    view::testing::export_screens(
        "CHAT_SCREEN_EXPORT",
        "chat/in-channel",
        &shown,
        open,
        |frame| serde_json::to_vec(frame).unwrap(),
    );
}
