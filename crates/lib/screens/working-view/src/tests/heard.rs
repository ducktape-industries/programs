//! Replies heard by a view over a fake node: where it hears them, and what of a feed it keeps.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Open;
use agents_trait::{Asked, Followed, LiveFeed};
use model_wire::forming::line;
use model_wire::{Block, Event};
use serde::{Deserialize, Serialize};
use view::methods::{Capability, FollowLane, HostMethods, Hosted, LaneFollow, LaneHeard, Query};
use view::testing::TestAppContext;

use super::*;

const TALK: u64 = 41;

#[derive(Default, Serialize, Deserialize)]
struct Listener {
    #[serde(skip)]
    heard: Heard,
    #[serde(skip)]
    went_on: usize,
}

impl Hears for Listener {
    fn replies_heard(&mut self) -> &mut Heard {
        &mut self.heard
    }

    fn went_on(&mut self, conversation: u64, _: &mut Context<Self>) {
        assert_eq!(conversation, TALK);
        self.went_on += 1;
    }
}

impl View for Listener {
    const NAME: &'static str = "Listener";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Host, Capability::Program, Capability::Lane];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        hear(self, BTreeSet::from([TALK]), cx);
    }
}

impl Render for Listener {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The agents' program, saying where the reply is heard.
#[derive(Clone, Default)]
struct Said(Rc<RefCell<Option<LiveFeed>>>);

impl Said {
    fn answers(&self, cx: &TestAppContext) {
        let said = self.clone();
        cx.host().handle::<Query<Asked>>(move |asked| match asked {
            agents_trait::Query::Now { of } => {
                assert_eq!(of, [Followed::heard(TALK)]);
                let now = Now {
                    feed: said.0.borrow().clone(),
                    ..Now::of(TALK, ActivityState::Preparing)
                };
                Ok(agents_trait::Reply::Now(vec![Open::of(&now)]))
            }
            other => panic!("unexpected question {other:?}"),
        });
    }

