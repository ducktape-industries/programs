//! Whoever asked for checks hears once, when the last of them is over: a push, a change, a dispatch,
//! a merge and a check run again, each asked by an agent's program that waits on nothing meanwhile.
use crate::common;
use common::*;

const NONE_ON_THE_CHANGE: &str =
    "no checks run on project change 1: no .toml file in .forge/workflows there starts on it";

fn ended(world: &World) -> WorkEnd {
    let sent = world.sent().pop().expect("an op was sent");
    sent.ended.expect("its work is over")
}

fn goes_on(world: &World) -> String {
    let sent = world.sent().pop().expect("an op was sent");
    assert!(sent.goes_on, "its work goes on: {sent:?}");
    assert_eq!(sent.ended, None);
    sent.about.expect("the work has an address")
}

fn is_over_with_its_answer(world: &World) {
    let sent = world.sent().pop().expect("an op was sent");
    assert_eq!((sent.goes_on, sent.ended), (false, None));
}

fn open_op(branch: &str) -> forge::Op {
    forge::Op::ChangeOpen {
        repo: REPO.into(),
        from: Revision::Ref(format!("refs/heads/{branch}").into_bytes()),
        into: MAIN.to_vec(),
        title: "Topic".into(),
        body: String::new(),
        reviewers: Vec::new(),
    }
}

fn branched(world: &mut World, workflow: &str) -> (Oid, Oid) {
    let base = world.commit(&[], &[]);
    world.push(None, base, "main");
    let topic = world.commit(&[base], &[("ci.toml", workflow)]);
    world.push(None, topic, "topic");
    (base, topic)
}

fn said(answer: &[u8]) -> forge::OpReply {
    abi::decode(answer).expect("forge's own answer")
}

#[test]
fn an_op_answers_what_it_did_while_ci_hears_of_it() {
    let mut world = World::new();
    let (_, topic) = branched(&mut world, ON_CHANGE);

    let opened = world.asks(forge::PROGRAM, &open_op("topic")).unwrap();
    assert!(matches!(said(&opened), forge::OpReply::Change { n: 1, .. }));

    let next = world.commit(&[topic], &[("ci.toml", ON_CHANGE)]);
    let push = world.push_op(Some(topic), next, "topic");
    let report = world.asks(forge::PROGRAM, &push).unwrap();
    let report = String::from_utf8(report).unwrap();
    assert!(report.contains("ok refs/heads/topic"), "{report}");
}

#[test]
fn whoever_opens_a_change_hears_once_when_its_last_check_ends() {
    let mut world = World::new();
    let (_, topic) = branched(&mut world, ON_CHANGE_TWO_JOBS);

    world.asks(forge::PROGRAM, &open_op("topic")).unwrap();

    let change = "@ducktape-industries/forge/project/change/1";
    assert_eq!(goes_on(&world), change);
    world.pass(world.check(&topic.to_hex(), "build").id);
    assert_eq!(goes_on(&world), change);
    world.fail(world.check(&topic.to_hex(), "mac").id);

    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Failed);
    assert_eq!(
        end.said,
        "2 checks on project change 1 ended: 1 passed, 1 failed (ci.toml#mac)"
    );
    let log = end.link.expect("the failed check's log");
    assert!(log.contains("/files/home/runner/checks/log"), "{log}");
}

#[test]
fn a_change_whose_checks_all_pass_is_told_done_with_the_change() {
    let mut world = World::new();
    let (_, topic) = branched(&mut world, ON_CHANGE);
    world.asks(forge::PROGRAM, &open_op("topic")).unwrap();

    world.pass(world.check(&topic.to_hex(), "build").id);

    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Done);
    assert_eq!(end.said, "1 check on project change 1 ended: 1 passed");
    assert!(end.link.unwrap().ends_with("/project/change/1"));
}

#[test]
fn whoever_opens_a_change_that_starts_nothing_hears_that_none_run() {
    let mut world = World::new();
    branched(&mut world, BUILD);

    world.asks(forge::PROGRAM, &open_op("topic")).unwrap();

    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Done);
    assert_eq!(end.said, NONE_ON_THE_CHANGE);
}

