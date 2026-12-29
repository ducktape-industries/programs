// The agent's answer spoken as it is heard being written, beside a chain that has not come to have it.
use abi::open::Open;
use model_wire::forming::line;
use model_wire::{Block as Written, Event};
use view::methods::{FollowLane, LaneHeard};

use super::*;

const REPLY: u64 = 4;

/// What the chain has of the agent's work: the reply it forms, whether its harness is from before it told
/// which, which attempt at it is heard, and its post's call.
#[derive(Clone, Default)]
struct Chain {
    forms: Rc<Cell<Option<u64>>>,
    is_from_before: Rc<Cell<bool>>,
    attempt: Rc<Cell<u8>>,
    posting: Rc<RefCell<Option<harness::CallState>>>,
}

fn answers_the(cx: &mut TestAppContext, chain: &Chain) {
    chain.forms.set(Some(REPLY));
    let chain = chain.clone();
    cx.host().handle::<Asked<harness::Harness>>(move |query| {
        Ok(match query {
            harness::Query::Call { .. } => match chain.posting.borrow().clone() {
                Some(state) => posting(state),
                None => harness::Reply::Call(None),
            },
            harness::Query::ReplyForming { .. } if chain.is_from_before.get() => {
                return Err(Error::new(abi::reason::INVALID_INPUT, "no query"));
            }
            harness::Query::ReplyForming { .. } => harness::Reply::ReplyForming(chain.forms.get()),
            harness::Query::LiveFeeds { conversations } => {
                let feeds = conversations.iter().filter_map(|conversation| {
                    let reply = chain.forms.get()?;
                    Some(Open::of(&harness::LiveFeed {
                        conversation: *conversation,
                        reply,
                        lane: "model/live-model-feed".into(),
                        node: vec![7; 32],
                        ask: vec![reply as u8, chain.attempt.get()],
                    }))
                });
                harness::Reply::LiveFeeds(feeds.collect())
            }
            query => harnessed(query, &[AGENT], working(Some("forge_log"))),
        })
    });
    live(cx);
    cx.host()
        .stream::<VoiceConnect>()
        .send(VoiceItem::Event(delegated("c1", "Did it ship?")));
    cx.run_until_parked();
}

fn writes(cx: &mut TestAppContext, events: Vec<Event>) {
    let bytes = events.iter().flat_map(line).collect();
    let feed = cx.host().stream::<FollowLane>();
    feed.send(LaneHeard::Bytes(bytes));
    cx.run_until_parked();
}

