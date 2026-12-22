use super::schedule::{answered, refused, schemed, schemed_as, succeeded, turn};
use super::*;

fn waited(chain: &MockChain, thread: u64, call: &str) -> u64 {
    answered(chain, thread, call)["wait"].as_u64().unwrap()
}

fn wakes(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter_map(|body| match body {
            body @ Body::Harness { .. } => Some(body.text()),
            body @ Body::Heard { .. } if heading(&body.text()).contains(" wait=") => {
                Some(body.text())
            }
            _ => None,
        })
        .collect()
}

fn heading(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

fn asking(chain: &MockChain) -> usize {
    called(chain).len()
}

fn wait_row(chain: &MockChain, wait: u64) -> Option<WaitRow> {
    let Reply::Wait(found) = chain.query(&harness(), &Query::Wait { wait }).unwrap() else {
        panic!("harness answers a wait")
    };
    found
}

fn armed(chain: &MockChain, thread: u64) -> Vec<u64> {
    let asked = Query::Armed {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Waits(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!("harness answers waits")
    };
    page.items.iter().map(|row| row.id).collect()
}

fn not_over(chain: &MockChain, agent: AccountNumber) -> (u64, Option<u64>) {
    let asked = Query::WaitsNotOver { agent };
    let Reply::WaitsNotOver(open) = chain.query(&harness(), &asked).unwrap() else {
        panic!("harness answers an agent's waits not over")
    };
    (open.count, open.newest.map(|row| row.id))
}

fn height(height: u64) -> Value {
    json!({ "event": { "height": height } })
}

#[test]
fn a_wait_for_a_height_answers_its_turn_and_wakes_its_conversation_once_at_its_block() {
    waits_for_a_height(schemed());
}

#[test]
fn a_wait_for_a_height_wakes_its_conversation_under_any_id_harness_is_seated_at() {
    waits_for_a_height(schemed_as(ELSEWHERE));
}

fn waits_for_a_height(world: World) {
    let chain = &world.chain;
    let thread = world.opened("m1", "wake me at block 10", Some(WINDOW));
    turn(&world, 3, &[("w1", "wait_for", height(10))]);
    let wait = waited(chain, thread, "w1");
    assert_eq!(asking(chain), 1, "the wait's answer goes back to the model");
    settled(chain, 5);
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert_eq!(armed(chain, thread), [wait]);
    assert!(wakes(chain, thread).is_empty());

    chain.at(9, 0);
    assert!(wakes(chain, thread).is_empty(), "nothing wakes before it");
    chain.at(11, 0);
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    assert_eq!(asking(chain), 1, "the wake asks the model");
    let ended = wait_row(chain, wait).unwrap().ended.expect("it is over");
    assert!(ended.height >= 10, "{ended:?}");
    let words = format!(
        "harness wait-over wait={wait}\nblock {} has come",
        ended.height
    );
    assert_eq!(wake, words);
    assert!(armed(chain, thread).is_empty());

    chain.at(12, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Up." }]),
        "end_turn",
    );
    chain.at(40, 0);
    assert_eq!(wakes(chain, thread).len(), 1, "it wakes once");
    assert_eq!(asking(chain), 0);
}

#[test]
fn a_wait_whose_canonical_conversation_closed_wakes_the_fresh_one_in_its_place() {
    let world = schemed();
    let chain = &world.chain;
    let (thread, wait) = waiting_in_canonical(&world);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    chain.at(6, 0);
    let fresh = world.mention("m2", "a fresh start");
    assert_ne!(fresh, thread);
    assert_eq!(armed(chain, fresh), [wait]);
    assert!(armed(chain, thread).is_empty());
    chain.at(21, 0);
    assert_eq!(over(chain, fresh, wait), 1, "{:?}", wakes(chain, fresh));
    assert!(wakes(chain, thread).is_empty());
    assert!(!undelivered(chain, thread), "{:?}", frames(chain, thread));
}

#[test]
fn a_refused_wait_does_not_end_the_turn() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake me in the past", Some(WINDOW));
    turn(&world, 3, &[("w1", "wait_for", height(2))]);
    refused(chain, thread, "w1");
    assert_eq!(
        asking(chain),
        1,
        "the refusal immediately resumes the model"
    );
    chain.at(6, 0);
    assert_eq!(asking(chain), 1, "the model hears the refusal");
    assert!(armed(chain, thread).is_empty());
}

#[test]
fn a_message_wakes_a_waiting_conversation_without_relisting_the_wait_which_stays() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake me at block 20", Some(WINDOW));
    turn(&world, 3, &[("w1", "wait_for", height(20))]);
    let wait = waited(chain, thread, "w1");
    settled(chain, 5);

    chain.at(7, 0);
    world.mention("m2", "still there?");
    assert_eq!(asking(chain), 1, "a message wakes it at once");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request).to_string();
    let at = sent
        .find("still there?")
        .expect("the message reaches the model");
    let input = sent[at..].split("\"type\"").next().unwrap_or_default();
    let listed = format!("wait {wait} for block 20");
    assert!(
        !input.contains(&listed),
        "the input re-lists the open wait: {input}"
    );
    chain.at(8, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Here." }]),
        "end_turn",
    );
    assert_eq!(armed(chain, thread), [wait], "the wait stays armed");

    chain.at(21, 0);
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    let over = format!("harness wait-over wait={wait}\n");
    assert!(wake.starts_with(&over), "{wake}");
}

