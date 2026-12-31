//! The turns of an agent harness doesn't run: while it keeps a conversation of its own open, every
//! rule that gives another agent the turn puts its message on the list of what it owes, asking no
//! model, and its own key, or closing that conversation, takes it off.
use super::external::{keeper, opened_outside};
use super::handoff::{handed_to, said_in_thread};
use super::*;

pub(super) fn owes(world: &World, agent: AccountNumber) -> Vec<String> {
    let asked = Query::Owed {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Owed(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers what an agent owes")
    };
    (page.items.into_iter())
        .map(|owed| owed.message_id)
        .collect()
}

pub(super) fn outside(world: &World) -> (AccountNumber, u64) {
    let agent = keeper(world);
    keyed(&world.chain, agent);
    (agent, opened_outside(world, &key_of(agent), agent))
}

fn closes(world: &World, thread: u64) {
    let close = Op::Close { thread };
    world.chain.submit(signed(ADA), PROGRAM, &close).unwrap();
}

fn open_conversations(world: &World, agent: AccountNumber) -> Vec<u64> {
    let asked = Query::Threads {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Threads(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers an agent's conversations")
    };
    let open = page.items.into_iter().filter(|row| !row.closed);
    open.map(|row| row.id).collect()
}

#[test]
fn a_tag_is_owed_an_answer_while_the_agent_keeps_a_conversation_and_no_model_is_asked() {
    let world = world();
    let agent = keeper(&world);
    let asks = format!("<@{agent}> who builds it?");
    world.post_owing(ADA, "general", "m1", &asks);
    assert!(owes(&world, agent).is_empty(), "nobody would read it");
    let kept = opened_outside(&world, ADA, agent);
    world.post_owing(ADA, "general", "m2", &asks);
    assert_eq!(owes(&world, agent), ["m2"]);
    assert!(called(&world.chain).is_empty(), "no model is asked");
    assert_eq!(open_conversations(&world, agent), [kept]);
    assert_eq!(thread_row(&world.chain, kept).frames, 0);
}

#[test]
fn a_persons_untagged_word_is_its_turn_where_it_spoke_last_and_nowhere_else() {
    let world = world();
    let (agent, _) = outside(&world);
    world.post_owing(ADA, "general", "m1", "who builds it?");
    assert!(
        owes(&world, agent).is_empty(),
        "nothing makes this its turn"
    );
    said_in_thread(&world, &key_of(agent), 1, "a1", "I do");
    said_in_thread(&world, BO, 1, "m2", "by when?");
    assert_eq!(owes(&world, agent), ["m2"]);
    said_in_thread(&world, &key_of(agent), 1, "a2", "tomorrow");
    assert!(owes(&world, agent).is_empty(), "its post answers");
    let to_another = format!("<@{}> is that right?", world.agent);
    said_in_thread(&world, BO, 1, "m3", &to_another);
    assert!(owes(&world, agent).is_empty(), "the tag named another");
}

#[test]
fn one_that_answers_its_manager_alone_is_owed_the_answer_of_whom_it_asked() {
    let world = world();
    let (agent, _) = outside(&world);
    let alone = identity::Op::SetOwnership {
        account: agent,
        ownership: ::program::Ownership::Owner,
    };
    identity_op(&world.chain, ADA, alone).unwrap();
    world.post_owing(ADA, "general", "m1", "who builds it?");
    said_in_thread(&world, BO, 1, "b1", &format!("<@{agent}> do you?"));
    assert!(owes(&world, agent).is_empty());
    let asks = format!("<@{}> which wood?", world.bo);
    said_in_thread(&world, &key_of(agent), 1, "a1", &asks);
    said_in_thread(&world, BO, 1, "b2", "oak");
    assert_eq!(owes(&world, agent), ["b2"]);
}

#[test]
fn it_marks_one_that_needs_no_words_answered() {
    let world = world();
    let (agent, _) = outside(&world);
    world.post_owing(ADA, "general", "m1", &format!("<@{agent}> thanks"));
    assert_eq!(owes(&world, agent), ["m1"]);
    answered_by(&world.chain, agent);
    assert!(owes(&world, agent).is_empty());
}

#[test]
fn its_answer_goes_back_to_the_agent_that_tagged_it() {
    let world = world();
    let (agent, _) = outside(&world);
    let scout = world.opened("m1", "who builds it?", Some(WINDOW));
    let hands_on = format!("<@{agent}> do you?");
    said_in_thread(&world, &key_of(world.agent), 1, "a1", &hands_on);
    assert_eq!(owes(&world, agent), ["a1"]);
    assert!(handed_to(&world.chain, scout, agent));
    said_in_thread(&world, &key_of(agent), 1, "r1", "I do");
    assert!(!handed_to(&world.chain, scout, agent));
    let heard = held(&world.chain, scout).into_iter();
    let heard = heard.chain(frames(&world.chain, scout));
    assert!(
        heard
            .filter(Body::heard_input)
            .any(|body| body.text().ends_with("I do")),
        "the agent that waited hears it"
    );
}

#[test]
fn closing_its_last_conversation_ends_what_it_owes_and_whoever_waits_for_it() {
    let world = world();
    let (agent, first) = outside(&world);
    let second = opened_outside(&world, ADA, agent);
    let scout = world.opened("m1", "who builds it?", Some(WINDOW));
    let hands_on = format!("<@{agent}> do you?");
    said_in_thread(&world, &key_of(world.agent), 1, "a1", &hands_on);
    closes(&world, second);
    assert_eq!(owes(&world, agent), ["a1"], "it keeps another one open");
    assert!(handed_to(&world.chain, scout, agent));
    closes(&world, first);
    assert!(owes(&world, agent).is_empty());
    assert!(!handed_to(&world.chain, scout, agent));
    world.post_owing(ADA, "general", "m2", &format!("<@{agent}> still there?"));
    assert!(owes(&world, agent).is_empty());
}

#[test]
fn an_author_it_does_not_answer_is_on_no_list_and_waits_for_nothing() {
    let world = world();
    let (agent, _) = outside(&world);
    let to_its_manager_alone = identity::Op::SetOwnership {
        account: agent,
        ownership: ::program::Ownership::Owner,
    };
    identity_op(&world.chain, ADA, to_its_manager_alone).unwrap();
    let scout = world.opened("m1", "who builds it?", Some(WINDOW));
    let hands_on = format!("<@{agent}> do you?");
    said_in_thread(&world, &key_of(world.agent), 1, "a1", &hands_on);
    assert!(owes(&world, agent).is_empty());
    assert!(!handed_to(&world.chain, scout, agent));
    said_in_thread(&world, ADA, 1, "m2", &hands_on);
    assert_eq!(owes(&world, agent), ["m2"], "its manager is answered");
}

#[test]
fn a_person_and_a_suspended_agent_that_keep_a_conversation_owe_nothing() {
    let world = world();
    let (agent, _) = outside(&world);
    let suspend = identity::Op::Suspend { account: agent };
    identity_op(&world.chain, ADA, suspend).unwrap();
    opened_outside(&world, ADA, world.ada);
    let tags_both = format!("<@{agent}> <@{}> who builds it?", world.ada);
    world.post_owing(BO, "general", "m1", &tags_both);
    assert!(owes(&world, agent).is_empty());
    assert!(owes(&world, world.ada).is_empty());
}

#[test]
fn an_agent_harness_runs_since_is_handed_what_it_owes_as_its_own_conversation_closes() {
    let world = world();
    let (agent, kept) = outside(&world);
    world.post_owing(ADA, "general", "m1", &format!("<@{agent}> who builds it?"));
    scripted(&world.chain, agent, CONFIG);
    closes(&world, kept);
    assert_eq!(owes(&world, agent), ["m1"]);
    let [run] = open_conversations(&world, agent)[..] else {
        panic!("one conversation harness runs")
    };
    let heard = held(&world.chain, run).into_iter();
    let heard = heard.chain(frames(&world.chain, run));
    assert!(
        heard
            .filter(Body::heard_input)
            .any(|body| body.text().ends_with("who builds it?"))
    );
}
