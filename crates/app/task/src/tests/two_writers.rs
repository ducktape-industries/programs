//! Two who write one task at once, each from what stood when they read it: whichever lands first,
//! what both wrote is on the task or back in its writer's hands, and its steps say who did what.
use ::program::code::{STALE, WRONG_STATE};

use super::*;

fn in_block(host: &MockHost, height: u64, account: u64, op: Op) -> Result<(), Error> {
    let key = format!("key-{account}").into_bytes();
    let env = Env {
        height,
        ..env().signed(key, Some(account))
    };
    host.attempt(|| Task::execute(&host.exec(env), op))
}

fn refused(host: &MockHost, height: u64, account: u64, op: Op, code: &str, says: &[&str]) {
    let refusal = in_block(host, height, account, op).unwrap_err();
    assert_eq!(refusal.code, code, "{}", refusal.message);
    for words in says {
        assert!(refusal.message.contains(words), "{}", refusal.message);
    }
}

fn retitle(title: &str) -> Op {
    Op::Retitle {
        task: 1104,
        title: title.into(),
    }
}

fn set_now(now: &str) -> Op {
    Op::SetNow {
        task: 1104,
        now: now.into(),
    }
}

fn set_status(status: Status) -> Op {
    Op::SetStatus { task: 1104, status }
}

fn unlink(link: &str) -> Op {
    Op::Unlink {
        task: 1104,
        link: link.into(),
    }
}

fn wait_on(link: &str, awaited: Option<u64>) -> Op {
    Op::Await {
        task: 1104,
        link: link.into(),
        awaited,
    }
}

#[test]
fn one_line_set_by_two_is_the_laters_and_both_are_in_the_steps() {
    for (first, second) in [("one", "two"), ("two", "one")] {
        let host = host_numbered_from(1104);
        open(&host, "t").unwrap();
        let before = steps(&host, 1104).len();
        for op in [retitle, set_now] {
            in_block(&host, 80, ORTHORY, op(first)).unwrap();
            in_block(&host, 80, TECH, op(second)).unwrap();
        }
        let row = task(&host, 1104);
        assert_eq!((row.title.as_str(), row.now.as_str()), (second, second));
        let said = [
            What::Title(first.into()),
            What::Title(second.into()),
            What::Now(first.into()),
            What::Now(second.into()),
        ];
        assert_eq!(steps(&host, 1104)[before..], said);
    }
}

#[test]
fn asking_for_what_stands_writes_nothing() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let assign = Op::Assign {
        task: 1104,
        owner: Some(REVIEWER),
    };
    let ops = [
        retitle("again"),
        set_now("again"),
        set_status(Status::Active),
        assign,
    ];
    for op in ops {
        in_block(&host, 80, ORTHORY, op.clone()).unwrap();
        let stood = task(&host, 1104);
        host.take_emitted();
        in_block(&host, 81, TECH, op).unwrap();
        assert_eq!(task(&host, 1104), stood);
        assert!(given_and_told(&host).is_empty());
    }
}

#[test]
fn done_and_cancelled_by_two_finishes_once() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    in_block(&host, 80, ORTHORY, set_status(Status::Done)).unwrap();
    let finished = task(&host, 1104).finished;
    host.take_emitted();
    in_block(&host, 81, TECH, set_status(Status::Cancelled)).unwrap();
    let row = task(&host, 1104);
    assert_eq!((row.status, row.finished), (Status::Cancelled, finished));
    let to_harness = sent_to(&host, harness::PROGRAM);
    assert!(to_harness.is_empty(), "its conversations are closed once");
}