#[test]
fn the_agent_lists_its_waits_and_cancels_one_which_then_never_wakes() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wait twice", Some(WINDOW));
    turn(&world, 3, &[("w1", "wait_for", height(20))]);
    let first = waited(chain, thread, "w1");
    chain.at(5, 0);
    world.mention("m2", "and cancel it");
    turn(
        &world,
        6,
        &[
            ("l1", "wait_list", json!({})),
            ("c1", "wait_cancel", json!({ "wait": first })),
        ],
    );
    let listed = answered(chain, thread, "l1");
    let rows = listed["waits"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["wait"], first);
    assert_eq!(rows[0]["for"], "block 20");
    assert_eq!(rows[0]["ended"], Value::Null);
    super::schedule::quiet(chain, thread, "c1");
    assert_eq!(wait_row(chain, first), None);
    assert!(armed(chain, thread).is_empty());

    chain.at(30, 0);
    assert!(
        wakes(chain, thread).is_empty(),
        "a cancelled wait never wakes"
    );
}

#[test]
fn only_the_waiting_agent_waits_in_its_conversation_or_cancels() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wait", Some(WINDOW));
    turn(&world, 3, &[("w1", "wait_for", height(20))]);
    let wait = waited(chain, thread, "w1");
    let mine = Op::Wait {
        thread,
        event: WaitFor::Height { height: 30 },
    };
    let error = chain.submit(signed(ADA), PROGRAM, &mine).unwrap_err();
    assert_eq!(error.code, code::INVALID_INPUT, "{error:?}");
    let unwait = Op::Unwait { wait };
    let error = chain.submit(signed(ADA), PROGRAM, &unwait).unwrap_err();
    assert_eq!(error.code, code::UNAUTHORIZED, "{error:?}");
    assert_eq!(armed(chain, thread), [wait]);
}

#[test]
fn a_wait_for_a_pod_is_refused_pointing_at_the_pods_services_own_wait() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wait for my pod", Some(WINDOW));
    let pod = json!({ "event": { "pod": { "name": "duckpond-7" } } });
    turn(&world, 3, &[("w1", "wait_for", pod)]);
    let text = refused(chain, thread, "w1");
    let pointed = text.starts_with(code::UNSUPPORTED) && text.contains("pod_wait");
    assert!(pointed, "{text}");
    assert!(armed(chain, thread).is_empty());
}

pub(super) fn channel(world: &World, id: &str) {
    let create = chat::Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy: chat::PostPolicy::Open,
    };
    world
        .chain
        .submit(signed(ADA), chat::PROGRAM, &create)
        .unwrap();
}

fn watches(chain: &MockChain, agent: AccountNumber, channel: &str) -> bool {
    let asked = ::conversations::Query::Watching {
        account: agent,
        page: PageRequest::every(),
    };
    let ::conversations::Reply::Watching(page) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("conversations answers what an account watches")
    };
    (page.items.iter()).any(|watched| chat::room_of(&watched.key()).as_deref() == Some(channel))
}

fn cut(chain: &MockChain, agent: AccountNumber, channel: &str) -> Option<::conversations::Notices> {
    let asked = ::conversations::Query::Chosen {
        account: agent,
        resource: chat::room(channel),
    };
    let ::conversations::Reply::Chosen { listening, notices } =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("chat answers what an account chose")
    };
    assert!(!listening, "a wait never listens");
    notices
}

