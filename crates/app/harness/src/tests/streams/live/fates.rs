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

#[test]
fn a_light_agents_text_forms_until_it_is_posted_and_broke_off_where_a_call_follows_it() {
    for calls_a_tool in [false, true] {
        let world = world();
        super::super::super::light::starts_light(&world, &["chat_channels"]);
        super::super::super::public_activity::bind(&world);
        let chain = &world.chain;
        let thread = world.opened_owing("m1", "when is lunch?", Some(WINDOW));
        chain.at(3, 0);
        let (request, _) = open_request(chain);
        let mut events = vec![began(), writes(0, "At noon."), stops(0)];
        events.extend(match calls_a_tool {
            true => vec![calls(1, "toolu_c", "chat_channels")],
            false => ended("end_turn").to_vec(),
        });
        through(chain, &request, &events, 3);
        let [told] = drafted(chain).try_into().unwrap();
        let post = PostHeard {
            message: told.message,
            feed: None,
        };
        assert_eq!(fate(chain, &post), PostFate::Forms);
        from(chain, &request, &events, 3);
        let becomes = match calls_a_tool {
            true => PostFate::BrokeOff,
            false => {
                end(chain, &request, events.len() as u64);
                assert_eq!(fate(chain, &post), PostFate::Forms);
                super::super::super::light::posted(chain, thread, 4);
                PostFate::Posted
            }
        };
        assert_eq!(fate(chain, &post), becomes);
    }
}