#[test]
fn done_and_active_by_two_is_the_laters_and_the_steps_say_both() {
    let orders = [
        (Status::Done, Status::Active, conversations::Posting::Anyone),
        (Status::Active, Status::Done, conversations::Posting::Closed),
    ];
    for (first, second, posts) in orders {
        let host = host_numbered_from(1104);
        open(&host, "t").unwrap();
        let before = steps(&host, 1104).len();
        in_block(&host, 80, ORTHORY, set_status(first)).unwrap();
        in_block(&host, 80, TECH, set_status(second)).unwrap();
        assert_eq!(task(&host, 1104).status, second);
        assert_eq!(posting(&host, 1104), posts);
        let said = [What::Status(first), What::Status(second)];
        assert_eq!(steps(&host, 1104)[before..], said);
    }
}

#[test]
fn words_written_as_the_other_finishes_it_are_kept_and_reopen_nothing() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    in_block(&host, 80, ORTHORY, set_status(Status::Done)).unwrap();
    host.take_emitted();
    let before = steps(&host, 1104).len();
    let note = Op::Note {
        task: 1104,
        text: "it plays on phones too".into(),
    };
    for op in [retitle("late"), set_now("late"), note, write("late", None)] {
        in_block(&host, 80, TECH, op).unwrap();
    }
    assert_eq!(steps(&host, 1104).len(), before + 4);
    assert_eq!(task(&host, 1104).status, Status::Done);
    assert!(given_and_told(&host).is_empty(), "nobody is woken for it");
}

fn write(brief: &str, over: Option<u64>) -> Op {
    Op::WriteBrief {
        task: 1104,
        brief: brief.into(),
        over,
    }
}

fn brief(host: &MockHost) -> Option<BriefRow> {
    match ask(host, Query::Brief { task: 1104 }) {
        Reply::Brief(brief) => brief,
        other => panic!("{other:?}"),
    }
}

fn brief_text(host: &MockHost) -> String {
    brief(host).unwrap().text
}

fn read(host: &MockHost) -> Option<u64> {
    brief(host).map(|brief| brief.at.height)
}

fn briefs(host: &MockHost) -> Vec<String> {
    let said = |what| match what {
        What::Brief(brief) => Some(brief),
        _ => None,
    };
    steps(host, 1104).into_iter().filter_map(said).collect()
}

#[test]
fn a_brief_written_over_one_that_changed_is_refused_and_neithers_words_are_lost() {
    let host = host_numbered_from(1104);
    open_linking(&host, PAGE);
    let read_by_both = read(&host);
    let first = "a river, newest first";
    in_block(&host, 80, ORTHORY, write(first, read_by_both)).unwrap();
    let says = ["account 15", "block 80", "over 80"];
    let second = write("a river, by owner", read_by_both);
    refused(&host, 80, TECH, second, STALE, &says);
    assert_eq!(brief_text(&host), first);
    let both = "a river, newest first, by owner";
    in_block(&host, 81, TECH, write(both, read(&host))).unwrap();
    assert_eq!(briefs(&host), ["tasks read as a river", first, both]);
}

#[test]
fn a_brief_someone_cleared_is_brought_back_by_no_one_who_did_not_see_it() {
    let host = host_numbered_from(1104);
    open_linking(&host, PAGE);
    let read_by_both = read(&host);
    let clears = Op::SetBrief {
        task: 1104,
        brief: String::new(),
    };
    in_block(&host, 80, ORTHORY, clears).unwrap();
    assert_eq!(brief(&host), None);
    let says = ["account 15 cleared", "block 80", "over null"];
    refused(&host, 80, TECH, write("mine", read_by_both), STALE, &says);
    in_block(&host, 81, TECH, write("mine", read(&host))).unwrap();
    assert_eq!(brief_text(&host), "mine");
    let clears_what_it_read = write("", read_by_both);
    refused(
        &host,
        82,
        ORTHORY,
        clears_what_it_read,
        STALE,
        &["account 21"],
    );
    in_block(&host, 82, ORTHORY, write("", read(&host))).unwrap();
    assert_eq!(brief(&host), None);
}