fn message(channel: &str, rest: Value) -> Value {
    let mut wanted = json!({ "channel": channel });
    if let (Some(wanted), Some(rest)) = (wanted.as_object_mut(), rest.as_object()) {
        wanted.extend(rest.clone());
    }
    json!({ "event": { "message": wanted } })
}

fn ended_turn(chain: &MockChain, at: u64) {
    chain.at(at, 0);
    let words = json!([{ "type": "text", "text": "Seen." }]);
    model_says(chain, words, "end_turn");
}

fn settled(chain: &MockChain, at: u64) {
    let mut at = at;
    while asking(chain) > 0 {
        ended_turn(chain, at);
        at += 1;
    }
}

#[test]
fn a_wait_for_a_message_wakes_once_on_the_first_that_matches_whoever_writes_it() {
    let world = schemed();
    let chain = &world.chain;
    channel(&world, "random");
    let thread = world.opened("m1", "wake me when Bo writes in random", Some(WINDOW));
    let wanted = message("random", json!({ "from": world.bo }));
    turn(&world, 3, &[("w1", "wait_for", wanted)]);
    let wait = waited(chain, thread, "w1");
    assert_eq!(asking(chain), 1, "the wait's answer goes back to the model");
    settled(chain, 5);
    assert!(
        !watches(chain, world.agent, "random"),
        "harness hears every post, so a wait watches nothing"
    );

    chain.at(7, 0);
    world.post(BO, "general", "g1", "elsewhere");
    world.post(ADA, "random", "r1", "not Bo");
    assert!(wakes(chain, thread).is_empty(), "nothing else ends it");
    assert_eq!(
        asking(chain),
        0,
        "a channel only a wait listens to asks nothing"
    );
    world.post(BO, "random", "r2", "Bo is here");
    let Reply::Activity(activity) = chain
        .query(
            PROGRAM,
            &Query::Activity {
                channel: "random".into(),
                page: PageRequest::first(1),
                tool_limit: None,
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(activity.items.len(), 1);
    assert_eq!(activity.items[0].conversation, thread);
    assert_eq!(activity.items[0].state, ActivityState::Preparing);
    assert!(activity.items[0].text.is_empty());
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    let opens = format!(
        "heard wait={wait} from=Bo/{} why=waited at=\"random\" post=ducktape-industries/chat:room:random seq=",
        world.bo
    );
    assert!(wake.starts_with(&opens), "{wake}");
    assert!(wake.ends_with("Bo is here"), "{wake}");
    assert_eq!(
        asking(chain),
        1,
        "a person the agent doesn't answer still ends it"
    );

    ended_turn(chain, 8);
    chain.at(9, 0);
    world.post(BO, "random", "r3", "again");
    assert_eq!(wakes(chain, thread).len(), 1, "it wakes once");
    assert_eq!(asking(chain), 0);
}

fn newest(chain: &MockChain, channel: &str) -> u64 {
    let asked = ::conversations::Query::MessagesAround {
        resource: chat::room(channel),
        seq: 0,
        viewer: Vec::new(),
        page: PageRequest::every(),
    };
    let ::conversations::Reply::Messages(rows) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("conversations answers messages")
    };
    rows.last().map_or(0, |row| row.seq)
}

#[test]
fn a_message_written_between_the_last_read_and_the_wait_ends_it_at_once() {
    let world = schemed();
    let chain = &world.chain;
    channel(&world, "random");
    let thread = world.opened("m1", "wake me when Bo writes in random", Some(WINDOW));
    world.post(BO, "random", "r1", "read already");
    let read = newest(chain, "random");
    world.post(ADA, "random", "r2", "not Bo");
    world.post(BO, "random", "r3", "Bo is here");
    world.post(BO, "random", "r4", "and again");
    let after = newest(chain, "random");
    let from_bo = |seen: u64| message("random", json!({ "from": world.bo, "seen": seen }));
    let calls = [
        ("w1", "wait_for", from_bo(after)),
        ("w2", "wait_for", from_bo(read)),
    ];
    turn(&world, 3, &calls);
    let (waiting, ended) = (waited(chain, thread, "w1"), waited(chain, thread, "w2"));
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    let opens = format!("heard wait={ended} from=Bo/{} why=waited ", world.bo);
    assert!(wake.starts_with(&opens), "{wake}");
    assert!(wake.ends_with("Bo is here"), "the first later one: {wake}");
    assert_eq!(
        armed(chain, thread),
        [waiting],
        "the other has read them all"
    );
}

#[test]
fn a_wait_reads_what_came_since_a_page_a_block_and_ends_at_the_first_it_matches() {
    let world = schemed();
    let chain = &world.chain;
    channel(&world, "random");
    let thread = world.opened("m1", "wake me when Bo writes in random", Some(WINDOW));
    world.post(ADA, "random", "r0", "read already");
    let read = newest(chain, "random");
    for n in 0..store::LISTED {
        world.post(ADA, "random", &format!("a{n}"), "not Bo");
    }
    world.post(BO, "random", "b1", "Bo is here");
    world.post(BO, "random", "b2", "and again");
    let from_bo = message("random", json!({ "from": world.bo, "seen": read }));
    turn(&world, 3, &[("w1", "wait_for", from_bo)]);
    let wait = waited(chain, thread, "w1");
    chain.at(12, 0);
    let row = wait_row(chain, wait).unwrap();
    let ended = row.ended.expect("what came since ends it");
    assert!(
        ended.height > row.made,
        "the block that armed it read one page: made at {}, ended at {}",
        row.made,
        ended.height
    );
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    assert!(wake.ends_with("Bo is here"), "the first later one: {wake}");
    assert!(armed(chain, thread).is_empty());
}

#[test]
fn a_wait_for_a_message_to_the_agent_is_ended_by_a_mention_heard_once() {
    let world = schemed();
    let chain = &world.chain;
    channel(&world, "random");
    let thread = world.opened("m1", "wake me when someone asks me in random", Some(WINDOW));
    let wanted = message("random", json!({ "mentions_me": true }));
    turn(&world, 3, &[("w1", "wait_for", wanted)]);
    let wait = waited(chain, thread, "w1");

    chain.at(5, 0);
    world.post(ADA, "random", "r1", "just talk");
    assert!(wakes(chain, thread).is_empty());
    let asks = format!("<@{}> look here", world.agent);
    world.post(ADA, "random", "r2", &asks);
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    assert!(
        wake.starts_with(&format!(
            "heard owed=2 wait={wait} from=Ada/{} why=mention ",
            world.ada
        )),
        "{wake}"
    );
    let heard = frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter(|body| body.text().contains("look here"))
        .count();
    assert_eq!(heard, 1, "the mention is heard once, as the wake");
    assert_eq!(asking(chain), 1);
}

#[test]
fn a_cancelled_message_wait_ends_and_an_unknown_channel_is_refused() {
    let world = schemed();
    let chain = &world.chain;
    channel(&world, "random");
    let thread = world.opened("m1", "wait in random", Some(WINDOW));
    let calls = [
        ("w1", "wait_for", message("random", json!({}))),
        ("w2", "wait_for", message("nowhere", json!({}))),
    ];
    turn(&world, 3, &calls);
    let wait = waited(chain, thread, "w1");
    let text = refused(chain, thread, "w2");
    assert!(text.contains("chat holds no channel nowhere"), "{text}");

    chain.at(5, 0);
    world.mention("m2", "never mind");
    turn(&world, 6, &[("c1", "wait_cancel", json!({ "wait": wait }))]);
    super::schedule::quiet(chain, thread, "c1");
    assert!(!watches(chain, world.agent, "random"));
    ended_turn(chain, 8);
    chain.at(10, 0);
    world.post(BO, "random", "r1", "hello?");
    assert!(wakes(chain, thread).is_empty());
    assert_eq!(asking(chain), 0);
}

#[test]
fn an_agent_moves_no_forge_watcher() {
    let mut world = schemed();
    world.chain.seat::<forge::Forge>(forge::PROGRAM);
    let bounds = super::forge_commit::bounds(10_000);
    world.chain.init(forge::PROGRAM, &bounds).unwrap();
    let chain = &world.chain;
    let thread = world.opened("m1", "move forge's watcher", Some(WINDOW));
    let watch = json!({ "program": forge::PROGRAM, "op": { "watch": { "deliver": "" } } });
    turn(&world, 3, &[("f1", "network_call", watch)]);
    let text = refused(chain, thread, "f1");
    assert!(text.starts_with(code::UNAUTHORIZED), "{text}");
}

#[test]
fn a_wait_in_a_room_turned_off_ends_with_its_message_and_nothing_else_arrives() {
    let world = schemed();
    let chain = &world.chain;
    channel(&world, "random");
    let off = ::conversations::Op::ChooseForMany {
        accounts: vec![world.agent],
        resource: chat::room("random"),
        listening: false,
        notices: Some(::conversations::Notices::Off),
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &off)
        .unwrap();
    let thread = world.opened("m1", "wake me when Bo writes in random", Some(WINDOW));
    let wanted = message("random", json!({ "from": world.bo }));
    turn(&world, 3, &[("w1", "wait_for", wanted)]);
    let wait = waited(chain, thread, "w1");
    settled(chain, 5);
    assert_eq!(
        cut(chain, world.agent, "random"),
        Some(::conversations::Notices::Off)
    );

    chain.at(7, 0);
    let early = format!("<@{}> are you there?", world.agent);
    world.post(ADA, "random", "r1", &early);
    assert!(wakes(chain, thread).is_empty());
    assert_eq!(asking(chain), 0, "an off room asks nothing");
    world.post(BO, "random", "r2", "Bo is here");
    let [wake] = wakes(chain, thread).try_into().expect("one wake");
    assert!(wake.starts_with(&format!("heard wait={wait} ")), "{wake}");
    assert!(wake.ends_with("Bo is here"), "{wake}");
    assert!(!watches(chain, world.agent, "random"));
    assert_eq!(
        cut(chain, world.agent, "random"),
        Some(::conversations::Notices::Off)
    );

    ended_turn(chain, 8);
    chain.at(9, 0);
    let late = format!("<@{}> and now?", world.agent);
    world.post(ADA, "random", "r3", &late);
    let leaked = frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter(|body| body.text().contains("are you there") || body.text().contains("and now"))
        .count();
    assert_eq!(leaked, 0, "nothing else of the room arrives");
    assert_eq!(world.threads().len(), 1);
    assert_eq!(asking(chain), 0);
}

#[test]
fn wait_list_names_this_conversations_open_waits_and_every_wait_with_all() {
    let world = schemed();
    let chain = &world.chain;
    let first = world.opened("m1", "wait here", Some(WINDOW));
    turn(&world, 3, &[("w1", "wait_for", height(40))]);
    let inherited = waited(chain, first, "w1");
    settled(chain, 5);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: first })
        .unwrap();
    chain.at(6, 0);
    let here = world.mention("m2", "a fresh start");
    assert_ne!(here, first);
    turn(&world, 7, &[("w2", "wait_for", height(12))]);
    let over = waited(chain, here, "w2");
    settled(chain, 9);
    chain.at(13, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Up." }]),
        "end_turn",
    );
    chain.at(14, 0);
    world.mention("m3", "what do you wait for?");
    turn(&world, 15, &[("w3", "wait_for", height(50))]);
    let open = waited(chain, here, "w3");
    settled(chain, 17);
    chain.at(19, 0);
    world.mention("m4", "list them");
    turn(
        &world,
        20,
        &[
            ("l1", "wait_list", json!({})),
            ("l2", "wait_list", json!({ "all": true })),
        ],
    );
    let listed = |id: &str| -> Vec<Value> {
        answered(chain, here, id)["waits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["wait"].clone())
            .collect()
    };
    assert_eq!(
        listed("l1"),
        [json!(inherited), json!(open)],
        "this conversation's waits not over yet, the closed one's it took over included"
    );
    assert_eq!(
        listed("l2"),
        [json!(inherited), json!(over), json!(open)],
        "every wait the agent made, in every conversation, over ones included"
    );
}

