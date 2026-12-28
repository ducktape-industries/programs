//! A change's own checks: its workflow files as a merge would leave them, ended with its head, its
//! target's jobs or the change itself; and who may start or repeat checks.
use crate::common;
use common::*;

fn topic_and_main(world: &mut World, base: &str, topic: &str, main: &str) -> (Oid, Oid) {
    let base = world.commit(&[], &[("ci.toml", base)]);
    let topic = world.commit(&[base], &[("ci.toml", topic)]);
    let main = world.commit(&[base], &[("ci.toml", main)]);
    world.push(None, main, "main");
    world.push(None, topic, "topic");
    (topic, main)
}

#[test]
fn a_new_head_ends_its_older_heads_run_even_once_started() {
    let mut world = World::new();
    let (first, _) = topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.open("topic");
    let started = world.check(&first.to_hex(), "build").id;
    world.claim(started);

    let second = world.commit(&[first], &[("ci.toml", ON_CHANGE)]);
    world.push(Some(first), second, "topic");

    assert_eq!(world.check_by_id(started).state, State::Superseded);
    assert_eq!(world.check(&second.to_hex(), "build").state, State::Queued);
    assert!(world.mac(&passed(started)).is_err());
    let updated = world.runs(Event::Updated { n: 1 });
    assert_eq!(updated.len(), 1);
    let target = updated[0].target.as_ref().expect("read against main");
    assert_eq!(target.branch, "main");
}

#[test]
fn a_changes_own_checks_go_before_a_pushs_and_after_a_merge_lines() {
    let mut world = World::new();
    topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.open("topic");
    let offers = world.offered(MAC.1);
    let turns: Vec<(bool, bool)> = (offers.iter())
        .map(|offer| (offer.ahead, offer.first.0))
        .collect();
    assert_eq!(
        turns,
        [(true, false)],
        "whoever merges the change waits on it, and nobody else"
    );
}

#[test]
fn closing_a_change_ends_what_its_head_still_runs() {
    let mut world = World::new();
    let (topic, _) = topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.open("topic");

    world.close();

    let build = world.check(&topic.to_hex(), "build");
    assert_eq!(build.state, State::Superseded);
    assert!(world.waiting_for_mac().is_empty());
}

#[test]
fn a_change_runs_its_targets_jobs_for_a_file_it_did_not_edit() {
    let mut world = World::new();
    let two = ON_CHANGE_TWO_JOBS;
    let (topic, _) = topic_and_main(&mut world, two, two, ON_CHANGE);
    world.open("topic");
    assert_eq!(world.jobs(&topic.to_hex()), ["build"]);
}

#[test]
fn a_trigger_runs_the_steps_its_commit_holds_where_the_target_has_others() {
    let mut world = World::new();
    let two = ON_CHANGE_TWO_JOBS;
    let (topic, _) = topic_and_main(&mut world, two, two, ON_CHANGE);
    let trigger = Op::Trigger {
        repo: REPO.into(),
        commit: topic.to_hex(),
    };
    world.ci(&trigger).unwrap();
    assert_eq!(world.jobs(&topic.to_hex()), ["build", "mac"]);
}

#[test]
fn a_change_that_edits_a_workflow_runs_its_own_version_of_it() {
    let mut world = World::new();
    let two = ON_CHANGE_TWO_JOBS;
    let (topic, _) = topic_and_main(&mut world, ON_CHANGE, two, ON_CHANGE);
    world.open("topic");
    assert_eq!(world.jobs(&topic.to_hex()), ["build", "mac"]);
}

#[test]
fn a_workflow_both_sides_edit_runs_as_the_two_merge() {
    let mut world = World::new();
    let two = ON_CHANGE_TWO_JOBS;
    let faster = two.replacen("runs-on = [\"mac\"]", "runs-on = [\"fast\"]", 1);
    let (topic, _) = topic_and_main(&mut world, two, &faster, ON_CHANGE);
    world.open("topic");
    assert_eq!(world.jobs(&topic.to_hex()), ["build"]);
    let offered = world.offered(MAC.1);
    assert_eq!(offered[0].runs_on, ["fast"]);
}

#[test]
fn a_workflow_both_sides_edit_that_does_not_merge_errs_its_run() {
    let mut world = World::new();
    let ours = ON_CHANGE.replace("make", "make all");
    let theirs = ON_CHANGE.replace("make", "make it");
    let (topic, _) = topic_and_main(&mut world, ON_CHANGE, &ours, &theirs);
    world.open("topic");
    let head = topic.to_hex();
    assert!(world.checks(&head).is_empty());
    assert_eq!(world.status(&head, "ci.toml"), Some(CheckState::Errored));
}

