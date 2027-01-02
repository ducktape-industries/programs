//! A card of a room and one of a message of it, through the host route.
use super::*;

fn boot(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    general_alone(&cx, 300);
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    if touch {
        cx.simulate_resize(390., 844.);
    } else {
        cx.simulate_resize(1280., 800.);
    }
    seat(&mut cx);
    (cx, view)
}

#[test]
fn a_card_of_a_room_shows_its_newest_within_the_card_and_one_of_a_message_all_of_that() {
    use view::methods::{Framing, FramingGiven};
    let card_h = 281.;
    for touch in [false, true] {
        for (path, one_message) in [("general", false), ("general/150", true)] {
            let (mut cx, _view) = boot(touch);
            let given = view::Given {
                inline: true,
                ..view::Given::default()
            };
            cx.host().stream::<FramingGiven>().send(Framing {
                given: given.to_bytes(),
                ..Framing::default()
            });
            cx.simulate_resize(342., card_h);
            (cx.host().stream::<view::methods::HostRoute>()).send(path.to_owned());
            cx.run_until_parked();
            let wire::Node::Embed {
                flows, fits, link, ..
            } = cx.node("chat-room-frame")
            else {
                panic!("the room is no embed");
            };
            assert_eq!((*flows, *fits), (one_message, !one_message), "{link}");
            let tallest = view::testing::drawn_px(cx.style("chat-room-frame").max_size.height);
            assert_eq!(tallest, Some(card_h), "{link}");
            assert!(super::frame::given(&cx).inline);
            assert!(cx.find("chat-room-page").is_none(), "the card names it");
        }
    }
}