pub(super) fn opened_at(world: &World, channel: &str) -> u64 {
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel {
            channel: channel.into(),
        },
    };
    abi::decode(&world.chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap()
}

pub(super) fn renewed(world: &World) -> u64 {
    let new = Op::NewThread { agent: world.agent };
    abi::decode(&world.chain.submit(signed(ADA), PROGRAM, &new).unwrap()).unwrap()
}

fn over(chain: &MockChain, thread: u64, wait: u64) -> usize {
    let words = format!("harness wait-over wait={wait}\n");
    let heard = format!(" wait={wait} ");
    wakes(chain, thread)
        .iter()
        .filter(|text| {
            text.starts_with(&words)
                || (text.starts_with("heard ") && heading(text).contains(&heard))
        })
        .count()
}

fn undelivered(chain: &MockChain, thread: u64) -> bool {
    frames(chain, thread)
        .into_iter()
        .any(|body| body.text().contains("Not delivered"))
}

fn waiting_in_canonical(world: &World) -> (u64, u64) {
    let thread = world.opened("m1", "wake me at block 20", Some(WINDOW));
    turn(world, 3, &[("w1", "wait_for", height(20))]);
    let wait = waited(&world.chain, thread, "w1");
    settled(&world.chain, 5);
    (thread, wait)
}

