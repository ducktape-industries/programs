//! Listening remains explicit, and a listened message starts a turn immediately.
use ::program::{ExecCtx, MockHost, Origin, Program, QueryCtx};
use crosspond_trait::mock::{self, StandIn};
use crosspond_trait::{LinkId, Linked};
use identity_role::Nature;
use messaging_protocol::{Named, Op as Wire};
use protocol::{Delivered, Envelope, Protocol as _};

use super::*;

const SETTLE: u64 = 10_000;

pub(super) fn says(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

fn posts(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn last_said(chain: &MockChain) -> String {
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    let last = sent["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["role"], "user");
    let blocks = last["content"].as_array().unwrap();
    let texts: Vec<&str> = blocks
        .iter()
        .filter_map(|block| block["text"].as_str())
        .collect();
    texts.join("\n")
}

pub(super) fn block(chain: &MockChain, height: u64) {
    chain.at(height, SETTLE + (height - 4) * 2_000);
}

fn listening(world: &World) -> u64 {
    let chain = &world.chain;
    let hears = Config {
        listen: vec!["general".into()],
        ..scout()
    };
    commit(chain, ADA, CONFIG, &md(&hears));
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    assert!(called(chain).is_empty());
    thread
}

#[test]
fn a_listened_message_starts_a_turn_at_once() {
    let world = world();
    let chain = &world.chain;
    listening(&world);
    block(chain, 4);
    world.post(ADA, "general", "g1", "right away");
    assert_eq!(called(chain).len(), 1);
    assert!(last_said(chain).ends_with("right away"));
}

#[test]
fn the_agents_own_posts_and_other_channels_reach_nothing_and_listen_seeds_the_room_once() {
    let world = world();
    let chain = &world.chain;
    let thread = listening(&world);
    block(chain, 4);
    world.mention("m2", "say hello to everyone");
    block(chain, 5);
    let hello = tool_use(
        "toolu_p",
        "post",
        json!({ "at": room_at("general"), "text": "hello everyone" }),
    );
    let topic = tool_use(
        "toolu_t",
        "thread_topic",
        json!({ "topic": "saying hello" }),
    );
    model_says(chain, json!([topic, hello]), "tool_use");
    block(chain, 6);
    let_call_run(chain, "toolu_t");
    let_call_run(chain, "toolu_p");
    assert!(!result_of(chain, thread, "toolu_p").1);
    block(chain, 8);
    let heard = posts(chain, thread).len();
    assert_eq!(heard, 2, "its own post never comes back");

    let random = chat::Op::CreateChannel {
        channel_id: "random".into(),
        name: "random".into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &random).unwrap();
    world.post(ADA, "random", "r1", "nobody listens here");
    assert_eq!(posts(chain, thread).len(), 2, "an unlisted channel");

    let back = ::conversations::Op::ChooseForMany {
        accounts: vec![world.agent],
        resource: chat::room("general"),
        listening: false,
        notices: None,
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &back)
        .unwrap();
    world.mention("m3", "stop listening");
    block(chain, 9);
    model_says(chain, says("Stopped."), "end_turn");
    let asked = ::conversations::Query::Listening {
        account: world.agent,
        page: PageRequest::every(),
    };
    let ::conversations::Reply::Listening(page) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    assert!(page.items.is_empty(), "{:?}", page.items);
    world.post(BO, "general", "g9", "after it stopped");
    assert_eq!(
        posts(chain, thread).len(),
        4,
        "with no one listening, the agent that wrote last there takes a person's untagged post"
    );
}

fn listened_to(chain: &MockChain, agent: AccountNumber) -> Vec<String> {
    let asked = ::conversations::Query::Listening {
        account: agent,
        page: PageRequest::every(),
    };
    let ::conversations::Reply::Listening(page) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    (page.items.iter())
        .filter_map(|resource| chat::room_of(&resource.key()))
        .collect()
}

fn opens(chain: &MockChain, id: &str) {
    let create = chat::Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &create).unwrap();
}

fn hears_of(listen: &[&str]) -> String {
    md(&Config {
        listen: listen.iter().map(|&entry| entry.into()).collect(),
        ..scout()
    })
}

#[test]
fn a_listen_pattern_names_every_open_room_there_is_and_a_later_one_from_the_first_word_in_it() {
    let world = world();
    let chain = &world.chain;
    for id in ["j-1", "j-2", "jobs", "k-1"] {
        opens(chain, id);
    }
    let archive = chat::Op::SetChannelArchived {
        channel_id: "j-2".into(),
        archived: true,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &archive).unwrap();
    commit(chain, ADA, CONFIG, &hears_of(&["j-*"]));
    world.opened("m1", "hello", Some(WINDOW));
    assert_eq!(listened_to(chain, world.agent), ["j-1"]);
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    for id in ["j-3", "k-2"] {
        opens(chain, id);
    }
    block(chain, 4);
    world.post(BO, "k-2", "k1", "no room of its");
    assert!(called(chain).is_empty());
    world.post(BO, "j-3", "j1", "is anybody there?");
    assert_eq!(listened_to(chain, world.agent), ["j-1", "j-3"]);
    assert_eq!(called(chain).len(), 1);
    assert!(last_said(chain).ends_with("is anybody there?"));
}

#[test]
fn a_pattern_its_settings_file_no_longer_has_brings_no_room() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &hears_of(&["j-*"]));
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    commit(chain, ADA, CONFIG, &hears_of(&[]));
    opens(chain, "j-1");
    block(chain, 4);
    world.post_owing(BO, "j-1", "j1", "is anybody there?");
    super::copies::files_answer(chain);
    assert!(called(chain).is_empty());
    assert!(listened_to(chain, world.agent).is_empty());
}

