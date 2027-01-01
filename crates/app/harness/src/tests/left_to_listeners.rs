//! What a person asked at a room's top level of an agent whose model is gone for good: who takes it over, and
//! what stays where it is.
use super::buried::another_agent;
use super::final_errors::{fails, rate_limited};
use super::*;

fn listens(world: &World, agent: AccountNumber) {
    let choice = ::conversations::Op::ChooseForMany {
        accounts: vec![agent],
        resource: chat::room("general"),
        listening: true,
        notices: None,
    };
    world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &choice)
        .unwrap();
}

fn hello_answered(world: &World) {
    world.opened("m0", "hello", Some(WINDOW));
    world.chain.at(3, 0);
    says_hi(&world.chain);
}

fn says_hi(chain: &MockChain) {
    let hi = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, hi, "end_turn");
}

fn answers_its_manager_alone(world: &World, agent: AccountNumber) {
    let its_manager_alone = identity::Op::SetOwnership {
        account: agent,
        ownership: ::program::Ownership::Owner,
    };
    identity_op(&world.chain, ADA, its_manager_alone).unwrap();
}

fn heard_by(chain: &MockChain, agent: AccountNumber) -> Vec<String> {
    let asked = Query::Threads {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Threads(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!("harness answers an agent's conversations")
    };
    let heard = page.items.iter().flat_map(|row| frames(chain, row.id));
    heard
        .filter(Body::heard_input)
        .map(|body| body.text())
        .collect()
}

fn owes(chain: &MockChain, agent: AccountNumber) -> Vec<String> {
    let asked = Query::Owed {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Owed(page) = chain.query(&harness(), &asked).unwrap() else {
        panic!("harness answers what an agent owes")
    };
    page.items.into_iter().map(|owed| owed.message_id).collect()
}

fn asked(world: &World) {
    world.opened_owing("m1", "how many were sold?", Some(WINDOW));
    world.chain.at(3, 0);
}

#[test]
fn it_goes_to_the_agent_that_listens_there_with_why_and_is_no_longer_the_first_ones() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    listens(&world, kit);
    asked(&world);
    assert!(
        heard_by(chain, kit).is_empty(),
        "it went to the one it tags"
    );
    fails(chain);
    let heard = heard_by(chain, kit);
    let [message, why] = &heard[..] else {
        panic!("the message, and why it came: {heard:?}")
    };
    assert!(message.contains("how many were sold?"), "{message}");
    assert!(why.contains("can't answer it"), "{why}");
    assert!(why.contains("malformed request"), "{why}");
    assert!(!why.contains("may have done part of it"), "{why}");
    assert_eq!(owes(chain, kit), ["m1"]);
    assert!(owes(chain, world.agent).is_empty());
    assert_eq!(called(chain).len(), 1, "it is asked at once");

    let adds = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), Some(1)),
        message_id: "m2".into(),
        blocks: ::conversations::parse_message("in December"),
        in_timeline: false,
    };
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &adds)
        .unwrap();
    assert_eq!(owes(chain, kit), ["m1", "m2"], "what she adds goes along");
}

#[test]
fn with_nobody_listening_it_stays_with_the_agent_it_went_to() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    asked(&world);
    fails(chain);
    assert!(heard_by(chain, kit).is_empty());
    assert_eq!(owes(chain, world.agent), ["m1"]);
}

#[test]
fn a_listener_that_fails_there_too_passes_it_on_and_it_never_comes_round() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    let olive = another_agent(&world, "Olive");
    listens(&world, kit);
    listens(&world, olive);
    listens(&world, world.agent);
    asked(&world);
    fails(chain);
    assert_eq!(owes(chain, kit), ["m1"]);
    chain.at(5, 0);
    fails(chain);
    assert_eq!(owes(chain, olive), ["m1"]);
    assert!(owes(chain, kit).is_empty());
    chain.at(7, 0);
    fails(chain);
    assert!(called(chain).is_empty(), "nobody is left to ask");
    assert_eq!(owes(chain, olive), ["m1"]);
}

#[test]
fn a_listener_that_doesnt_answer_who_wrote_it_takes_nothing_over() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    listens(&world, kit);
    hello_answered(&world);
    answers_its_manager_alone(&world, kit);
    chain.at(5, 0);
    let asked = format!("<@{}> how many were sold?", world.agent);
    world.post_owing(BO, "general", "m1", &asked);
    chain.at(6, 0);
    fails(chain);
    assert!(heard_by(chain, kit).is_empty());
    assert_eq!(owes(chain, world.agent), ["m1"]);
}

#[test]
fn a_listener_the_message_tags_itself_hears_it_once() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    listens(&world, kit);
    hello_answered(&world);
    chain.at(5, 0);
    let both = format!("<@{}> <@{kit}> and in November?", world.agent);
    world.post_owing(ADA, "general", "m2", &both);
    let calls = called(chain);
    assert_eq!(calls.len(), 2, "each is asked for its own part");
    chain.at(6, 0);
    for call in &calls {
        answer(
            chain,
            call,
            Answer::Output(super::final_errors::refused_for_good()),
        );
    }
    assert_eq!(heard_by(chain, kit).len(), 1);
}

fn retried(world: &World) {
    let thread = world.threads()[0].id;
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Retry { thread })
        .unwrap();
}