fn closed_waiting_in_ops(world: &World) -> (u64, u64) {
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    channel(world, "ops");
    let thread = opened_at(world, "ops");
    let ask = format!("<@{}> wake me at block 20", world.agent);
    world.post(ADA, "ops", "o1", &ask);
    turn(world, 4, &[("w1", "wait_for", height(20))]);
    let wait = waited(chain, thread, "w1");
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    (thread, wait)
}

#[test]
fn a_wait_moves_to_the_conversation_new_thread_starts_in_its_place_and_wakes_it_there() {
    let world = schemed();
    let chain = &world.chain;
    let (thread, wait) = waiting_in_canonical(&world);
    let heir = renewed(&world);
    assert!(
        thread_row(chain, thread).closed,
        "the idle one it replaced closes"
    );
    assert_eq!(armed(chain, heir), [wait]);
    assert!(armed(chain, thread).is_empty());
    assert_eq!(wait_row(chain, wait).unwrap().thread, heir);
    chain.at(21, 0);
    assert_eq!(over(chain, heir, wait), 1, "{:?}", wakes(chain, heir));
    assert!(wakes(chain, thread).is_empty());
    assert!(!undelivered(chain, thread), "{:?}", frames(chain, thread));
}

#[test]
fn a_wait_left_on_a_closed_bound_conversation_moves_to_the_one_opened_next_at_its_place() {
    let world = schemed();
    let chain = &world.chain;
    let (thread, wait) = closed_waiting_in_ops(&world);
    let heir = opened_at(&world, "ops");
    assert_ne!(heir, thread);
    assert_eq!(armed(chain, heir), [wait]);
    assert!(armed(chain, thread).is_empty());
    chain.at(21, 0);
    assert_eq!(over(chain, heir, wait), 1, "{:?}", wakes(chain, heir));
    assert!(!undelivered(chain, thread), "{:?}", frames(chain, thread));
}

