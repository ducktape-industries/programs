//! What chat shows stands while it is answered again: a link that drops, a return to the screen
//! and a write each leave what is drawn drawn, and only what moved is asked for.
use super::*;

fn asked(cx: &TestAppContext) -> Vec<Query> {
    cx.host().requests::<Ask<::chat::Chat>>()
}

fn link(cx: &mut TestAppContext, connected: bool) {
    cx.host().stream::<HostSession>().send(Session {
        connected,
        ..session()
    });
    cx.run_until_parked();
}

#[test]
fn a_link_that_drops_and_a_node_that_never_answers_leave_the_rooms_and_the_open_one_drawn() {
    let (mut cx, view) = opened();
    cx.host().never::<Ask<::chat::Chat>>();
    cx.host().never::<Ask<messaging_trait::Asked>>();
    cx.host().never::<Ask<::conversations::Conversations>>();
    cx.host().never::<Ask<Identity>>();
    link(&mut cx, false);
    link(&mut cx, true);
    cx.host().stand::<::chat::Chat>().moved();
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.host().stand::<::conversations::Conversations>().moved();
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    view.read(|chat| {
        assert_eq!(chat.room_id(), "general");
        assert!(chat.room_info().is_some());
        let reviewer = Principal::Account(8);
        assert_eq!(chat.names().name(&reviewer), Some("reviewer"));
    });
    home(&mut cx, &view);
    assert!(cx.find("chat-sidebar-channel-general").is_some());
    assert!(cx.has_text("Review web#3"), "{:?}", cx.texts());
}

#[test]
fn a_link_that_comes_back_and_a_return_to_the_screen_ask_chat_nothing() {
    let (mut cx, _view) = opened();
    let before = asked(&cx).len();
    link(&mut cx, false);
    link(&mut cx, true);
    cx.host().stream::<HostVisible>().send(false);
    cx.host().stream::<HostVisible>().send(true);
    cx.run_until_parked();
    assert_eq!(asked(&cx).split_off(before), []);
}

#[test]
fn an_archived_room_opened_by_a_link_keeps_its_name() {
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
    view.read(|chat| {
        let info = chat.room_info().expect("the room is answered by its id");
        assert_eq!(info.channel.name, "Old");
    });
}
