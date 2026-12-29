//! An answer read as it is written stays in sight as it ends: its words stand until the record holds
//! what became of them, and its row takes their place in the same draw.
use super::conversation::says;
use super::record::record_of;
use super::*;
use view::wire::{Event, ListCommand, ListOffset, ListScroll, Node};

const ANSWER: &str = "The timeout fell to 0.8 s in the last deploy.";
const NEXT: &str = "I put it back to 3 s.";
const ROW: &str = "step-4";
const WORDS: usize = 3;

fn writing(words: &str) -> Vec<(u64, Partial)> {
    let partial = Partial {
        said: vec![Said::Text(words.into())],
        forming: Forming::Kept { index: 0 },
        ..streaming()
    };
    vec![(7, partial)]
}

fn written_as_it_opens(phone: bool) -> (TestAppContext, Shared) {
    let net = Net {
        partials: writing(ANSWER),
        ..Net::default()
    };
    let (cx, shared) = record_of(net, phone);
    assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
    (cx, shared)
}

fn times(cx: &TestAppContext, words: &str) -> usize {
    cx.texts().iter().filter(|text| *text == words).count()
}

fn reads_what_came(query: &harness::Query) -> bool {
    matches!(query, harness::Query::FramesFrom { from: 4.., .. })
}

fn reads_the_words(query: &harness::Query) -> bool {
    matches!(query, harness::Query::PartialSince { .. })
}

fn times_asked_what_forms(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let what_forms = |query: &&harness::Query| matches!(query, harness::Query::ReplyForming { .. });
    asked.iter().filter(what_forms).count()
}

fn ends_as(shared: &Shared, frame: Frame) {
    let mut net = shared.borrow_mut();
    net.partials.clear();
    net.threads[0].frames = frame.seq;
    net.frames.push((7, frame));
}

fn the_chain_moves(cx: &mut TestAppContext) {
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
}

fn is_answered(cx: &mut TestAppContext, shared: &Shared) {
    shared.borrow_mut().holds = None;
    cx.host().answer_held::<Query<harness::Harness>>();
    cx.run_until_parked();
}

fn is_whole(cx: &TestAppContext, row: &str) -> Option<bool> {
    cx.interactivity(&format!("{row}-0-press")).aria.expanded
}

#[test]
fn an_answer_stands_as_it_was_read_until_its_row_takes_its_place() {
    for phone in [false, true] {
        let (mut cx, shared) = written_as_it_opens(phone);
        shared.borrow_mut().holds = Some(reads_what_came);
        ends_as(&shared, says(4, ANSWER));
        the_chain_moves(&mut cx);
        assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
        assert!(cx.find(ROW).is_none(), "{:?}", cx.texts());
        is_answered(&mut cx, &shared);
        assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
        assert!(written(&cx, ROW).iter().any(|text| text == ANSWER));
        assert_eq!(is_whole(&cx, ROW), Some(true), "as it was read");
        presses(&mut cx, &["step-4-0-press"]);
        assert_eq!(is_whole(&cx, ROW), Some(false), "it folds as any other");
    }
}

#[test]
fn an_answer_whose_row_came_first_is_not_said_twice() {
    for phone in [false, true] {
        let (mut cx, shared) = written_as_it_opens(phone);
        shared.borrow_mut().holds = Some(reads_the_words);
        ends_as(&shared, says(4, ANSWER));
        the_chain_moves(&mut cx);
        assert!(cx.find(ROW).is_some(), "{:?}", cx.texts());
        assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
        is_answered(&mut cx, &shared);
        assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
    }
}

#[test]
fn an_answer_that_ends_as_the_next_begins_stands_before_it() {
    for phone in [false, true] {
        let (mut cx, shared) = written_as_it_opens(phone);
        shared.borrow_mut().holds = Some(reads_what_came);
        ends_as(&shared, says(4, ANSWER));
        shared.borrow_mut().partials = writing(NEXT);
        shared.borrow_mut().reply = 2;
        the_chain_moves(&mut cx);
        assert_eq!((times(&cx, ANSWER), times(&cx, NEXT)), (1, 0));
        ends_as(&shared, says(5, NEXT));
        the_chain_moves(&mut cx);
        assert_eq!((times(&cx, ANSWER), times(&cx, NEXT)), (1, 0));
        is_answered(&mut cx, &shared);
        assert_eq!((times(&cx, ANSWER), times(&cx, NEXT)), (1, 1));
        for row in [ROW, "step-5"] {
            assert!(cx.find(row).is_some(), "{row}: {:?}", cx.texts());
        }
    }
}

