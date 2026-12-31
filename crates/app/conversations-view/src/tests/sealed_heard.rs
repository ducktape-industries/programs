//! The encrypted answer of an agent against the fake host: drawn as it forms where the embedder opens its
//! key, however often its stream begins again, and no word of it where nobody here has that key.
use super::forming::Writer;
use super::heard::line as named;
use super::seals::{Embedder, TO_ADA, ada_answers_sealed, takes_posts};
use super::working::at_end;
use super::*;
use conversations::frame::decode;
use conversations_sealed::frame::{HEARD_KEY, HeardKey};
use model_wire::forming::line;
use model_wire::{Block as Written, Event};
use sealed_words::feed::{Begun, Key, Telling};
use view::methods::{ChainHeads, FollowLane, FrameAsk, FramingGiven, Head, LaneHeard, refusal};

const KEY_OF_IT: Key = [9; 32];
const ROW: &str = "chat-message-harness-41-answer-12-row";

fn begun() -> Begun {
    Begun {
        item: "8/41/answer-12/heard".into(),
        key: encryption_role::Sealed {
            version: 1,
            bytes: vec![1; 73],
        },
    }
}

fn begins(words: &str) -> Vec<u8> {
    let block = Written::Text {
        text: String::new(),
        citations: Vec::new(),
    };
    [line(&Event::Block { index: 0, block }), grows(words)].concat()
}

fn grows(words: &str) -> Vec<u8> {
    let text = words.into();
    line(&Event::Delta { index: 0, text })
}

/// Ada writes an encrypted answer here, whose key the embedder has or not.
fn written_where(key: Option<Key>) -> (TestAppContext, Entity<Conversation>, Writer) {
    let writer = Writer::sealed();
    let (mut cx, view, _) = opened_with(writer.answers());
    let says = Embedder::says(TO_ADA);
    Embedder { key, ..says }.answers(&cx);
    ada_answers_sealed(&cx, Writer::heard(None).feed());
    cx.host().stream::<FramingGiven>().send(takes_posts(1, 0));
    cx.run_until_parked();
    (cx, view, writer)
}

fn comes(cx: &mut TestAppContext, item: LaneHeard) {
    cx.host().stream::<FollowLane>().send(item);
    cx.run_until_parked();
}

fn says(cx: &mut TestAppContext, bytes: &[u8]) {
    comes(cx, LaneHeard::Bytes(bytes.to_vec()));
}

#[test]
fn an_encrypted_answer_is_drawn_as_it_forms_and_says_nothing_twice() {
    let (mut cx, _view, writer) = written_where(Some(KEY_OF_IT));
    comes(&mut cx, LaneHeard::Opened);
    let (first, mut telling) = Telling::begin(KEY_OF_IT, &begun());
    let before = [first, telling.say(&begins("On Friday"))].concat();
    before.chunks(7).for_each(|bytes| says(&mut cx, bytes));
    assert!(cx.find(ROW).is_some());
    assert!(cx.has_text("On Friday"), "{:?}", cx.texts());
    assert_eq!(named(&cx, &at_end(&writer.mark())), "ada · writing");
    let asked = cx.host().requests::<FrameAsk>().into_iter();
    let mut asked = asked.filter(|asked| asked.kind == HEARD_KEY);
    let key: HeardKey = decode(&asked.next().expect("its key is asked for").body).unwrap();
    assert_eq!((key.at, decode(&key.begun)), (at(), Some(begun())));
    assert!(asked.next().is_none(), "once");

    comes(&mut cx, LaneHeard::Opened);
    says(&mut cx, &before);
    assert!(cx.has_text("On Friday"), "it says the same again");
    says(&mut cx, &telling.say(&grows(" at nine")));
    assert!(cx.has_text("On Friday at nine"), "{:?}", cx.texts());
}

#[test]
fn an_encrypted_answer_whose_key_nobody_here_has_says_no_word() {
    let (mut cx, _view, writer) = written_where(None);
    comes(&mut cx, LaneHeard::Opened);
    let (first, mut telling) = Telling::begin(KEY_OF_IT, &begun());
    says(
        &mut cx,
        &[first, telling.say(&begins("On Friday"))].concat(),
    );
    assert!(cx.find(ROW).is_none());
    assert!(!cx.texts().concat().contains("On Friday"));
    assert_eq!(named(&cx, &at_end(&writer.mark())), "ada · thinking");
}

#[test]
fn an_encrypted_answer_whose_stream_broke_is_opened_again_until_it_is_said_nowhere() {
    let (mut cx, _view, _writer) = written_where(Some(KEY_OF_IT));
    let (first, mut telling) = Telling::begin(KEY_OF_IT, &begun());
    comes(&mut cx, LaneHeard::Opened);
    let whole = [first, telling.say(&begins("On Friday"))].concat();
    says(&mut cx, &whole);
    let lane = cx.host().stream::<FollowLane>();
    lane.end_refused(refusal::LANE_BROKEN, "the stream broke");
    let _ = cx.host().feeds::<FollowLane>();
    cx.run_until_parked();
    for height in [1, 2] {
        cx.host().stream::<ChainHeads>().send(Head {
            height,
            ..Head::default()
        });
        cx.run_until_parked();
    }
    assert_eq!(cx.host().requests::<FollowLane>().len(), 2);
    assert!(cx.has_text("On Friday"), "{:?}", cx.texts());

    ada_answers_sealed(&cx, None);
    cx.host().stand::<sealed_talk_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(!cx.host().stream::<FollowLane>().subscribed());
    assert!(cx.has_text("On Friday"), "its message is still to come");
}
