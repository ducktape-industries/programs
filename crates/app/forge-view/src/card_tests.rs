//! The view in a link's card: a link to a change shows what was written of it and what was said since, a link
//! to a message of its conversation that message alone, and any other link the screen it always opened.
use super::*;
use conversations::frame::{Given, decode};
use view::methods::{Framing, FramingGiven, HostRoute};

const PHONE: (f32, f32) = (342., 281.);
const WINDOW: (f32, f32) = (760., 300.);

fn unframed(size: (f32, f32), route: &str) -> TestAppContext {
    unframed_view(size, route).0
}

fn unframed_view(
    (width, height): (f32, f32),
    route: &str,
) -> (TestAppContext, view::Entity<Forge>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    let sessions = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<HostRoute>();
    let _ = cx.host().stream::<FramingGiven>();
    cx.simulate_resize(width, height);
    let view = cx.open::<Forge>();
    cx.simulate_touch((width, height) == PHONE);
    cx.run_until_parked();
    sessions.send(seat(b"reviewer", Some(2)));
    routes.send(route.into());
    cx.run_until_parked();
    (cx, view)
}

fn in_the_card(cx: &mut TestAppContext) {
    is_told_of_the_card(cx);
    cx.run_until_parked();
}

fn is_told_of_the_card(cx: &TestAppContext) {
    let given = view::Given {
        inline: true,
        titled: true,
        ..view::Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: given.to_bytes(),
        ..Framing::default()
    });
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

/// What stands around a change on its own screen, on a phone and in a window.
const THE_SCREENS_OWN: [&str; 14] = [
    "forge-page-change-title",
    "forge-page-change-heading",
    "forge-change-actions",
    "forge-change-state",
    "forge-change-tabs",
    "forge-checks-title",
    "forge-merge",
    "forge-start-review",
    "forge-reply",
    "forge-reply-send",
    "forge-narrow-bar",
    "forge-change-header",
    "forge-change-detail",
    "forge-dock",
];

#[test]
fn a_link_to_a_change_shows_what_was_written_and_said_of_it_and_nothing_of_its_screen() {
    for size in [PHONE, WINDOW] {
        let mut cx = unframed(size, "project/change/1");
        in_the_card(&mut cx);
        let texts = cx.texts();
        let said = |words: &str| texts.iter().position(|text| text.contains(words));
        let Reply::Change { change, .. } = reply("change") else {
            panic!("a change");
        };
        let written = said(change.body.lines().next().unwrap_or_default());
        assert_eq!(written, Some(0), "its first words come first: {texts:?}");
        assert_eq!(said(&change.title), None, "the card says it: {texts:?}");
        assert!(said("Reading it now").is_some_and(|at| at > 0), "{texts:?}");
        for part in THE_SCREENS_OWN {
            assert!(cx.find(part).is_none(), "{part} at {size:?}");
        }
        assert!(
            cx.back_handler().is_none(),
            "nothing leads back out of a card"
        );
        let card = cx.style("forge-card");
        assert!(card.size.height.is_none(), "it is as tall as what it holds");
    }
}

#[test]
fn a_change_opens_its_card_once_in_whatever_order_its_answers_land() {
    for size in [PHONE, WINDOW] {
        for is_last_first in [false, true] {
            let mut cx = unframed(size, "project/change/1");
            is_told_of_the_card(&cx);
            cx.opens_in_one_move(is_last_first);
            let said = cx
                .texts()
                .iter()
                .any(|text| text.contains("Reading it now"));
            assert!(said, "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_file_the_words_of_a_change_lead_to_opens_in_the_app_and_the_card_stays() {
    for size in [PHONE, WINDOW] {
        let (mut cx, view) = unframed_view(size, "project/change/1");
        in_the_card(&mut cx);
        let texts = cx.texts();
        cx.update(&view, |forge, _, cx| forge.follow_link(b"", "a/b", cx));
        cx.run_until_parked();
        let file = view.read(|forge| forge.browsed().link("blob", b"a/b"));
        assert_eq!(
            cx.host().visited(view::methods::LinkPlace::Here),
            [file.expect("a link")]
        );
        assert_eq!(cx.texts(), texts, "at {size:?}");
        assert!(cx.find("forge-card").is_some());
    }
}

#[test]
fn a_link_to_anything_else_opens_its_screen() {
    for size in [PHONE, WINDOW] {
        let mut cx = unframed(size, "project");
        in_the_card(&mut cx);
        assert!(cx.find("forge-card").is_none());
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