#[test]
fn a_job_the_target_drops_goes_with_the_changes_next_head() {
    let mut world = World::new();
    let two = ON_CHANGE_TWO_JOBS;
    let (topic, main) = topic_and_main(&mut world, two, two, two);
    world.open("topic");
    let mac = world.check(&topic.to_hex(), "mac").id;

    world.next_main(main, ON_CHANGE);
    assert_eq!(world.check_by_id(mac).state, State::Queued);

    let next = world.commit(&[topic], &[("ci.toml", two)]);
    world.push(Some(topic), next, "topic");
    assert_eq!(world.check_by_id(mac).state, State::Superseded);
    assert_eq!(world.jobs(&next.to_hex()), ["build"]);
}

#[test]
fn a_check_of_a_head_a_newer_one_replaced_is_not_run_again() {
    let mut world = World::new();
    let (first, _) = topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.open("topic");
    let old = world.check(&first.to_hex(), "build").id;
    world.fail(old);
    let second = world.commit(&[first], &[("ci.toml", ON_CHANGE)]);
    world.push(Some(first), second, "topic");

    let refused = world.ci(&Op::Rerun { check: old }).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let newest = world.check(&second.to_hex(), "build").id;
    world.fail(newest);
    world.ci(&Op::Rerun { check: newest }).unwrap();
}

#[test]
fn a_trigger_and_a_rerun_are_for_whoever_may_push() {
    let mut world = World::new();
    let tip = world.main_with(BUILD);
    let commit = tip.to_hex();
    let build = world.check(&commit, "build").id;
    world.fail(build);
    let trigger = Op::Trigger {
        repo: REPO.into(),
        commit: "main".into(),
    };
    let asks = [trigger, Op::Rerun { check: build }];
    for ask in &asks {
        let refused = world.by(STRANGER.0, forge_ci::PROGRAM, ask).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{ask:?}");
    }
    assert_eq!(world.checks(&commit).len(), 1);

    for ask in &asks {
        world.by(WRITER.0, forge_ci::PROGRAM, ask).unwrap();
    }

    assert_eq!(world.checks(&commit).len(), 3);
    let triggered = world.runs(Event::Trigger);
    assert_eq!(triggered.len(), 1);
    assert_eq!(triggered[0].commit, commit);
    assert_eq!(triggered[0].by, Some(Principal::Account(WRITER.1)));
    let offers = world.offered(MAC.1);
    let ahead: Vec<bool> = offers.iter().map(|offer| offer.ahead).collect();
    assert_eq!(ahead, [true, false], "the rerun is its push's check again");
}

#[test]
fn a_trigger_is_refused_where_ci_is_off_and_passes_over_a_file_that_takes_none() {
    let mut world = World::new();
    let quiet = BUILD.replace("[on]", "[on]\ntrigger = false");
    let commit = world.main_with(&quiet).to_hex();
    let trigger = Op::Trigger {
        repo: REPO.into(),
        commit: commit.clone(),
    };
    world.ci(&trigger).unwrap();
    assert!(world.runs(Event::Trigger).is_empty());

    world.withdraw().unwrap();

    let refused = world.ci(&trigger).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("Enroll"), "{}", refused.message);
}

#[test]
fn a_change_whose_workflow_files_start_nothing_says_so_until_ci_is_turned_on() {
    let mut world = World::off();
    topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.open("topic");
    assert_eq!(world.unstarted(), Some(Unstarted::Off));

    world.enroll().unwrap();
    assert_eq!(world.unstarted(), Some(Unstarted::Missed));

    world.withdraw().unwrap();
    assert_eq!(world.unstarted(), Some(Unstarted::Off));
}

