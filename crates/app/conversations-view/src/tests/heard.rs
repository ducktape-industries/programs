//! What a person who does not see the conversation hears of it: each message as one line, and what
//! came, went, failed or began once, as it happens.
use super::arriving::{comes, draft_key, general};
use super::linear::{framed, reply};
use super::writing::opened_at;
use super::*;
use view::methods::ClipboardWrite;
use view::wire::Node;

const LIST: &str = "chat-message-list";

pub(super) fn told(cx: &TestAppContext) -> Vec<String> {
    fn collect(node: &Node, said: &mut Vec<String>) {
        let live = node.interactivity().filter(|node| node.aria.live.is_some());
        said.extend(live.and_then(|node| node.aria.label.as_ref().map(ToString::to_string)));
        for child in node.children() {
            collect(child, said);
        }
    }
    let mut said = Vec::new();
    collect(cx.root(), &mut said);
    said
}

pub(super) fn line(cx: &TestAppContext, node: &str) -> String {
    let label = cx.interactivity(node).aria.label.as_ref();
    label.expect("a message has a name").to_string()
}

fn file(name: &str, content_type: &str) -> conversations::Block {
    conversations::Block::Attachment(conversations::message::Attachment {
        path: format!("/chat/general/m1/{name}"),
        snapshot: [5; 32],
        name: name.into(),
        size: 3,
        content_type: content_type.into(),
    })
}

fn has_a_past() -> MsgRow {
    MsgRow {
        rev: 1,
        reactions: vec![conversations::Reaction {
            emoji: "👍".into(),
            count: 2,
            reacted_by_me: true,
        }],
        blocks: vec![
            conversations::Block::paragraph("look at this"),
            conversations::Block::Divider,
            file("cover.png", "image/png"),
            file("notes.pdf", "application/pdf"),
        ],
        ..row(4, 8, "look at this")
    }
}

#[test]
fn a_message_is_read_as_one_line_with_who_what_when_and_what_became_of_it() {
    for touch in [false, true] {
        let (mut cx, _view, talk) = opened_at(&general());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let under = [5, 6].map(|seq| reply(seq, 4, 8, "a reply"));
        talk.replies.borrow_mut().extend(under);
        comes(&mut cx, &talk, has_a_past());
        let node = match touch {
            true => "chat-message-m4-row",
            false => "chat-message-m4",
        };
        let said = line(&cx, node);
        let time = design::clock(0);
        let after = format!("{time}, edited, 2 replies, Reactions: 2 👍 with yours.");
        let words = "look at this\nPicture cover.png\nFile notes.pdf.";
        assert!(said.contains(&format!("ada: {words} {after}")), "{said}");
    }
}

#[test]
fn a_message_says_which_it_is_and_its_list_of_how_many_only_where_the_room_is_read_whole() {
    for (touch, list) in [(false, LIST), (true, "chat-timeline")] {
        let (mut cx, view, talk) = opened_at(&general());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let count = talk.rows.borrow().len();
        let whole = (Some(3), Some(count));
        for (older, newer, which) in [
            (true, false, (None, None)),
            (false, true, (None, None)),
            (false, false, whole),
        ] {
            cx.update(&view, |chat, _, cx| {
                let room = chat.room.as_mut().expect("the room it reads");
                (room.has_older, room.landed) = (older, newer);
                cx.notify();
            });
            cx.run_until_parked();
            let row = &cx.interactivity("chat-message-m3-row").aria;
            let of = cx.interactivity(list).aria.size_of_set;
            assert_eq!((row.position_in_set, of), which, "touch {touch}");
            assert_eq!(row.size_of_set, None, "touch {touch}");
        }
    }
}

#[test]
fn a_message_that_comes_leaves_the_rows_over_the_last_as_they_were() {
    for (touch, list) in [(false, LIST), (true, "chat-timeline")] {
        let (mut cx, view, talk) = opened_at(&general());
        cx.simulate_touch(touch);
        cx.update(&view, |chat, _, cx| {
            chat.room.as_mut().expect("the room it reads").has_older = false;
            cx.notify();
        });
        cx.run_until_parked();
        let rows = |cx: &TestAppContext| {
            ["m1", "m2"].map(|id| cx.node(&format!("chat-message-{id}-row")).clone())
        };
        let (were, held) = (rows(&cx), cx.interactivity(list).aria.size_of_set);
        comes(&mut cx, &talk, row(4, 8, "a fourth"));
        let holds = cx.interactivity(list).aria.size_of_set;
        assert_eq!(holds, held.map(|held| held + 1), "touch {touch}");
        assert!(rows(&cx) == were, "touch {touch}");
    }
}