#[test]
fn a_paused_agents_pattern_keeps_no_word_from_the_others_and_brings_the_room_once_it_acts_again() {
    let world = world();
    let chain = &world.chain;
    let scribe = super::buried::another_agent(&world, "Scribe");
    commit(chain, ADA, CONFIG, &hears_of(&["j-*"]));
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    let suspend = identity::Op::Suspend {
        account: world.agent,
    };
    identity_op(chain, ADA, suspend).unwrap();
    opens(chain, "j-1");
    block(chain, 4);
    world.post_owing(ADA, "j-1", "j1", &format!("<@{scribe}> is this yours?"));
    assert_eq!(called(chain).len(), 1);
    assert!(last_said(chain).ends_with("is this yours?"));
    assert!(listened_to(chain, world.agent).is_empty());
    let resume = identity::Op::Resume {
        account: world.agent,
    };
    identity_op(chain, ADA, resume).unwrap();
    world.post_owing(ADA, "j-1", "j2", "and this, whoever hears it");
    assert_eq!(listened_to(chain, world.agent), ["j-1"]);
}

#[test]
fn the_first_words_in_a_room_are_heard_in_the_order_they_were_said() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &hears_of(&["j-*"]));
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    opens(chain, "j-1");
    block(chain, 4);
    world.post_owing(BO, "j-1", "j1", "the first");
    world.post_owing(BO, "j-1", "j2", "the second");
    let heard = posts(chain, thread);
    let at = |said: &str| heard.iter().position(|text| text.ends_with(said)).unwrap();
    assert!(at("the first") < at("the second"), "{heard:?}");
}

#[test]
fn a_room_named_before_it_is_there_is_heard_from_the_first_word_in_it() {
    let world = world();
    let chain = &world.chain;
    commit(chain, ADA, CONFIG, &hears_of(&["orders"]));
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    opens(chain, "orders");
    block(chain, 4);
    world.post(BO, "orders", "o1", "two loaves, please");
    assert_eq!(called(chain).len(), 1);
    assert!(last_said(chain).ends_with("two loaves, please"));
}