#[test]
fn a_push_that_starts_no_workflow_is_over_with_its_answer() {
    let mut world = World::new();
    let base = world.commit(&[], &[("ci.toml", BUILD)]);
    let push = world.push_op(None, base, "topic");

    world.asks(forge::PROGRAM, &push).unwrap();

    is_over_with_its_answer(&world);
}

#[test]
fn a_push_where_ci_is_off_is_over_with_its_answer() {
    let mut world = World::off();
    let base = world.commit(&[], &[("ci.toml", BUILD)]);
    let push = world.push_op(None, base, "main");

    world.asks(forge::PROGRAM, &push).unwrap();

    is_over_with_its_answer(&world);
}

#[test]
fn a_push_to_a_branch_and_its_open_change_is_one_end() {
    let mut world = World::new();
    let both = ON_CHANGE_TWO_JOBS.replace("[on]", "[on]\npush = [\"topic\"]");
    let (_, topic) = branched(&mut world, &both);
    world.open("topic");
    let next = world.commit(&[topic], &[("ci.toml", &both)]);
    let push = world.push_op(Some(topic), next, "topic");

    world.asks(forge::PROGRAM, &push).unwrap();

    let checks = world.checks(&next.to_hex());
    assert_eq!(checks.len(), 4);
    for (at, check) in checks.iter().enumerate() {
        assert!(goes_on(&world).ends_with("/change/1"), "after {at}");
        world.pass(check.id);
    }
    let end = ended(&world);
    assert_eq!(end.said, "4 checks on project change 1 ended: 4 passed");
}

#[test]
fn a_newer_push_ends_the_older_ones_wait_as_withdrawn() {
    let mut world = World::new();
    let (_, topic) = branched(&mut world, ON_CHANGE);
    world.open("topic");
    let second = world.commit(&[topic], &[("ci.toml", ON_CHANGE)]);
    let push = world.push_op(Some(topic), second, "topic");
    world.asks(forge::PROGRAM, &push).unwrap();
    goes_on(&world);

    let third = world.commit(&[second], &[("ci.toml", ON_CHANGE)]);
    world.push(Some(second), third, "topic");

    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Withdrawn);
    assert_eq!(end.said, "1 check on project change 1 ended: 1 superseded");
}

#[test]
fn a_dispatch_hears_its_checks_or_that_none_run() {
    let mut world = World::new();
    let nightly = BUILD.replace("push = [\"main\"]", "dispatch = [\"nightly\"]");
    let tip = world.main_with(&nightly);

    world
        .asks(forge::PROGRAM, &world.dispatch("weekly", b""))
        .unwrap();
    let at = &tip.to_hex()[..12];
    let none = format!(
        "no checks run on project at {at} for dispatch weekly: no .toml file in .forge/workflows there starts on it"
    );
    assert_eq!(ended(&world).said, none);

    world
        .asks(forge::PROGRAM, &world.dispatch("nightly", b""))
        .unwrap();
    let about = goes_on(&world);
    assert!(
        about.ends_with(&format!("/project/commit/{tip}")),
        "{about}"
    );
    world.pass(world.check(&tip.to_hex(), "build").id);
    assert_eq!(ended(&world).went, WorkWent::Done);
}

#[test]
fn a_dispatch_where_ci_is_off_hears_how_it_is_turned_on() {
    let mut world = World::new();
    let nightly = BUILD.replace("push = [\"main\"]", "dispatch = [\"nightly\"]");
    let tip = world.main_with(&nightly);
    world.withdraw().unwrap();

    world
        .asks(forge::PROGRAM, &world.dispatch("nightly", b""))
        .unwrap();

    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Failed);
    assert!(end.said.contains("turns it on with Enroll"), "{}", end.said);
    assert!(world.checks(&tip.to_hex()).is_empty());
}

#[test]
fn a_file_that_does_not_parse_is_told_with_its_reason() {
    let mut world = World::new();
    let (_, _) = branched(&mut world, "[on\n");

    world.asks(forge::PROGRAM, &open_op("topic")).unwrap();

    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Failed);
    let told = "1 check on project change 1 ended: 1 errored (ci.toml: ";
    assert!(end.said.starts_with(told), "{}", end.said);
}

