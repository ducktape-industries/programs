//! What becomes of a post somebody read as it was written: told from before the chain has a word of it
//! until it is posted, or is known to become no message.
use super::*;
use crate::{LiveFeed, PostFate, PostHeard};

const BEGINS: &str = r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Hi"#;
const ENDS: &str = r#" there","ends_turn":true}"#;

fn heard_now(chain: &MockChain, thread: u64) -> LiveFeed {
    let asked = Query::LiveFeeds {
        conversations: vec![thread],
    };
    let Reply::LiveFeeds(feeds) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    feeds[0].read().unwrap()
}

fn heard_at(feed: &LiveFeed, call: &str) -> PostHeard {
    PostHeard {
        message: format!("harness-{}-{call}", feed.conversation),
        feed: Some(feed.clone()),
    }
}

fn fate(chain: &MockChain, post: &PostHeard) -> PostFate {
    let asked = Query::PostFates {
        posts: vec![post.clone()],
    };
    let Reply::PostFates(fates) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let [fate] = &fates[..] else {
        panic!("one fate for one post: {fates:?}");
    };
    fate.read().unwrap()
}

#[test]
fn a_post_heard_forms_until_it_is_posted_and_is_posted_ever_after() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let feed = heard_now(chain, thread);
    let post = heard_at(&feed, "toolu_p");
    assert_eq!(fate(chain, &post), PostFate::Forms, "no word of it landed");
    let events = post_events("toolu_p", &[BEGINS, ENDS]);
    from(chain, &request, &events, 0);
    end(chain, &request, events.len() as u64);
    assert!(message(chain, &post.message).is_none());
    assert_eq!(
        fate(chain, &post),
        PostFate::Forms,
        "its call is yet to run"
    );
    ran(chain, "toolu_p");
    assert!(message(chain, &post.message).is_some());
    let drafted = PostHeard {
        feed: None,
        ..post.clone()
    };
    for post in [&post, &drafted] {
        assert_eq!(fate(chain, post), PostFate::Posted);
    }
    let reply = feed.reply + 1;
    let ahead = LiveFeed { reply, ..feed };
    assert_eq!(
        fate(chain, &heard_at(&ahead, "toolu_q")),
        PostFate::Forms,
        "this node is yet to come to that reply"
    );
}

#[test]
fn a_post_its_place_refuses_failed() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let post = heard_at(&heard_now(chain, thread), "toolu_p");
    let nowhere = BEGINS.replace("general", "nowhere");
    let events = post_events("toolu_p", &[&nowhere, ENDS]);
    from(chain, &request, &events, 0);
    end(chain, &request, events.len() as u64);
    ran(chain, "toolu_p");
    assert_eq!(fate(chain, &post), PostFate::Failed);
}

#[test]
fn a_post_for_a_room_another_talks_in_shows_nowhere_and_is_withdrawn_once_that_one_has_its_words() {
    use super::super::super::places::{channel, opened_at};
    let world = world();
    let chain = &world.chain;
    asked(&world);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    world.post(ADA, "ops", "o1", &world.asks("tell general"));
    chain.at(5, 0);
    let (request, _) = open_request(chain);
    let post = heard_at(&heard_now(chain, ops), "toolu_p");
    let events = post_events("toolu_p", &[BEGINS, ENDS]);
    through(chain, &request, &events, 5);
    assert!(drafted(chain).is_empty(), "another says it there");
    from(chain, &request, &events, 5);
    end(chain, &request, events.len() as u64);
    chain.at(6, 0);
    let_call_run(chain, "toolu_p");
    assert!(message(chain, &post.message).is_none());
    assert_eq!(fate(chain, &post), PostFate::Withdrawn);
}

#[test]
fn a_post_taken_back_with_the_reply_that_made_it_is_withdrawn() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let post = heard_at(&heard_now(chain, thread), "toolu_a");
    let first = post_events("toolu_a", &[BEGINS, ENDS]);
    through(chain, &request, &first, 7);
    ran(chain, "toolu_a");
    assert_eq!(fate(chain, &post), PostFate::Posted);
    let second = [
        vec![began(), writes(0, "Done."), stops(0)],
        ended("end_turn").to_vec(),
    ]
    .concat();
    from(chain, &request, &second, 0);
    end(chain, &request, second.len() as u64);
    assert!(message(chain, &post.message).unwrap().deleted);
    assert_eq!(fate(chain, &post), PostFate::Withdrawn);
}

#[test]
fn a_post_whose_reply_breaks_or_is_closed_before_it_is_whole_broke_off() {
    for closes in [false, true] {
        let world = world();
        let chain = &world.chain;
        let (thread, request) = asked(&world);
        let post = heard_at(&heard_now(chain, thread), "toolu_p");
        let mut events = post_events("toolu_p", &[BEGINS, ENDS]);
        through(chain, &request, &events, 5);
        assert_eq!(fate(chain, &post), PostFate::Forms);
        match closes {
            true => {
                let close = Op::Close { thread };
                chain.submit(signed(ADA), PROGRAM, &close).unwrap();
            }
            false => {
                events[5] = b"event: content_block_delta\r\ndata: not json".to_vec();
                stream(chain, &request, &events, &[5, 6, 7]);
                end(chain, &request, 8);
            }
        }
        assert_eq!(fate(chain, &post), PostFate::BrokeOff, "closes: {closes}");
    }
}

