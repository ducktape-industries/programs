//! Waiting on you: the asks chat's Asks keeps open for the reader, counted on Follow up's row and
//! answered from a card, whose picked option posts in the ask's thread and reads that thread.
use super::unreads::export;
use super::*;

fn ask_place() -> chat::AskPlace {
    let choice = |label: &str| chat::asking::Choice {
        label: label.into(),
        detail: String::new(),
    };
    let ask = chat::asking::Ask {
        to: vec![7],
        question: "Which cache size should the node use?".into(),
        options: vec![choice("64 MB"), choice("128 MB")],
        default: Some(1),
    };
    let blocks = chat::asking::blocks(&ask);
    let root = MsgRow {
        text: chat::plain_text(&blocks),
        blocks,
        ..row(3, 8, "")
    };
    chat::AskPlace {
        channel_id: "general".into(),
        thread: 3,
        since: root.time,
        asks: vec![root.clone()],
        root: Some(root),
        rows: Vec::new(),
    }
}

fn second_ask() -> MsgRow {
    let choice = |label: &str| chat::asking::Choice {
        label: label.into(),
        detail: String::new(),
    };
    let ask = chat::asking::Ask {
        to: vec![7],
        question: "Which disk?".into(),
        options: vec![choice("SSD"), choice("HDD")],
        default: None,
    };
    let blocks = chat::asking::blocks(&ask);
    MsgRow {
        text: chat::plain_text(&blocks),
        blocks,
        thread: Some(3),
        ..row(4, 8, "")
    }
}

fn waiting() -> (TestAppContext, Entity<Chat>) {
    waiting_on(ask_place())
}

fn waiting_on(place: chat::AskPlace) -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened();
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    let mut rest = rooms_alone(|query| Ok(chat_reply(query)));
    cx.host()
        .handle::<Ask<::chat::Chat>>(move |query| match query {
            Query::Asks { .. } => Ok(Reply::Asks(page(vec![place.clone()]))),
            Query::ForMe { .. } => Ok(Reply::ForMe(page(Vec::new()))),
            query => rest(query),
        });
    cx.update(&view, |chat, _, cx| {
        cx.notify();
        chat.channels_landed(vec![channel("general", "General", 9)], cx);
    });
    cx.run_until_parked();
    (cx, view)
}

fn posted_in_thread(cx: &TestAppContext) -> Vec<String> {
    let posted = cx.host().requests::<Submit<::chat::Chat>>();
    (posted.iter())
        .filter_map(|op| match op {
            Op::PostMessage {
                channel_id,
                thread: Some(3),
                blocks,
                ..
            } if channel_id == "general" => Some(chat::plain_text(blocks)),
            _ => None,
        })
        .collect()
}

#[test]
fn an_open_ask_is_counted_on_follow_up_and_its_pick_posts_in_its_thread() {
    let (mut cx, view) = waiting();
    let held = view.read(|chat| {
        let places = chat.desk.places.ready().map(Vec::len);
        (chat.my_account(), places, chat.desk.stacks.len())
    });
    assert_eq!(held, (Some(7), Some(1), 1), "{:?}", cx.texts());
    assert!(cx.find("chat-sidebar-unreads-count").is_some());
    assert!(cx.has_text("Follow up"));
    cx.simulate_click("chat-sidebar-unreads");
    cx.run_until_parked();
    assert!(cx.has_text("Waiting on you"), "{:?}", cx.texts());
    export(&mut cx, "follow-up-desktop");
    cx.simulate_click("chat-desk-general-3");
    cx.run_until_parked();
    view.read(|chat| assert!(chat.desk.card_open));
    assert!(cx.has_text("Which cache size should the node use?"));
    export(&mut cx, "follow-up-card-desktop");
    cx.simulate_click("chat-desk-general-3-card-3-option-0");
    cx.run_until_parked();
    cx.simulate_click("chat-desk-general-3-send");
    cx.run_until_parked();
    assert_eq!(posted_in_thread(&cx), ["64 MB"]);
    view.read(|chat| assert!(!chat.desk.card_open));
}