    fn now(&self, cx: &mut TestAppContext, feed: Option<LiveFeed>) {
        *self.0.borrow_mut() = feed;
        cx.host().stand::<Asked>().moved();
        cx.run_until_parked();
    }
}

fn feed(reply: u64, ask: u8) -> Option<LiveFeed> {
    Some(LiveFeed {
        conversation: TALK,
        reply,
        lane: "model/live-model-feed".to_owned(),
        node: vec![7; 32],
        ask: vec![ask],
        posts_as: "post-".to_owned(),
    })
}

fn opened() -> (TestAppContext, Entity<Listener>, Said) {
    let mut cx = TestAppContext::new();
    let said = Said::default();
    said.answers(&cx);
    let listener = cx.open::<Listener>();
    cx.run_until_parked();
    (cx, listener, said)
}

fn comes(cx: &mut TestAppContext, item: LaneHeard) {
    cx.host().stream::<FollowLane>().send(item);
    cx.run_until_parked();
}

fn says(cx: &mut TestAppContext, bytes: &[u8]) {
    comes(cx, LaneHeard::Bytes(bytes.to_vec()));
}

fn begins(words: &str) -> Vec<u8> {
    let block = said("");
    [line(&Event::Block { index: 0, block }), grows(words)].concat()
}

fn grows(words: &str) -> Vec<u8> {
    let text = words.into();
    line(&Event::Delta { index: 0, text })
}

fn heard(listener: &Entity<Listener>) -> Option<(u64, Vec<Block>)> {
    listener.read(|listener| {
        let reply = listener.heard.reply(TALK)?;
        Some((reply.number, reply.said().to_vec()))
    })
}

fn words(number: u64, text: &str) -> Option<(u64, Vec<Block>)> {
    Some((number, vec![said(text)]))
}

fn said(text: &str) -> Block {
    Block::Text {
        text: text.into(),
        citations: Vec::new(),
    }
}

fn asked(cx: &TestAppContext) -> Vec<Vec<u8>> {
    let asked = cx.host().requests::<FollowLane>();
    asked.into_iter().map(|asked| asked.ask).collect()
}

#[test]
fn a_reply_is_heard_where_it_is_said_to_be_and_the_next_one_begins_anew() {
    let (mut cx, listener, said) = opened();
    assert!(asked(&cx).is_empty(), "nobody writes");
    said.now(&mut cx, feed(8, 1));
    let place = LaneFollow {
        lane: "model/live-model-feed".to_owned(),
        node: vec![7; 32],
        ask: vec![1],
    };
    assert_eq!(cx.host().requests::<FollowLane>(), [place]);
    comes(&mut cx, LaneHeard::Opened);
    let whole = [begins("Two "), grows("words")].concat();
    let (first, second) = whole.split_at(whole.len() / 2);
    says(&mut cx, first);
    says(&mut cx, second);
    assert_eq!(heard(&listener), words(8, "Two words"));
    said.now(&mut cx, None);
    assert_eq!(cx.host().stream::<FollowLane>().subscriptions(), 0);
    assert_eq!(heard(&listener), words(8, "Two words"), "it may land still");
    said.now(&mut cx, feed(9, 2));
    assert_eq!(heard(&listener), Some((9, Vec::new())));
    says(&mut cx, &begins("Next"));
    assert_eq!(heard(&listener), words(9, "Next"));
}

#[test]
fn an_attempt_made_again_takes_the_place_of_what_the_first_one_said() {
    let (mut cx, listener, said) = opened();
    said.now(&mut cx, feed(8, 1));
    says(&mut cx, &begins("It broke o"));
    said.now(&mut cx, feed(8, 2));
    assert_eq!(asked(&cx), [[1], [2]]);
    assert_eq!(cx.host().stream::<FollowLane>().subscriptions(), 1);
    assert_eq!(heard(&listener), Some((8, Vec::new())));
}

#[test]
fn a_feed_opened_again_says_the_same_bytes_and_only_the_new_ones_are_words() {
    let (mut cx, listener, said) = opened();
    said.now(&mut cx, feed(8, 1));
    comes(&mut cx, LaneHeard::Opened);
    says(&mut cx, &begins("Two "));
    let went_on = listener.read(|listener| listener.went_on);
    comes(&mut cx, LaneHeard::Opened);
    let whole = [begins("Two "), grows("words")].concat();
    let (first, second) = whole.split_at(begins("Two ").len() - 5);
    says(&mut cx, first);
    assert_eq!(listener.read(|listener| listener.went_on), went_on);
    assert_eq!(heard(&listener), words(8, "Two "));
    says(&mut cx, second);
    assert_eq!(heard(&listener), words(8, "Two words"));
}

#[test]
fn a_feed_that_is_over_leaves_its_words_until_the_view_lets_go() {
    for breaks in [false, true] {
        let (mut cx, listener, said) = opened();
        said.now(&mut cx, feed(8, 1));
        says(&mut cx, &begins("Two words"));
        match breaks {
            true => {
                let stream = cx.host().stream::<FollowLane>();
                stream.end_refused(view::methods::refusal::LANE_BROKEN, "the stream broke");
                cx.run_until_parked();
            }
            false => comes(&mut cx, LaneHeard::Finished),
        }
        assert_eq!(heard(&listener), words(8, "Two words"));
        cx.update(&listener, |listener, _, cx| {
            hear(listener, BTreeSet::new(), cx)
        });
        assert_eq!(heard(&listener), None);
    }
}

#[test]
fn a_host_that_follows_no_lane_is_asked_for_none() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<HostMethods>(|()| {
        Ok(Hosted {
            level: view::wire::FOLLOW_LANE_LEVEL - 1,
            kinds: Vec::new(),
        })
    });
    let said = Said::default();
    *said.0.borrow_mut() = feed(8, 1);
    said.answers(&cx);
    cx.open::<Listener>();
    cx.run_until_parked();
    assert!(asked(&cx).is_empty());
}
