//! A wait is written only where something is still to come that ends it, which the linked address's
//! own program says by its LinkEnds query: a wait on a check wakes as the check ends, and one that
//! nothing would end is refused saying why.
use ::program::QueryCtx;
use ::program::code::{INVALID_INPUT, WRONG_STATE};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::ends::Endings;

use super::*;

pub(super) const CHECKS: &str = "ducktape-industries/forge-ci";
pub(super) const OLDER: &str = "ducktape-industries/older";
const CHECK: &str = "duck://net-725bcad1/@ducktape-industries/forge-ci/check/8489";
const OLDERS: &str = "duck://net-725bcad1/@ducktape-industries/older/run/7";

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum Asked {
    Check(u64),
    Checks,
    LinkEnds(LinkEnds),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum Told {
    Check(u64),
    LinkEnds(Endings),
}

/// A program task knows nothing of but the query every program answers alike.
pub(super) struct Checks;

impl Program for Checks {
    const NAME: &'static str = CHECKS;
    const TABLES: &'static [::program::schema::Table] = &[];
    type Op = ();
    type Query = Asked;
    type Reply = Told;

    fn query(_: &QueryCtx, _: Asked) -> Result<Told, Error> {
        Err(::program::invalid("each test answers for the checks"))
    }
}

/// A program from before anyone asked what ends a wait.
pub(super) struct Older;

impl Program for Older {
    const NAME: &'static str = OLDER;
    const TABLES: &'static [::program::schema::Table] = &[];
    type Op = ();
    type Query = u64;
    type Reply = u64;

    fn query(_: &QueryCtx, asked: u64) -> Result<u64, Error> {
        Ok(asked)
    }
}

fn checks_say(host: &MockHost, end: Option<WaitEnd>) {
    let answers = move |_: Env, asked: &[u8]| {
        // Built before the traits: it reads no question of one.
        let asked = ::program::decoded(CHECKS, "Query", asked)?;
        let Asked::LinkEnds(ask) = asked else {
            panic!("task asks the checks only what ends a wait");
        };
        assert_eq!(ask.paths, [["check", "8489"]]);
        Ok(abi::encode(&Told::LinkEnds(ending(ask, end.clone()))))
    };
    host.borrow_mut()
        .siblings
        .insert(CHECKS.into(), Box::new(answers));
}

fn went(how: &str) -> String {
    format!(
        "check 8489, tests.toml#tests on {} in programs: {how}",
        head()
    )
}

fn ended(how: &str) -> Announcement {
    Announcement {
        text: went(how),
        settles: true,
        closed: true,
        ..activity(&address_of(CHECK), "ended", None)
    }
}

fn forge_says(host: &MockHost, end: WaitEnd) {
    let answers = move |env: Env, asked: &[u8]| match abi::decode(asked) {
        Ok(forge::Query::LinkEnds(ask)) => {
            let said = ending(ask, Some(end.clone()));
            Ok(abi::encode(&forge::Reply::LinkEnds(said)))
        }
        _ => forge_answers(env, asked),
    };
    host.borrow_mut()
        .siblings
        .insert(forge::PROGRAM.into(), Box::new(answers));
}

fn settled_in_programs(below: &[&str], closed: bool) -> Announcement {
    let tail = [&["programs"][..], below].concat();
    let at = ducklink::path(forge::PROGRAM, &tail).unwrap();
    Announcement {
        settles: true,
        closed,
        ..activity(&at, "settled", Some(REVIEWER))
    }
}

fn refusal(host: &MockHost, id: TaskId, link: &str, awaited: Option<u64>) -> Error {
    let before = task(host, id);
    let refused = await_on(host, id, link, awaited).unwrap_err();
    assert_eq!(waited_on(host, id), [], "{link}");
    assert_eq!(task(host, id), before, "{link}");
    refused
}

#[test]
fn a_wait_on_a_check_wakes_its_task_as_the_check_ends_passed_or_failed() {
    for how in ["passed, ok", "failed, exit code 101"] {
        let host = host_numbered_from(1104);
        checks_say(&host, Some(WaitEnd::Comes));
        let id = open_linking(&host, CHECK);
        await_on(&host, id, CHECK, None).unwrap();
        assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
        host.take_emitted();
        announce(&host, ended(how)).unwrap();
        assert_eq!(woke(&host).0, [TECH], "{how}");
        assert_eq!(wait_state(&host, id), None);
        assert_eq!(task(&host, id).status, Status::Active);
    }
}

#[test]
fn a_wait_on_a_commit_ends_as_its_last_check_does_and_says_how_each_went() {
    let host = host_numbered_from(1104);
    let head = head();
    let commit = format!("duck://net-725bcad1/forge/programs/commit/{head}");
    let ended = |context| settled_in_programs(&["commit", &head, "check", context], true);
    let id = open_linking(&host, &commit);
    await_on(&host, id, &commit, None).unwrap();
    host.take_emitted();
    announce(&host, ended("lint")).unwrap();
    assert!(woke(&host).0.is_empty(), "the other check still goes");
    assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    assert_eq!(task(&host, id).status, Status::Waiting);
    let text = format!("on {head} in programs: lint failed, tests passed");
    let whole = format!("which ended its wait ({text})");
    forge_says(&host, WaitEnd::Came { text });
    announce(&host, ended("tests")).unwrap();
    let words = told_in_words(&host);
    assert!(words.contains(&whole), "{words}");
    assert_eq!(wait_state(&host, id), None);
    assert_eq!(task(&host, id).status, Status::Active);
}

#[test]
fn a_wait_on_a_commit_ends_for_a_person_too_only_once_its_last_check_has() {
    let host = host_numbered_from(1104);
    let head = head();
    let commit = format!("duck://net-725bcad1/forge/programs/commit/{head}");
    let ended = |context| settled_in_programs(&["commit", &head, "check", context], true);
    let id = open_linking(&host, &commit);
    let theirs = Op::Assign {
        task: id,
        owner: Some(ORTHORY),
    };
    send(&host, TECH, theirs).unwrap();
    await_on(&host, id, &commit, None).unwrap();
    announce(&host, ended("lint")).unwrap();
    assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    let text = "every check passed".to_owned();
    forge_says(&host, WaitEnd::Came { text });
    announce(&host, ended("tests")).unwrap();
    assert_eq!(wait_state(&host, id), None);
    assert_eq!(task(&host, id).status, Status::Active);
}

#[test]
fn a_wait_on_a_repository_ends_as_a_ref_moves_and_not_as_a_check_or_a_change_is_over() {
    let host = host_numbered_from(1104);
    let repository = "duck://net-725bcad1/forge/programs";
    let id = open_linking(&host, repository);
    await_on(&host, id, repository, None).unwrap();
    host.take_emitted();
    let head = head();
    let over: [&[&str]; 2] = [&["commit", &head, "check", "tests"], &["change", "1500"]];
    for below in over {
        announce(&host, settled_in_programs(below, true)).unwrap();
        assert!(woke(&host).0.is_empty(), "{below:?}");
        assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    }
    let moved = settled_in_programs(&["ref", "refs", "heads", "main"], false);
    announce(&host, moved).unwrap();
    assert_eq!(woke(&host).0, [TECH]);
}

#[test]
fn a_check_that_ended_before_the_wait_was_written_says_at_once_how_it_went() {
    for how in ["passed, ok", "failed, exit code 101"] {
        let host = host_numbered_from(1104);
        checks_say(&host, Some(WaitEnd::Came { text: went(how) }));
        open(&host, "waits on a check").unwrap();
        let over = refusal(&host, 1104, CHECK, None);
        assert_eq!(over.code, WRONG_STATE);
        assert!(over.message.contains(&went(how)), "{}", over.message);
    }
}

#[test]
fn a_wait_nothing_would_end_is_refused_saying_why() {
    let host = host_numbered_from(1104);
    checks_say(&host, None);
    open(&host, "waits").unwrap();
    let refused = [
        (PAGE, "names nothing here"),
        (CHECK, "ducktape-industries/forge-ci announces ends a wait"),
        (
            OLDERS,
            "ducktape-industries/older answers no LinkEnds query",
        ),
        (MESSAGE, "name in awaited the account"),
    ];
    for (link, why) in refused {
        let refusal = refusal(&host, 1104, link, None);
        assert_eq!(refusal.code, INVALID_INPUT, "{link}");
        assert!(refusal.message.contains(why), "{}", refusal.message);
    }
    let talked_to_itself = refusal(&host, 1104, CHECK, Some(ORTHORY));
    assert_eq!(talked_to_itself.code, INVALID_INPUT);
    await_on(&host, 1104, MESSAGE, Some(REVIEWER)).unwrap();
    assert_eq!(wait_state(&host, 1104), Some(WaitState::Waiting));
}

#[test]
fn an_account_is_awaited_where_a_merged_change_is_talked_about() {
    let host = host_numbered_from(1104);
    let discussed = || forge::change_conversation(forge::PROGRAM, "programs", 1500);
    let over = |env: Env, asked: &[u8]| match abi::decode(asked) {
        Ok(forge::Query::LinkEnds(ask)) => {
            let text = "change 1500 in programs merged".to_owned();
            let came = ending(ask, Some(WaitEnd::Came { text }));
            Ok(abi::encode(&forge::Reply::LinkEnds(came)))
        }
        _ => forge_answers(env, asked),
    };
    let named = move |_: Env, asked: &[u8]| {
        use resource_trait::{Described, Query, Reply, What};
        let asked = Called::opened::<resource_trait::Op, Query>(asked);
        let Some(Query::Describe { what }) = asked else {
            panic!("asked what a change's link names: {asked:?}");
        };
        let What::Link { tail } = what else {
            panic!("asked of a link: {what:?}");
        };
        assert_eq!(tail, ["programs", "change", "1500"]);
        Ok(abi::encode(&Reply::Described(Some(Described {
            at: Address::of(discussed()),
            seq: None,
            label: None,
        }))))
    };
    {
        let mut held = host.borrow_mut();
        held.siblings.insert(forge::PROGRAM.into(), Box::new(over));
        let as_its_link_names_it = "forge".into();
        held.siblings.insert(as_its_link_names_it, Box::new(named));
    }
    let id = open_linking(&host, CHANGE);
    let merged = refusal(&host, id, CHANGE, None);
    assert_eq!(merged.code, WRONG_STATE);
    assert!(merged.message.contains("merged"), "{}", merged.message);
    await_on(&host, id, CHANGE, Some(ORTHORY)).unwrap();
    host.take_emitted();
    announce(&host, posted(discussed(), None, ORTHORY)).unwrap();
    assert_eq!(woke(&host).0, [TECH]);
}

#[test]
fn another_task_ends_a_wait_as_it_is_done_and_not_once_it_is() {
    let host = host_numbered_from(1104);
    open(&host, "waits").unwrap();
    open(&host, "is waited on").unwrap();
    let end = |id: &str| {
        let asked = Query::LinkEnds(LinkEnds {
            paths: vec![vec![id.to_owned()]],
            page: page(),
        });
        let Reply::LinkEnds(mut page) = ask(&host, asked) else {
            panic!("what ends a wait on a task");
        };
        page.items.remove(0).1.map(|end| end.read().unwrap())
    };
    assert_eq!(end("1105"), Some(WaitEnd::Comes));
    for unmade in ["1106", "01105", "waits"] {
        assert_eq!(end(unmade), None, "{unmade}");
    }
    await_on(&host, 1104, OTHER_TASK, None).unwrap();
    let done = Op::SetStatus {
        task: 1105,
        status: Status::Done,
    };
    send(&host, TECH, done).unwrap();
    let text = "task 1105 is now Done".to_owned();
    assert_eq!(end("1105"), Some(WaitEnd::Came { text: text.clone() }));
    let active = Op::SetStatus {
        task: 1104,
        status: Status::Active,
    };
    send(&host, TECH, active).unwrap();
    let over = refusal(&host, 1104, OTHER_TASK, None);
    assert_eq!(over.code, WRONG_STATE);
    assert!(over.message.contains(&text), "{}", over.message);
}

#[test]
fn an_upgrade_lets_go_of_the_ends_an_earlier_build_kept() {
    let host = host_numbered_from(1104);
    let kept = store::Map::<(TaskId, String), String>::new("ks/");
    let at = (1104, CHANGE.to_owned());
    kept.put(&host.exec(env()), &at, &"merged".to_owned());
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    assert!(kept.all(&host.exec(env())).unwrap().is_empty());
}
