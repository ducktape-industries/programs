//! A resource whose program takes a place in for it: whoever is bound to the resource whole hears and
//! speaks there, after one bound to the place itself, and hears a message there once. A room where
//! people talk is taken in for none.
use super::places::{agents_room, channel};
use super::schedule::{refused, schemed_and_linked, succeeded, turn};
use super::*;
use ::program::{Program, QueryCtx};
use resource_trait::{Access, Address, Described, Hearing, Level, Resource, Resources, What};
use store::Item;

pub(super) const WORK: &str = "work";
/// Kinds of a thing whose id begins with the number of the agent it is with.
const TALK: &str = "talk";
const DIRECT: &str = "direct";
const TAKES: Item<Vec<(Address, Resource)>> = Item::new("takes");

pub(super) struct Work;

impl Program for Work {
    const NAME: &'static str = WORK;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Work: resource_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Resources for Work {
    fn access(_: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        let with = id.split('-').next().and_then(|with| with.parse().ok());
        let hearing = with.map(|agent| Hearing {
            owner: Some(agent),
            level: Level::All,
        });
        Ok(Some(match kind {
            TALK | DIRECT => Access {
                hearing,
                apart: kind == TALK,
                ..Access::OPEN
            },
            _ => Access::OPEN,
        }))
    }

    fn describe(_: &QueryCtx, _: What) -> Result<Option<Described>, Error> {
        Ok(None)
    }

    fn taken_in(ctx: &QueryCtx, at: &[Address]) -> Result<Vec<(Address, Resource)>, Error> {
        let mut takes = TAKES.get(ctx)?.unwrap_or_default();
        takes.retain(|(address, _)| at.contains(address));
        Ok(takes)
    }
}

pub(super) fn job(id: &str) -> Resource {
    Resource::new(WORK, "job", id)
}

/// What a job may take in.
pub(super) fn change(id: &str) -> Resource {
    Resource::new(WORK, "change", id)
}

fn worked() -> World {
    let mut world = schemed_and_linked();
    seat_work(&mut world);
    greeted(&world);
    world
}

pub(super) fn seat_work(world: &mut World) {
    world.chain.seat::<Work>(WORK);
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    crate::covers::GIVERS.insert(&ctx, &WORK.to_owned());
}

pub(super) fn takes_in(world: &World, by: &str, at: Address) {
    let ctx = world.chain.host(WORK).exec(world.chain.env(WORK));
    let mut takes = TAKES.get(&ctx).unwrap().unwrap_or_default();
    takes.push((at, job(by)));
    TAKES.put(&ctx, &takes);
}

pub(super) fn opened_for(world: &World, by: &str) -> u64 {
    opened_on(world, job(by))
}

fn opened_on(world: &World, resource: Resource) -> u64 {
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Resource {
            resource,
            root: None,
        },
    };
    abi::decode(&world.chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap()
}

pub(super) fn asks_at(world: &World, by: &str, id: &str, text: &str) {
    says_at(world, Address::of(job(by)), id, text);
}

fn says_at(world: &World, at: Address, id: &str, text: &str) {
    let op = ::conversations::Op::PostText {
        at,
        message_id: id.into(),
        text: text.into(),
    };
    let chain = &world.chain;
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &op)
        .unwrap();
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

/// Ada asks the agent there, and whoever hears it answers.
fn asked_on(world: &World, resource: Resource, root: Option<u64>, id: &str, text: &str) {
    let at = Address::in_thread(resource, root);
    says_at(world, at, id, &format!("<@{}> {text}", world.agent));
    world.answered();
}