#[test]
fn a_post_of_a_reply_that_lands_anew_forms_still_and_one_of_the_attempt_before_broke_off() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    through(chain, &request, &two_calls(), FIRST_CALL_WHOLE);
    ran(chain, "toolu_a");
    let feed = heard_now(chain, thread);
    let post = heard_at(&feed, "toolu_p");
    let again = [
        began(),
        calls(0, "toolu_c", "chat_channels"),
        input(0, "{}"),
        stops(0),
    ];
    through(chain, &request, &again, again.len());
    assert_eq!(heard_now(chain, thread).reply, feed.reply + 1);
    assert_eq!(fate(chain, &post), PostFate::Forms);
    let ask = Vec::new();
    let before = LiveFeed { ask, ..feed };
    assert_eq!(
        fate(chain, &heard_at(&before, "toolu_p")),
        PostFate::BrokeOff
    );
}

/// The first words of a light agent that was asked for lunch, and the model call that writes them.
fn writes_lightly(world: &World) -> (u64, Called, PostHeard) {
    super::super::super::light::starts_light(world, &["network_accounts"]);
    super::super::super::public_activity::bind(world);
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "when is lunch?", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    through(chain, &request, &says_noon(), 3);
    let [told] = drafted(chain).try_into().unwrap();
    assert!(told.may_give_way.0, "what comes behind it is not known yet");
    let post = PostHeard {
        message: told.message,
        feed: None,
    };
    assert_eq!(fate(chain, &post), PostFate::Forms);
    (thread, request, post)
}

fn says_noon() -> Vec<Vec<u8>> {
    vec![began(), writes(0, "At noon."), stops(0)]
}

#[test]
fn a_light_agents_text_forms_until_it_is_posted() {
    let world = world();
    let chain = &world.chain;
    let (thread, request, post) = writes_lightly(&world);
    let events = [says_noon(), ended("end_turn").to_vec()].concat();
    from(chain, &request, &events, 3);
    end(chain, &request, events.len() as u64);
    assert_eq!(fate(chain, &post), PostFate::Forms);
    let answer = super::super::super::light::posted(chain, thread, 4);
    assert_eq!(answer.message_id, post.message);
    assert_eq!(fate(chain, &post), PostFate::Posted);
}

#[test]
fn a_light_agents_text_stands_through_the_call_behind_it_until_its_next_words() {
    let world = world();
    let chain = &world.chain;
    let (_, request, post) = writes_lightly(&world);
    let call = vec![
        calls(1, "toolu_c", "network_accounts"),
        input(1, "{}"),
        stops(1),
    ];
    let events = [says_noon(), call, ended("tool_use").to_vec()].concat();
    from(chain, &request, &events, 3);
    assert_eq!(fate(chain, &post), PostFate::Forms);
    end(chain, &request, events.len() as u64);
    ran(chain, "toolu_c");
    assert_eq!(fate(chain, &post), PostFate::Forms, "it is asked again");
    chain.at(5, 0);
    let (next, _) = open_request(chain);
    through(chain, &next, &says_noon(), 3);
    assert_eq!(fate(chain, &post), PostFate::BrokeOff);
}

#[test]
fn a_light_agents_text_stands_while_its_reply_is_begun_anew() {
    let world = world();
    let chain = &world.chain;
    let (_, request, post) = writes_lightly(&world);
    chain.at(4, 0);
    through(chain, &request, &says_noon(), 1);
    assert_eq!(fate(chain, &post), PostFate::Forms);
    from(chain, &request, &says_noon(), 1);
    assert_eq!(fate(chain, &post), PostFate::BrokeOff);
}

#[test]
fn a_light_agents_text_stands_while_its_broken_reply_is_asked_for_again() {
    let world = world();
    let chain = &world.chain;
    let (thread, request, post) = writes_lightly(&world);
    let broke = NodeSaid::End {
        id: request.id,
        events: 3,
        end: model::End::Cut("connection error: timed out".into()),
    };
    node(chain, broke).unwrap();
    assert_eq!(fate(chain, &post), PostFate::Forms, "it is asked again");
    let left = draft_of(chain, thread).expect("its words stand");
    assert_eq!(
        (left.message, left.text),
        (post.message.clone(), "At noon.".into())
    );
    chain.at(5, 0);
    let (next, _) = open_request(chain);
    assert_eq!(fate(chain, &post), PostFate::Forms);
    through(chain, &next, &says_noon(), 3);
    assert_eq!(fate(chain, &post), PostFate::BrokeOff);
}
