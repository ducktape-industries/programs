use super::places::{channel, opened_at};
use super::schedule::{refused, schemed, succeeded, turn};
use super::*;

fn room(channel: &str) -> Place {
    Place::Channel {
        channel: channel.into(),
    }
}

fn covers(world: &World, by: &str, place: Place, covered: bool) -> Result<Vec<u8>, Error> {
    let op = Op::Covers {
        resource: chat::room(by),
        place,
        covered,
    };
    let its_own = ::program::Origin::Program(chat::PROGRAM.into());
    world.chain.submit(its_own, PROGRAM, &op)
}

fn heard(chain: &MockChain, thread: u64, words: &str) -> bool {
    (frames(chain, thread).into_iter())
        .chain(held(chain, thread))
        .any(|body| body.text().contains(words))
}

fn greeted(world: &World) {
    world.opened("m1", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    let words = json!([{ "type": "text", "text": "Hi." }]);
    model_says(&world.chain, words, "end_turn");
}

fn reply(world: &World, channel: &str, id: &str, root: u64, text: &str) {
    let op = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room(channel), Some(root)),
        message_id: id.into(),
        blocks: ::conversations::parse_message(&format!("<@{}> {text}", world.agent)),
        in_timeline: false,
    };
    let chain = &world.chain;
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &op)
        .unwrap();
}

fn notice_of(world: &World, at: &str, id: &str, link: Option<String>, detail: &str) {
    let op = ::conversations::Op::Notify {
        at: ::conversations::Address::of(chat::room(at)),
        message_id: id.into(),
        notice: ::conversations::Notice {
            kind: "task".into(),
            group: id.into(),
            subject: "a task".into(),
            link,
            status: ::conversations::message::Status::Note,
            detail: detail.into(),
            concerns: vec![world.agent],
        },
        by: None,
        text: None,
    };
    let chain = &world.chain;
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &op)
        .unwrap();
}

fn message_link(channel: &str, seq: u64) -> String {
    let chain = ducklink::ChainId::of("testnet", &[7; 32]).unwrap();
    let at = ::conversations::Address::of(chat::room(channel));
    let tail = ::conversations::link::path(&at, Some(seq));
    let link = ducklink::Link::new(chain, ::conversations::PROGRAM, tail).unwrap();
    link.to_string()
}

#[test]
fn only_a_resources_own_program_says_what_it_covers_and_saying_it_again_changes_nothing() {
    let world = schemed();
    let chain = &world.chain;
    let op = Op::Covers {
        resource: chat::room("task"),
        place: room("eng"),
        covered: true,
    };
    let refused = chain.submit(signed(ADA), PROGRAM, &op).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    let rows = || {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        let by = room("task").key();
        let covers = crate::covers::COVERS;
        let covered = crate::covers::COVERED;
        let at = covered
            .scan(&ctx, covered.prefix_of(&room("eng").key()))
            .unwrap();
        (
            covers.scan(&ctx, covers.prefix_of(&by)).unwrap().len(),
            at.len(),
        )
    };
    assert_eq!(rows(), (0, 0));
    covers(&world, "task", room("eng"), true).unwrap();
    covers(&world, "task", room("eng"), true).unwrap();
    assert_eq!(rows(), (1, 1));
    covers(&world, "task", room("eng"), false).unwrap();
    covers(&world, "task", room("eng"), false).unwrap();
    assert_eq!(rows(), (0, 0));
}

#[test]
fn a_covered_place_is_heard_by_the_conversation_bound_to_its_resource_after_a_closer_binding() {
    let world = schemed();
    let chain = &world.chain;
    greeted(&world);
    channel(&world, "task");
    channel(&world, "eng");
    let task = opened_at(&world, "task");
    covers(&world, "task", room("eng"), true).unwrap();
    let said = format!("<@{}> a review in eng", world.agent);
    world.post(ADA, "eng", "e1", &said);
    assert!(heard(chain, task, "a review in eng"));
    let eng = opened_at(&world, "eng");
    let said = format!("<@{}> eng has its own", world.agent);
    world.post(ADA, "eng", "e2", &said);
    assert!(
        heard(chain, eng, "eng has its own"),
        "a binding of the place wins a tie"
    );
    assert!(!heard(chain, task, "eng has its own"));
    let thread = Place::Thread {
        channel: "eng".into(),
        root: 1,
    };
    covers(&world, "task", thread, true).unwrap();
    reply(&world, "eng", "e3", 1, "in the review's thread");
    assert!(
        heard(chain, task, "in the review's thread"),
        "a covered thread is closer"
    );
    assert!(!heard(chain, eng, "in the review's thread"));
}

#[test]
fn a_conversation_posts_where_its_resource_covers_even_where_another_is_bound_and_nowhere_else() {
    let world = schemed();
    let chain = &world.chain;
    greeted(&world);
    channel(&world, "task");
    channel(&world, "eng");
    channel(&world, "ops");
    opened_at(&world, "eng");
    let task = opened_at(&world, "task");
    covers(&world, "task", room("eng"), true).unwrap();
    let ask = format!("<@{}> answer in eng", world.agent);
    world.post(ADA, "task", "t1", &ask);
    let post = |id: &str, channel: &str| {
        let at = json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": channel }, "anchor": [] });
        let op = json!({ "post_text": { "at": at, "message_id": id, "text": "done" } });
        json!({ "program": ::conversations::PROGRAM, "op": op })
    };
    turn(&world, 4, &[("p1", "network_call", post("x1", "eng"))]);
    succeeded(chain, task, "p1");
    turn(&world, 6, &[("p2", "network_call", post("x2", "ops"))]);
    let words = refused(chain, task, "p2");
    assert!(words.contains("not in chat channel ops"), "{words}");
}