#[test]
fn a_wait_left_on_a_closed_bound_conversation_moves_to_the_open_one_bound_there_next() {
    let world = schemed();
    let chain = &world.chain;
    let (thread, wait) = closed_waiting_in_ops(&world);
    channel(&world, "draft");
    let draft = opened_at(&world, "draft");
    let bind = Op::Bind {
        thread: draft,
        place: Place::Channel {
            channel: "ops".into(),
        },
    };
    chain.submit(signed(ADA), PROGRAM, &bind).unwrap();
    assert_eq!(armed(chain, draft), [wait]);
    assert!(armed(chain, thread).is_empty());
    chain.at(21, 0);
    assert_eq!(over(chain, draft, wait), 1, "{:?}", wakes(chain, draft));
    assert!(!undelivered(chain, thread), "{:?}", frames(chain, thread));
}

#[test]
fn a_wait_whose_bound_conversation_closed_with_none_opened_at_its_place_ends_there_as_a_notice() {
    let world = schemed();
    let chain = &world.chain;
    let (thread, wait) = closed_waiting_in_ops(&world);
    chain.at(21, 0);
    let noticed = frames(chain, thread).into_iter().any(|body| match body {
        Body::Notice { text } => text.starts_with(&format!(
            "Not delivered, as this conversation is closed: harness wait-over wait={wait}\nblock"
        )),
        _ => false,
    });
    assert!(noticed, "{:?}", frames(chain, thread));
}

