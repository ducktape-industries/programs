//! What chat shows stands while it is read again: a link that drops, a return to the screen and a
//! block each ask for what may have moved, and nothing drawn goes away meanwhile.
use super::*;

fn asked(cx: &TestAppContext) -> Vec<Query> {
    cx.host().requests::<Ask<::chat::Chat>>()
}

fn asked_since(cx: &TestAppContext, before: usize) -> Vec<Query> {
    asked(cx).split_off(before)
}

fn disconnected() -> Session {
    Session {
        connected: false,
        ..session()
    }
}

fn silent(cx: &TestAppContext) {
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.host().never::<Ask<Identity>>();
}

#[test]
fn a_link_that_drops_and_a_node_that_never_answers_leave_the_rooms_and_the_open_one_drawn() {
    let (mut cx, view) = opened();
    let sessions = cx.host().stream::<HostSession>();
    silent(&cx);
    sessions.send(disconnected());
    cx.run_until_parked();
    sessions.send(session());
    (cx.host().stream::<Changes<::chat::Chat>>()).send(None);
    (cx.host()
        .stream::<Changes<::conversations::Conversations>>())
    .send(None);
    (cx.host().stream::<Changes<Identity>>()).send(None);
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(chat.room_id(), "general");
        assert!(chat.room_info().is_some());
        assert!(chat.names.ready().is_some());
    });
    home(&mut cx, &view);
    assert!(cx.find("chat-sidebar-channel-general").is_some());
    assert!(cx.has_text("Review web#3"), "{:?}", cx.texts());
}

#[test]
fn a_link_that_comes_back_with_nothing_missed_asks_chat_nothing() {
    let (mut cx, _view) = opened();
    let sessions = cx.host().stream::<HostSession>();
    let before = asked(&cx).len();
    sessions.send(disconnected());
    cx.run_until_parked();
    sessions.send(session());
    cx.host().stream::<HostVisible>().send(false);
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    assert_eq!(asked_since(&cx, before), []);
}

#[test]
fn a_block_that_moved_one_room_asks_for_that_room_alone() {
    let (mut cx, _view) = opened();
    let before = asked(&cx).len();
    let moved = conversations::tables::HEADS.key(&::chat::room("forge:web:3").key());
    let elsewhere = conversations::tables::HEADS.key(&::chat::room("dm-20-21").key());
    (cx.host()
        .stream::<Changes<::conversations::Conversations>>())
    .send(block(9, vec![moved, elsewhere]));
    cx.run_until_parked();
    assert_eq!(
        asked_since(&cx, before),
        [Query::RoomsOf {
            reader: Some(Principal::Account(7)),
            ids: vec!["forge:web:3".into()],
        }],
        "a room the list does not hold is not asked for"
    );
}

#[test]
fn an_archived_room_opened_by_a_link_is_asked_for_by_its_id_once() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(&cx.host(), |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => {
                let mut old = channel("old", "Old", 1);
                old.channel.archived = true;
                Answer::Rooms(page(vec![channel("general", "General", 3), old]))
            }
            query => chat_reply(query),
        })
    });
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.update(&view, |chat, _, cx| chat.open("old".into(), cx));
    cx.run_until_parked();
    let named: Vec<_> = (asked(&cx).into_iter())
        .filter(|query| matches!(query, Query::RoomsOf { .. }))
        .collect();
    assert_eq!(
        named,
        [Query::RoomsOf {
            reader: Some(Principal::Account(7)),
            ids: vec!["old".into()],
        }]
    );
    view.read(|chat| assert_eq!(chat.room_info().unwrap().channel.name, "Old"));
}