#[test]
fn what_stands_over_a_message_is_in_its_line_on_a_desktop() {
    let (cx, view, _talk) = opened_at(&general());
    let day = view.read(|chat| {
        let messages = chat.messages(Pane::Timeline);
        crate::message::new_day(&messages, 0, chat.today)
    });
    let day = day.expect("the first message opens its day");
    let said = line(&cx, "chat-message-m1");
    assert!(said.starts_with(&format!("{day}. eddy: hello.")), "{said}");
    assert!(line(&cx, "chat-message-m2").starts_with("ada: hi there."));
}

#[test]
fn a_message_that_comes_is_told_once_and_the_readers_own_as_sent() {
    for touch in [false, true] {
        let (mut cx, view, talk) = opened_at(&general());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert_eq!(told(&cx), [""; 0], "what stood there is no news");
        comes(&mut cx, &talk, row(4, 8, "a fourth\nand its second line"));
        assert_eq!(told(&cx), ["ada: a fourth"]);
        cx.update(&view, |_, _, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(told(&cx), ["ada: a fourth"]);
        comes(&mut cx, &talk, row(5, 7, "mine"));
        assert_eq!(told(&cx), ["ada: a fourth", words::SENT.said()]);
        talk.rows.borrow_mut()[3] = MsgRow {
            rev: 1,
            ..row(4, 8, "a fourth, edited")
        };
        moved(&mut cx);
        assert_eq!(told(&cx), [words::SENT.said()], "an edit is no news");
    }
}

#[test]
fn a_message_that_does_not_go_is_told_with_why() {
    let (mut cx, _view, _talk) = opened_at(&general());
    cx.host()
        .handle::<Submit<conversations::Conversations>>(|_| {
            Err(view::host::Error::new(
                view::methods::refusal::SESSION_LOCKED,
                "Unlock the key",
            ))
        });
    let draft = draft_key(&general());
    cx.simulate_input(&format!("{draft}/editor"), "on its way");
    cx.simulate_click(&format!("{draft}/send"));
    cx.run_until_parked();
    let said = told(&cx);
    let [said] = said.as_slice() else {
        panic!("one thing is told: {said:?}")
    };
    assert!(said.starts_with("Not sent"), "{said}");
    assert!(said.contains("Unlock the key"), "{said}");
}

#[test]
fn a_refused_copy_says_why_over_the_messages_until_it_is_read_or_put_away() {
    for (is_a_phone, is_read) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut cx, _view, _talk) = opened_at(&general());
        cx.simulate_focus(LIST);
        cx.simulate_key_down(LIST, "shift-up");
        cx.run_until_parked();
        let why = "the clipboard is locked";
        cx.host().refuse::<ClipboardWrite>("host_fault", why);
        cx.simulate_click("chat-selection-copy");
        cx.run_until_parked();
        if is_a_phone {
            super::attachments::on_a_phone(&mut cx);
        }
        assert!(cx.lies_over_content("chat-room-notice"));
        match is_read {
            true => cx.simulate_seconds(15),
            false => cx.simulate_click("chat-room-notice-dismiss"),
        }
        cx.run_until_parked();
        let stands = cx.find("chat-room-notice").is_some();
        assert!(!stands, "{:?}", cx.texts());
    }
}