fn read_by_forges_tool(world: &World) -> String {
    use forge::tool::{ChangeArgs, ToolQuery};
    let read = forge::Query::Tool(ToolQuery::Change(ChangeArgs {
        repo: REPO.into(),
        number: 1,
        cursor: None,
        limit: None,
        whole: None,
    }));
    match world.ask_forge(&read) {
        forge::Reply::Tool { json, .. } => json,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_change_without_a_check_reads_with_the_op_that_starts_them() {
    let mut world = World::off();
    topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.open("topic");
    let turns_it_on = r#"{\"enroll\": {\"repo\": \"project\", \"change\": 1}}"#;
    let read = read_by_forges_tool(&world);
    assert!(read.contains(turns_it_on), "{read}");

    world.enroll().unwrap();
    let starts_them = r#"{\"start\": {\"repo\": \"project\", \"change\": 1}}"#;
    let read = read_by_forges_tool(&world);
    assert!(read.contains(starts_them), "{read}");

    world.start_the_change(OWNER.0).unwrap();
    let read = read_by_forges_tool(&world);
    assert!(!read.contains("why_no_checks"), "{read}");
}

#[test]
fn a_change_with_no_workflow_file_reads_without_a_word_on_checks() {
    let mut world = World::off();
    let base = world.commit(&[], &[]);
    let topic = world.commit(&[base], &[]);
    world.push(None, base, "main");
    world.push(None, topic, "topic");
    world.open("topic");
    let read = read_by_forges_tool(&world);
    assert!(!read.contains("why_no_checks"), "{read}");
}

#[test]
fn a_change_that_holds_no_workflow_file_has_none_that_did_not_run() {
    let mut world = World::off();
    let base = world.commit(&[], &[]);
    let topic = world.commit(&[base], &[]);
    world.push(None, base, "main");
    world.push(None, topic, "topic");
    world.open("topic");
    assert_eq!(world.unstarted(), None);
    world.enroll().unwrap();
    assert_eq!(world.unstarted(), None);
}

#[test]
fn turning_ci_on_from_a_change_starts_what_its_opening_would_have() {
    let mut world = World::off();
    let (head, _) = topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.open("topic");
    assert!(world.checks(&head.to_hex()).is_empty());

    assert_eq!(world.enroll_seeing_the_change(), 1);

    assert_eq!(world.check(&head.to_hex(), "build").state, State::Queued);
    assert_eq!(world.runs(Event::Opened { n: 1 }).len(), 1);
    assert_eq!(world.enroll_seeing_the_change(), 0);
    assert_eq!(world.runs(Event::Opened { n: 1 }).len(), 1);
}

#[test]
fn turning_ci_on_from_a_change_whose_files_wait_for_a_push_starts_nothing() {
    let mut world = World::off();
    let (head, _) = topic_and_main(&mut world, BUILD, BUILD, BUILD);
    world.open("topic");

    assert_eq!(world.enroll_seeing_the_change(), 0);

    assert!(world.checks(&head.to_hex()).is_empty());
    assert_eq!(world.unstarted(), None);
}

#[test]
fn a_change_opened_while_ci_is_on_missed_nothing_in_the_block_before_its_checks_start() {
    let mut world = World::new();
    let (head, _) = topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    let open = forge::Op::ChangeOpen {
        repo: REPO.into(),
        from: Revision::Ref(b"refs/heads/topic".to_vec()),
        into: MAIN.to_vec(),
        title: "Topic".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };

    world.unsettled(OWNER.0, forge::PROGRAM, &open).unwrap();
    assert!(world.checks(&head.to_hex()).is_empty());
    assert_eq!(world.unstarted(), None);

    world.settle();
    assert_eq!(world.jobs(&head.to_hex()), ["build"]);
    assert_eq!(world.unstarted(), None);
}

#[test]
fn news_ci_refused_is_said_on_the_commit_and_whoever_may_push_starts_what_it_missed() {
    let mut world = World::new();
    let (head, _) = topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.break_the_scheduler();

    world.open("topic");

    let head = head.to_hex();
    let refused = world.said_by_forge(&head);
    assert!(refused.starts_with("ci refused this commit: "), "{refused}");
    assert_eq!(world.unstarted(), Some(Unstarted::Missed));

    let by_a_stranger = world.start_the_change(STRANGER.0).unwrap_err();
    assert_eq!(by_a_stranger.code, code::UNAUTHORIZED);
    assert_eq!(world.start_the_change(WRITER.0), Ok(1));
    assert_eq!(world.jobs(&head), ["build"]);
    assert_eq!(world.unstarted(), None);
    assert_eq!(world.start_the_change(WRITER.0), Ok(0));
}

#[test]
fn start_says_that_a_change_that_ended_has_nothing_to_check() {
    let mut world = World::off();
    topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.open("topic");
    world.close();
    assert_eq!(world.enroll_seeing_the_change(), 0);

    let refused = world.start_the_change(WRITER.0).unwrap_err();

    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("no head to check"), "{refused}");
}

#[test]
fn a_file_that_does_not_read_is_one_that_did_not_run() {
    let mut world = World::off();
    let (head, _) = topic_and_main(&mut world, ON_CHANGE, "not = [toml", ON_CHANGE);
    world.open("topic");
    world.enroll().unwrap();
    assert_eq!(world.unstarted(), Some(Unstarted::Missed));

    assert_eq!(world.start_the_change(OWNER.0), Ok(1));

    let said = world.status(&head.to_hex(), "ci.toml");
    assert_eq!(said, Some(CheckState::Errored));
    assert_eq!(world.unstarted(), None);
}

#[test]
fn where_ci_is_off_start_says_how_to_turn_it_on() {
    let mut world = World::off();
    topic_and_main(&mut world, ON_CHANGE, ON_CHANGE, ON_CHANGE);
    world.open("topic");

    let refused = world.start_the_change(OWNER.0).unwrap_err();

    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("Enroll"), "{refused}");
}
