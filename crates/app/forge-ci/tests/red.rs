//! Who hears of a red check: the author of the change whose merge made the commit, in that change's
//! conversation and as their turn; and the place a workflow's `notify` names.
use crate::common;
use common::*;
use messaging_trait::{Resource, Status};

const TESTS: &str = r#"
name = "tests"

[on]
push = ["main"]
dispatch = ["release"]

[[jobs]]
id = "build"
runs-on = ["mac"]
runners = [4]
steps = ["make"]
"#;

fn telling(id: &str) -> String {
    format!(
        "{TESTS}\n[notify]\nprogram = \"ducktape-industries/chat\"\nkind = \"room\"\nid = \"{id}\"\n"
    )
}

#[test]
fn a_notify_that_names_no_conversation_makes_a_run_that_says_what_to_write() {
    let mut world = World::new();
    world.main_with(&format!("notify = \"ci\"\n{TESTS}"));

    let run = world.pushes().remove(0);
    let why = run.error.expect("the run says why");
    assert!(
        why.contains("expected a conversation, as { program, kind, id }"),
        "{why}"
    );
}

fn lands_a_change(world: &mut World, base: Oid, workflow: &str) -> String {
    let topic = world.commit(&[base], &[("ci.toml", workflow)]);
    world.push(None, topic, "topic");
    world.open("topic");
    world.ask_merge(topic);
    let landed = world.head("main").expect("main stands");
    assert_ne!(landed, base.to_hex(), "the change lands");
    landed
}

#[test]
fn a_red_push_is_told_to_the_author_of_the_change_that_landed_it() {
    let mut world = World::new();
    let base = world.main_with(TESTS);
    world.pass(world.check(&base.to_hex(), "build").id);
    let landed = lands_a_change(&mut world, base, TESTS);
    let build = world.check(&landed, "build").id;
    world.fail(build);

    let red = world.told_once();
    assert_eq!(
        red.at,
        forge::change_conversation(forge::PROGRAM, REPO, 1),
        "the change's own conversation"
    );
    assert_eq!(red.text.as_deref(), Some("<@11>"), "its author moves next");
    assert_eq!(red.notice.concerns, [OWNER.1]);
    assert_eq!(red.notice.kind, "check");
    assert_eq!(red.notice.status, Status::Failed);
    assert_eq!(red.notice.subject, format!("tests on {REPO} main"));
    assert_eq!(
        red.notice.link.as_deref(),
        Some("@ducktape-industries/files/home/runner/checks/log")
    );
    let detail = format!(
        "failed at {}: check {build} (job build, attempt 1). exit code 101. \
         It last passed on main at {base}",
        &landed[..12]
    );
    assert_eq!(red.notice.detail, detail);
}

#[test]
fn a_red_check_that_never_passed_on_its_branch_names_no_commit_it_passed_at() {
    let mut world = World::new();
    let base = world.main_with(TESTS);
    let landed = lands_a_change(&mut world, base, TESTS);
    world.fail(world.check(&landed, "build").id);
    let red = world.told_once();
    assert!(red.notice.detail.ends_with(". exit code 101"));
}

#[test]
fn a_merge_whose_workflow_cannot_start_is_told_to_its_author_too() {
    let mut world = World::new();
    let base = world.main_with(TESTS);
    let landed = lands_a_change(&mut world, base, &TESTS.replace("[on]", "[on"));
    assert!(world.checks(&landed).is_empty());
    let red = world.told_once();
    assert_eq!(red.at, forge::change_conversation(forge::PROGRAM, REPO, 1));
    assert_eq!(red.text.as_deref(), Some("<@11>"));
    assert!(red.notice.detail.contains("before it queued a check"));
}

#[test]
fn a_red_check_no_change_landed_and_a_red_dispatch_are_told_in_no_change() {
    let mut world = World::new();
    let base = world.main_with(TESTS);
    world.fail(world.check(&base.to_hex(), "build").id);
    let landed = lands_a_change(&mut world, base, TESTS);
    world.pass(world.check(&landed, "build").id);
    let release = world.dispatch_at("release", b"", Revision::Oid(landed.clone()));
    world.forge(&release).unwrap();
    world.fail(world.check(&landed, "build").id);
    assert!(world.told().is_empty());
}

#[test]
fn a_red_check_and_a_run_that_cannot_start_are_told_where_the_file_says() {
    let mut world = World::new();
    let tip = world.main_with(&telling("engineering"));
    let commit = tip.to_hex();
    let build = world.check(&commit, "build").id;
    world.fail(build);

    let red = world.told_once();
    let room = Resource::new("ducktape-industries/chat", "room", "engineering");
    assert_eq!(red.at, room);
    assert_eq!(red.text, None, "it hands nobody a turn");
    assert_eq!(red.notice.concerns, [OWNER.1], "the pusher alone");
    assert_eq!(red.notice.group, format!("check {build}"));
    let short = &commit[..12];
    assert_eq!(
        red.notice.detail,
        format!("failed at {short}: check {build} (job build, attempt 1). exit code 101")
    );

    let release = world.dispatch("release", &[0xff]);
    world.by(WRITER.0, forge::PROGRAM, &release).unwrap();

    let told = world.told();
    let errored = told.last().expect("the dispatch is told too");
    assert_eq!(told.len(), 2);
    assert_eq!(errored.at, room);
    assert_ne!(errored.message_id, red.message_id);
    assert_eq!(errored.notice.concerns, [WRITER.1], "the dispatcher alone");
    assert_eq!(
        errored.notice.subject,
        format!("tests on {REPO} dispatch release")
    );
    assert_eq!(errored.notice.link, None);
    assert!(
        errored.notice.detail.contains("before it queued a check"),
        "{}",
        errored.notice.detail
    );
}

#[test]
fn a_green_check_says_nothing_and_a_place_that_refuses_leaves_the_report_standing() {
    let mut world = World::new();
    let no_such_change = telling("project:99")
        .replace("ducktape-industries/chat", forge::PROGRAM)
        .replace("\"room\"", "\"change\"");
    let tip = world.main_with(&no_such_change);
    let build = world.check(&tip.to_hex(), "build").id;
    world.fail(build);
    assert_eq!(world.check_by_id(build).state, State::Failed);
    assert_eq!(
        world.status(&tip.to_hex(), "ci.toml#build"),
        Some(CheckState::Failed)
    );

    world.ci(&Op::Rerun { check: build }).unwrap();
    world.pass(world.check(&tip.to_hex(), "build").id);

    assert!(world.told().is_empty());
}