#[test]
fn a_brief_cleared_before_who_cleared_it_was_kept_is_refused_all_the_same() {
    let host = host_numbered_from(1104);
    open_linking(&host, PAGE);
    let read_before = read(&host);
    crate::state::BRIEFS.remove(&host.exec(env()), &1104);
    let says = ["no brief now", "over null"];
    refused(&host, 80, TECH, write("mine", read_before), STALE, &says);
}

#[test]
fn a_first_brief_by_two_is_the_firsts_and_the_same_one_twice_is_one_step() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let nothing = read(&host);
    in_block(&host, 80, ORTHORY, write("ours", nothing)).unwrap();
    refused(
        &host,
        80,
        TECH,
        write("mine", nothing),
        STALE,
        &["block 80"],
    );
    let stood = brief(&host);
    in_block(&host, 81, TECH, write(" ours ", nothing)).unwrap();
    assert_eq!(brief(&host), stood, "it says so already");
    assert_eq!(briefs(&host), ["ours"]);
}

#[test]
fn a_link_unlinked_as_its_kind_is_set_leaves_no_kind_without_a_link() {
    let mark = |kind: &str| Op::SetLinkKind {
        task: 1104,
        link: PAGE.into(),
        kind: kind.into(),
    };
    let kinds = |host: &MockHost| kinds_of(host, 1104);
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    in_block(&host, 80, ORTHORY, mark("Specification")).unwrap();
    in_block(&host, 80, TECH, unlink(PAGE)).unwrap();
    assert!(linked(&host, 1104).is_empty());
    assert!(kinds(&host).is_empty());
    in_block(&host, 80, ORTHORY, mark("")).unwrap();
    assert!(
        linked(&host, 1104).is_empty(),
        "a mark cleared links nothing"
    );
    in_block(&host, 80, ORTHORY, mark("Specification")).unwrap();
    assert_eq!(linked(&host, 1104), [PAGE]);
    assert_eq!(kinds(&host), [(PAGE.into(), "Specification".into())]);
}