#[test]
fn a_session_that_was_not_read_says_so_until_one_is() {
    for is_a_phone in [false, true] {
        let (mut cx, _view, _talk) = opened_at(&general());
        if is_a_phone {
            super::attachments::on_a_phone(&mut cx);
        }
        let sessions = cx.host().stream::<HostSession>();
        sessions.refuse("unavailable", "the key is locked");
        cx.run_until_parked();
        cx.simulate_seconds(15);
        let says_so = |cx: &TestAppContext| cx.find("chat-session-unread").is_some();
        assert!(says_so(&cx), "none is read yet: {:?}", cx.texts());
        sessions.send(session());
        cx.run_until_parked();
        assert!(!says_so(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn a_copy_that_works_takes_the_refusal_before_it_down() {
    let (mut cx, view, _talk) = opened_at(&general());
    let copy = |cx: &mut TestAppContext| {
        let text = "hello".to_owned();
        cx.update(&view, |chat, _, cx| chat.copy_text(text, "Text", cx));
        cx.run_until_parked();
    };
    cx.host()
        .refuse::<ClipboardWrite>("host_fault", "the clipboard is locked");
    copy(&mut cx);
    assert!(cx.find("chat-room-notice").is_some());
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    copy(&mut cx);
    assert!(cx.find("chat-room-notice").is_none(), "{:?}", cx.texts());
    assert_eq!(cx.answers().len(), 1, "{:?}", cx.answers());
}

#[test]
fn shift_with_the_arrows_takes_messages_and_copy_copies_them() {
    let (mut cx, view, _talk) = opened_at(&general());
    cx.simulate_focus(LIST);
    cx.simulate_key_down(LIST, "shift-up");
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(chat.copy_count(), 2);
        let on = chat.cursor(Pane::Timeline).id;
        assert_eq!(
            on.as_deref(),
            Some("m2"),
            "the keys are on the last one taken"
        );
    });
    let taken = |cx: &TestAppContext, node: &str| cx.interactivity(node).aria.selected;
    assert_eq!(taken(&cx, "chat-message-m2"), Some(true));
    assert_eq!(taken(&cx, "chat-message-m1"), None);
    cx.simulate_key_down(LIST, "shift-up");
    cx.simulate_key_down(LIST, "shift-down");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.copy_count(), 2, "one let go again"));
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.simulate_click("chat-selection-copy");
    cx.run_until_parked();
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, ["ada: hi there\neddy: a third"]);
    assert_eq!(cx.answers(), [(1, "Copied 2 messages")]);
    cx.simulate_focus(LIST);
    cx.simulate_key_down(LIST, "up");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.copy_count(), 0, "an arrow alone lets them go"));
}

#[test]
fn the_box_around_the_field_is_no_stop_beside_the_field() {
    let (mut cx, _view, _talk) = opened_at(&general());
    let draft = draft_key(&general());
    let field = format!("{draft}/editor");
    let keys = |cx: &TestAppContext| cx.focused().and_then(Node::key).map(str::to_owned);
    cx.simulate_input(&field, "hi");
    cx.run_until_parked();
    let the_box = format!("{draft}/box");
    assert!(cx.interactivity(&the_box).focus_handle.is_some());
    cx.simulate_focus(&field);
    cx.simulate_tab(false);
    assert_ne!(keys(&cx), Some(the_box));
    cx.simulate_tab(true);
    assert_eq!(keys(&cx), Some(field));
}

#[test]
fn the_keys_reach_each_reply_drawn_in_the_flow_of_its_root() {
    let talk = Talk::new();
    talk.replies.borrow_mut().extend([
        reply(4, 2, 8, "a reply under hi"),
        reply(5, 2, 7, "and another one"),
    ]);
    let (mut cx, view, _) = open_on(talk, |_| {});
    framed(&mut cx);
    cx.simulate_viewport(10);
    cx.run_until_parked();
    let replies = "chat-thread-list";
    cx.simulate_focus(replies);
    let is_on = |cx: &TestAppContext, node: &str| cx.interactivity(node).aria.active_descendant;
    assert!(is_on(&cx, "chat-message-m5"), "the newest first");
    cx.simulate_key_down(replies, "up");
    cx.run_until_parked();
    assert!(is_on(&cx, "chat-message-m4"));
    cx.simulate_key_down(replies, "shift-f10");
    cx.run_until_parked();
    view.read(|chat| {
        let menu = chat.menu.as_ref().expect("its menu is open");
        assert_eq!((menu.pane, menu.seq), (Pane::Thread(2), 4));
    });
}

#[test]
fn a_search_for_an_emoji_says_how_many_it_found() {
    let (mut cx, _, _) = opened();
    super::lifted::held(&mut cx, "m2");
    super::lifted::laid(&mut cx);
    cx.simulate_click("chat-actions-all-reactions");
    cx.run_until_parked();
    cx.simulate_input("chat-reaction-search", "zzzz");
    cx.run_until_parked();
    let nothing = |said: &String| said == words::NO_EMOJI_MATCHES.said();
    assert!(told(&cx).iter().any(nothing), "{:?}", told(&cx));
    assert!(cx.has_text(&words::NO_EMOJI_MATCHES), "{:?}", cx.texts());
    cx.simulate_input("chat-reaction-search", "heart");
    cx.run_until_parked();
    let found = |said: &String| said.ends_with(" matches") && !nothing(said);
    assert!(told(&cx).iter().any(found), "{:?}", told(&cx));
}

#[test]
fn a_phones_message_is_one_thing_that_says_itself_whole() {
    let (mut cx, _view, _talk) = opened_at(&general());
    cx.simulate_touch(true);
    cx.run_until_parked();
    let row = "chat-message-m2-row";
    assert_eq!(cx.interactivity(row).role, Some(Role::Article));
    assert!(line(&cx, row).contains("ada: hi there."));
}
