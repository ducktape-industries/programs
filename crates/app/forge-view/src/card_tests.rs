//! The view in a link's card: a link to a message of a change's conversation shows that message alone, and any
//! other link the screen it always opened.
use super::*;
use conversations::frame::{Given, decode};
use view::methods::{Framing, FramingGiven, HostRoute};

const PHONE: (f32, f32) = (342., 281.);
const WINDOW: (f32, f32) = (760., 300.);

fn unframed((width, height): (f32, f32), route: &str) -> TestAppContext {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    let sessions = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<HostRoute>();
    cx.host().stream::<FramingGiven>().unhold();
    cx.simulate_resize(width, height);
    cx.open::<Forge>();
    cx.simulate_touch((width, height) == PHONE);
    cx.run_until_parked();
    sessions.send(seat(b"reviewer", Some(2)));
    routes.send(route.into());
    cx.run_until_parked();
    cx
}

fn in_the_card(cx: &mut TestAppContext) {
    let given = view::Given {
        inline: true,
        titled: true,
        ..view::Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: given.to_bytes(),
        ..Framing::default()
    });
    cx.run_until_parked();
}

#[test]
fn a_link_to_a_message_of_a_change_shows_that_message_and_reads_nothing_of_the_change() {
    for size in [PHONE, WINDOW] {
        let mut cx = unframed(size, "project/change/1/12");
        in_the_card(&mut cx);
        assert_eq!(cx.texts(), Vec::<String>::new(), "the message says it all");
        let wire::Node::Embed {
            link,
            given,
            body,
            flows,
            ..
        } = cx.node("forge-card-message")
        else {
            panic!("the message is conversations' to draw");
        };
        assert!(link.contains("/conversations/"), "{link}");
        assert!(link.ends_with("/12"), "{link}");
        assert!(*body & *flows, "as tall as it is");
        let given = decode::<Given>(given).expect("the conversation is handed a given");
        assert_eq!(given, Given::a_cards_message());
        assert!(cx.host().requests::<Ask>().is_empty());
    }
}

#[test]
fn a_link_to_the_change_itself_opens_its_screen() {
    for size in [PHONE, WINDOW] {
        let mut cx = unframed(size, "project/change/1");
        in_the_card(&mut cx);
        assert!(cx.find("forge-card-message").is_none());
        assert!(!cx.texts().is_empty());
    }
}

#[test]
fn nothing_is_read_or_drawn_until_the_host_says_what_frames_it() {
    for size in [PHONE, WINDOW] {
        let cx = unframed(size, "project/change/1");
        let root = &cx.styles()[cx.root().style().expect("the root is styled")];
        assert!(root.size.height.is_none(), "it would take the whole card");
        assert!(cx.root().children().is_empty(), "{:?}", cx.texts());
        assert!(cx.host().requests::<Ask>().is_empty());
    }
}
