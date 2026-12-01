//! task over a MockHost: numbering from params, a step per change, links kept as addresses only,
//! and a finished task closed to posts with harness told to close what is bound there.
use ::program::{Env, Error, MockHost, Program, ProgramId};

use crate::*;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const PAGE: &str = "duck://duckpond-725bcad1/@ducktape-industries/pages/1795920001";

fn env() -> Env {
    Env {
        time: 1_800_000_000_000,
        height: 77,
        ..MockHost::env(PROGRAM)
    }
}

fn host_numbered_from(first: TaskId) -> MockHost {
    let host = MockHost::default();
    let params = abi::encode(&Params { first });
    host.attempt(|| Task::init(&host.exec(env()), &params))
        .unwrap();
    host.take_emitted();
    host
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let key = format!("key-{account}").into_bytes();
    let env = env().signed(key, Some(account));
    host.attempt(|| Task::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Task::query(&host.query(env()), query).unwrap()
}

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(10),
    }
}

fn open(host: &MockHost, title: &str) -> Result<(), Error> {
    let op = Op::Create {
        title: title.into(),
        owner: Some(TECH),
        requester: Some(ORTHORY),
        now: "reading the spec".into(),
        links: vec![PAGE.into()],
    };
    send(host, ORTHORY, op)
}

fn task(host: &MockHost, id: TaskId) -> TaskRow {
    match ask(host, Query::Task { task: id }) {
        Reply::Task(Some(task)) => task,
        other => panic!("{other:?}"),
    }
}

fn steps(host: &MockHost, id: TaskId) -> Vec<What> {
    match ask(host, Query::Steps { task: id, page: page() }) {
        Reply::Steps(steps) => steps.items.into_iter().map(|step| step.what).collect(),
        other => panic!("{other:?}"),
    }
}

fn ids(reply: Reply) -> Vec<TaskId> {
    match reply {
        Reply::Tasks(tasks) => tasks.items.into_iter().map(|task| task.id).collect(),
        other => panic!("{other:?}"),
    }
}

fn sent_to(host: &MockHost, program: &str) -> Vec<Vec<u8>> {
    let to = ProgramId::from(program);
    host.take_emitted()
        .into_iter()
        .filter(|emitted| emitted.message.target == to)
        .map(|emitted| emitted.message.payload)
        .collect()
}

fn posting(host: &MockHost, id: TaskId) -> conversations::Posting {
    let asked = Query::Discussable {
        kind: TASK.into(),
        id: id.to_string(),
    };
    match ask(host, asked) {
        Reply::Discussable(Some(access)) => access.posting,
        other => panic!("{other:?}"),
    }
}

#[test]
fn numbering_starts_at_the_params_first_and_a_later_set_keeps_it() {
    let host = host_numbered_from(1104);
    open(&host, "first").unwrap();
    let again = abi::encode(&Params { first: 1104 });
    host.attempt(|| Task::init(&host.exec(env()), &again))
        .unwrap();
    open(&host, "second").unwrap();
    assert_eq!(task(&host, 1104).title, "first");
    assert_eq!(task(&host, 1105).title, "second");
}

#[test]
fn a_network_with_no_params_numbers_from_one_and_zero_is_refused() {
    let host = MockHost::default();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    open(&host, "first").unwrap();
    assert_eq!(task(&host, 1).title, "first");
    let zero = abi::encode(&Params { first: 0 });
    let fresh = MockHost::default();
    assert!(fresh.attempt(|| Task::init(&fresh.exec(env()), &zero)).is_err());
}

#[test]
fn init_registers_discussable_and_label_and_no_may_post() {
    let host = MockHost::default();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    let registered: Vec<conversations::Hooks> = sent_to(&host, conversations::PROGRAM)
        .iter()
        .filter_map(|payload| match abi::decode(payload) {
            Ok(conversations::Op::Register { hooks }) => Some(hooks),
            _ => None,
        })
        .collect();
    assert_eq!(registered.len(), 1);
    assert!(registered[0].label.is_some());
    assert!(registered[0].may_post.is_none());
}

#[test]
fn opening_writes_its_steps_and_owner_and_requester_follow() {
    let host = host_numbered_from(1104);
    open(&host, "  task program  ").unwrap();
    let row = task(&host, 1104);
    assert_eq!(row.title, "task program");
    assert_eq!(row.status, Status::Todo);
    assert_eq!(row.now, "reading the spec");
    assert_eq!(row.created.by, ORTHORY);
    assert_eq!(
        steps(&host, 1104),
        [
            What::Opened("task program".into()),
            What::Now("reading the spec".into()),
            What::Linked(PAGE.into())
        ]
    );
    let followers: Vec<u64> = sent_to(&host, conversations::PROGRAM)
        .iter()
        .filter_map(|payload| match abi::decode(payload) {
            Ok(conversations::Op::Follow {
                resource, account, ..
            }) if resource == crate::resource(1104) => Some(account),
            _ => None,
        })
        .collect();
    assert_eq!(followers, [TECH, ORTHORY]);
}

