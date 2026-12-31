//! An agent's post that is all a room holds comes word by word to whoever looked at nothing there yet, once.
use super::arriving::{comes, general};
use super::pills::drawn_over;
use super::said_alone::agent;
use super::threads::{list_hangs_at_its_foot, list_shows};
use super::*;
use conversations::{Block, Mark, Span};
use view::methods::{HostVisible, PartRead, WatchReadParts};
use view::wire::Node;

const CHIEF: u64 = 21;

type Opened = (TestAppContext, Entity<Conversation>, Talk);

fn opens(at: &Address, author: u64, touch: bool) -> Opened {
    let said = ["Hi, I am chief.", "Write below."];
    let blocks = said.map(Block::paragraph).to_vec();
    opens_with(blocks, at, author, touch)
}

fn opens_with(blocks: Vec<Block>, at: &Address, author: u64, touch: bool) -> Opened {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = vec![MsgRow {
        root_key: at.root_key(),
        blocks,
        ..row(1, author, "")
    }];
    let (mut cx, view, talk) = open_on(talk, |cx| {
        let _ = cx.host().stream::<WatchReadParts>();
        let chief = agent(CHIEF, "chief");
        roster(cx, vec![person(7, "eddy"), person(8, "ada"), chief]);
    });
    cx.host().stream::<HostVisible>().send(false);
    cx.simulate_touch(touch);
    let route = conversations::link::path(at, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    (cx, view, talk)
}

fn told_as_read(cx: &mut TestAppContext, read_to: Option<u64>) {
    told_of(cx, read_to, 0);
}

fn told_of(cx: &mut TestAppContext, read_to: Option<u64>, unseen_notices: u32) {
    let read = PartRead {
        read_to,
        display_after: Some(1),
        unseen_notices,
        ..PartRead::default()
    };
    cx.host().stream::<WatchReadParts>().send(vec![read]);
    cx.run_until_parked();
}

fn turn(node: &Node) -> Option<u32> {
    let motion = node.interactivity().and_then(|own| own.motion.as_deref());
    let enter = motion.and_then(|motion| motion.enter.as_ref());
    let own = enter.map(|enter| enter.timing.delay_ms);
    own.or_else(|| node.children().iter().find_map(turn))
}

fn coming(cx: &TestAppContext) -> Vec<(String, u32)> {
    let words = drawn_over(cx.node("chat-message-m1-place")).into_iter();
    words
        .filter_map(|(word, drawn)| Some((word, turn(&drawn)?)))
        .collect()
}

fn is_drawn(cx: &mut TestAppContext) {
    cx.simulate_bounds("chat-message-m1-block-0-in-sight", (0., 0.), (600., 20.));
    cx.run_until_parked();
    list_hangs_at_its_foot(cx, "chat-timeline");
}

fn is_hidden(cx: &TestAppContext) -> bool {
    let blocks = [0, 1].map(|at| format!("chat-message-m1-block-{at}-comes"));
    let mut blocks = blocks.iter();
    blocks.all(|block| cx.find(block).is_some() && cx.style(block).opacity == Some(0.))
}

fn word_by_word() -> Vec<(String, u32)> {
    let words = ["Hi,", "I", "am", "chief.", "Write", "below."].map(str::to_owned);
    words.into_iter().zip((0..).step_by(45)).collect()
}

#[test]
fn an_agents_first_words_in_a_room_come_one_after_another_until_they_leave_the_screen() {
    for touch in [false, true] {
        let (mut cx, view, talk) = opens(&general(), CHIEF, touch);
        assert!(is_hidden(&cx) && coming(&cx).is_empty(), "none has begun");
        assert!(cx.has_text("Hi, I am chief."));
        is_drawn(&mut cx);
        assert!(is_hidden(&cx), "the centre has not said");
        told_as_read(&mut cx, None);
        assert!(!is_hidden(&cx));
        assert_eq!(coming(&cx), word_by_word());
        cx.host().stream::<HostVisible>().send(true);
        cx.run_until_parked();
        told_as_read(&mut cx, Some(1));
        assert_eq!(coming(&cx), word_by_word(), "read as it came");
        comes(&mut cx, &talk, row(2, 7, "an answer"));
        assert_eq!(coming(&cx), word_by_word(), "it stands as it came");
        let first = view.read(|chat| chat.listing(Pane::Timeline).unwrap().lead());
        list_shows(&mut cx, first + 1..first + 2);
        list_shows(&mut cx, 0..first + 2);
        assert!(coming(&cx).is_empty(), "it comes once");
        assert!(cx.has_text("Hi, I am chief."));
    }
}

#[test]
fn the_words_wait_for_the_drawing_that_shows_them() {
    let (mut cx, _view, _talk) = opens(&general(), CHIEF, false);
    told_as_read(&mut cx, None);
    assert!(is_hidden(&cx) && coming(&cx).is_empty());
    is_drawn(&mut cx);
    assert_eq!(coming(&cx), word_by_word());
}

#[test]
fn a_press_that_reads_the_room_before_anybody_saw_it_takes_nothing_from_its_first_words() {
    let (mut cx, _view, _talk) = opens(&general(), CHIEF, false);
    is_drawn(&mut cx);
    told_of(&mut cx, Some(1), 1);
    assert_eq!(coming(&cx), word_by_word());
}

#[test]
fn the_line_under_a_link_goes_on_between_its_words() {
    let link = |text: &str| Span {
        text: text.to_owned(),
        marks: vec![Mark::Link("https://example.com".to_owned())],
    };
    let said = Block::Paragraph(vec![Span::plain("See the "), link("first day")]);
    let (mut cx, _view, _talk) = opens_with(vec![said], &general(), CHIEF, false);
    is_drawn(&mut cx);
    told_as_read(&mut cx, None);
    let words = coming(&cx).into_iter().map(|(word, _)| word);
    assert_eq!(words.collect::<Vec<_>>(), ["See", "the", "first ", "day"]);
}

#[test]
fn what_was_read_before_stands_whole() {
    for touch in [false, true] {
        let (mut cx, _view, _talk) = opens(&general(), CHIEF, touch);
        told_as_read(&mut cx, Some(1));
        assert!(!is_hidden(&cx) && coming(&cx).is_empty());
    }
}

#[test]
fn a_persons_post_and_one_that_is_in_no_room_stand_whole() {
    for (at, author) in [(general(), 8), (general(), 7), (super::at(), CHIEF)] {
        let (cx, _view, _talk) = opens(&at, author, false);
        assert!(cx.has_text("Hi, I am chief."));
        let stands = !is_hidden(&cx) && coming(&cx).is_empty();
        assert!(stands, "{author} at {at:?}");
    }
}