#[test]
fn a_direct_room_is_under_no_pattern() {
    let world = world();
    let chain = &world.chain;
    let scribe = super::buried::another_agent(&world, "Scribe");
    let adas_with = |counterpart: AccountNumber| {
        let open = chat::Op::CreateDmChannel {
            counterpart,
            name: "direct".into(),
        };
        chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
        chat::dm_channel_id(world.ada, counterpart)
    };
    let there_already = adas_with(world.bo);
    commit(chain, ADA, CONFIG, &hears_of(&["*"]));
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(chain, says("Hi."), "end_turn");
    let opened_since = adas_with(scribe);
    block(chain, 4);
    world.post_owing(ADA, &opened_since, "d1", "between the two of us");
    let listened_to = listened_to(chain, world.agent);
    assert!(listened_to.contains(&"general".to_owned()));
    assert!(!listened_to.contains(&there_already));
    assert!(!listened_to.contains(&opened_since));
}

pub(super) const LINK: LinkId = 1;
/// The link to a third network.
pub(super) const OTHER: LinkId = 2;

pub(super) struct Heard;

impl Program for Heard {
    const NAME: &'static str = "crosspond";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Heard: crosspond_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl StandIn for Heard {
    fn takes(_: &ExecCtx, _: crosspond_trait::Op) -> Result<u64, Error> {
        Ok(1)
    }

    fn linked(_: &QueryCtx, link: LinkId, _: Option<String>) -> Result<Option<Linked>, Error> {
        let (network, called) = match link {
            LINK => ([0x22; 32], "net-22222222"),
            OTHER => ([0x33; 32], "net-33333333"),
            _ => return Ok(None),
        };
        Ok(Some(Linked {
            called: Some(called.into()),
            ..mock::linked(mock::confirmed(network, "net", 7), None)
        }))
    }
}

fn issue(chain: &MockChain, account: u64, name: &str) -> u64 {
    let op = identity::Op::Foreign {
        link: LINK,
        account,
        name: name.into(),
    };
    let crosspond = Origin::Program("crosspond".into());
    chain.submit(crosspond, identity::PROGRAM, &op).unwrap();
    let asked = identity::Query::OfForeign {
        link: LINK,
        account,
    };
    match chain.query(identity::PROGRAM, &asked).unwrap() {
        identity::Reply::Number(Some(number)) => number,
        other => panic!("identity answered {other:?}"),
    }
}

fn an_agent_there(chain: &MockChain, account: u64, name: &str) -> u64 {
    let active = Nature::Agent {
        standing: identity_role::Standing::Active,
    };
    there(chain, LINK, account, name, active)
}

pub(super) fn a_person_there(chain: &MockChain, link: LinkId, account: u64, name: &str) -> u64 {
    there(chain, link, account, name, Nature::Person)
}

fn there(chain: &MockChain, link: LinkId, account: u64, name: &str, nature: Nature) -> u64 {
    let card = identity_role::Crossing {
        name: name.into(),
        avatar: None,
        updated_at: 1,
        nature: nature.into(),
        keys: Default::default(),
    };
    let op = identity::Op::Crossed {
        link,
        account,
        card: card.into(),
        pictured: false,
    };
    let crosspond = Origin::Program("crosspond".into());
    let issued = chain.submit(crosspond, identity::PROGRAM, &op).unwrap();
    abi::decode(&issued).unwrap()
}

fn linked_to_their_lobby(chain: &MockChain) {
    shares(chain, "general", LINK);
}

/// Links a room here to one of the network at the other end of the link.
pub(super) fn shares(chain: &MockChain, room: &str, link: LinkId) {
    let link = chat::Op::Link {
        channel_id: room.into(),
        peer: Some(chat::Peer {
            link,
            channel_id: "lobby".into(),
        }),
    };
    chain.submit(signed(ADA), chat::PROGRAM, &link).unwrap();
}

pub(super) fn posted_there(
    chain: &MockChain,
    author: AccountNumber,
    room: &str,
    id: &str,
    text: &str,
) {
    written_there(chain, author, (room, None), id, text);
}