#[test]
fn a_blank_title_or_a_link_that_is_not_a_duck_address_is_refused() {
    let host = host_numbered_from(1104);
    assert!(open(&host, "   ").is_err());
    let op = Op::Create {
        title: "t".into(),
        owner: None,
        requester: None,
        now: String::new(),
        links: vec!["https://example.com".into()],
    };
    assert!(send(&host, TECH, op).is_err());
    let bare = Op::Create {
        title: "t".into(),
        owner: None,
        requester: None,
        now: String::new(),
        links: vec!["duck://".into()],
    };
    assert!(send(&host, TECH, bare).is_err());
    assert!(matches!(
        ask(&host, Query::Task { task: 1104 }),
        Reply::Task(None)
    ));
}

#[test]
fn set_now_adds_a_step_and_an_unchanged_now_writes_nothing() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let now = |text: &str| Op::SetNow {
        task: 1104,
        now: text.into(),
    };
    send(&host, TECH, now("building")).unwrap();
    send(&host, TECH, now("building")).unwrap();
    let row = task(&host, 1104);
    assert_eq!(row.now, "building");
    assert_eq!(row.updated.by, TECH);
    assert_eq!(steps(&host, 1104).len(), 4);
    assert_eq!(steps(&host, 1104)[3], What::Now("building".into()));
}

#[test]
fn finishing_closes_posting_and_tells_harness_once_and_reopening_opens_it() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    host.take_emitted();
    let status = |status| Op::SetStatus { task: 1104, status };
    send(&host, TECH, status(Status::Active)).unwrap();
    assert!(sent_to(&host, harness::PROGRAM).is_empty());
    assert_eq!(posting(&host, 1104), conversations::Posting::Anyone);

    send(&host, TECH, status(Status::Done)).unwrap();
    let emitted = host.take_emitted();
    let to_harness: Vec<harness::Op> = emitted
        .iter()
        .filter(|emitted| emitted.message.target == harness::PROGRAM)
        .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
        .collect();
    assert_eq!(
        to_harness,
        [harness::Op::CloseBound {
            resource: crate::resource(1104)
        }]
    );
    let retold = emitted.iter().any(|emitted| {
        matches!(
            abi::decode(&emitted.message.payload),
            Ok(conversations::Op::Retell { .. })
        )
    });
    assert!(retold);
    assert_eq!(posting(&host, 1104), conversations::Posting::Closed);
    let finished = task(&host, 1104).finished.unwrap();

    send(&host, TECH, status(Status::Cancelled)).unwrap();
    assert!(sent_to(&host, harness::PROGRAM).is_empty());
    assert_eq!(task(&host, 1104).finished, Some(finished));

    send(&host, TECH, status(Status::Active)).unwrap();
    assert_eq!(posting(&host, 1104), conversations::Posting::Anyone);
    assert_eq!(task(&host, 1104).finished, None);
}

#[test]
fn links_are_addresses_only_and_relinking_or_unlinking_twice_writes_nothing() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let change = "duck://duckpond-725bcad1/forge/programs/changes/1500";
    let link = || Op::Link {
        task: 1104,
        link: change.into(),
    };
    let unlink = || Op::Unlink {
        task: 1104,
        link: change.into(),
    };
    send(&host, TECH, link()).unwrap();
    send(&host, TECH, link()).unwrap();
    match ask(&host, Query::Links { task: 1104, page: page() }) {
        Reply::Links(links) => {
            let mut linked = links.items;
            linked.sort();
            assert_eq!(linked, [PAGE.to_owned(), change.to_owned()]);
        }
        other => panic!("{other:?}"),
    }
    send(&host, TECH, unlink()).unwrap();
    send(&host, TECH, unlink()).unwrap();
    let written = steps(&host, 1104);
    assert_eq!(written.len(), 5);
    assert_eq!(written[4], What::Unlinked(change.into()));
}

