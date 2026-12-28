use view::methods::{FollowLane, Haptic, HostHaptic, HostMethods, LaneHeard};

use super::*;
use model_wire::forming::line;
use model_wire::{Block, Event};

/// The number the fake network's `PartialSince` answers.
const REPLY: u64 = 1;

fn asked() -> Net {
    let nothing_yet = Partial {
        said: Vec::new(),
        forming: Forming::Nothing,
        next_seq: 0,
        ..streaming()
    };
    Net {
        partials: vec![(7, nothing_yet)],
        heard: vec![feed(REPLY)],
        ..Net::default()
    }
}

fn feed(reply: u64) -> harness::LiveFeed {
    harness::LiveFeed {
        conversation: 7,
        reply,
        lane: "model/live-model-feed".into(),
        node: vec![7; 32],
        ask: reply.to_be_bytes().to_vec(),
    }
}

fn says(cx: &mut TestAppContext, events: Vec<Event>) {
    let bytes = events.iter().flat_map(line).collect();
    let feed = cx.host().stream::<FollowLane>();
    feed.send(LaneHeard::Bytes(bytes));
    cx.run_until_parked();
}

fn text(words: &str) -> Vec<Event> {
    let block = Block::Text {
        text: String::new(),
        citations: Vec::new(),
    };
    let opened = Event::Block { index: 0, block };
    let first = Event::Delta {
        index: 0,
        text: words.into(),
    };
    vec![opened, first]
}

fn more(words: &str) -> Vec<Event> {
    let text = words.into();
    vec![Event::Delta { index: 0, text }]
}

fn partials_asked(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let partials = asked
        .iter()
        .filter(|query| matches!(query, harness::Query::PartialSince { .. }));
    partials.count()
}

#[test]
fn a_reply_is_seen_as_it_is_written_and_the_chain_is_asked_nothing() {
    let (mut cx, _) = seated(asked(), EDDY);
    opens_the_conversation(&mut cx);
    let before = partials_asked(&cx);
    says(&mut cx, text("The slowdown"));
    assert!(cx.has_text("The slowdown"), "{:?}", cx.texts());
    says(&mut cx, more(" began with"));
    assert!(cx.has_text("The slowdown began with"), "{:?}", cx.texts());
    assert_eq!(partials_asked(&cx), before);
    assert_eq!(cx.host().requests::<HostHaptic>(), [Haptic::Murmur; 2]);
}

#[test]
fn what_landed_past_the_words_heard_is_shown() {
    let (mut cx, shared) = seated(asked(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    opens_the_conversation(&mut cx);
    says(&mut cx, text("Only heard"));
    shared.borrow_mut().partials = vec![(7, streaming())];
    changes.moved();
    cx.run_until_parked();
    assert!(cx.has_text("The slowdown began with"), "{:?}", cx.texts());
    assert!(!cx.has_text("Only heard"), "{:?}", cx.texts());
}

#[test]
fn a_reply_that_failed_says_so_over_the_words_heard() {
    let (mut cx, shared) = seated(asked(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    opens_the_conversation(&mut cx);
    says(&mut cx, text("The slowdown"));
    let failed = Partial {
        flow: Flow::Failed {
            text: "the provider is overloaded".into(),
        },
        ..asked().partials[0].1.clone()
    };
    shared.borrow_mut().partials = vec![(7, failed)];
    changes.moved();
    cx.run_until_parked();
    let told = cx.has_text("the provider is overloaded");
    assert!(told, "{:?}", cx.texts());
}

#[test]
fn the_words_of_another_reply_and_of_one_that_is_over_are_not_shown() {
    let next = Net {
        heard: vec![feed(REPLY + 1)],
        ..asked()
    };
    let (mut cx, shared) = seated(next, EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    opens_the_conversation(&mut cx);
    says(&mut cx, text("The next answer"));
    assert!(!cx.has_text("The next answer"), "{:?}", cx.texts());
    shared.borrow_mut().heard = vec![feed(REPLY)];
    changes.moved();
    cx.run_until_parked();
    says(&mut cx, text("The slowdown"));
    assert!(cx.has_text("The slowdown"), "{:?}", cx.texts());
    shared.borrow_mut().partials.clear();
    changes.moved();
    cx.run_until_parked();
    assert!(!cx.has_text("The slowdown"), "{:?}", cx.texts());
}

#[test]
fn a_host_that_follows_no_lane_is_asked_for_none() {
    let net = Net {
        partials: vec![(7, streaming())],
        heard: vec![feed(REPLY)],
        ..Net::default()
    };
    let (mut cx, _) = seated_in(TestAppContext::new(), net, EDDY, |cx| {
        let older = view::methods::Hosted {
            level: 111,
            kinds: Vec::new(),
        };
        cx.host().handle::<HostMethods>(move |()| Ok(older.clone()));
        cx.open::<Agents>();
    });
    opens_the_conversation(&mut cx);
    assert!(cx.has_text("The slowdown began with"), "{:?}", cx.texts());
    assert!(cx.host().requests::<FollowLane>().is_empty());
}