#[test]
fn a_booked_step_that_is_refused_whole_still_ends_what_was_asked() {
    let mut world = World::new();
    let (_, topic) = branched(&mut world, ON_CHANGE);
    world
        .asks_unsettled(forge::PROGRAM, &open_op("topic"))
        .unwrap();
    let refused = Op::NotActed {
        ask: 1,
        event: forge::Watched::Opened {
            repo: REPO.into(),
            n: 1,
            from: Revision::Ref(b"refs/heads/topic".to_vec()),
            into: MAIN.to_vec(),
            head: topic.to_hex(),
            by: Principal::Account(WRITER.1),
        },
        refused: scheduler_contract::RunRefused {
            entry: 1,
            refusal: abi::Refusal::new("trap", "out of fuel"),
        },
    };
    let anyone = world.unsettled(OWNER.0, forge_ci::PROGRAM, &refused);
    assert_eq!(anyone.unwrap_err().code, code::UNAUTHORIZED);
    let scheduler = Origin::Program(scheduler::PROGRAM.into());
    world
        .chain
        .submit(scheduler, forge_ci::PROGRAM, &refused)
        .unwrap();
    world.settle();

    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Failed);
    let said = "1 check on project change 1 ended: 1 errored (.forge/workflows: out of fuel)";
    assert_eq!(end.said, said);
}

#[test]
fn whoever_asks_for_a_merge_hears_that_it_landed() {
    let mut world = World::new();
    let topic = world.ready_to_merge(ON_MERGE_ONLY, &["ci.toml#build"], CI_ACCOUNT);

    let asked = world.asks(forge::PROGRAM, &merge_of(topic)).unwrap();

    assert!(matches!(said(&asked), forge::OpReply::Change { n: 1, .. }));
    assert!(goes_on(&world).ends_with("/project/change/1"));
    let staged = world.staged().expect("the change is staged");
    world.pass(world.check(&staged, "build").id);
    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Done);
    assert_eq!(end.said, format!("project change 1 merged as {staged}"));
}

#[test]
fn whoever_asks_for_a_merge_hears_why_it_left_the_line() {
    let mut world = World::new();
    let topic = world.ready_to_merge(ON_MERGE_ONLY, &["ci.toml#build"], CI_ACCOUNT);
    world.asks(forge::PROGRAM, &merge_of(topic)).unwrap();
    let staged = world.staged().expect("the change is staged");

    world.fail(world.check(&staged, "build").id);

    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Failed);
    let left = "project change 1 left its merge line: ci.toml#build failed";
    assert!(end.said.starts_with(left), "{}", end.said);
}

#[test]
fn a_closed_change_withdraws_the_merge_that_waited() {
    let mut world = World::new();
    let topic = world.ready_to_merge(ON_MERGE_ONLY, &["ci.toml#build"], CI_ACCOUNT);
    world.asks(forge::PROGRAM, &merge_of(topic)).unwrap();

    world.close();

    assert_eq!(ended(&world).went, WorkWent::Withdrawn);
}

#[test]
fn a_merge_that_lands_at_once_is_over_with_its_answer() {
    let mut world = World::new();
    let topic = world.ready_to_merge(ON_MERGE_ONLY, &[], CI_ACCOUNT);

    let asked = world.asks(forge::PROGRAM, &merge_of(topic)).unwrap();

    let landed = said(&asked);
    assert!(matches!(
        landed,
        forge::OpReply::Merged {
            change: Some(1),
            ..
        }
    ));

    is_over_with_its_answer(&world);
    assert_ne!(world.head("main"), None);
}

#[test]
fn a_check_run_again_ends_for_whoever_ran_it_again() {
    let mut world = World::new();
    let tip = world.main_with(BUILD);
    let build = world.check(&tip.to_hex(), "build").id;
    world.fail(build);

    world
        .asks(forge_ci::PROGRAM, &Op::Rerun { check: build })
        .unwrap();

    goes_on(&world);
    let again = world.checks(&tip.to_hex()).pop().unwrap();
    world.pass(again.id);
    let at = &tip.to_hex()[..12];
    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Done);
    assert_eq!(
        end.said,
        format!("1 check on project main at {at} ended: 1 passed")
    );
}