#[test]
fn listings_page_by_status_newest_first_and_as_lines() {
    let host = host_numbered_from(1104);
    for title in ["a", "b", "c"] {
        open(&host, title).unwrap();
    }
    let active = Op::SetStatus {
        task: 1105,
        status: Status::Active,
    };
    send(&host, TECH, active).unwrap();
    let in_status = |status| Query::Tasks {
        status,
        page: page(),
    };
    assert_eq!(ids(ask(&host, in_status(Status::Todo))), [1104, 1106]);
    assert_eq!(ids(ask(&host, in_status(Status::Active))), [1105]);
    assert_eq!(ids(ask(&host, Query::River { page: page() })), [1106, 1105, 1104]);
    let two = PageRequest {
        after: None,
        limit: Some(2),
    };
    match ask(&host, Query::Lines { page: two }) {
        Reply::Lines(lines) => {
            assert_eq!(lines.items.len(), 2);
            assert_eq!(lines.items[0].note, "reading the spec");
            assert_eq!(lines.items[1].status, Status::Active);
            assert!(lines.next.is_some());
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn label_and_link_previews_read_the_title() {
    let host = host_numbered_from(1104);
    open(&host, "task program").unwrap();
    let asked = Query::Label {
        kind: TASK.into(),
        id: "1104".into(),
    };
    match ask(&host, asked) {
        Reply::Label(Some(label)) => {
            assert_eq!(label.title, "task program");
            assert_eq!(label.path, ["1104"]);
        }
        other => panic!("{other:?}"),
    }
    let previews = Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec!["1104".into()], vec!["9".into()]],
        page: page(),
    });
    match ask(&host, previews) {
        Reply::LinkPreviews(labels) => assert_eq!(
            labels.items,
            [
                (vec!["1104".to_owned()], Some("task program".to_owned())),
                (vec!["9".to_owned()], None)
            ]
        ),
        other => panic!("{other:?}"),
    }
    let other_kind = Query::Discussable {
        kind: "page".into(),
        id: "1104".into(),
    };
    assert!(matches!(ask(&host, other_kind), Reply::Discussable(None)));
}

#[test]
fn involved_lists_owners_and_requesters_and_follows_a_new_owner() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let of = |account| ids(ask(&host, Query::Involved { account, page: page() }));
    assert_eq!(of(TECH), [1104]);
    assert_eq!(of(ORTHORY), [1104]);
    let to_ada = Op::Assign {
        task: 1104,
        owner: Some(33),
    };
    send(&host, ORTHORY, to_ada).unwrap();
    assert!(of(TECH).is_empty());
    assert_eq!(of(33), [1104]);
    let to_requester = Op::Assign {
        task: 1104,
        owner: Some(ORTHORY),
    };
    send(&host, ORTHORY, to_requester).unwrap();
    let away = Op::Assign {
        task: 1104,
        owner: None,
    };
    send(&host, ORTHORY, away).unwrap();
    assert_eq!(of(ORTHORY), [1104], "the requester stays listed");
    assert!(of(33).is_empty());
}

#[test]
fn a_finished_task_leaves_its_owners_and_requesters_lists_and_comes_back_reopened() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let of = |account| ids(ask(&host, Query::Involved { account, page: page() }));
    let status = |status| Op::SetStatus { task: 1104, status };
    send(&host, TECH, status(Status::Done)).unwrap();
    assert!(of(TECH).is_empty());
    assert!(of(ORTHORY).is_empty());
    let to_ada = Op::Assign {
        task: 1104,
        owner: Some(33),
    };
    send(&host, ORTHORY, to_ada).unwrap();
    assert!(of(33).is_empty(), "a finished task lists no new owner");
    send(&host, TECH, status(Status::Active)).unwrap();
    assert_eq!(of(33), [1104]);
    assert_eq!(of(ORTHORY), [1104]);
    assert!(of(TECH).is_empty());
}

#[test]
fn newest_steps_page_back_from_the_latest_and_end_at_the_first() {
    let host = host_numbered_from(1104);
    open(&host, "paged").unwrap();
    for n in 1..=4 {
        let note = Op::Note {
            task: 1104,
            text: format!("note {n}"),
        };
        send(&host, TECH, note).unwrap();
    }
    let mut after = None;
    let mut pages = Vec::new();
    loop {
        let page = PageRequest {
            after,
            limit: Some(3),
        };
        let Reply::Steps(steps) = ask(&host, Query::NewestSteps { task: 1104, page }) else {
            panic!("not steps");
        };
        pages.push(steps.items.into_iter().map(|step| step.seq).collect::<Vec<_>>());
        match steps.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    assert_eq!(pages, [vec![6, 5, 4], vec![3, 2, 1], vec![0]]);
    let missing = Query::NewestSteps {
        task: 9999,
        page: page(),
    };
    assert!(Task::query(&host.query(env()), missing).is_err());
}
