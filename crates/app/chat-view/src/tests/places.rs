//! Another resource's conversation opened at one of its parts through the host route: its
//! timeline is read at that part, chat's roster is never asked and the room has no header.
use super::*;

const PART: &str = "ducktape-industries/pages page 7\u{0}block:5";

fn opened_at_the_part(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    threaded(&cx, 3, |_| None);
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    match touch {
        true => cx.simulate_resize(390., 844.),
        false => cx.simulate_resize(1280., 800.),
    }
    seat(&mut cx);
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("at/@ducktape-industries/pages/page/7/block:5/0".to_owned());
    cx.run_until_parked();
    (cx, view)
}

fn roots_read_at(cx: &TestAppContext) -> Vec<conversations::Address> {
    cx.host()
        .requests::<Ask<::conversations::Conversations>>()
        .into_iter()
        .filter_map(|query| match query {
            conversations::Query::Roots { at, .. } => Some(at),
            _ => None,
        })
        .collect()
}

#[test]
fn a_part_of_another_resource_opens_its_own_timeline_without_chat_s_room_parts() {
    for touch in [false, true] {
        let (cx, view) = opened_at_the_part(touch);
        let id = view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()));
        assert_eq!(id, Some(crate::place::of_root_key(PART)));
        let part = conversations::Address::of_root_key(PART).unwrap();
        assert!(
            roots_read_at(&cx).contains(&part),
            "the timeline reads at the part: {:?}",
            roots_read_at(&cx)
        );
        let members = cx
            .host()
            .requests::<Ask<::chat::Chat>>()
            .into_iter()
            .filter(|query| matches!(query, Query::Members { .. }))
            .count();
        assert_eq!(members, 0, "a resource place has no chat roster");
        assert!(cx.has_text("row 3"), "{:?}", cx.texts());
        match touch {
            true => {
                assert!(cx.find("chat-room-place").is_some());
                assert!(cx.find("chat-room-page").is_none());
            }
            false => assert!(cx.find("chat-room-header").is_none()),
        }
    }
}