#[test]
fn a_wait_the_replaced_conversation_arms_while_it_finishes_its_turn_moves_to_its_heir_as_it_closes()
{
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake me at block 20", Some(WINDOW));
    let heir = renewed(&world);
    assert!(
        !thread_row(chain, thread).closed,
        "its turn is still asking"
    );
    turn(&world, 3, &[("w1", "wait_for", height(20))]);
    let wait = waited(chain, thread, "w1");
    assert!(
        !thread_row(chain, thread).closed,
        "the wait's answer goes back to its model first"
    );
    ended_turn(chain, 5);
    assert!(
        thread_row(chain, thread).closed,
        "it closes once its turn ends"
    );
    assert_eq!(armed(chain, heir), [wait]);
    assert!(armed(chain, thread).is_empty());
    assert_eq!(wait_row(chain, wait).unwrap().thread, heir);
    chain.at(21, 0);
    assert_eq!(over(chain, heir, wait), 1, "{:?}", wakes(chain, heir));
    assert!(!undelivered(chain, thread), "{:?}", frames(chain, thread));
}

#[test]
fn a_message_said_where_another_conversation_is_bound_reaches_it_and_leaves_the_wait() {
    let world = schemed();
    let chain = &world.chain;
    let canonical = world.opened("m1", "wait for Ada in ops", Some(WINDOW));
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    let event = json!({ "event": { "message": { "channel": "ops", "mentions_me": true } } });
    turn(&world, 3, &[("w1", "wait_for", event)]);
    let wait = waited(chain, canonical, "w1");

    chain.at(5, 0);
    let said = format!("<@{}> here it is", world.agent);
    world.post(ADA, "ops", "o1", &said);
    assert_eq!(
        over(chain, canonical, wait),
        0,
        "{:?}",
        wakes(chain, canonical)
    );
    let heard: Vec<String> = frames(chain, ops)
        .into_iter()
        .chain(held(chain, ops))
        .map(|body| body.text())
        .filter(|text| text.contains("here it is"))
        .collect();
    assert!(!heard.is_empty(), "the bound one is told");
    assert!(armed(chain, canonical).contains(&wait), "the wait stays");
}

