//! What an agent hears of a room is its choice there in chat: every message, only what is meant for it
//! (mentions, and a thread reply that answers it), which is its default too, or off. A direct message
//! always reaches it, and nothing it chose not to hear reaches a conversation of it or the model.
use super::*;

const PLAIN: &str = "plain words";
const MENTIONED: &str = "mentioned words";
const THREADED: &str = "threaded words";

#[derive(Clone, Copy, Debug)]
enum Choice {
    Every,
    Default,
    Mentions,
    Off,
}

fn choose(world: &World, channel: &str, choice: Choice) {
    let account = world.agent;
    let choose = |listening, notices| ::conversations::Op::ChooseForMany {
        accounts: vec![account],
        resource: chat::room(channel),
        listening,
        notices,
    };
    let cut = |notices| choose(false, notices);
    let op = match choice {
        Choice::Every => choose(true, None),
        Choice::Default => cut(None),
        Choice::Mentions => cut(Some(::conversations::Notices::Mentions)),
        Choice::Off => cut(Some(::conversations::Notices::Off)),
    };
    world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &op)
        .unwrap();
}

fn bodies(world: &World) -> Vec<Body> {
    let chain = &world.chain;
    let threads = world.threads().into_iter();
    threads
        .flat_map(|row| frames(chain, row.id).into_iter().chain(held(chain, row.id)))
        .collect()
}