/// What its model is asked now, whole.
fn is_asked(chain: &MockChain) -> String {
    let (request, _) = open_request(chain);
    body(chain, &request).to_string()
}

#[test]
fn once_its_model_answers_again_the_first_one_leaves_what_went_on_alone() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    listens(&world, kit);
    asked(&world);
    fails(chain);
    answered_by(chain, kit);
    chain.at(5, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Twelve." }]),
        "end_turn",
    );
    retried(&world);
    chain.at(7, 0);
    assert!(called(chain).is_empty(), "nothing is its to answer");
    assert!(super::final_errors::final_errors(&world).is_empty());

    world.post_owing(
        ADA,
        "general",
        "m3",
        &format!("<@{}> and now?", world.agent),
    );
    chain.at(8, 0);
    let asked = is_asked(chain);
    assert!(asked.contains("went on to Kit"), "{asked}");
    assert!(asked.contains("and now?"), "{asked}");
}

#[test]
fn a_cutoff_is_no_new_task_once_the_listener_takes_over() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    listens(&world, kit);
    begun(&world);
    for height in [5, 6] {
        chain.at(height, 0);
        model_says(chain, json!([{"type":"text", "text":"Twel"}]), "max_tokens");
    }
    let heard = heard_by(chain, kit);
    assert!(
        heard
            .last()
            .unwrap()
            .contains("Scout may have done part of it")
    );
    answered_by(chain, kit);
    chain.at(7, 0);
    says_hi(chain);
    retried(&world);
    assert!(called(chain).is_empty());
    assert!(super::final_errors::final_errors(&world).is_empty());
}

#[test]
fn what_went_on_to_nobody_is_asked_again_and_the_rest_reads_as_gone() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    listens(&world, kit);
    answers_its_manager_alone(&world, kit);
    world.opened("m0", "hello", Some(WINDOW));
    chain.at(3, 0);
    let tagged = |words: &str| format!("<@{}> {words}", world.agent);
    world.post_owing(ADA, "general", "m1", &tagged("how many were sold?"));
    world.post_owing(BO, "general", "m2", &tagged("where is the key?"));
    says_hi(chain);
    chain.at(4, 0);
    fails(chain);
    assert_eq!(owes(chain, kit), ["m1"]);
    assert_eq!(owes(chain, world.agent), ["m2"]);
    chain.at(5, 0);
    fails(chain);
    retried(&world);
    chain.at(7, 0);
    let asked = is_asked(chain);
    assert!(asked.contains("where is the key?"), "{asked}");
    assert!(asked.contains("went on to Kit"), "{asked}");
}

#[test]
fn whoever_takes_over_what_was_begun_is_told_where_to_read_how_far_it_came() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    let olive = another_agent(&world, "Olive");
    listens(&world, kit);
    listens(&world, olive);
    begun(&world);
    fails(chain);
    let heard = heard_by(chain, kit);
    let why = heard.last().expect("why it came");
    let thread = world.threads()[0].id;
    assert!(why.contains("Scout may have done part of it"), "{why}");
    assert!(
        why.contains(&format!("its conversation {thread} ")),
        "{why}"
    );

    chain.at(6, 0);
    fails(chain);
    let heard = heard_by(chain, olive);
    let why = heard.last().expect("why it came");
    assert!(why.contains("Kit may have done part of it"), "{why}");
}

/// The agent was asked, called a tool, and its model is asked on.
fn begun(world: &World) {
    asked(world);
    let call = tool_use("toolu_l", "network_accounts", json!({}));
    model_says(&world.chain, json!([call]), "tool_use");
    world.chain.at(4, 0);
}

#[test]
fn an_agent_outside_that_hears_no_notice_takes_over_only_what_nobody_began() {
    let takes_over = |was_begun: bool| {
        let world = world();
        let claude = super::external::keeper(&world);
        super::external::opened_outside(&world, ADA, claude);
        listens(&world, claude);
        match was_begun {
            true => begun(&world),
            false => asked(&world),
        }
        fails(&world.chain);
        owes(&world.chain, claude)
    };
    assert_eq!(takes_over(false), ["m1"]);
    assert!(takes_over(true).is_empty());
}

#[test]
fn what_came_while_its_last_turn_was_being_written_goes_on_too() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    listens(&world, kit);
    world.opened("m0", "hello", Some(WINDOW));
    chain.at(3, 0);
    let tagged = format!("<@{}> how many were sold?", world.agent);
    world.post_owing(ADA, "general", "m1", &tagged);
    says_hi(chain);
    chain.at(4, 0);
    fails(chain);
    assert_eq!(owes(chain, kit), ["m1"]);
    retried(&world);
    chain.at(8, 0);
    let asked_again = called(chain).into_iter();
    assert_eq!(asked_again.count(), 1, "Kit alone is asked");
}

#[test]
fn a_model_that_is_asked_again_by_itself_keeps_what_it_was_asked() {
    let world = world();
    let chain = &world.chain;
    let kit = another_agent(&world, "Kit");
    listens(&world, kit);
    asked(&world);
    let (request, _) = open_request(chain);
    answer(chain, &request, Answer::Output(rate_limited()));
    assert!(heard_by(chain, kit).is_empty());
    assert_eq!(owes(chain, world.agent), ["m1"]);
}