#[test]
fn a_trigger_and_a_start_that_run_nothing_say_so() {
    let mut world = World::new();
    let quiet = BUILD.replace("push = [\"main\"]", "trigger = false");
    let (_, topic) = branched(&mut world, &quiet);
    world.open("topic");

    world
        .asks(
            forge_ci::PROGRAM,
            &Op::Trigger {
                repo: REPO.into(),
                commit: topic.to_hex(),
            },
        )
        .unwrap();
    assert!(
        ended(&world)
            .said
            .starts_with("no checks run on project at")
    );

    let start = Op::Start {
        repo: REPO.into(),
        change: 1,
    };
    world.asks(forge_ci::PROGRAM, &start).unwrap();
    assert_eq!(ended(&world).said, NONE_ON_THE_CHANGE);
}

#[test]
fn turning_ci_off_ends_what_was_asked() {
    let mut world = World::new();
    let base = world.commit(&[], &[("ci.toml", BUILD)]);
    let push = world.push_op(None, base, "main");
    world.asks(forge::PROGRAM, &push).unwrap();
    goes_on(&world);

    world.withdraw().unwrap();

    assert_eq!(ended(&world).went, WorkWent::Withdrawn);
}

#[test]
fn whoever_asks_second_hears_the_end_of_what_goes_already() {
    let mut world = World::new();
    let at = world.main_with(BUILD).to_hex();
    let build = world.check(&at, "build").id;
    world.fail(build);
    let trigger = Op::Trigger {
        repo: REPO.into(),
        commit: at.clone(),
    };
    for asked in [Op::Rerun { check: build }, trigger] {
        world.ci(&asked).unwrap();
        let first = world.check(&at, "build").id;

        world.asks(forge_ci::PROGRAM, &asked).unwrap();

        goes_on(&world);
        assert_eq!(world.check(&at, "build").id, first);
        world.pass(first);
        assert_eq!(ended(&world).went, WorkWent::Done);
    }
}

#[test]
fn a_merge_asked_for_twice_is_told_to_both() {
    let mut world = World::new();
    let topic = world.ready_to_merge(ON_MERGE_ONLY, &["ci.toml#build"], CI_ACCOUNT);
    for _ in 0..2 {
        let asked = world.asks(forge::PROGRAM, &merge_of(topic)).unwrap();
        assert!(matches!(said(&asked), forge::OpReply::Change { n: 1, .. }));
        goes_on(&world);
    }

    let staged = world.staged().expect("the change is staged");
    world.pass(world.check(&staged, "build").id);

    let sent = world.sent();
    assert_eq!(sent.len(), 2);
    for sent in sent {
        assert_eq!(sent.ended.map(|end| end.went), Some(WorkWent::Done));
    }
}

#[test]
fn whoever_asks_for_a_check_nobody_is_there_to_take_hears_that_it_waits() {
    let mut world = World::new();
    let to_an_account = "runs-on = [\"mac\"]\nrunners = [4]";
    let nobody_yet = ON_CHANGE.replace(to_an_account, "runs-on = [\"busy\"]");
    let (_, topic) = branched(&mut world, &nobody_yet);
    world.asks(forge::PROGRAM, &open_op("topic")).unwrap();
    goes_on(&world);
    let check = world.check(&topic.to_hex(), "build");
    assert_eq!(check.state, State::Queued);

    let why = "no computer of this network offers to run checks";
    world.machine(&ToldMachine::Say(Op::Untaken {
        check: check.id,
        why: why.into(),
    }));

    let end = ended(&world);
    assert_eq!(end.went, WorkWent::Failed);
    let waits = format!("1 of 1 checks on project change 1 wait and have not run: {why}. ");
    assert!(end.said.starts_with(&waits), "{}", end.said);
    let waiting = world.check_by_id(check.id);
    assert_eq!(
        (waiting.state, waiting.summary.as_str()),
        (State::Queued, why)
    );

    world.machine(&ToldMachine::Say(Op::Claim {
        check: check.id,
        at: None,
    }));
    let running = world.check_by_id(check.id);
    assert_eq!(
        (running.state, running.summary.as_str()),
        (State::Running, "")
    );
}