fn posts(world: &World) -> Vec<String> {
    let posts = bodies(world).into_iter();
    posts
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn told(world: &World) -> Vec<String> {
    let told = bodies(world).into_iter();
    told.filter_map(|body| match body {
        #[allow(deprecated)]
        Body::Light { text, .. } => Some(text),
        body if body.heard_input() => Some(body.text()),
        _ => None,
    })
    .collect()
}

fn talk(world: &World, choice: Choice) {
    let chain = &world.chain;
    world.opened("m0", "start a thread", Some(WINDOW));
    chain.at(3, 0);
    let answer = json!({ "at": room_at("general"), "text": "on it", "reply_to": 1 });
    model_says(
        chain,
        json!([tool_use("toolu_a", "post", answer)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    assert!(called(chain).is_empty());
    choose(world, "general", choice);
    world.post(ADA, "general", "p1", PLAIN);
    let mention = format!("<@{}> {MENTIONED}", world.agent);
    world.post(ADA, "general", "m1", &mention);
    replies(world, 1, "t1", THREADED);
}

fn replies(world: &World, root: u64, id: &str, words: &str) {
    let reply = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), Some(root)),
        message_id: id.into(),
        blocks: ::conversations::parse_message(words),
        in_timeline: false,
    };
    world
        .chain
        .submit(signed(BO), ::conversations::PROGRAM, &reply)
        .unwrap();
}

/// The agent's own message at the room's top level, by its seq.
fn thread_of_its_own(world: &World) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("m0", "start a thread", Some(WINDOW));
    chain.at(3, 0);
    let own = json!({ "at": room_at("general"), "text": "a thread of my own" });
    model_says(chain, json!([tool_use("toolu_a", "post", own)]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    let asked = ::conversations::Query::MessageById {
        message_id: format!("harness-{thread}-toolu_a"),
    };
    let ::conversations::Reply::Message(Some(root)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    root.seq
}

#[test]
fn each_choice_delivers_what_it_names_and_nothing_else_reaches_the_model() {
    let table = [
        (Choice::Every, [true, true, true]),
        (Choice::Default, [false, true, true]),
        (Choice::Mentions, [false, true, true]),
        (Choice::Off, [false, false, false]),
    ];
    let words = [PLAIN, MENTIONED, THREADED];
    for (choice, delivered) in table {
        let world = world();
        let chain = &world.chain;
        talk(&world, choice);
        let heard = told(&world);
        for (words, delivered) in words.into_iter().zip(delivered) {
            let times = heard.iter().filter(|text| text.ends_with(words)).count();
            assert_eq!(
                times,
                usize::from(delivered),
                "{choice:?} {words}: {heard:?}"
            );
        }
        if !delivered.contains(&true) {
            assert!(called(chain).is_empty(), "{choice:?} asks nothing");
            continue;
        }
        let (request, _) = open_request(chain);
        let sent = provider_body(chain, &request).to_string();
        for (words, delivered) in words.into_iter().zip(delivered) {
            let reached = sent.contains(words);
            assert!(
                delivered || !reached,
                "{choice:?}: {words} reached the model"
            );
        }
        let first = match choice {
            Choice::Every => PLAIN,
            Choice::Default | Choice::Mentions | Choice::Off => MENTIONED,
        };
        assert!(sent.contains(first), "{choice:?}: {sent}");
    }
}

#[test]
fn a_persons_reply_in_the_agents_own_thread_wakes_it_as_a_post() {
    let world = world();
    let chain = &world.chain;
    let root = thread_of_its_own(&world);
    choose(&world, "general", Choice::Default);
    replies(&world, root, "t1", THREADED);
    let as_a_post = bodies(&world)
        .into_iter()
        .any(|body| body.heard_input() && body.text().ends_with(THREADED));
    assert!(as_a_post, "it arrives as a post");
    assert_eq!(called(chain).len(), 1, "and starts a turn");
}

#[test]
fn an_agent_that_stopped_listening_hears_each_untagged_answer_in_its_own_thread() {
    let world = world();
    let root = thread_of_its_own(&world);
    choose(&world, "general", Choice::Every);
    choose(&world, "general", Choice::Mentions);
    replies(&world, root, "t1", THREADED);
    assert_eq!(called(&world.chain).len(), 1, "the first starts a turn");
    replies(&world, root, "t2", "and one more after it");
    world.post(ADA, "general", "p1", PLAIN);
    let heard = posts(&world);
    let times = |words: &str| heard.iter().filter(|text| text.ends_with(words)).count();
    assert_eq!(times(THREADED), 1, "{heard:?}");
    assert_eq!(times("and one more after it"), 1, "{heard:?}");
    assert_eq!(times(PLAIN), 0, "the room's top level: {heard:?}");
}

fn direct_room(world: &World) -> String {
    let dm = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "us".into(),
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &dm).unwrap();
    chat::dm_channel_id(world.ada, world.agent)
}

#[test]
fn a_direct_message_reaches_the_agent_whatever_it_chose_in_that_room() {
    for choice in [Choice::Mentions, Choice::Off] {
        let world = world();
        let room = direct_room(&world);
        choose(&world, &room, choice);
        world.post(ADA, &room, "d1", "a direct word");
        let heard = posts(&world);
        let [direct] = &heard[..] else {
            panic!("{heard:?}")
        };
        assert!(direct.ends_with("a direct word"), "{direct}");
        assert_eq!(called(&world.chain).len(), 1, "and starts a turn");
    }
}

#[test]
fn a_direct_message_reaches_the_agent_whatever_its_other_rooms_say() {
    let world = world();
    let room = direct_room(&world);
    choose(&world, "general", Choice::Off);
    let mention = format!("<@{}> {MENTIONED}", world.agent);
    world.post(ADA, "general", "m1", &mention);
    world.post(BO, "general", "b1", &mention);
    assert!(world.threads().is_empty(), "nothing of an off room");
    world.post(ADA, &room, "d1", "a direct word");
    let heard = posts(&world);
    let [direct] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert!(direct.ends_with("a direct word"), "{direct}");
    let noticed = bodies(&world).into_iter();
    let noticed: Vec<Body> = noticed
        .filter(|body| matches!(body, Body::Notice { .. }))
        .collect();
    assert!(noticed.is_empty(), "{noticed:?}");
}

#[test]
fn a_new_agent_answers_a_stranger_and_a_list_narrows_it() {
    let world = world();
    let chain = &world.chain;
    let mention = format!("<@{}> {MENTIONED}", world.agent);
    world.post(BO, "general", "b1", &mention);
    let heard = posts(&world);
    let [from_bo] = &heard[..] else {
        panic!("{heard:?}")
    };
    let bo = format!(
        "heard owed=1 from=\"Bo (account {})\" why=mention ",
        world.bo
    );
    assert!(from_bo.starts_with(&bo), "{from_bo}");
    assert_eq!(
        called(chain).len(),
        1,
        "a stranger's mention asks the model"
    );

    manager_only(&world);
    world.post(BO, "general", "b2", &format!("<@{}> again", world.agent));
    assert_eq!(posts(&world).len(), 1, "a list narrows it");
    let noticed: Vec<Body> = bodies(&world)
        .into_iter()
        .filter(|body| matches!(body, Body::Notice { .. }))
        .collect();
    let [Body::Notice { text }] = &noticed[..] else {
        panic!("{noticed:?}")
    };
    assert!(text.starts_with("dropped a mention from account"), "{text}");
}

#[test]
fn a_notice_reaches_the_agent_its_text_tags_at_once_and_never_one_that_only_listens() {
    let world = world();
    let chain = &world.chain;
    choose(&world, "general", Choice::Every);
    let notify = |id: &str, concerns: Vec<u64>| ::conversations::Op::Notify {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: id.into(),
        notice: ::conversations::Notice {
            kind: "pod".into(),
            group: id.into(),
            subject: format!("pod {id}"),
            link: None,
            status: ::conversations::message::Status::Failed,
            detail: "exit code 1".into(),
            concerns: concerns.clone(),
        },
        by: None,
        text: Some(format!("<@{}>", concerns[0])),
    };
    let theirs = notify("theirs", vec![world.ada]);
    chain
        .submit(signed(BO), ::conversations::PROGRAM, &theirs)
        .unwrap();
    assert!(
        posts(&world).is_empty(),
        "a listener is told nothing of a notice for another"
    );
    let mine = notify("mine", vec![world.agent]);
    chain
        .submit(signed(BO), ::conversations::PROGRAM, &mine)
        .unwrap();
    let heard = posts(&world);
    let [notice] = &heard[..] else {
        panic!("{heard:?}")
    };
    let from = format!("heard from=\"Bo (account {})\" why=notice ", world.bo);
    assert!(notice.starts_with(&from), "{notice}");
    assert!(notice.contains("pod mine failed — exit code 1"), "{notice}");
    assert_eq!(called(chain).len(), 1, "a notice asks the model at once");
}

#[test]
fn a_mention_it_does_not_answer_is_told_to_its_author_in_the_thread() {
    let world = world();
    let chain = &world.chain;
    manager_only(&world);
    world.post(
        BO,
        "general",
        "b1",
        &format!("<@{}> take this", world.agent),
    );
    assert!(
        posts(&world).is_empty(),
        "the mention reaches no conversation"
    );
    assert!(called(chain).is_empty(), "a dropped mention asks no model");
    let by_id = |message_id: &str| {
        let asked = ::conversations::Query::MessageById {
            message_id: message_id.into(),
        };
        match chain.query(::conversations::PROGRAM, &asked).unwrap() {
            ::conversations::Reply::Message(Some(row)) => row,
            other => panic!("{other:?}"),
        }
    };
    let mention = by_id("b1");
    let told = by_id(&format!("undelivered-{}-b1", world.agent));
    assert_eq!(told.author, Principal::Account(world.agent));
    assert_eq!(told.thread, Some(mention.seq));
    assert!(
        told.text.contains("doesn't take messages from you"),
        "{}",
        told.text
    );
    let noticed: Vec<Body> = bodies(&world)
        .into_iter()
        .filter(|body| matches!(body, Body::Notice { .. }))
        .collect();
    let [Body::Notice { text }] = &noticed[..] else {
        panic!("{noticed:?}")
    };
    assert!(
        text.ends_with("this agent doesn't answer it (identity: Refuses)"),
        "{text}"
    );
}

#[test]
fn a_mention_it_does_not_answer_leaves_what_it_owes_in_that_thread_owed() {
    let world = world();
    let chain = &world.chain;
    world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    manager_only(&world);
    let asks = format!("<@{}> and mine", world.agent);
    super::handoff::said_in_thread(&world, BO, 1, "b1", &asks);
    let asked = ::conversations::Query::MessageById {
        message_id: format!("undelivered-{}-b1", world.agent),
    };
    let told = chain.query(::conversations::PROGRAM, &asked).unwrap();
    assert!(
        matches!(&told, ::conversations::Reply::Message(Some(row)) if row.thread == Some(1)),
        "{told:?}"
    );
    assert_eq!(owed_lines(chain, world.agent), lines);
}

#[test]
fn a_drop_whose_author_notice_chat_refuses_keeps_its_notice_and_says_the_author_was_not_told() {
    let world = world();
    let chain = &world.chain;
    manager_only(&world);
    let create = chat::Op::CreateChannel {
        channel_id: "closed".into(),
        name: "closed".into(),
        post_policy: chat::PostPolicy::MembersOnly,
    };
    chain.submit(signed(BO), chat::PROGRAM, &create).unwrap();
    world.post(BO, "closed", "c1", &format!("<@{}> take this", world.agent));
    assert!(
        posts(&world).is_empty(),
        "the mention reaches no conversation"
    );
    let asked = ::conversations::Query::MessageById {
        message_id: format!("undelivered-{}-c1", world.agent),
    };
    let unposted = chain.query(::conversations::PROGRAM, &asked).unwrap();
    assert!(
        matches!(unposted, ::conversations::Reply::Message(None)),
        "{unposted:?}"
    );
    let noticed: Vec<String> = bodies(&world)
        .into_iter()
        .filter_map(|body| match body {
            Body::Notice { text } => Some(text),
            _ => None,
        })
        .collect();
    let [dropped, untold] = &noticed[..] else {
        panic!("{noticed:?}")
    };
    assert!(
        dropped.starts_with("dropped a mention from account"),
        "{dropped}"
    );
    assert!(
        untold.starts_with("the author of chat message c1 could not be told"),
        "{untold}"
    );
}