#[test]
fn a_bound_conversation_posts_listens_and_waits_in_its_own_place_alone() {
    let world = schemed();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    let ask = format!("<@{}> keep to ops", world.agent);
    world.post(ADA, "ops", "o1", &ask);
    let listen = json!({ "program": ::conversations::PROGRAM, "op": { "listen": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "listening": true } } });
    turn(&world, 4, &[("n1", "network_call", listen)]);
    let words = refused(chain, ops, "n1");
    assert!(words.contains("bound to chat channel ops"), "{words}");
    let elsewhere = json!({ "event": { "message": { "channel": "general" } } });
    turn(&world, 6, &[("w1", "wait_for", elsewhere)]);
    let words = refused(chain, ops, "w1");
    assert!(words.contains("not in chat channel general"), "{words}");
    let post = json!({ "post_text": { "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "anchor": [] }, "message_id": "b1", "text": "later" } });
    let booked = json!({ "program": ::conversations::PROGRAM, "op": post, "in": 2 });
    turn(&world, 8, &[("b1", "schedule_run", booked)]);
    let words = refused(chain, ops, "b1");
    assert!(words.contains("not in chat channel general"), "{words}");
    let here = json!({ "event": { "message": { "channel": "ops" } } });
    turn(&world, 10, &[("w2", "wait_for", here)]);
    assert!(waited(chain, ops, "w2") > 0);
}

#[test]
fn a_bound_conversation_also_posts_in_the_channels_its_configuration_names_and_nothing_more() {
    let world = schemed();
    let chain = &world.chain;
    let posting = crate::config::PromptConfig {
        also_posts_in: vec!["release".into()],
        ..crate::config::PromptConfig::parse(md(&scout()).as_bytes()).unwrap()
    };
    commit(chain, ADA, CONFIG, &posting.write());
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    channel(&world, "ops");
    channel(&world, "release");
    let ops = opened_at(&world, "ops");
    let ask = format!("<@{}> post the entry", world.agent);
    world.post(ADA, "ops", "o1", &ask);
    let entry = json!({ "post_text": { "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "release" }, "anchor": [] }, "message_id": "r1", "text": "live" } });
    let call = json!({ "program": ::conversations::PROGRAM, "op": entry });
    turn(&world, 4, &[("p1", "network_call", call)]);
    succeeded(chain, ops, "p1");
    let listen = json!({ "program": ::conversations::PROGRAM, "op": { "listen": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "release" }, "listening": true } } });
    turn(&world, 6, &[("n1", "network_call", listen)]);
    let words = refused(chain, ops, "n1");
    assert!(words.contains("not in chat channel release"), "{words}");
    let elsewhere = json!({ "post_text": { "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "anchor": [] }, "message_id": "g1", "text": "no" } });
    let call = json!({ "program": ::conversations::PROGRAM, "op": elsewhere });
    turn(&world, 8, &[("p2", "network_call", call)]);
    let words = refused(chain, ops, "p2");
    assert!(words.contains("not in chat channel general"), "{words}");
}

#[test]
fn a_post_into_a_place_bound_to_another_conversation_is_refused_naming_it() {
    let world = schemed();
    let chain = &world.chain;
    let canonical = world.opened("m1", "hello", Some(WINDOW));
    channel(&world, "ops");
    world.post(ADA, "ops", "o1", "a thread");
    let reply = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("ops"), Some(1)),
        message_id: "o2".into(),
        blocks: ::conversations::parse_message("in it"),
        in_timeline: false,
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &reply)
        .unwrap();
    let ops = opened_at(&world, "ops");
    let within = opened_in_thread(&world, "ops", 1);
    let calls = [
        ("p1", "network_call", post("p1", "ops", None)),
        ("p2", "network_call", post("p2", "ops", Some(2))),
        ("p3", "network_call", post("p3", "general", None)),
    ];
    turn(&world, 3, &calls);
    let words = refused(chain, canonical, "p1");
    let named = format!("chat channel ops is bound to conversation {ops} ");
    assert!(words.contains(&named), "{words}");
    let words = refused(chain, canonical, "p2");
    let named =
        format!("the thread of message 1 in chat channel ops is bound to conversation {within} ");
    assert!(words.contains(&named), "{words}");
    succeeded(chain, canonical, "p3");
}

#[test]
fn a_conversation_bound_to_a_channel_is_refused_in_a_thread_bound_to_another() {
    let world = schemed();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    channel(&world, "ops");
    world.post(ADA, "ops", "o1", "a thread");
    let ops = opened_at(&world, "ops");
    let within = opened_in_thread(&world, "ops", 1);
    world.post(ADA, "ops", "o2", &format!("<@{}> post here", world.agent));
    let calls = [
        ("q1", "network_call", post("q1", "ops", None)),
        ("q2", "network_call", post("q2", "ops", Some(1))),
    ];
    turn(&world, 4, &calls);
    succeeded(chain, ops, "q1");
    let words = refused(chain, ops, "q2");
    let named =
        format!("the thread of message 1 in chat channel ops is bound to conversation {within} ");
    assert!(words.contains(&named), "{words}");
}

fn opened_in_thread(world: &World, channel: &str, root: u64) -> u64 {
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Thread {
            channel: channel.into(),
            root,
        },
    };
    abi::decode(&world.chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap()
}

fn post(id: &str, channel: &str, thread: Option<u64>) -> Value {
    let anchor = match thread {
        Some(root) => json!([{ "kind": "message", "id": root.to_string() }]),
        None => json!([]),
    };
    let at = json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": channel }, "anchor": anchor });
    let op = json!({ "post_text": { "at": at, "message_id": id, "text": "hi" } });
    json!({ "program": ::conversations::PROGRAM, "op": op })
}

#[test]
fn an_agents_waits_not_over_count_each_until_it_ends_and_fill_once_for_older_ones() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake me at blocks 10 and 30", Some(WINDOW));
    turn(
        &world,
        3,
        &[
            ("w1", "wait_for", height(10)),
            ("w2", "wait_for", height(30)),
        ],
    );
    let (first, second) = (waited(chain, thread, "w1"), waited(chain, thread, "w2"));
    settled(chain, 5);
    assert_eq!(not_over(chain, world.agent), (2, Some(second)));
    chain.at(11, 0);
    assert!(wait_row(chain, first).unwrap().ended.is_some());
    assert_eq!(not_over(chain, world.agent), (1, Some(second)));
    let kept = crate::state::NOT_OVER.key(&(world.agent, second));
    chain.host(PROGRAM).borrow_mut().state.remove(&kept);
    assert_eq!(not_over(chain, world.agent), (0, None));
    chain
        .submit(signed(ADA), PROGRAM, &Op::FillWaitsNotOver { limit: 1 })
        .unwrap();
    chain.at(20, 0);
    assert_eq!(not_over(chain, world.agent), (1, Some(second)));
}