fn wait(host: &MockHost) -> Option<Wait> {
    let asked = Query::Waits {
        tasks: vec![1104],
        page: page(),
    };
    match ask(host, asked) {
        Reply::Waits(mut listed) => listed.items.pop().map(|(_, wait)| wait),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_second_wait_takes_the_place_of_the_first() {
    let host = host_numbered_from(1104);
    open_linking(&host, MESSAGE);
    in_block(&host, 80, TECH, wait_on(MESSAGE, Some(ORTHORY))).unwrap();
    in_block(&host, 80, ORTHORY, wait_on(CHANGE, None)).unwrap();
    assert_eq!(wait(&host).unwrap().link, CHANGE);
    let asked_of_them = Query::AwaitedBy {
        account: ORTHORY,
        page: page(),
    };
    assert!(ids(ask(&host, asked_of_them)).is_empty());
    let awaits = |what: &What| matches!(what, What::Awaits { .. });
    let said = steps(&host, 1104);
    assert_eq!(said.iter().filter(|what| awaits(what)).count(), 2);
}

#[test]
fn the_same_wait_twice_is_one_wait_and_one_that_woke_no_one_is_taken_up_again() {
    let host = host_numbered_from(1104);
    open_linking(&host, MESSAGE);
    let same = || wait_on(MESSAGE, Some(ORTHORY));
    in_block(&host, 80, TECH, same()).unwrap();
    let (stood, waits) = (task(&host, 1104), wait(&host));
    host.take_emitted();
    in_block(&host, 81, REVIEWER, same()).unwrap();
    assert_eq!((task(&host, 1104), wait(&host)), (stood, waits));
    assert!(given_and_told(&host).is_empty());
    announce(&host, posted(general(), Some(3), ORTHORY)).unwrap();
    let nobody_takes_it = ::program::invalid("no conversation takes task 1104");
    answer_tell(&host, Outcome::Rejected(nobody_takes_it));
    assert_eq!(wait_state(&host, 1104), Some(WaitState::Unwoken));
    in_block(&host, 82, TECH, same()).unwrap();
    assert_eq!(wait_state(&host, 1104), Some(WaitState::Waiting));
}

#[test]
fn a_wait_added_twice_is_added_once_and_awaiting_one_of_two_leaves_that_one() {
    let host = host_numbered_from(1104);
    open_linking(&host, MESSAGE);
    in_block(&host, 80, TECH, wait_on(MESSAGE, Some(ORTHORY))).unwrap();
    let also = || Op::AwaitAlso {
        task: 1104,
        link: CHANGE.into(),
        awaited: None,
    };
    in_block(&host, 80, TECH, also()).unwrap();
    let both = [MESSAGE, CHANGE].map(|link| (link.to_owned(), WaitState::Waiting));
    assert_eq!(waited_on(&host, 1104), both);
    let stood = task(&host, 1104);
    in_block(&host, 81, REVIEWER, also()).unwrap();
    assert_eq!(
        (task(&host, 1104), waited_on(&host, 1104)),
        (stood, both.to_vec())
    );
    in_block(&host, 82, ORTHORY, wait_on(CHANGE, None)).unwrap();
    assert_eq!(waited_on(&host, 1104), both[1..]);
}

#[test]
fn unlinking_what_a_task_waits_on_ends_the_wait_and_says_so() {
    let host = host_numbered_from(1104);
    open_linking(&host, CHANGE);
    in_block(&host, 80, TECH, wait_on(CHANGE, None)).unwrap();
    let before = steps(&host, 1104).len();
    in_block(&host, 80, ORTHORY, unlink(CHANGE)).unwrap();
    assert_eq!(wait(&host), None);
    let said = [
        What::Unawaited(CHANGE.into()),
        What::Unlinked(CHANGE.into()),
    ];
    assert_eq!(steps(&host, 1104)[before..], said);
}

#[test]
fn a_status_set_as_a_task_starts_to_wait_leaves_no_wait_behind() {
    let host = host_numbered_from(1104);
    open_linking(&host, CHANGE);
    in_block(&host, 80, TECH, wait_on(CHANGE, None)).unwrap();
    in_block(&host, 80, ORTHORY, set_status(Status::Active)).unwrap();
    assert_eq!(task(&host, 1104).status, Status::Active);
    assert_eq!(wait(&host), None);
    in_block(&host, 80, TECH, wait_on(CHANGE, None)).unwrap();
    assert_eq!(task(&host, 1104).status, Status::Waiting);
    assert!(wait(&host).is_some());
}

fn write_stages(names: &[&str], at: u32, over: Option<Stages>) -> Op {
    Op::WriteStages {
        task: 1104,
        stages: names.iter().map(|name| stage(name)).collect(),
        at,
        over,
    }
}

fn reach(at: u32, name: Option<&str>) -> Op {
    Op::ReachNamedStage {
        task: 1104,
        at,
        name: name.map(str::to_owned),
    }
}

fn names(host: &MockHost) -> (Vec<String>, u32) {
    let stages = stages(host).unwrap();
    let names = stages.all.into_iter().map(|stage| stage.name);
    (names.collect(), stages.at)
}

#[test]
fn stages_written_over_a_list_that_moved_are_refused_saying_what_stands() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    in_block(&host, 80, TECH, write_stages(&["Read", "Draft"], 0, None)).unwrap();
    let says = ["0 Read, 1 Draft", "with 0 under way"];
    let mine = write_stages(&["Plan"], 0, None);
    refused(&host, 80, ORTHORY, mine, STALE, &says);
    in_block(
        &host,
        80,
        ORTHORY,
        write_stages(&["Read", "Draft"], 0, None),
    )
    .unwrap();
    let read_by_both = stages(&host);
    in_block(&host, 81, TECH, reach(1, Some("Draft"))).unwrap();
    let longer = |at, over| write_stages(&["Read", "Draft", "Check"], at, over);
    let says = ["with 1 under way"];
    refused(
        &host,
        81,
        ORTHORY,
        longer(0, read_by_both.clone()),
        STALE,
        &says,
    );
    in_block(&host, 82, ORTHORY, longer(1, stages(&host))).unwrap();
    assert_eq!(
        names(&host),
        (["Read", "Draft", "Check"].map(str::to_owned).to_vec(), 1)
    );
    in_block(&host, 83, TECH, write_stages(&[], 0, stages(&host))).unwrap();
    assert_eq!(stages(&host), None);
    let says = ["no stages now"];
    refused(&host, 83, ORTHORY, longer(0, read_by_both), STALE, &says);
}

#[test]
fn a_stage_reached_by_its_place_in_a_list_someone_replaced_is_refused() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    refused(&host, 80, TECH, reach(0, None), WRONG_STATE, &["no stages"]);
    set_stages(&host, &["Read", "Draft"], 0).unwrap();
    set_stages(&host, &["Read", "Plan", "Draft"], 0).unwrap();
    let says = ["0 Read, 1 Plan, 2 Draft"];
    refused(&host, 80, TECH, reach(1, Some("Draft")), STALE, &says);
    refused(&host, 80, TECH, reach(2, None), STALE, &says);
    refused(&host, 80, TECH, reach(9, Some("Check")), STALE, &says);
    assert_eq!(names(&host).1, 0);
    in_block(&host, 81, TECH, reach(2, Some("Draft"))).unwrap();
    in_block(&host, 81, ORTHORY, reach(1, Some("Plan"))).unwrap();
    assert_eq!(
        names(&host).1,
        1,
        "of two that both read right the later stands"
    );
    in_block(&host, 82, TECH, reach(3, None)).unwrap();
    assert_eq!(names(&host).1, 3);
}