fn begins(index: u64, call: &str, text: &str) -> Vec<Event> {
    let place = the_calls_place();
    let (program, kind, id) = (place.program, place.kind, place.id);
    let at = format!(r#"{{"program":"{program}","kind":"{kind}","id":"{id}"}}"#);
    let input = format!(r#"{{"at":{{"resource":{at}}},"reply_to":5,"text":"{text}"#);
    let block = Written::ToolUse {
        id: call.into(),
        name: "post".into(),
        input: String::new(),
    };
    vec![Event::Block { index, block }, grows(index, &input)]
}

fn grows(index: u64, text: &str) -> Event {
    let text = text.into();
    Event::Delta { index, text }
}

fn ends(index: u64) -> Vec<Event> {
    vec![grows(index, "\"}"), Event::End { index }]
}

fn words(cx: &TestAppContext) -> Vec<String> {
    let said = spoken(cx).into_iter();
    said.map(|event| {
        let content = event["content"].as_str().unwrap();
        content
            .split_once(": ")
            .expect("the ask to say it")
            .1
            .to_owned()
    })
    .collect()
}

fn problems(cx: &mut TestAppContext, voice: &Entity<Voice>) -> Vec<String> {
    let call = the_call(cx, voice).upgrade().expect("it goes on");
    call.read(|call| {
        let steps = call.talk.rows.iter().map(|row| &row.step);
        steps
            .filter_map(|step| match step {
                crate::talk::Step::Problem { sentence, .. } => Some(sentence.clone()),
                _ => None,
            })
            .collect()
    })
}

#[test]
fn each_sentence_is_spoken_as_it_is_heard_and_the_post_adds_only_the_rest() {
    let mut cx = rigged();
    let chain = Chain::default();
    answers_the(&mut cx, &chain);
    writes(&mut cx, begins(0, "toolu_post", "It shipped"));
    assert!(spoken(&cx).is_empty(), "no sentence is over");
    writes(&mut cx, vec![grows(0, ". Chan")]);
    assert_eq!(words(&cx), ["It shipped."]);
    assert!(cx.has_text("writing: It shipped. Chan"), "{:?}", cx.texts());
    writes(&mut cx, vec![grows(0, "ge 821")]);
    assert_eq!(words(&cx), ["It shipped."]);
    writes(&mut cx, ends(0));
    *chain.posting.borrow_mut() = Some(harness::CallState::Done {
        height: 9,
        failed: false,
    });
    chain.forms.set(None);
    cx.host()
        .handle::<Asked<conversations::Conversations>>(|query| {
            Ok(match query {
                conversations::Query::RepliesBetween { .. } => {
                    let posted = MsgRow {
                        message_id: "harness-1-toolu_post".into(),
                        ..row(9, AGENT, &["It shipped. Change 821"])
                    };
                    conversations::Reply::Thread {
                        root: None,
                        replies: conversations::PageResponse {
                            height: 9,
                            items: vec![posted],
                            next: None,
                        },
                    }
                }
                query => chat_reply(query),
            })
        });
    cx.host().stand::<harness::Harness>().moved();
    cx.host().stand::<conversations::Conversations>().moved();
    cx.run_until_parked();
    assert_eq!(words(&cx), ["It shipped.", "Change 821"]);
}

#[test]
fn a_post_that_broke_off_says_so_and_the_next_one_heard_is_spoken() {
    let next_reply = |chain: &Chain| chain.forms.set(Some(REPLY + 1));
    let another_attempt = |chain: &Chain| chain.attempt.set(1);
    let ways: [fn(&Chain); 2] = [next_reply, another_attempt];
    for begins_again in ways {
        let (mut cx, voice) = rigged_view();
        let chain = Chain::default();
        answers_the(&mut cx, &chain);
        writes(&mut cx, begins(0, "toolu_post", "It shipped. Ch"));
        assert_eq!(words(&cx), ["It shipped."]);
        assert!(problems(&mut cx, &voice).is_empty(), "it may land still");
        begins_again(&chain);
        cx.host().stand::<harness::Harness>().moved();
        cx.run_until_parked();
        writes(&mut cx, begins(0, "toolu_again", "It did. An"));
        assert_eq!(words(&cx), ["It shipped.", "It did."]);
        let told = problems(&mut cx, &voice);
        assert_eq!(told, ["the agent's answer broke off before it was posted"]);
    }
}

#[test]
fn a_post_still_written_did_not_break_off_where_harness_does_not_know_which_reply_forms() {
    let (mut cx, voice) = rigged_view();
    let chain = Chain::default();
    chain.is_from_before.set(true);
    answers_the(&mut cx, &chain);
    writes(&mut cx, begins(0, "toolu_post", "It shipped. Ch"));
    cx.host().stand::<harness::Harness>().moved();
    cx.run_until_parked();
    assert!(problems(&mut cx, &voice).is_empty(), "it is written still");
    writes(&mut cx, vec![grows(0, "ange 821. An")]);
    assert_eq!(words(&cx), ["It shipped.", "Change 821."]);
}

#[test]
fn an_answer_to_another_place_is_not_spoken() {
    let mut cx = rigged();
    let chain = Chain::default();
    answers_the(&mut cx, &chain);
    let elsewhere = begins(0, "toolu_post", "It shipped. Ch");
    let elsewhere = elsewhere.into_iter().map(|event| match event {
        Event::Delta { index, text } => Event::Delta {
            index,
            text: text.replace(r#""reply_to":5"#, r#""reply_to":6"#),
        },
        event => event,
    });
    writes(&mut cx, elsewhere.collect());
    assert!(spoken(&cx).is_empty());
}
