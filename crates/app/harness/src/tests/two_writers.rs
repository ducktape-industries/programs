//! Two people, or one on two devices, who press the same thing on a conversation in the same
//! block, in either order and late: what each is answered, and what stands after both.
use super::conversations::{bind, in_room, renew_of, renewed, room};
use super::model_change::{settings, status};
use super::network::{http_answer, pods_answer, pods_get, served};
use super::schedule::{at, booking, entry_of, schemed, turn};
use super::*;

fn vote() -> Origin {
    Origin::Program(::program::MockHost::role(abi::role::VALIDATORS))
}

fn open_conversations(world: &World) -> Vec<u64> {
    let mut open: Vec<u64> = world
        .threads()
        .into_iter()
        .filter(|row| !row.closed)
        .map(|row| row.id)
        .collect();
    open.sort_unstable();
    open
}

#[test]
fn two_who_renew_one_conversation_are_answered_the_same_heir() {
    let world = world();
    room(&world, "j-a");
    let first = bind(&world, ADA, in_room("j-a")).unwrap();
    let heir = renew_of(&world, first).unwrap();
    assert_ne!(heir, first);
    assert_eq!(renew_of(&world, first).unwrap(), heir);
    assert_eq!(open_conversations(&world), [heir], "one heir, not two");

    let next = renew_of(&world, heir).unwrap();
    assert_eq!(
        renew_of(&world, first).unwrap(),
        next,
        "a renew that comes late is answered the one that stands now"
    );
}

#[test]
fn two_who_open_a_place_are_answered_one_conversation() {
    let world = world();
    room(&world, "j-a");
    let first = bind(&world, ADA, in_room("j-a")).unwrap();
    assert_eq!(bind(&world, BO, in_room("j-a")).unwrap(), first);
    assert_eq!(open_conversations(&world), [first]);
}

#[test]
fn two_who_start_a_fresh_conversation_get_one_until_something_is_said_in_it() {
    let world = world();
    let chain = &world.chain;
    let new = Op::NewThread { agent: world.agent };
    let first = renewed(chain, ADA, &new).unwrap();
    assert_eq!(renewed(chain, ADA, &new).unwrap(), first);
    assert_eq!(open_conversations(&world), [first]);

    let heard = world.opened("m1", "remember the plan", Some(WINDOW));
    assert_eq!(heard, first);
    let second = renewed(chain, ADA, &new).unwrap();
    assert_ne!(
        second, first,
        "one with words in it is left for a fresh one"
    );
}

#[test]
fn binding_a_conversation_to_a_place_it_is_bound_to_changes_nothing() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    room(&world, "j-b");
    let thread = bind(&world, ADA, in_room("j-a")).unwrap();
    let to_b = Op::Bind {
        thread,
        place: in_room("j-b"),
    };
    chain.submit(signed(ADA), PROGRAM, &to_b).unwrap();
    chain.submit(signed(ADA), PROGRAM, &to_b).unwrap();
    assert_eq!(bind(&world, ADA, in_room("j-b")).unwrap(), thread);
}

fn change_to(thread: u64, expected: &str, destination: &str) -> Op {
    Op::ChangeModel {
        thread,
        expected: settings(expected),
        destination: settings(destination),
        compact: false,
    }
}

#[test]
fn two_who_ask_for_one_model_ask_once_and_one_who_asks_for_another_hears_whose_stands() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    let kept_already = change_to(thread, "claude-before", MODEL);
    chain.submit(signed(ADA), PROGRAM, &kept_already).unwrap();
    let Reply::ModelChange(none) = chain
        .query(PROGRAM, &Query::ModelChange { thread })
        .unwrap()
    else {
        panic!("ModelChange answers as ModelChange")
    };
    assert_eq!(none, None, "it runs that model already");

    let to_next = change_to(thread, MODEL, "claude-next");
    chain.submit(signed(ADA), PROGRAM, &to_next).unwrap();
    let asked = (status(chain, thread), thread_row(chain, thread).frames);
    chain.submit(signed(ADA), PROGRAM, &to_next).unwrap();
    let after = (status(chain, thread), thread_row(chain, thread).frames);
    assert_eq!(after, asked, "the second press says nothing more");

    let to_other = change_to(thread, MODEL, "claude-other");
    let refused = chain.submit(signed(ADA), PROGRAM, &to_other).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let who = format!("account {}", world.ada);
    for said in [who.as_str(), "claude-next"] {
        assert!(refused.message.contains(said), "{}", refused.message);
    }
    assert_eq!(status(chain, thread).destination, settings("claude-next"));

    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    let refused = chain.submit(signed(ADA), PROGRAM, &to_other).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("closed"), "{}", refused.message);
}

#[test]
fn a_model_change_over_one_applied_meanwhile_is_refused_naming_the_model_it_runs_now() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    super::kept::done(chain);
    let late = change_to(thread, "claude-before", "claude-next");
    let refused = chain.submit(signed(ADA), PROGRAM, &late).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    for said in [MODEL, "claude-before"] {
        assert!(refused.message.contains(said), "{}", refused.message);
    }
}

fn listener(program: &str, tag: u8) -> Extension {
    Extension {
        program: program.into(),
        deliver: vec![tag],
    }
}

#[test]
fn two_who_each_add_a_program_both_have_theirs_and_one_taken_away_stays_away() {
    let world = world();
    let chain = &world.chain;
    let change = |add: Vec<Extension>, remove: Vec<String>| Op::ChangeExtensions { add, remove };
    let listed = || {
        let Reply::Extensions(listed) = chain.query(PROGRAM, &Query::Extensions).unwrap() else {
            panic!("Extensions answers as Extensions")
        };
        listed
    };
    let first = change(vec![listener("memory", 1)], Vec::new());
    assert!(chain.submit(signed(BO), PROGRAM, &first).is_err());
    chain.submit(vote(), PROGRAM, &first).unwrap();
    let second = change(vec![listener("digest", 2)], Vec::new());
    chain.submit(vote(), PROGRAM, &second).unwrap();
    chain.submit(vote(), PROGRAM, &first).unwrap();
    assert_eq!(listed(), [listener("memory", 1), listener("digest", 2)]);

    let away = change(Vec::new(), vec!["memory".into()]);
    chain.submit(vote(), PROGRAM, &away).unwrap();
    chain.submit(vote(), PROGRAM, &away).unwrap();
    let anew = change(vec![listener("digest", 3)], Vec::new());
    chain.submit(vote(), PROGRAM, &anew).unwrap();
    assert_eq!(listed(), [listener("digest", 3)]);
}

#[test]
fn a_run_that_started_is_not_cancelled_and_its_answer_still_arrives() {
    let world = schemed();
    let chain = &world.chain;
    served(chain);
    let thread = world.opened("m1", "check the pod at block 10", Some(WINDOW));
    let check = at(10, pods_get("/v1/pods/p"));
    turn(&world, 3, &[("b1", "schedule_run", check)]);
    let entry = entry_of(chain, thread, "b1");
    chain.at(11, 0);
    turn(
        &world,
        12,
        &[("c1", "schedule_cancel", json!({ "entry": entry }))],
    );
    let (told, refused) = result_of(chain, thread, "c1");
    assert!(refused, "{told}");
    assert!(told.contains("started at block 10"), "{told}");

    let answer = http_answer(200, "application/json", br#"{"pod": "p"}"#);
    pods_answer(chain, "/v1/pods/p", answer);
    let ran = booking(chain, entry).unwrap().ran.unwrap();
    assert!(!ran.failed, "{}", ran.text);
}