#[test]
fn an_answer_that_goes_on_where_its_reader_may_not_read_stands_until_it_is_over() {
    for is_told_again in [false, true] {
        let (mut cx, shared) = written_as_it_opens(false);
        shared.borrow_mut().threads[0].asking = Asking::Asked { upto: 3 };
        shared.borrow_mut().is_for_others = true;
        the_chain_moves(&mut cx);
        assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
        let asked = times_asked_what_forms(&cx);
        for _ in 0..3 {
            the_chain_moves(&mut cx);
        }
        assert_eq!(times_asked_what_forms(&cx), asked, "nothing moved");
        assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
        let mut whole = ANSWER.to_owned();
        if is_told_again {
            whole = format!("{ANSWER} {NEXT}");
            shared.borrow_mut().is_for_others = false;
            shared.borrow_mut().partials = writing(&whole);
            the_chain_moves(&mut cx);
            assert_eq!((times(&cx, ANSWER), times(&cx, &whole)), (0, 1));
        }
        ends_as(&shared, says(4, &whole));
        the_chain_moves(&mut cx);
        assert!(written(&cx, ROW).contains(&whole), "{:?}", cx.texts());
        assert_eq!(times(&cx, &whole), 1, "{:?}", cx.texts());
    }
}

#[test]
fn a_reply_that_left_nothing_goes_once_the_record_says_so() {
    let refused = "The provider refused the request.";
    let notice = Body::Notice {
        text: refused.into(),
    };
    for left in [None, Some(frame(4, notice))] {
        let (mut cx, shared) = written_as_it_opens(false);
        shared.borrow_mut().holds = Some(reads_what_came);
        let is_told = left.is_some();
        match left {
            Some(frame) => ends_as(&shared, frame),
            None => shared.borrow_mut().partials.clear(),
        }
        the_chain_moves(&mut cx);
        assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
        is_answered(&mut cx, &shared);
        assert_eq!(times(&cx, ANSWER), 0, "{:?}", cx.texts());
        assert_eq!(times(&cx, refused), usize::from(is_told));
        shared.borrow_mut().partials = writing(NEXT);
        shared.borrow_mut().reply = 2;
        the_chain_moves(&mut cx);
        assert_eq!(times(&cx, NEXT), 1, "{:?}", cx.texts());
    }
}

#[test]
fn an_answer_whose_row_could_not_be_read_stands_until_it_is() {
    let (mut cx, shared) = written_as_it_opens(false);
    shared.borrow_mut().refuses = Some(reads_what_came);
    ends_as(&shared, says(4, ANSWER));
    the_chain_moves(&mut cx);
    assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
    shared.borrow_mut().refuses = None;
    presses(&mut cx, &["record-unread-retry"]);
    assert!(cx.find(ROW).is_some(), "{:?}", cx.texts());
    assert_eq!(times(&cx, ANSWER), 1, "{:?}", cx.texts());
}

#[test]
fn whoever_reads_up_in_a_long_answer_goes_on_reading_there() {
    let reads_at = ListOffset {
        item_ix: WORDS,
        offset_in_item: 40.,
    };
    let (mut cx, shared) = written_as_it_opens(false);
    let Node::List {
        scroll_handler: Some(handler),
        item_count,
        ..
    } = *cx.node("record-steps")
    else {
        panic!("the record is a list that hears where it stands");
    };
    let event = ListScroll {
        visible_start: WORDS,
        visible_end: item_count,
        count: item_count,
        is_scrolled: true,
        is_following_tail: false,
        offset: reads_at,
    };
    cx.tick(vec![Event::ListScroll { handler, event }]);
    cx.run_until_parked();
    ends_as(&shared, says(4, ANSWER));
    the_chain_moves(&mut cx);
    let Node::List { commands, .. } = cx.node("record-steps") else {
        panic!("the record is a list");
    };
    assert_eq!(commands.last(), Some(&ListCommand::ScrollTo(reads_at)));
}