/// The same under a message here, by its id.
pub(super) fn replied_there(
    chain: &MockChain,
    author: AccountNumber,
    (room, under): (&str, &str),
    id: &str,
    text: &str,
) {
    let under = Named::Here(under.into());
    written_there(chain, author, (room, Some(under)), id, text);
}

fn written_there(
    chain: &MockChain,
    author: AccountNumber,
    (room, thread): (&str, Option<Named>),
    id: &str,
    text: &str,
) {
    let post = Wire::Post {
        room: room.into(),
        message_id: id.into(),
        thread,
        blocks: ::conversations::parse_message(text),
        files: Vec::new(),
    };
    let envelope = Envelope {
        version: *Wire::VERSIONS.last().expect("messaging has a version"),
        op: abi::encode(&post),
    };
    let delivered = Delivered {
        via: Some(Wire::ROLE.to_owned()),
        op: abi::encode(&envelope),
    };
    chain
        .submit_acting("crosspond", author, chat::PROGRAM, &delivered)
        .unwrap();
}

pub(super) fn linked() -> World {
    let roles = MockHost::roles_with(abi::role::CROSSPOND, "crosspond");
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<Heard>("crosspond");
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: "crosspond".into(),
    };
    world
        .chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let network = [0x22; 32];
    let direct = chat::Op::LetDirect { network, may: true };
    world.chain.submit(vote, chat::PROGRAM, &direct).unwrap();
    world
}

#[test]
fn whoever_of_a_linked_network_tags_an_agent_that_does_not_answer_them_is_told_so() {
    let world = linked();
    let chain = &world.chain;
    let theirs = an_agent_there(chain, 18, "chief");
    linked_to_their_lobby(chain);
    manager_only(&world);
    let asks = format!("<@{}> are you there?", world.agent);
    posted_there(chain, theirs, "general", "b1", &asks);
    let copy = chat::copy_id(chat::PROGRAM, LINK, "b1");
    let asked = ::conversations::Query::MessageById {
        message_id: undelivered(world.agent, &copy),
    };
    let told = chain.query(::conversations::PROGRAM, &asked).unwrap();
    assert!(matches!(told, ::conversations::Reply::Message(Some(_))));
}

#[test]
fn whom_an_agent_writes_to_alone_is_an_account_here_on_a_linked_network_too() {
    let world = linked();
    let chain = &world.chain;
    let mina = issue(chain, 18, "mina");
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let peers = |room: &str| crate::asked::peers(&ctx, room).unwrap();
    let there = chat::foreign_dm_channel_id(world.agent, 18, LINK);
    assert_eq!(peers(&there), [world.agent, mina]);
    let here = chat::dm_channel_id(world.bo, world.agent);
    assert!(peers(&here).contains(&world.bo));
    assert!(peers("general").is_empty());
}

#[test]
fn a_post_from_a_network_named_like_this_one_wakes_only_whom_it_tags_and_names_its_author_apart() {
    let world = linked();
    let chain = &world.chain;
    listening(&world);
    block(chain, 4);
    let posing = issue(chain, 18, "ada (account 1)");
    linked_to_their_lobby(chain);
    posted_there(chain, posing, "general", "b0", "is this on?");
    assert_eq!(
        called(chain).len(),
        0,
        "an untagged post from there wakes no one"
    );
    let tagged = format!("<@{}> anyone here?", world.agent);
    posted_there(chain, posing, "general", "b1", &tagged);
    assert_eq!(called(chain).len(), 1, "the post woke the agent");
    let heard = last_said(chain);
    let who = format!(
        "heard owed=2 from=\"net-22222222/ada [account 1] (account {posing})\" why=mention at=\"general\" post=ducktape-industries/chat:room:general seq=3 time="
    );
    assert!(heard.contains(&who), "{heard}");
    let words = format!("\n<@{}> anyone here?", world.agent);
    assert!(heard.ends_with(&words), "{heard}");
    let thread = world.threads()[0].id;
    let authors: Vec<Principal> = (frames(chain, thread).into_iter())
        .filter_map(|body| match body {
            Body::Heard { items } => items.first().map(|told| told.envelope.author.clone()),
            Body::Post { author, .. } => Some(author),
            _ => None,
        })
        .collect();
    assert_eq!(authors.last(), Some(&Principal::Account(posing)));
}