fn notice_of(world: &World, at: &str, id: &str, link: Option<String>, detail: &str) {
    let op = ::conversations::Op::Notify {
        at: Address::of(job(at)),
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

fn message_link(resource: Resource, seq: u64) -> String {
    let chain = ducklink::ChainId::of("net", &[0x11; 32]).unwrap();
    let at = Address::of(resource);
    let tail = ::conversations::link::path(&at, Some(seq));
    let link = ducklink::Link::new(chain, ::conversations::PROGRAM, tail).unwrap();
    link.to_string()
}

fn says_to_the_agent(world: &World, kind: &str, which: &str, text: &str) {
    let with = Resource::new(WORK, kind, &format!("{}-{which}", world.agent));
    let op = ::conversations::Op::PostText {
        at: Address::of(with),
        message_id: text.replace(' ', "-"),
        text: text.into(),
    };
    let to = ::conversations::PROGRAM;
    world.chain.submit(signed(ADA), to, &op).unwrap();
}

#[test]
fn each_talk_with_the_agent_alone_has_a_conversation_of_its_own_from_its_first_words() {
    let world = worked();
    let chain = &world.chain;
    let [canonical] = world.threads().try_into().unwrap();
    says_to_the_agent(&world, DIRECT, "a", "in a direct room");
    assert_eq!(
        world.threads().len(),
        1,
        "a direct room has none of its own"
    );
    assert!(heard(chain, canonical.id, "in a direct room"));

    says_to_the_agent(&world, TALK, "a", "the first question");
    says_to_the_agent(&world, TALK, "b", "another question");
    says_to_the_agent(&world, TALK, "a", "and then");
    let hears = |words: &str| -> Vec<u64> {
        let threads = world.threads().into_iter().map(|row| row.id);
        threads.filter(|id| heard(chain, *id, words)).collect()
    };
    let first = hears("the first question");
    let other = hears("another question");
    assert_eq!((first.len(), other.len()), (1, 1));
    assert_ne!(first, other);
    assert!(!first.contains(&canonical.id) && !other.contains(&canonical.id));
    assert_eq!(hears("and then"), first);
    assert_eq!(world.threads().len(), 3);
}

#[test]
fn a_talk_with_the_agent_alone_outlasts_the_close_of_the_agents_quiet_conversations() {
    let world = worked();
    let chain = &world.chain;
    says_to_the_agent(&world, TALK, "a", "the first question");
    world.answered();
    chain.at(4, 0);
    let words = json!([{ "type": "text", "text": "The first answer." }]);
    model_says(chain, words, "end_turn");
    let mut threads = world.threads().into_iter();
    let talk = threads.find(|row| heard(chain, row.id, "the first question"));
    let talk = talk.unwrap().id;
    let task = opened_for(&world, "task");
    chain.at(20, 0);
    let quiet = Op::CloseQuiet {
        agent: world.agent,
        before: 19,
        limit: 64,
    };
    chain.submit(signed(ADA), PROGRAM, &quiet).unwrap();
    chain.at(24, 0);
    assert!(
        thread_row(chain, talk).rests(),
        "it is as idle as the other"
    );
    let closed = [task, talk].map(|thread| thread_row(chain, thread).closed);
    assert_eq!(closed, [true, false]);
}

#[test]
fn a_quickchat_is_answered_out_of_a_conversation_of_its_own_that_its_two_people_alone_read() {
    let mut world = worked();
    world.chain.seat::<quickchat::Quickchat>(quickchat::PROGRAM);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: quickchat::PROGRAM.into(),
    };
    let registered = abi::kernel::Ask::Identity(register);
    world.chain.kernel(identity::PROGRAM, registered).unwrap();
    let chain = &world.chain;
    let [canonical] = world.threads().try_into().unwrap();
    let asks = |id: &str, words: &str| -> u64 {
        let op = quickchat::Op::Ask {
            agent: world.agent,
            message_id: id.into(),
            blocks: ::conversations::parse_message(words),
        };
        chain.submit(signed(ADA), quickchat::PROGRAM, &op).unwrap();
        let threads = world.threads().into_iter().map(|row| row.id);
        let hears: Vec<u64> = threads.filter(|id| heard(chain, *id, words)).collect();
        let [thread] = hears.try_into().unwrap();
        thread
    };
    let pay = asks("q1", "do I earn too little");
    let harbor = asks("q2", "is the harbor open");
    assert!(pay != harbor && ![pay, harbor].contains(&canonical.id));
    let reads =
        |reader: &[u8]| super::sight::read_by(&world, reader, pay).contains("do I earn too little");
    assert!(reads(ADA));
    assert!(!reads(BO));
}

#[test]
fn a_covered_place_is_heard_by_the_conversation_bound_to_its_resource_after_a_closer_binding() {
    let world = worked();
    let chain = &world.chain;
    let task = opened_for(&world, "task");
    takes_in(&world, "task", Address::of(change("7")));
    asked_on(&world, change("7"), None, "e1", "a review of it");
    assert!(heard(chain, task, "a review of it"));
    let its_own = opened_on(&world, change("7"));
    asked_on(&world, change("7"), None, "e2", "it has its own");
    assert!(
        heard(chain, its_own, "it has its own"),
        "a binding of the place wins a tie"
    );
    assert!(!heard(chain, task, "it has its own"));
    takes_in(&world, "task", Address::in_thread(change("7"), Some(1)));
    asked_on(&world, change("7"), Some(1), "e3", "in the review's thread");
    assert!(
        heard(chain, task, "in the review's thread"),
        "a covered thread is closer"
    );
    assert!(!heard(chain, its_own, "in the review's thread"));
}

#[test]
fn a_room_is_taken_in_where_agents_alone_talk_and_stays_with_whoever_talks_there_where_people_do() {
    let world = worked();
    let chain = &world.chain;
    let [canonical] = world.threads().try_into().unwrap();
    channel(&world, "eng");
    let chief = key_of(agents_room(&world, "yard"));
    let task = opened_for(&world, "task");
    for room in ["eng", "yard"] {
        takes_in(&world, "task", Address::of(chat::room(room)));
    }
    let asks = |key: &[u8], room: &str, text: &str| {
        world.post(key, room, text, &format!("<@{}> {text}", world.agent));
    };
    asks(ADA, "eng", "among-people");
    assert!(heard(chain, canonical.id, "among-people"));
    assert!(!heard(chain, task, "among-people"));
    asks(&chief, "yard", "among-agents");
    assert!(heard(chain, task, "among-agents"));
    let joins = chat::Op::Join {
        channel_id: "yard".into(),
        joined: true,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &joins).unwrap();
    asks(ADA, "yard", "a-person-came");
    assert!(heard(chain, canonical.id, "a-person-came"));
    assert!(!heard(chain, task, "a-person-came"));
}

#[test]
fn a_conversation_posts_where_its_resource_takes_a_place_in_even_where_another_is_bound_and_nowhere_else()
 {
    let world = worked();
    let chain = &world.chain;
    opened_on(&world, change("7"));
    let task = opened_for(&world, "task");
    takes_in(&world, "task", Address::of(change("7")));
    let ask = format!("<@{}> answer there", world.agent);
    asks_at(&world, "task", "t1", &ask);
    let post = |id: &str, on: &str| {
        let at =
            json!({ "resource": { "program": WORK, "kind": "change", "id": on }, "anchor": [] });
        let op = json!({ "post_text": { "at": at, "message_id": id, "text": "done" } });
        json!({ "program": ::conversations::PROGRAM, "op": op })
    };
    turn(&world, 4, &[("p1", "network_call", post("x1", "7"))]);
    succeeded(chain, task, "p1");
    turn(&world, 6, &[("p2", "network_call", post("x2", "8"))]);
    let words = refused(chain, task, "p2");
    let its_own = "it posts, listens and waits there alone";
    assert!(words.contains(its_own), "{words}");
}

#[test]
fn a_message_heard_through_coverage_and_the_notice_naming_it_reach_the_conversation_once() {
    let world = worked();
    let chain = &world.chain;
    channel(&world, "ops");
    let task = opened_for(&world, "task");
    takes_in(&world, "task", Address::of(change("7")));
    asked_on(&world, change("7"), None, "e1", "a review");
    assert!(heard(chain, task, "a review"));
    let told = Some(message_link(change("7"), 1));
    notice_of(&world, "task", "n1", told, "told of the review again");
    assert!(!heard(chain, task, "told of the review again"));
    world.post(ADA, "ops", "o1", &format!("<@{}> elsewhere", world.agent));
    let told = Some(message_link(chat::room("ops"), 1));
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
    let world = worked();
    let chain = &world.chain;
    channel(&world, "ops");
    let task = opened_for(&world, "task");
    let said = format!("<@{}> the release is out", world.agent);
    world.post(ADA, "ops", "o1", &said);
    assert!(!heard(chain, task, "the release is out"));
    let told = Some(message_link(chat::room("ops"), 1));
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

fn edit(world: &World, resource: Resource, seq: u64, text: &str) {
    let edit = ::conversations::Op::Edit {
        resource,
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
    let world = worked();
    let chain = &world.chain;
    let task = opened_for(&world, "task");
    takes_in(&world, "task", Address::of(change("7")));
    asked_on(&world, change("7"), None, "e1", "a review");
    assert!(heard(chain, task, "a review"));
    edit(&world, change("7"), 1, "a review, for no one yet");
    let again = format!("<@{}> a review, yours again", world.agent);
    edit(&world, change("7"), 1, &again);
    assert!(
        !heard(chain, task, "yours again"),
        "an edit passes no new turn"
    );
    let told = Some(message_link(change("7"), 1));
    notice_of(&world, "task", "n1", told, "told of the review again");
    assert!(!heard(chain, task, "told of the review again"));
}

#[test]
fn a_turn_heard_through_coverage_works_where_it_was_heard() {
    let world = worked();
    let chain = &world.chain;
    let task = opened_for(&world, "task");
    takes_in(&world, "task", Address::of(change("7")));
    asked_on(&world, change("7"), None, "e1", "a review of it");
    assert!(heard(chain, task, "a review of it"));
    chain.at(4, 0);
    let asked = Query::Marks {
        at: Address::of(change("7")),
        page: PageRequest::first(10),
    };
    let Reply::Marks(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("a page of work")
    };
    let [work] = &page.items[..] else {
        panic!("the turn works where it was heard: {:?}", page.items);
    };
    assert_eq!(work.conversation, task);
    assert_eq!(work.place.resource(), change("7"));
}
