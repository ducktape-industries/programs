//! An agent's room in a view that draws its title itself and may have something for the conversation there.
use view::methods::{FrameAsk, FrameAsking, Framing, FramingGiven};

use super::*;

#[test]
fn a_room_its_embedder_titles_has_no_title_of_its_own_and_says_still_who_can_read_it() {
    for (mut cx, _view) in Told::encrypted().in_its_room() {
        assert!(cx.find("chat-room-avatar").is_some());
        let given = view::Given {
            titled: true,
            ..view::Given::default()
        };
        cx.host().stream::<FramingGiven>().send(Framing {
            given: given.to_bytes(),
            ..Framing::default()
        });
        cx.run_until_parked();
        assert!(cx.find("chat-room-avatar").is_none());
        says(&cx, &words::SEALED_TALK);
        assert!(cx.find("chat-room-who").is_some());
        assert!(cx.find("chat-room-frame").is_some());
    }
}

#[test]
fn an_ask_that_is_none_of_chats_is_answered_by_whoever_embeds_it_whenever_that_comes() {
    for (mut cx, _view) in Told::encrypted().in_its_room() {
        cx.host().never::<FrameAsk>();
        let asking = FrameAsking {
            kind: "conversations.next_text".into(),
            body: b"for this conversation".to_vec(),
        };
        let at_once = asked(&mut cx, 7, &asking.kind, asking.body.clone());
        assert_eq!(at_once, None);
        assert_eq!(cx.host().requests::<FrameAsk>(), [asking]);

        cx.host()
            .handle::<FrameAsk>(|_| Ok(b"the open mail".to_vec()));
        cx.host().answer_held::<FrameAsk>();
        cx.run_until_parked();
        assert_eq!(answered(&cx, 7), Some(b"the open mail".to_vec()));
    }
}
