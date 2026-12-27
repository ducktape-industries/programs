//! The task in a link's card, no taller than the card lets it be: one message where its link names one,
//! else what the task says of itself now over its conversation, and nothing the card or the screen
//! around it says already.
use conversations::frame::{LANDED, Landed};
use view::methods::{Framing, FramingGiven};
use view::testing::drawn_px;

use super::*;

const PHONE: (f32, f32) = (342., 281.);
const WINDOW: (f32, f32) = (760., 300.);
const SAID_NOW: &str = "reading the schema";
const NOW_H: f32 = 41.;

fn unframed(mut cx: TestAppContext, to: &str, size: (f32, f32)) -> TestAppContext {
    cx.host().stream::<FramingGiven>().unhold();
    cx.open::<Tasks>();
    in_session(&mut cx, size == PHONE);
    route(&mut cx, to);
    cx
}

fn carded(to: &str, size: (f32, f32)) -> TestAppContext {
    let mut cx = unframed(hosted(false), to, size);
    in_the_card(&mut cx, size);
    cx
}

fn in_the_card(cx: &mut TestAppContext, (width, height): (f32, f32)) {
    cx.simulate_resize(width, height);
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

fn flows(cx: &TestAppContext) -> bool {
    matches!(cx.node("task-talk-frame"), Node::Embed { flows: true, .. })
}

#[test]
fn a_link_to_a_message_shows_that_message_and_nothing_of_the_screen_around_it() {
    let a_notice = 621;
    for size in [PHONE, WINDOW] {
        for seq in [620, a_notice] {
            let mut cx = carded(&format!("task:1111/{seq}"), size);
            assert_eq!(cx.texts(), Vec::<String>::new(), "the message says it all");
            for of_the_screen in ["task-page", "task-head", "task-details-open", "tasks-list"] {
                assert!(cx.find(of_the_screen).is_none(), "{of_the_screen}");
            }
            let given = talk_given(&cx);
            assert!(given.inline & given.in_a_card);
            assert!(!given.said_alone, "whatever it is, it was linked");
            assert!(flows(&cx), "as tall as it is");
            let named = talk_link(&cx);
            assert!(named.ends_with(&format!("/{seq}")), "{named}");
            let at = conversations::Address::in_thread(::task::resource(1111), None);
            let landed = conversations::frame::encode(&Landed { at, seq });
            cx.simulate_frame_ask("task-talk-frame", None, LANDED, landed);
            route(&mut cx, "1111");
            assert_eq!(talk_link(&cx), named, "it stays the one message");
        }
    }
}

#[test]
fn a_task_says_what_it_says_now_once_over_its_conversation_in_what_the_card_leaves() {
    for size in [PHONE, WINDOW] {
        let mut cx = carded("1111", size);
        assert_eq!(cx.texts(), [SAID_NOW], "its title and state are the card's");
        let given = talk_given(&cx);
        assert!(given.inline & given.in_a_card & given.said_alone & given.latest);
        assert!(!flows(&cx), "it stands at its newest");
        cx.simulate_bounds("task-card-now", (0., 0.), (size.0, NOW_H));
        cx.run_until_parked();
        let tallest = drawn_px(cx.style("task-talk-frame").max_size.height);
        assert_eq!(tallest, Some(size.1 - NOW_H));
        let oldest = {
            let newest = rows_asked(&mut cx, 1, None);
            rows_asked(&mut cx, 2, newest.next)
        };
        let now = [conversations::Block::paragraph(SAID_NOW)];
        assert!(oldest.items.iter().all(|row| row.blocks != now));
        assert_eq!(oldest.items.len(), 1, "the asking: {oldest:?}");
    }
}

#[test]
fn what_a_task_says_now_is_pressed_as_the_markdown_it_is_written_in() {
    for size in [PHONE, WINDOW] {
        let cx = hosted(false);
        cx.host()
            .handle::<Asked<::task::Task>>(|query| match query {
                Query::Task { task: 1111 } => {
                    let now = format!("**Asked** in [the change]({CHANGE})");
                    let asks = row(1111, "Op cards", Status::Active, &now, 90 * DAY);
                    Ok(Reply::Task(Some(asks)))
                }
                query => answer(query, false),
            });
        let mut cx = unframed(cx, "1111", size);
        in_the_card(&mut cx, size);
        lacks(&cx, &["**Asked**", CHANGE]);
        cx.simulate_rich_click("task-card-words-0", 0);
        cx.run_until_parked();
        let opened = cx.host().visited(LinkPlace::Here);
        assert_eq!(opened.last().map(String::as_str), Some(CHANGE));
    }
}

#[test]
fn nothing_is_drawn_until_the_host_says_what_frames_it() {
    for size in [PHONE, WINDOW] {
        let mut cx = unframed(hosted(false), "1111", size);
        let root = &cx.styles()[cx.root().style().expect("the root is styled")];
        assert!(root.size.height.is_none(), "it would take the whole card");
        assert!(cx.root().children().is_empty(), "{:?}", cx.texts());
        in_the_card(&mut cx, size);
        assert!(embeds_the_talk(&cx));
    }
}

#[test]
fn a_card_of_no_task_says_so() {
    let cx = carded("4040", PHONE);
    has(&cx, &["No task 4040."]);
    assert!(!embeds_the_talk(&cx));
}