#[test]
fn a_message_heard_through_coverage_and_the_notice_naming_it_reach_the_conversation_once() {
    let world = schemed();
    let chain = &world.chain;
    greeted(&world);
    channel(&world, "task");
    channel(&world, "eng");
    channel(&world, "ops");
    let task = opened_at(&world, "task");
    covers(&world, "task", room("eng"), true).unwrap();
    world.post(ADA, "eng", "e1", &format!("<@{}> a review", world.agent));
    assert!(heard(chain, task, "a review"));
    let told = Some(message_link("eng", 1));
    notice_of(&world, "task", "n1", told, "told of the review again");
    assert!(!heard(chain, task, "told of the review again"));
    world.post(ADA, "ops", "o1", &format!("<@{}> elsewhere", world.agent));
    let told = Some(message_link("ops", 1));
    notice_of(&world, "task", "n2", told, "told of ops");
    assert!(
        heard(chain, task, "told of ops"),
        "ops is not covered: its notice is told"
    );
    notice_of(&world, "task", "n3", None, "a step");
    assert!(
        heard(chain, task, "a step"),
        "a task's own notice wakes its conversation"
    );
}

#[test]
fn a_notice_naming_a_message_the_agent_reads_brings_that_message_with_it() {
    let world = schemed();
    let chain = &world.chain;
    greeted(&world);
    channel(&world, "task");
    channel(&world, "ops");
    let task = opened_at(&world, "task");
    let said = format!("<@{}> the release is out", world.agent);
    world.post(ADA, "ops", "o1", &said);
    assert!(!heard(chain, task, "the release is out"));
    let told = Some(message_link("ops", 1));
    notice_of(&world, "task", "n1", told, "new message");
    assert!(heard(chain, task, "the release is out"));
    notice_of(&world, "task", "n2", None, "a step alone");
    assert!(heard(chain, task, "a step alone"));
}

#[test]
fn a_part_of_a_resource_is_heard_where_the_whole_resource_is() {
    let pages = ::conversations::Resource::new("ducktape-industries/pages", "page", "17");
    let block = ::conversations::Part::new("block", "5");
    let at_block = ::conversations::Address::at(pages.clone(), vec![block]);
    let room = Place::of(at_block, None).room();
    let whole = Place::Resource {
        resource: pages,
        root: None,
    };
    let places = crate::agents::places_of(&room, Some(4)).unwrap();
    assert_eq!(places.len(), 3);
    assert_eq!(places[2], whole.key());
    assert_eq!(Place::at(&room, Some(4)).unwrap().whole(), whole);
    let in_chat = crate::agents::places_of("eng", Some(4)).unwrap();
    assert_eq!(in_chat, ["chat/eng/4".to_owned(), "chat/eng".to_owned()]);
}

fn edit(world: &World, channel: &str, seq: u64, text: &str) {
    let edit = ::conversations::Op::Edit {
        resource: chat::room(channel),
        seq,
        blocks: ::conversations::parse_message(text),
        base_rev: None,
    };
    let chain = &world.chain;
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &edit)
        .unwrap();
}

#[test]
fn a_covered_message_edited_wakes_no_one_and_only_its_notice_pairs_with_it() {
    let world = schemed();
    let chain = &world.chain;
    greeted(&world);
    channel(&world, "task");
    channel(&world, "eng");
    let task = opened_at(&world, "task");
    covers(&world, "task", room("eng"), true).unwrap();
    world.post(ADA, "eng", "e1", &format!("<@{}> a review", world.agent));
    assert!(heard(chain, task, "a review"));
    edit(&world, "eng", 1, "a review, for no one yet");
    let again = format!("<@{}> a review, yours again", world.agent);
    edit(&world, "eng", 1, &again);
    assert!(
        !heard(chain, task, "yours again"),
        "an edit passes no new turn"
    );
    let told = Some(message_link("eng", 1));
    notice_of(&world, "task", "n1", told, "told of the review again");
    assert!(!heard(chain, task, "told of the review again"));
}

#[test]
fn a_turn_heard_through_coverage_works_where_it_was_heard() {
    let world = schemed();
    let chain = &world.chain;
    greeted(&world);
    channel(&world, "task");
    channel(&world, "eng");
    let task = opened_at(&world, "task");
    covers(&world, "task", room("eng"), true).unwrap();
    let said = format!("<@{}> a review in eng", world.agent);
    world.post(ADA, "eng", "e1", &said);
    assert!(heard(chain, task, "a review in eng"));
    chain.at(4, 0);
    let working = |channel: &str| {
        let asked = Query::Working {
            at: ::conversations::Address::of(chat::room(channel)),
            page: PageRequest::first(10),
        };
        let Reply::Working(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("a page of work")
        };
        page.items
    };
    let [work] = &working("eng")[..] else {
        panic!("the turn works where it was heard: {:?}", working("eng"));
    };
    assert_eq!(work.conversation, task);
    assert_eq!(work.place.room(), "eng");
}
