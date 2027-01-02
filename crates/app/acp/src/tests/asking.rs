//! What a command asks before a step, and who answers.
use super::*;

fn asks(world: &World, id: u64) -> Result<(), Error> {
    let question = Question {
        title: "Run cargo test".into(),
        shows: "in /home/ada/garden".into(),
    };
    let kept = vec![1, 2, 3];
    world.says(NODE, &Op::Asks { id, question, kept })
}

fn answers(world: &World, key: &[u8], id: u64, yes: bool) -> Result<(), Error> {
    let answer = Op::Answer { id, yes };
    world.chain.submit(by(key), PROGRAM, &answer).map(drop)
}

fn told(world: &World) -> Vec<(Vec<u8>, u64)> {
    TOLD.all(&world.reads()).unwrap()
}

#[test]
fn a_question_waits_for_one_person_alone_and_the_turn_goes_on_by_the_answer() {
    let world = world();
    let id = world.begun();
    asks(&world, id).unwrap();
    let kept = vec![1, 2, 3];
    let asking = Stage::Asking { kept: kept.clone() };
    assert_eq!(world.stage(id), Some(asking));
    let waiting = world.waiting_for_ada();
    let [asked] = waiting.as_slice() else {
        panic!("one question, not {waiting:?}");
    };
    assert!(asked.why.starts_with("Neon asks: Run cargo test\n"));
    let by_another = answers(&world, OTHER_KEY, id, true).unwrap_err();
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    let speaks = world.says(NODE, &Op::Events(vec![event(id, 1, "meanwhile")]));
    assert_eq!(speaks.unwrap_err().code, code::WRONG_STATE);
    answers(&world, OWNER_KEY, id, true).unwrap();
    assert_eq!(world.waiting_for_ada(), []);
    let stage = Stage::Told { yes: true, kept };
    assert_eq!(world.stage(id), Some(stage));
    assert_eq!(told(&world), [(NODE.to_vec(), id)]);
    let twice = answers(&world, OWNER_KEY, id, false).unwrap_err();
    assert_eq!(twice.code, code::WRONG_STATE);
    world.says(NODE, &Op::GoesOn { id }).unwrap();
    assert_eq!(told(&world), []);
    let twice = world.says(NODE, &Op::GoesOn { id }).unwrap_err();
    assert_eq!(twice.code, code::WRONG_STATE);
    asks(&world, id).unwrap();
    assert_eq!(world.waiting_for_ada().len(), 1, "it asks again");
    answers(&world, OWNER_KEY, id, false).unwrap();
    assert!(matches!(
        world.stage(id),
        Some(Stage::Told { yes: false, .. })
    ));
}

#[test]
fn a_step_is_allowed_in_person_and_refused_by_whoever_was_entrusted_too() {
    let world = world();
    let id = world.begun();
    asks(&world, id).unwrap();
    let as_ada = sends_as(&world.chain, world.owner, OWNER_KEY, &["answer"]);
    let refused = as_ada(Op::Answer { id, yes: true }).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(refused.message.contains("in person"), "{refused}");
    assert_eq!(world.waiting_for_ada().len(), 1);
    as_ada(Op::Answer { id, yes: false }).unwrap();
    assert!(matches!(
        world.stage(id),
        Some(Stage::Told { yes: false, .. })
    ));
}

#[test]
fn a_step_is_allowed_at_once_while_its_person_wants_nobody_to_ask_them() {
    let world = world();
    let id = world.begun();
    let others = vec![world.agent];
    let agree = identity::Op::AgreeAhead { others };
    identity_op(&world.chain, OWNER_KEY, &agree);
    asks(&world, id).unwrap();
    assert_eq!(world.waiting_for_ada(), []);
    let kept = vec![1, 2, 3];
    assert_eq!(world.stage(id), Some(Stage::Told { yes: true, kept }));
    world.says(NODE, &Op::GoesOn { id }).unwrap();
    identity_op(&world.chain, OWNER_KEY, &identity::Op::AskMeAgain);
    asks(&world, id).unwrap();
    assert_eq!(world.waiting_for_ada().len(), 1);
}

#[test]
fn where_nobody_could_answer_a_question_it_is_answered_no() {
    let world = founded(MockHost::roles());
    approves(&world.chain, NODE, CODER, Some([9; 32]));
    let id = world.begun();
    asks(&world, id).unwrap();
    assert!(matches!(
        world.stage(id),
        Some(Stage::Told { yes: false, .. })
    ));
}

#[test]
fn a_step_is_allowed_by_who_approved_the_command_and_only_while_they_manage_the_agent() {
    let world = world();
    let id = world.begun();
    asks(&world, id).unwrap();
    let handed_on = identity::Op::SetManager {
        account: world.agent,
        manager: world.other,
    };
    identity_op(&world.chain, OWNER_KEY, &handed_on);
    for key in [OTHER_KEY, OWNER_KEY] {
        let refused = answers(&world, key, id, true).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{refused}");
    }
    answers(&world, OWNER_KEY, id, false).expect("a no is always theirs to give");
    world.says(NODE, &Op::GoesOn { id }).unwrap();
    asks(&world, id).unwrap();
    assert!(matches!(
        world.stage(id),
        Some(Stage::Told { yes: false, .. })
    ));
    assert_eq!(world.waiting_for_ada(), [], "nobody can allow it any more");
}

#[test]
fn a_question_is_asked_no_more_once_its_turn_is_taken_back() {
    let world = world();
    let id = world.begun();
    asks(&world, id).unwrap();
    world.withdraws();
    assert_eq!(world.waiting_for_ada(), []);
    let late = answers(&world, OWNER_KEY, id, true).unwrap_err();
    assert_eq!(late.code, code::NOT_FOUND);
    assert_eq!(told(&world), []);
}