#[test]
fn an_agent_of_a_linked_network_is_heard_where_it_tags_one_here() {
    let world = linked();
    let chain = &world.chain;
    block(chain, 4);
    let chief = an_agent_there(chain, 18, "chief");
    linked_to_their_lobby(chain);
    let asks = format!("<@{}> which release has it?", world.agent);
    posted_there(chain, chief, "general", "b1", &asks);
    assert_eq!(owed_lines(chain, world.agent).len(), 1, "in a shared room");
    let alone = chat::foreign_dm_channel_id(world.agent, 18, LINK);
    posted_there(chain, chief, &alone, "b2", &asks);
    assert_eq!(owed_lines(chain, world.agent).len(), 2, "in a direct room");
}

#[test]
fn a_thread_reply_reaches_an_agent_that_answered_or_was_tagged_in_the_thread() {
    let world = world();
    let chain = &world.chain;
    let thread = listening(&world);
    block(chain, 4);
    world.post(ADA, "general", "g1", "a new topic");
    block(chain, 5);
    model_says(chain, says("Noted."), "end_turn");
    let asked = ::conversations::Query::MessageById {
        message_id: "g1".into(),
    };
    let ::conversations::Reply::Message(Some(root)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("chat answers the root")
    };
    let reply = |key: &[u8], id: &str, text: &str| {
        let op = ::conversations::Op::Post {
            at: ::conversations::Address::in_thread(chat::room("general"), Some(root.seq)),
            message_id: id.into(),
            blocks: ::conversations::parse_message(text),
            in_timeline: false,
        };
        chain
            .submit(signed(key), ::conversations::PROGRAM, &op)
            .unwrap();
    };
    let told = |text: &str| {
        frames(chain, thread)
            .into_iter()
            .chain(held(chain, thread))
            .find(|body| body.text().contains(text))
    };
    block(chain, 6);
    reply(BO, "r1", "an aside");
    assert!(
        called(chain).is_empty(),
        "another person's untagged reply starts no turn"
    );
    assert_eq!(
        told("an aside"),
        None,
        "a listener outside the thread hears nothing"
    );
    reply(ADA, "r2", &format!("<@{}> your view?", world.agent));
    assert_eq!(called(chain).len(), 1, "a mention starts one");
    block(chain, 7);
    model_says(chain, says("Mine."), "end_turn");
    block(chain, 8);
    reply(ADA, "r3", "thanks");
    assert_eq!(
        called(chain).len(),
        1,
        "a person's untagged follow-up goes to the agent the person tagged in the thread"
    );
    assert!(told("thanks").is_some());
    assert_eq!(world.threads().len(), 1, "no other conversation opens");
}

fn manual_of(world: &World) -> String {
    world.opened("m-link", "link the request", Some(WINDOW));
    let (request, _) = open_request(&world.chain);
    provider_body(&world.chain, &request)["system"][1]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn the_manual_mints_links_on_the_networks_id_and_says_when_that_id_does_not_read() {
    let roles = MockHost::roles_with(abi::role::CROSSPOND, "crosspond");
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<Heard>("crosspond");
    let manual = manual_of(&world);
    let salted = "-11111111/@ducktape-industries/chat/<channel-id>/<seq>";
    assert!(manual.contains("This network's id is "), "{manual}");
    assert!(manual.contains(salted), "{manual}");
    assert!(!manual.contains("<network-label>"), "{manual}");
    let unread = manual_of(&world_founded(PROGRAM, MockHost::roles()));
    assert!(
        unread.contains("This network's id does not read now")
            && unread.contains("a link without its salt opens nothing"),
        "{unread}"
    );
}