#[test]
fn a_phone_opens_an_asks_card_over_follow_up_and_back_returns_to_it() {
    let (mut cx, view) = waiting();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.update(&view, |chat, _, cx| {
        chat.back();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-rooms-unreads-count").is_some());
    cx.simulate_click("chat-rooms-unreads");
    cx.run_until_parked();
    export(&mut cx, "follow-up-phone");
    cx.simulate_click("chat-desk-general-3");
    cx.run_until_parked();
    view.read(|chat| assert_eq!(*chat.pages().top(), Page::DeskCard));
    export(&mut cx, "follow-up-card-phone");
    cx.update(&view, |chat, _, cx| {
        chat.back();
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| assert_eq!(*chat.pages().top(), Page::Unreads));
}

#[test]
fn a_stack_sends_one_reply_only_once_every_card_is_answered() {
    let mut place = ask_place();
    place.asks.push(second_ask());
    let (mut cx, view) = waiting_on(place);
    cx.simulate_click("chat-sidebar-unreads");
    cx.run_until_parked();
    cx.simulate_click("chat-desk-general-3");
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(
            chat.desk.selected_stack().map(|stack| stack.cards.len()),
            Some(2)
        )
    });
    cx.simulate_click("chat-desk-general-3-card-3-option-1");
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        chat.send_desk_answers(cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        posted_in_thread(&cx).is_empty(),
        "one card of two is no reply"
    );
    cx.simulate_click("chat-desk-general-3-next");
    cx.run_until_parked();
    cx.simulate_click("chat-desk-general-3-card-4-option-0");
    cx.run_until_parked();
    cx.simulate_click("chat-desk-general-3-send");
    cx.run_until_parked();
    let posted = cx.host().requests::<Submit<::chat::Chat>>();
    let lines: Vec<String> = (posted.iter())
        .filter_map(|op| match op {
            Op::PostMessage {
                thread: Some(3),
                blocks,
                ..
            } => Some(
                blocks
                    .iter()
                    .map(|block| chat::plain_text(std::slice::from_ref(block))),
            ),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(
        lines,
        [
            "Which cache size should the node use?: 128 MB",
            "Which disk?: SSD"
        ]
    );
}

#[test]
fn ask_back_asks_the_open_cards_asker_and_names_every_other_asker_of_the_thread() {
    let mut place = ask_place();
    place.asks.push(MsgRow {
        author: chat::Principal::Account(9),
        ..second_ask()
    });
    let (mut cx, view) = waiting_on(place);
    cx.simulate_click("chat-sidebar-unreads");
    cx.run_until_parked();
    cx.simulate_click("chat-desk-general-3");
    cx.run_until_parked();
    cx.simulate_click("chat-desk-general-3-next");
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        chat.desk.draft = view::TextField::new("Which zone is it for?");
        chat.ask_desk_back(cx);
        cx.notify();
    });
    cx.run_until_parked();
    let posted = cx.host().requests::<Submit<::chat::Chat>>();
    let mentioned: Vec<Vec<u64>> = (posted.iter())
        .filter_map(|op| match op {
            Op::PostMessage {
                thread: Some(3),
                blocks,
                ..
            } => Some(
                (blocks.iter())
                    .filter_map(|block| match block {
                        chat::Block::Paragraph(spans) => Some(spans),
                        _ => None,
                    })
                    .flatten()
                    .flat_map(|span| &span.marks)
                    .filter_map(|mark| match mark {
                        chat::Mark::Mention(chat::Principal::Account(asker)) => Some(*asker),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(
        mentioned,
        [vec![9, 8]],
        "the open card's asker first, then the thread's other asker so their ask stays open"
    );
}

#[test]
fn an_answer_picked_on_the_asks_notice_posts_in_its_thread() {
    let (mut cx, _view) = waiting();
    cx.host()
        .stream::<view::methods::NotifyAnswered>()
        .send(view::methods::Answered {
            tag: "ask/general/3".into(),
            key: "pick/3/128 MB".into(),
            text: String::new(),
        });
    cx.run_until_parked();
    assert_eq!(posted_in_thread(&cx), ["128 MB"]);
}