fn recommend(parts: &[&str], over: Option<Recommended>) -> Op {
    Op::Recommend {
        task: 1104,
        link: MESSAGE.into(),
        recommended: Some(in_parts(parts)),
        over,
    }
}

fn in_parts(parts: &[&str]) -> Recommended {
    let part = |name: &&str| AnswerPart {
        name: (*name).into(),
        can_be_undone: true,
    };
    Recommended {
        answer: "Go ahead".into(),
        can_be_undone: true,
        parts: parts.iter().map(part).collect(),
    }
}

#[test]
fn a_part_two_add_to_one_recommended_answer_is_never_lost() {
    for (first, second) in [("Undo", "Search"), ("Search", "Undo")] {
        let host = host_numbered_from(1104);
        open_linking(&host, MESSAGE);
        in_block(&host, 80, TECH, wait_on(MESSAGE, Some(ORTHORY))).unwrap();
        in_block(&host, 81, TECH, recommend(&[first], None)).unwrap();
        in_block(&host, 81, REVIEWER, recommend(&[first], None)).unwrap();
        let blind = recommend(&[second], None);
        let says = ["account 21", "at height 81", "Go ahead", first];
        refused(&host, 81, REVIEWER, blind, STALE, &says);
        let both = recommend(&[first, second], Some(in_parts(&[first])));
        in_block(&host, 82, REVIEWER, both).unwrap();
        let take_back = |over| Op::Recommend {
            task: 1104,
            link: MESSAGE.into(),
            recommended: None,
            over,
        };
        let from_before = take_back(Some(in_parts(&[first])));
        refused(&host, 83, TECH, from_before, STALE, &[first, second]);
        let stands = Some(in_parts(&[first, second]));
        in_block(&host, 83, TECH, take_back(stands.clone())).unwrap();
        in_block(&host, 83, REVIEWER, take_back(stands.clone())).unwrap();
        let onto_nothing = recommend(&["Third"], stands);
        let says = ["nothing is recommended"];
        refused(&host, 83, REVIEWER, onto_nothing, STALE, &says);
    }
}
