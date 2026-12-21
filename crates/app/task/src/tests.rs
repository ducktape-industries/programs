//! task over a MockHost, beside fakes of conversations, forge and crosspond: numbering from params,
//! a step per change, links kept as addresses and heard as their owners name them, and a finished
//! task closed to posts with harness told to close what is bound there.
use ::program::{Env, Error, MockHost, Program, ProgramId};

use crate::*;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const PAGE: &str = "duck://duckpond-725bcad1/@ducktape-industries/pages/1795920001";
const PAGE_TALK: &str = "duck://duckpond-725bcad1/@ducktape-industries/conversations/%40ducktape-industries/pages/page/1795920001";
const ROOM: &str = "duck://duckpond-725bcad1/@ducktape-industries/chat/general";
const MESSAGE: &str = "duck://duckpond-725bcad1/@ducktape-industries/chat/general/3";
const OTHER_TASK: &str = "duck://duckpond-725bcad1/@ducktape-industries/task/1105";

const WORKSPACE: &str = "workspace-tree";
const ASKED_IN: &str = "chat/general";

fn roles_filling_no_workspace() -> abi::Roles {
    MockHost::roles_with(abi::role::CROSSPOND, "crosspond")
}

fn roles_filling_the_workspace() -> abi::Roles {
    roles_filling_no_workspace()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(hierarchy::ROLE.to_owned(), WORKSPACE.to_owned())])
        .collect()
}

fn env() -> Env {
    Env {
        time: 1_800_000_000_000,
        height: 77,
        roles: MockHost::roles_and(
            roles_filling_the_workspace(),
            notifications_contract::ROLE,
            attribution::PROGRAM,
        ),
        ..MockHost::env(PROGRAM)
    }
}

fn general() -> conversations::Resource {
    conversations::Resource::new("ducktape-industries/chat", "room", "general")
}

fn named(link: &str) -> Option<(conversations::Resource, Option<u64>)> {
    let page = conversations::Resource::new("ducktape-industries/pages", "page", "1795920001");
    match link {
        PAGE_TALK => Some((page, None)),
        MESSAGE => Some((general(), Some(3))),
        OTHER_TASK => Some((resource(1105), None)),
        _ => None,
    }
}

fn head() -> String {
    "ab".repeat(20)
}

fn notice_once_sent(message_id: &str) -> Option<conversations::MsgRow> {
    let step: u64 = message_id.strip_prefix("task-1104-step-")?.parse().ok()?;
    let notice = conversations::Notice {
        kind: TASK.into(),
        group: "task-1104".into(),
        subject: "task view".into(),
        link: None,
        status: conversations::message::Status::Note,
        detail: "new message".into(),
        concerns: vec![TECH],
    };
    Some(conversations::MsgRow {
        root_key: resource(1104).key(),
        seq: 100 + step,
        message_id: message_id.to_owned(),
        blocks: vec![conversations::Block::Notice(notice)],
        ..conversations::MsgRow::by(::program::Principal::Account(165))
    })
}

fn conversations_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    match abi::decode(asked) {
        Ok(conversations::Query::Linked { link }) => {
            Ok(abi::encode(&conversations::Reply::Linked(named(&link))))
        }
        Ok(conversations::Query::MessageById { message_id }) => {
            let row = notice_once_sent(&message_id);
            Ok(abi::encode(&conversations::Reply::Message(row)))
        }
        _ => Err(::program::invalid(
            "this conversations answers Linked and MessageById alone",
        )),
    }
}

fn merged_commit() -> String {
    "cd".repeat(20)
}

fn forge_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    let Ok(forge::Query::Change { repo, n, .. }) = abi::decode(asked) else {
        return Err(::program::invalid("this forge answers Change alone"));
    };
    let open = (repo.as_str(), n) == ("programs", 1500);
    let merged = (repo.as_str(), n) == ("programs", 1501);
    let known = open || merged;
    if !known {
        return Err(::program::not_found(format!(
            "there is no change {repo} #{n}"
        )));
    }
    let (state, merge_oid) = match merged {
        true => (forge::ChangeState::Merged, Some(merged_commit())),
        false => (forge::ChangeState::Open, None),
    };
    let change = forge::Change {
        n,
        from: forge::Revision::Oid(head()),
        into: b"refs/heads/dev".to_vec(),
        title: "task view".into(),
        body: String::new(),
        author: ::program::Principal::Account(TECH),
        state,
        reviewers: Vec::new(),
        created_height: 70,
        updated_height: 70,
        created_time: 1,
        updated_time: 1,
        review_count: 0,
        comment_count: 0,
        verdicts: forge::ReviewCounts::default(),
        merge_oid,
        closed_by: None,
        merged_by: None,
        merged_heads: None,
    };
    let reviews = PageResponse {
        height: 77,
        items: Vec::new(),
        next: None,
    };
    let reply = forge::Reply::Change {
        height: 77,
        change,
        source_head: Some(head()),
        target_head: None,
        reviews,
    };
    Ok(abi::encode(&reply))
}

fn crosspond_answers(_: Env, _: &[u8]) -> Result<Vec<u8>, Error> {
    let mut genesis = [0u8; 32];
    genesis[..4].copy_from_slice(&[0x72, 0x5b, 0xca, 0xd1]);
    Ok(abi::encode(&crosspond_contract::Reply::Home(genesis)))
}

fn programs_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    if let Ok(programs::Query::Owner(_)) = abi::decode(asked) {
        let reply = programs::Reply::Owner {
            height: 77,
            holder: Some(programs::Holder::Account(TECH)),
        };
        return Ok(abi::encode(&reply));
    }
    let Ok(abi::kernel::programs::Read::Renames(_)) = abi::decode(asked) else {
        return Err(::program::invalid(
            "this programs answers Owner and Renames alone",
        ));
    };
    let renames = vec![("forge".to_owned(), forge::PROGRAM.to_owned())];
    Ok(abi::encode(&abi::kernel::programs::Reply::Renames(renames)))
}

fn roster() -> identity_contract::mock::Roster {
    let person = |number: u64| identity_contract::Profile {
        number,
        name: format!("person {number}"),
        kind: identity_contract::Kind::User,
    };
    let agent = |number: u64| identity_contract::Profile {
        number,
        name: format!("agent {number}"),
        kind: identity_contract::Kind::Program {
            manager: 17,
            category: identity_contract::Category::Agent,
            standing: identity_contract::Standing::Active,
            script: None,
        },
    };
    let profiles = vec![
        person(ORTHORY),
        agent(17),
        person(18),
        agent(TECH),
        agent(REVIEWER),
    ];
    identity_contract::mock::Roster::from(profiles)
}

fn identity_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    identity_contract::mock::identity_role(&roster(), asked)
}

fn nothing_kept(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    let hierarchy::Query::Kept { children } = abi::decode(request).unwrap() else {
        panic!("task asks the workspace only whom it keeps a task for");
    };
    let kept = children.into_iter().map(|child| (child, None)).collect();
    Ok(abi::encode(&hierarchy::Reply::Kept(kept)))
}

fn hosted() -> MockHost {
    let host = MockHost::default();
    {
        let mut held = host.borrow_mut();
        let siblings = &mut held.siblings;
        siblings.insert(WORKSPACE.into(), Box::new(nothing_kept));
        siblings.insert(
            conversations::PROGRAM.into(),
            Box::new(conversations_answers),
        );
        siblings.insert(forge::PROGRAM.into(), Box::new(forge_answers));
        siblings.insert(
            crosspond_contract::PROGRAM.into(),
            Box::new(crosspond_answers),
        );
        siblings.insert("programs".into(), Box::new(programs_answers));
        siblings.insert(
            identity_contract::PROGRAM.into(),
            Box::new(identity_answers),
        );
    }
    host
}

fn host_numbered_from(first: TaskId) -> MockHost {
    let host = hosted();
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
    match ask(
        host,
        Query::Steps {
            task: id,
            page: page(),
        },
    ) {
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
    let host = hosted();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    open(&host, "first").unwrap();
    assert_eq!(task(&host, 1).title, "first");
    let zero = abi::encode(&Params { first: 0 });
    let fresh = MockHost::default();
    assert!(
        fresh
            .attempt(|| Task::init(&fresh.exec(env()), &zero))
            .is_err()
    );
}

#[test]
fn init_registers_discussable_label_and_may_post() {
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
    assert!(registered[0].may_post.is_some());
}

#[test]
fn init_turns_threads_off_in_its_conversations() {
    let host = MockHost::default();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    let switched: Vec<(conversations::Switch, bool)> = sent_to(&host, conversations::PROGRAM)
        .iter()
        .filter_map(|payload| match abi::decode(payload) {
            Ok(conversations::Op::Switch { switch, on }) => Some((switch, on)),
            _ => None,
        })
        .collect();
    assert_eq!(switched, [(conversations::Switch::Threads, false)]);
}

#[test]
fn only_the_holder_of_tasks_name_turns_threads_in_its_conversations() {
    let host = host_numbered_from(1);
    assert!(send(&host, ORTHORY, Op::SetThreads { on: false }).is_err());
    assert!(sent_to(&host, conversations::PROGRAM).is_empty());
    send(&host, TECH, Op::SetThreads { on: false }).unwrap();
    let switched: Vec<conversations::Op> = sent_to(&host, conversations::PROGRAM)
        .iter()
        .map(|payload| abi::decode(payload).unwrap())
        .collect();
    assert!(matches!(
        switched.as_slice(),
        [conversations::Op::Switch {
            switch: conversations::Switch::Threads,
            on: false
        }]
    ));
}

fn hearing_registered(host: &MockHost) -> usize {
    sent_to(host, conversations::PROGRAM)
        .iter()
        .filter_map(|payload| abi::decode::<conversations::Op>(payload).ok())
        .filter(|op| matches!(op, conversations::Op::RegisterHearing { .. }))
        .count()
}

#[test]
fn init_and_hears_first_page_register_hearing_and_the_owner_hears_all_of_its_conversation() {
    let host = MockHost::default();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    assert_eq!(hearing_registered(&host), 1);
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    send(&host, 17, Op::Hear { limit: 1 }).unwrap();
    assert_eq!(hearing_registered(&host), 1);
    let asked = |id: &str| Query::Hearing {
        kind: TASK.into(),
        id: id.into(),
    };
    match ask(&host, asked(&id.to_string())) {
        Reply::Hearing(Some(hearing)) => {
            assert_eq!(hearing.owner, Some(TECH));
            assert_eq!(hearing.level, conversations::Level::All);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(ask(&host, asked("9")), Reply::Hearing(None));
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
fn hand_sets_the_owner_and_has_harness_bind_the_conversation_for_its_sender() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    host.take_emitted();
    let hand = |owner, task| Op::Hand {
        task,
        owner,
        conversation: 4666,
    };
    let bound_for = |account| harness::Op::BindFor {
        account,
        thread: 4666,
        place: harness::Place::Resource {
            resource: crate::resource(1104),
            root: None,
        },
    };
    let to_harness = |host: &MockHost| -> Vec<harness::Op> {
        sent_to(host, harness::PROGRAM)
            .iter()
            .map(|payload| abi::decode(payload).unwrap())
            .collect()
    };

    let written = steps(&host, 1104);
    send(&host, TECH, hand(TECH, 1104)).unwrap();
    assert_eq!(to_harness(&host), [bound_for(TECH)]);
    assert_eq!(
        steps(&host, 1104),
        written,
        "an unchanged owner writes no step"
    );

    send(&host, ORTHORY, hand(ORTHORY, 1104)).unwrap();
    assert_eq!(to_harness(&host), [bound_for(ORTHORY)]);
    assert_eq!(task(&host, 1104).owner, Some(ORTHORY));
    assert!(steps(&host, 1104).contains(&What::Owner(Some(ORTHORY))));

    let missing = send(&host, TECH, hand(TECH, 1105)).unwrap_err();
    assert_eq!(
        missing.code,
        ::program::code::NOT_FOUND,
        "{}",
        missing.message
    );
    send(
        &host,
        TECH,
        Op::SetStatus {
            task: 1104,
            status: Status::Done,
        },
    )
    .unwrap();
    host.take_emitted();
    let finished = send(&host, TECH, hand(TECH, 1104)).unwrap_err();
    assert!(
        finished.message.contains("finished"),
        "{}",
        finished.message
    );
    assert!(sent_to(&host, harness::PROGRAM).is_empty());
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
fn a_status_change_is_told_while_its_conversation_takes_posts() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let routed = Op::SetNow {
        task: id,
        now: "routed".into(),
    };
    send(&host, 17, routed).unwrap();
    host.take_emitted();
    let status = |status| Op::SetStatus { task: id, status };
    let told = || -> Vec<conversations::Op> {
        host.take_emitted()
            .iter()
            .filter(|emitted| emitted.message.target == conversations::PROGRAM)
            .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
            .collect()
    };
    let notice_and_retell = |told: &[conversations::Op]| {
        let notified = told
            .iter()
            .position(|op| matches!(op, conversations::Op::Notify { .. }));
        let retold = told
            .iter()
            .position(|op| matches!(op, conversations::Op::Retell { .. }));
        (notified, retold)
    };

    send(&host, TECH, status(Status::Done)).unwrap();
    let finishing = told();
    let (Some(notified), Some(retold)) = notice_and_retell(&finishing) else {
        panic!("finishing it is told and closes its conversation: {finishing:?}");
    };
    assert!(
        notified < retold,
        "the notice lands while its conversation still takes posts"
    );
    match &finishing[notified] {
        conversations::Op::Notify { notice, .. } => assert_eq!(notice.concerns, [17]),
        other => panic!("{other:?}"),
    }

    send(&host, TECH, status(Status::Cancelled)).unwrap();
    assert!(
        told_owner(&host).is_empty(),
        "a finished task's conversation takes no posts"
    );
    let after = Op::SetNow {
        task: id,
        now: "after".into(),
    };
    send(&host, TECH, after).unwrap();
    assert!(told_owner(&host).is_empty());

    send(&host, TECH, status(Status::Active)).unwrap();
    let reopening = told();
    let (Some(notified), Some(retold)) = notice_and_retell(&reopening) else {
        panic!("reopening it opens its conversation and is told: {reopening:?}");
    };
    assert!(
        retold < notified,
        "the notice waits for its conversation to take posts again"
    );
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
    match ask(
        &host,
        Query::Links {
            task: 1104,
            page: page(),
        },
    ) {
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
    assert_eq!(
        ids(ask(&host, Query::River { page: page() })),
        [1106, 1105, 1104]
    );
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

fn counts(host: &MockHost) -> Vec<(Status, u64)> {
    match ask(host, Query::Counts) {
        Reply::Counts(counts) => counts,
        other => panic!("{other:?}"),
    }
}

fn newest_in(status: Status) -> Query {
    Query::NewestInStatus {
        status,
        page: page(),
    }
}

#[test]
fn each_status_pages_newest_first_and_counts_its_tasks_as_they_move() {
    let host = host_numbered_from(1104);
    for title in ["a", "b", "c", "d"] {
        open(&host, title).unwrap();
    }
    let moves = [
        (1104, Status::Active),
        (1106, Status::Active),
        (1107, Status::Done),
    ];
    for (task, status) in moves {
        send(&host, TECH, Op::SetStatus { task, status }).unwrap();
    }
    assert_eq!(ids(ask(&host, newest_in(Status::Active))), [1106, 1104]);
    assert_eq!(ids(ask(&host, newest_in(Status::Todo))), [1105]);
    assert_eq!(ids(ask(&host, newest_in(Status::Done))), [1107]);
    assert_eq!(
        counts(&host),
        [
            (Status::Todo, 1),
            (Status::Active, 2),
            (Status::Waiting, 0),
            (Status::Done, 1),
            (Status::Cancelled, 0)
        ]
    );
    let waits = Op::SetStatus {
        task: 1106,
        status: Status::Waiting,
    };
    send(&host, TECH, waits).unwrap();
    assert_eq!(ids(ask(&host, newest_in(Status::Active))), [1104]);
    assert_eq!(ids(ask(&host, newest_in(Status::Waiting))), [1106]);
    assert_eq!(
        counts(&host)[1..3],
        [(Status::Active, 1), (Status::Waiting, 1)]
    );
    let one = PageRequest {
        after: None,
        limit: Some(1),
    };
    let first = Query::NewestInStatus {
        status: Status::Todo,
        page: one,
    };
    let back = Op::SetStatus {
        task: 1106,
        status: Status::Todo,
    };
    send(&host, TECH, back).unwrap();
    match ask(&host, first) {
        Reply::Tasks(tasks) => {
            assert_eq!(tasks.items[0].id, 1106);
            assert!(tasks.next.is_some());
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn numbered_answers_the_tasks_asked_in_their_order_a_page_at_a_time() {
    let host = host_numbered_from(1104);
    for title in ["a", "b", "c"] {
        open(&host, title).unwrap();
    }
    let asked = |tasks: Vec<u32>, page: PageRequest| Query::Numbered { tasks, page };
    let one_missing = asked(vec![1106, 9, 1104], page());
    assert_eq!(ids(ask(&host, one_missing)), [1106, 1104]);
    let two = PageRequest {
        after: None,
        limit: Some(2),
    };
    let first = match ask(&host, asked(vec![1105, 1104, 1106], two)) {
        Reply::Tasks(tasks) => tasks,
        other => panic!("{other:?}"),
    };
    let first_ids: Vec<u32> = first.items.iter().map(|task| task.id).collect();
    assert_eq!(first_ids, [1105, 1104]);
    let rest = PageRequest {
        after: first.next,
        limit: Some(2),
    };
    assert_eq!(ids(ask(&host, asked(vec![1105, 1104, 1106], rest))), [1106]);
}

#[test]
fn filing_by_status_files_tasks_kept_before_once_and_counts_a_move_made_meanwhile_once() {
    let host = host_numbered_from(1104);
    for title in ["a", "b", "c"] {
        open(&host, title).unwrap();
    }
    let active = Op::SetStatus {
        task: 1105,
        status: Status::Active,
    };
    send(&host, TECH, active).unwrap();
    let kept_before = [
        (1104, Status::Todo),
        (1105, Status::Active),
        (1106, Status::Todo),
    ];
    host.attempt(|| {
        let ctx = host.exec(env());
        for (id, status) in kept_before {
            state::NEWEST_BY_STATUS.remove(&ctx, &(status.tag(), TaskId::MAX - id));
            state::COUNTS.remove(&ctx, &status.tag());
        }
        Ok(())
    })
    .unwrap();
    assert!(ids(ask(&host, newest_in(Status::Todo))).is_empty());
    let waits = Op::SetStatus {
        task: 1106,
        status: Status::Waiting,
    };
    send(&host, TECH, waits).unwrap();
    assert!(send(&host, TECH, Op::FileByStatus { limit: 0 }).is_err());
    let filed = [
        (Status::Todo, 1),
        (Status::Active, 1),
        (Status::Waiting, 1),
        (Status::Done, 0),
        (Status::Cancelled, 0),
    ];
    send(&host, TECH, Op::FileByStatus { limit: 2 }).unwrap();
    let walking = state::FILING.get(&host.query(env())).unwrap().flatten();
    assert!(walking.is_some());
    send(&host, TECH, Op::FileByStatus { limit: 2 }).unwrap();
    let walked = state::FILING.get(&host.query(env())).unwrap().flatten();
    assert!(walked.is_none());
    assert_eq!(counts(&host), filed);
    send(&host, TECH, Op::FileByStatus { limit: 5 }).unwrap();
    assert_eq!(counts(&host), filed);
    assert_eq!(ids(ask(&host, newest_in(Status::Todo))), [1104]);
    assert_eq!(ids(ask(&host, newest_in(Status::Active))), [1105]);
    assert_eq!(ids(ask(&host, newest_in(Status::Waiting))), [1106]);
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
    let of = |account| {
        ids(ask(
            &host,
            Query::Involved {
                account,
                page: page(),
            },
        ))
    };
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
    let of = |account| {
        ids(ask(
            &host,
            Query::Involved {
                account,
                page: page(),
            },
        ))
    };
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
        pages.push(
            steps
                .items
                .into_iter()
                .map(|step| step.seq)
                .collect::<Vec<_>>(),
        );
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

const CHANGE: &str = "duck://net-725bcad1/forge/programs/change/1500";
const REVIEWER: u64 = 56;

fn from_program(host: &MockHost, program: &str, op: Op) -> Result<(), Error> {
    let env = env().from_program(program, Some(9));
    host.attempt(|| Task::execute(&host.exec(env), op))
}

fn told_owner(host: &MockHost) -> Vec<conversations::Notice> {
    sent_to(host, conversations::PROGRAM)
        .into_iter()
        .filter_map(|payload| match abi::decode::<conversations::Op>(&payload) {
            Ok(conversations::Op::Notify { notice, .. }) => Some(notice),
            _ => None,
        })
        .collect()
}

fn open_linking(host: &MockHost, link: &str) -> TaskId {
    let op = Op::Open {
        title: "task view".into(),
        owner: Some(TECH),
        requester: Some(ORTHORY),
        now: String::new(),
        links: vec![link.into()],
        brief: "tasks read as a river".into(),
    };
    send(host, ORTHORY, op).unwrap();
    host.take_emitted();
    1104
}

fn last(host: &MockHost, id: TaskId) -> What {
    steps(host, id).pop().unwrap()
}

fn reviewed(by: u64) -> Op {
    Op::Forged(forge::Watched::Reviewed {
        repo: "programs".into(),
        n: 1500,
        id: 1,
        verdict: forge::Verdict::Approve,
        by: ::program::Principal::Account(by),
    })
}

fn post_in(
    resource: conversations::Resource,
    thread: Option<u64>,
    author: u64,
    mentions: Vec<u64>,
    notice: bool,
) -> Op {
    Op::Posted(conversations::Posted {
        resource,
        seq: 4,
        message_id: "m".into(),
        author: ::program::Principal::Account(author),
        thread,
        mentions,
        notice,
    })
}

fn post_at(resource: conversations::Resource, author: u64, mentions: Vec<u64>, notice: bool) -> Op {
    post_in(resource, None, author, mentions, notice)
}

fn said_in(link: Option<&str>, thread: Option<u64>) -> What {
    What::Happened {
        link: link.map(str::to_owned),
        happened: Happened::Said { seq: 4, thread },
    }
}

fn said(link: Option<&str>) -> What {
    said_in(link, None)
}

#[test]
fn open_keeps_the_brief_as_a_step_and_set_brief_steps_each_change() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    match ask(&host, Query::Brief { task: id }) {
        Reply::Brief(Some(brief)) => {
            assert_eq!(brief.text, "tasks read as a river");
            assert_eq!(brief.at.by, ORTHORY);
        }
        other => panic!("{other:?}"),
    }
    send(
        &host,
        TECH,
        Op::SetBrief {
            task: id,
            brief: "rows".into(),
        },
    )
    .unwrap();
    send(
        &host,
        TECH,
        Op::SetBrief {
            task: id,
            brief: "rows".into(),
        },
    )
    .unwrap();
    let briefs: Vec<What> = steps(&host, id)
        .into_iter()
        .filter(|what| matches!(what, What::Brief(_)))
        .collect();
    assert_eq!(
        briefs,
        [
            What::Brief("tasks read as a river".into()),
            What::Brief("rows".into())
        ]
    );
}

#[test]
fn create_is_open_with_no_brief() {
    let host = host_numbered_from(1104);
    open(&host, "first").unwrap();
    assert_eq!(ask(&host, Query::Brief { task: 1104 }), Reply::Brief(None));
    assert_eq!(
        steps(&host, 1104),
        [
            What::Opened("first".into()),
            What::Now("reading the spec".into()),
            What::Linked(PAGE.into())
        ]
    );
}

#[test]
fn a_link_keeps_who_linked_it_and_when_and_a_row_kept_before_reads_none() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let old = "duck://duckpond-725bcad1/files/shared/notes.md".to_owned();
    host.attempt(|| {
        let ctx = host.exec(env());
        ctx.set(
            crate::state::LINKS.key(&(id, old.clone())),
            Vec::<u8>::new(),
        );
        Ok(())
    })
    .unwrap();
    let stamps = match ask(
        &host,
        Query::LinkStamps {
            task: id,
            page: page(),
        },
    ) {
        Reply::LinkStamps(stamps) => stamps.items,
        other => panic!("{other:?}"),
    };
    assert_eq!(stamps.len(), 2);
    assert_eq!(stamps[0].0, PAGE);
    assert_eq!(stamps[0].1.map(|stamp| stamp.by), Some(ORTHORY));
    assert_eq!(stamps[1], (old.clone(), None));
    match ask(
        &host,
        Query::Links {
            task: id,
            page: page(),
        },
    ) {
        Reply::Links(links) => assert_eq!(links.items, [PAGE.to_owned(), old]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn participants_are_the_owner_the_requester_and_who_changed_it_not_who_acted_on_its_links() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    send(
        &host,
        17,
        Op::Note {
            task: id,
            text: "go".into(),
        },
    )
    .unwrap();
    from_program(&host, forge::PROGRAM, reviewed(REVIEWER)).unwrap();
    let in_its_room = post_at(resource(id), 18, Vec::new(), false);
    from_program(&host, conversations::PROGRAM, in_its_room).unwrap();
    match ask(
        &host,
        Query::Participants {
            task: id,
            page: page(),
        },
    ) {
        Reply::Accounts(accounts) => assert_eq!(accounts.items, [ORTHORY, 17, TECH]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_step_wakes_every_agent_involved_but_its_author_the_owner_first() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let set_now = |by: u64, now: &str| {
        let op = Op::SetNow {
            task: id,
            now: now.into(),
        };
        send(&host, by, op).unwrap();
        told_owner(&host)
    };
    let woken = set_now(ORTHORY, "look");
    assert_eq!(woken.len(), 1);
    assert_eq!(woken[0].concerns, [TECH]);
    assert_eq!(woken[0].detail, "NOW: look");
    let woken = set_now(17, "routed");
    assert_eq!(woken.len(), 1);
    assert_eq!(woken[0].concerns, [TECH]);
    let woken = set_now(TECH, "looking");
    assert_eq!(woken.len(), 1);
    assert_eq!(woken[0].concerns, [17]);
}

#[test]
fn a_status_change_wakes_agents_alone_as_every_other_step_does() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let routed = Op::SetNow {
        task: id,
        now: "routed".into(),
    };
    send(&host, 17, routed).unwrap();
    host.take_emitted();
    let waiting = Op::SetStatus {
        task: id,
        status: Status::Waiting,
    };
    send(&host, TECH, waiting).unwrap();
    let woken = told_owner(&host);
    assert_eq!(woken.len(), 1);
    assert_eq!(
        woken[0].concerns,
        [17],
        "a status change concerns no person involved"
    );
    let held = Op::SetNow {
        task: id,
        now: "held".into(),
    };
    send(&host, TECH, held).unwrap();
    let woken = told_owner(&host);
    assert_eq!(woken.len(), 1);
    assert_eq!(
        woken[0].concerns,
        [17],
        "a step that changes no status wakes agents alone too"
    );
}

#[test]
fn a_status_change_of_a_task_only_people_are_involved_in_sends_no_notice() {
    let host = host_numbered_from(1104);
    let op = Op::Open {
        title: "t".into(),
        owner: None,
        requester: Some(ORTHORY),
        now: String::new(),
        links: Vec::new(),
        brief: String::new(),
    };
    send(&host, 17, op).unwrap();
    assert!(
        told_owner(&host).is_empty(),
        "opening it is no status change"
    );
    let active = Op::SetStatus {
        task: 1104,
        status: Status::Active,
    };
    send(&host, 17, active).unwrap();
    assert!(told_owner(&host).is_empty());
}

fn given_and_told(host: &MockHost) -> Vec<String> {
    host.take_emitted()
        .into_iter()
        .filter_map(|emitted| {
            let payload = &emitted.message.payload;
            if emitted.message.target == harness::PROGRAM {
                return match abi::decode::<harness::Op>(payload) {
                    Ok(harness::Op::Give {
                        resource,
                        agent,
                        by,
                    }) if resource == crate::resource(1104) => {
                        Some(format!("give {agent} by {by}"))
                    }
                    Ok(harness::Op::BindFor {
                        account, thread, ..
                    }) => Some(format!("bind {thread} for {account}")),
                    _ => None,
                };
            }
            if emitted.message.target != conversations::PROGRAM {
                return None;
            }
            match abi::decode::<conversations::Op>(payload) {
                Ok(conversations::Op::Notify { notice, .. }) => {
                    Some(format!("tell {:?}", notice.concerns))
                }
                _ => None,
            }
        })
        .collect()
}

#[test]
fn a_task_given_to_an_agent_has_harness_give_it_the_task_conversation_before_it_is_told() {
    let host = host_numbered_from(1104);
    let opened = Op::Open {
        title: "t".into(),
        owner: Some(TECH),
        requester: Some(ORTHORY),
        now: String::new(),
        links: Vec::new(),
        brief: String::new(),
    };
    send(&host, ORTHORY, opened).unwrap();
    assert_eq!(given_and_told(&host), ["give 21 by 15", "tell [21]"]);

    let assign = |owner| Op::Assign { task: 1104, owner };
    send(&host, ORTHORY, assign(Some(17))).unwrap();
    assert_eq!(given_and_told(&host), ["give 17 by 15", "tell [17, 21]"]);

    let note = |text: &str| Op::Note {
        task: 1104,
        text: text.into(),
    };
    send(&host, 17, note("on it")).unwrap();
    assert_eq!(
        given_and_told(&host),
        ["tell [21]"],
        "the owner's own step gives it nothing"
    );
    send(&host, TECH, note("a hint")).unwrap();
    assert_eq!(given_and_told(&host), ["give 17 by 21", "tell [17]"]);

    send(&host, TECH, assign(Some(ORTHORY))).unwrap();
    assert_eq!(
        given_and_told(&host),
        ["tell [17]"],
        "a person who owns a task is given nothing"
    );

    let hand = Op::Hand {
        task: 1104,
        owner: TECH,
        conversation: 4666,
    };
    send(&host, 17, hand).unwrap();
    assert_eq!(
        given_and_told(&host),
        ["bind 4666 for 17", "give 21 by 17", "tell [21]"],
        "the handed conversation is bound before the owner is given one"
    );

    let done = Op::SetStatus {
        task: 1104,
        status: Status::Done,
    };
    send(&host, ORTHORY, done).unwrap();
    let finishing = given_and_told(&host);
    assert!(
        finishing.iter().all(|said| !said.starts_with("give")),
        "{finishing:?}"
    );
}

#[test]
fn an_agent_that_gives_itself_a_task_is_given_its_conversation_and_told() {
    let host = host_numbered_from(1104);
    let opened = Op::Open {
        title: "t".into(),
        owner: Some(TECH),
        requester: Some(ORTHORY),
        now: String::new(),
        links: Vec::new(),
        brief: String::new(),
    };
    send(&host, TECH, opened).unwrap();
    assert_eq!(given_and_told(&host), ["give 21 by 21", "tell [21]"]);

    let note = Op::Note {
        task: 1104,
        text: "on it".into(),
    };
    send(&host, TECH, note).unwrap();
    let noted = given_and_told(&host);
    assert!(
        noted.is_empty(),
        "its other own steps tell it nothing: {noted:?}"
    );

    let assign = |owner| Op::Assign { task: 1104, owner };
    send(&host, TECH, assign(None)).unwrap();
    given_and_told(&host);
    send(&host, TECH, assign(Some(TECH))).unwrap();
    assert_eq!(given_and_told(&host), ["give 21 by 21", "tell [21]"]);

    let status = |status| Op::SetStatus { task: 1104, status };
    send(&host, TECH, status(Status::Done)).unwrap();
    let finished = given_and_told(&host);
    assert!(
        finished.is_empty(),
        "a person hears no status change: {finished:?}"
    );
    send(&host, TECH, status(Status::Active)).unwrap();
    assert_eq!(
        given_and_told(&host),
        ["give 21 by 21", "tell [21]"],
        "reopening gives it back"
    );
    send(&host, TECH, status(Status::Waiting)).unwrap();
    let waiting = given_and_told(&host);
    assert!(
        waiting.is_empty(),
        "a person hears no status change: {waiting:?}"
    );
}

#[test]
fn opening_a_task_for_someone_wakes_them() {
    let host = host_numbered_from(1104);
    let op = Op::Open {
        title: "t".into(),
        owner: Some(TECH),
        requester: Some(ORTHORY),
        now: String::new(),
        links: Vec::new(),
        brief: String::new(),
    };
    send(&host, ORTHORY, op).unwrap();
    assert_eq!(told_owner(&host).len(), 1);
}

#[test]
fn a_change_event_on_a_linked_change_is_a_step_that_wakes_the_owner() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    from_program(&host, forge::PROGRAM, reviewed(REVIEWER)).unwrap();
    assert_eq!(
        last(&host, id),
        What::Happened {
            link: Some(CHANGE.into()),
            happened: Happened::Review {
                id: 1,
                verdict: "approve".into()
            }
        }
    );
    let woken = told_owner(&host);
    assert_eq!(woken.len(), 1);
    assert_eq!(woken[0].link.as_deref(), Some(CHANGE));
    assert_eq!(task(&host, id).updated.by, REVIEWER);
}

#[test]
fn a_change_event_the_owner_made_is_a_step_no_person_is_told_of() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    from_program(&host, forge::PROGRAM, reviewed(TECH)).unwrap();
    assert!(matches!(last(&host, id), What::Happened { .. }));
    assert!(told_owner(&host).is_empty());
}

#[test]
fn a_finished_task_hears_nothing_until_reopened_and_an_unlinked_change_reaches_no_task() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    let before = task(&host, id).steps;
    send(
        &host,
        TECH,
        Op::Unlink {
            task: id,
            link: CHANGE.into(),
        },
    )
    .unwrap();
    from_program(&host, forge::PROGRAM, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, before + 1);
    send(
        &host,
        TECH,
        Op::Link {
            task: id,
            link: CHANGE.into(),
        },
    )
    .unwrap();
    send(
        &host,
        TECH,
        Op::SetStatus {
            task: id,
            status: Status::Done,
        },
    )
    .unwrap();
    let finished = task(&host, id).steps;
    host.take_emitted();
    from_program(&host, forge::PROGRAM, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, finished);
    assert!(told_owner(&host).is_empty());
    send(
        &host,
        TECH,
        Op::SetStatus {
            task: id,
            status: Status::Active,
        },
    )
    .unwrap();
    let reopened = task(&host, id).steps;
    from_program(&host, forge::PROGRAM, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, reopened + 1);
}

#[test]
fn a_check_that_ends_on_a_linked_changes_head_as_forge_reads_it_is_a_step_and_pending_or_superseded_is_not()
 {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    let head = head();
    let status = |state| {
        Op::Forged(forge::Watched::Status {
            repo: "programs".into(),
            commit: head.clone(),
            status: forge::CommitStatus {
                reporter: ::program::Principal::Account(REVIEWER),
                context: "gates".into(),
                state,
                url: None,
                height: 70,
            },
        })
    };
    let before = task(&host, id).steps;
    from_program(&host, forge::PROGRAM, status(forge::CheckState::Pending)).unwrap();
    assert_eq!(task(&host, id).steps, before);
    let superseded = forge::CheckState::Superseded {
        by: Some(head.clone()),
    };
    from_program(&host, forge::PROGRAM, status(superseded)).unwrap();
    assert_eq!(task(&host, id).steps, before);
    from_program(&host, forge::PROGRAM, status(forge::CheckState::Failed)).unwrap();
    assert_eq!(
        last(&host, id),
        What::Happened {
            link: Some(CHANGE.into()),
            happened: Happened::Checked {
                commit: head.clone(),
                context: "gates".into(),
                state: "failed".into()
            }
        }
    );
}

#[test]
fn a_post_is_a_step_that_sends_no_notice_since_the_post_is_its_own_message() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let room = || resource(id);
    let plain = post_at(room(), ORTHORY, Vec::new(), false);
    from_program(&host, conversations::PROGRAM, plain).unwrap();
    assert_eq!(last(&host, id), said(None));
    assert!(told_owner(&host).is_empty(), "a post sends no notice");
    let in_his_thread = post_in(room(), Some(2), 17, Vec::new(), false);
    from_program(&host, conversations::PROGRAM, in_his_thread).unwrap();
    assert_eq!(last(&host, id), said_in(None, Some(2)));
    assert!(told_owner(&host).is_empty(), "nor does one in a thread");
    let before = task(&host, id).steps;
    let notice = post_at(room(), ORTHORY, Vec::new(), true);
    from_program(&host, conversations::PROGRAM, notice).unwrap();
    assert_eq!(task(&host, id).steps, before);
    assert!(told_owner(&host).is_empty());
}

const MERGED_CHANGE: &str = "duck://net-725bcad1/@ducktape-industries/forge/programs/change/1501";

fn check_on(commit: String) -> Op {
    Op::Forged(forge::Watched::Status {
        repo: "programs".into(),
        commit,
        status: forge::CommitStatus {
            reporter: ::program::Principal::Account(REVIEWER),
            context: "tests".into(),
            state: forge::CheckState::Passed,
            url: None,
            height: 70,
        },
    })
}

fn checked_on(link: &str, commit: String) -> What {
    What::Happened {
        link: Some(link.into()),
        happened: Happened::Checked {
            commit,
            context: "tests".into(),
            state: "passed".into(),
        },
    }
}

#[test]
fn a_check_on_the_commit_a_linked_change_merges_as_is_a_step_and_one_on_another_commit_is_not() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    let squash = "ef".repeat(20);
    let merged = Op::Forged(forge::Watched::Merged {
        repo: "programs".into(),
        n: 1500,
        oid: squash.clone(),
        by: ::program::Principal::Account(TECH),
    });
    from_program(&host, forge::PROGRAM, merged).unwrap();
    host.take_emitted();
    from_program(&host, forge::PROGRAM, check_on(squash.clone())).unwrap();
    assert_eq!(last(&host, id), checked_on(CHANGE, squash));
    let woken = told_owner(&host);
    assert_eq!(woken.len(), 1);
    assert_eq!(woken[0].detail, "tests: passed");
    assert_eq!(woken[0].concerns, [TECH]);
    let before = task(&host, id).steps;
    from_program(&host, forge::PROGRAM, check_on("01".repeat(20))).unwrap();
    assert_eq!(task(&host, id).steps, before);
}

#[test]
fn linking_a_change_merged_already_hears_its_merged_commits_checks_until_it_is_unlinked() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, MERGED_CHANGE);
    from_program(&host, forge::PROGRAM, check_on(merged_commit())).unwrap();
    assert_eq!(last(&host, id), checked_on(MERGED_CHANGE, merged_commit()));
    let unlink = Op::Unlink {
        task: id,
        link: MERGED_CHANGE.into(),
    };
    send(&host, TECH, unlink).unwrap();
    let before = task(&host, id).steps;
    from_program(&host, forge::PROGRAM, check_on(merged_commit())).unwrap();
    assert_eq!(task(&host, id).steps, before);
}

#[test]
fn a_post_on_a_page_linked_in_conversations_form_is_a_step_and_one_elsewhere_is_not() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE_TALK);
    let page_of =
        |page: &str| conversations::Resource::new("ducktape-industries/pages", "page", page);
    let linked = post_at(page_of("1795920001"), 18, Vec::new(), false);
    from_program(&host, conversations::PROGRAM, linked).unwrap();
    assert_eq!(last(&host, id), said(Some(PAGE_TALK)));
    let before = task(&host, id).steps;
    let other = post_at(page_of("1"), 18, Vec::new(), false);
    from_program(&host, conversations::PROGRAM, other).unwrap();
    assert_eq!(task(&host, id).steps, before);
}

#[test]
fn only_forge_tells_change_events_and_only_conversations_tells_posts() {
    let host = host_numbered_from(1104);
    open_linking(&host, CHANGE);
    assert!(send(&host, ORTHORY, reviewed(REVIEWER)).is_err());
    assert!(from_program(&host, conversations::PROGRAM, reviewed(REVIEWER)).is_err());
    let post = post_at(resource(1104), ORTHORY, Vec::new(), false);
    assert!(from_program(&host, forge::PROGRAM, post).is_err());
}

#[test]
fn hear_subscribes_and_indexes_links_kept_before_so_their_events_reach_the_task() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    host.attempt(|| {
        let ctx = host.exec(env());
        ctx.set(
            crate::state::LINKS.key(&(id, CHANGE.to_owned())),
            Vec::<u8>::new(),
        );
        Ok(())
    })
    .unwrap();
    let before = task(&host, id).steps;
    from_program(&host, forge::PROGRAM, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, before);
    send(&host, 17, Op::Hear { limit: 1 }).unwrap();
    assert!(!abi::decode::<bool>(&host.take_output()).unwrap());
    let watched: Vec<Vec<u8>> = sent_to(&host, forge::PROGRAM);
    assert_eq!(watched.len(), 1);
    send(&host, 17, Op::Hear { limit: 1 }).unwrap();
    assert!(abi::decode::<bool>(&host.take_output()).unwrap());
    from_program(&host, forge::PROGRAM, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, before + 1);
}

#[test]
fn a_message_link_hears_its_thread_alone_and_a_room_link_nothing_yet() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, MESSAGE);
    let in_thread = post_in(general(), Some(3), 18, Vec::new(), false);
    from_program(&host, conversations::PROGRAM, in_thread).unwrap();
    assert_eq!(last(&host, id), said_in(Some(MESSAGE), Some(3)));
    let before = task(&host, id).steps;
    let at_top = || post_at(general(), 18, Vec::new(), false);
    from_program(&host, conversations::PROGRAM, at_top()).unwrap();
    assert_eq!(task(&host, id).steps, before);
    send(
        &host,
        TECH,
        Op::Link {
            task: id,
            link: ROOM.into(),
        },
    )
    .unwrap();
    let linked = task(&host, id).steps;
    from_program(&host, conversations::PROGRAM, at_top()).unwrap();
    assert_eq!(task(&host, id).steps, linked);
}

#[test]
fn a_change_link_of_another_network_is_kept_and_unheard() {
    let host = host_numbered_from(1104);
    let elsewhere = "duck://duckpond-725bcad1/forge/programs/change/1500";
    let id = open_linking(&host, elsewhere);
    let before = task(&host, id).steps;
    from_program(&host, forge::PROGRAM, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, before);
}

fn attributed(host: &MockHost) -> Vec<notifications_contract::Report> {
    sent_to(host, attribution::PROGRAM)
        .iter()
        .filter_map(|payload| match abi::decode(payload) {
            Ok(notifications_contract::Op::Report(update)) => Some(update),
            _ => None,
        })
        .collect()
}

fn held(update: &notifications_contract::Report) -> Vec<(u64, attribution::Reason)> {
    let held = update.relations.iter();
    held.map(|relation| (relation.recipient, relation.reason.clone()))
        .collect()
}

#[test]
fn a_task_relates_its_owner_and_requester_while_open_and_withdraws_both_as_it_finishes() {
    let host = host_numbered_from(1);
    open(&host, "first").unwrap();
    let requester = attribution::Reason::Defined(REQUESTER.into());
    let opened = attributed(&host);
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].object.kind, TASK);
    assert_eq!(opened[0].object.id, "1");
    assert_eq!(opened[0].actor, attribution::Actor::Account(ORTHORY));
    assert_eq!(
        held(&opened[0]),
        [
            (TECH, attribution::Reason::Assignment),
            (ORTHORY, requester.clone())
        ]
    );

    send(
        &host,
        ORTHORY,
        Op::Assign {
            task: 1,
            owner: Some(17),
        },
    )
    .unwrap();
    let reassigned = attributed(&host);
    assert_eq!(
        held(&reassigned[0]),
        [
            (17, attribution::Reason::Assignment),
            (ORTHORY, requester.clone())
        ]
    );
    assert!(reassigned[0].revision > opened[0].revision);

    send(
        &host,
        17,
        Op::SetNow {
            task: 1,
            now: "building".into(),
        },
    )
    .unwrap();
    assert!(attributed(&host).is_empty(), "NOW changes no relation");

    let done = Op::SetStatus {
        task: 1,
        status: Status::Done,
    };
    send(&host, 17, done).unwrap();
    let finished = attributed(&host);
    assert!(held(&finished[0]).is_empty());
    assert_eq!(finished[0].actor, attribution::Actor::Account(17));

    let reopened = Op::SetStatus {
        task: 1,
        status: Status::Active,
    };
    send(&host, 17, reopened).unwrap();
    let related_again = attributed(&host);
    assert_eq!(held(&related_again[0]).len(), 2);
    let quiet = Some(notifications_contract::Strength::Quiet);
    let quietly = related_again[0].relations.iter();
    assert!(
        quietly.map(|told| told.strength).all(|told| told == quiet),
        "a status change is no notice"
    );
    let opened_quietly = opened[0].relations.iter();
    assert!(
        opened_quietly
            .map(|told| told.strength)
            .all(|told| told == quiet),
        "opening and assigning raise no banner either"
    );
}

fn attribution_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    let Ok(attribution::Query::Relations { source }) = abi::decode(asked) else {
        return Err(::program::invalid(
            "this attribution answers Relations alone",
        ));
    };
    let held = (source.object.id == "2").then(|| attribution::Relations {
        source,
        revision: 9,
        relations: Vec::new(),
    });
    Ok(abi::encode(&attribution::Reply::Relations(held)))
}

#[test]
fn index_reports_each_open_task_attribution_holds_nothing_for_once_as_the_program() {
    let host = host_numbered_from(1);
    let answers = Box::new(attribution_answers);
    host.borrow_mut()
        .siblings
        .insert(attribution::PROGRAM.into(), answers);
    for title in ["kept before", "assigned after", "finished", "waiting"] {
        open(&host, title).unwrap();
    }
    let done = Op::SetStatus {
        task: 3,
        status: Status::Done,
    };
    send(&host, TECH, done).unwrap();
    let waiting = Op::SetStatus {
        task: 4,
        status: Status::Waiting,
    };
    send(&host, TECH, waiting).unwrap();
    host.take_emitted();
    let before: Vec<u32> = (1..=4).map(|id| task(&host, id).steps).collect();
    assert!(send(&host, TECH, Op::Index { limit: 0 }).is_err());

    let mut emitted = Vec::new();
    let mut ended = false;
    for _ in 0..8 {
        send(&host, TECH, Op::Index { limit: 1 }).unwrap();
        ended = abi::decode::<bool>(&host.take_output()).unwrap();
        emitted.extend(host.take_emitted());
        if ended {
            break;
        }
    }
    assert!(ended, "the walk ends once it passes every open status");
    let to = ProgramId::from(attribution::PROGRAM);
    assert!(
        emitted.iter().all(|sent| sent.message.target == to),
        "no notice, no wake"
    );
    let reported: Vec<notifications_contract::Report> = emitted
        .iter()
        .flat_map(|sent| match abi::decode(&sent.message.payload) {
            Ok(notifications_contract::Op::ReportBatch { reports }) => reports,
            other => panic!("{other:?}"),
        })
        .collect();
    let ids: Vec<&str> = reported
        .iter()
        .map(|update| update.object.id.as_str())
        .collect();
    assert_eq!(ids, ["1", "4"], "held and finished tasks are not reported");
    let requester = attribution::Reason::Defined(REQUESTER.into());
    for update in &reported {
        assert_eq!(
            update.actor,
            attribution::Actor::Program(ProgramId::from(PROGRAM))
        );
        let id: TaskId = update.object.id.parse().unwrap();
        assert_eq!(update.revision, u64::from(task(&host, id).steps));
        assert_eq!(
            held(update),
            [
                (TECH, attribution::Reason::Assignment),
                (ORTHORY, requester.clone())
            ]
        );
    }
    let after: Vec<u32> = (1..=4).map(|id| task(&host, id).steps).collect();
    assert_eq!(after, before, "Index writes no step");
}

fn covered(host: &MockHost, id: TaskId) -> Vec<(harness::Place, bool)> {
    sent_to(host, harness::PROGRAM)
        .into_iter()
        .filter_map(|payload| match abi::decode::<harness::Op>(&payload) {
            Ok(harness::Op::Covers {
                resource,
                place,
                covered,
            }) if resource == crate::resource(id) => Some((place, covered)),
            _ => None,
        })
        .collect()
}

fn the_page() -> conversations::Resource {
    conversations::Resource::new("ducktape-industries/pages", "page", "1795920001")
}

#[test]
fn a_link_naming_a_place_covers_it_in_harness_until_it_is_unlinked_or_the_task_finishes() {
    let host = host_numbered_from(1104);
    let op = Op::Open {
        title: "spec".into(),
        owner: Some(TECH),
        requester: Some(ORTHORY),
        now: String::new(),
        links: vec![
            PAGE_TALK.into(),
            MESSAGE.into(),
            CHANGE.into(),
            PAGE.into(),
            OTHER_TASK.into(),
        ],
        brief: String::new(),
    };
    send(&host, ORTHORY, op).unwrap();
    let page = harness::Place::Resource {
        resource: the_page(),
        root: None,
    };
    let thread = harness::Place::Thread {
        channel: "general".into(),
        root: 3,
    };
    let opened = covered(&host, 1104);
    assert_eq!(
        opened.len(),
        2,
        "a change, another task, and a link no program names, cover nothing"
    );
    assert!(opened.contains(&(page.clone(), true)));
    assert!(opened.contains(&(thread.clone(), true)));
    let unlink = Op::Unlink {
        task: 1104,
        link: MESSAGE.into(),
    };
    send(&host, TECH, unlink).unwrap();
    assert_eq!(covered(&host, 1104), [(thread.clone(), false)]);
    let done = Op::SetStatus {
        task: 1104,
        status: Status::Done,
    };
    send(&host, TECH, done).unwrap();
    assert_eq!(covered(&host, 1104), [(page.clone(), false)]);
    let reopened = Op::SetStatus {
        task: 1104,
        status: Status::Active,
    };
    send(&host, TECH, reopened).unwrap();
    assert_eq!(covered(&host, 1104), [(page, true)]);
}

#[test]
fn a_post_in_a_linked_place_is_a_step_and_sends_no_notice() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE_TALK);
    let post = post_in(the_page(), Some(2), REVIEWER, Vec::new(), false);
    from_program(&host, conversations::PROGRAM, post).unwrap();
    assert_eq!(last(&host, id), said_in(Some(PAGE_TALK), Some(2)));
    assert!(told_owner(&host).is_empty(), "a post sends no notice");
}

#[test]
fn withdraw_post_notices_deletes_the_notice_once_sent_for_each_post_and_for_no_other_step() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let first_post = u64::from(task(&host, id).steps);
    for _ in 0..2 {
        let post = post_at(resource(id), ORTHORY, Vec::new(), false);
        from_program(&host, conversations::PROGRAM, post).unwrap();
    }
    host.take_emitted();
    let mut deleted = Vec::new();
    let mut ended = false;
    while !ended {
        send(&host, 17, Op::WithdrawPostNotices { limit: 2 }).unwrap();
        ended = abi::decode::<bool>(&host.take_output()).unwrap();
        for payload in sent_to(&host, conversations::PROGRAM) {
            match abi::decode::<conversations::Op>(&payload) {
                Ok(conversations::Op::Delete { resource: at, seq }) => deleted.push((at, seq)),
                _ => panic!("a withdrawing walk sends Delete alone"),
            }
        }
    }
    let notice_of = |step: u64| (resource(id), 100 + step);
    assert_eq!(deleted, [notice_of(first_post), notice_of(first_post + 1)]);
    assert!(send(&host, 17, Op::WithdrawPostNotices { limit: 0 }).is_err());
}

#[test]
fn a_link_is_marked_with_a_kind_as_a_step_and_unlinking_drops_the_kind() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let spec = "duck://duckpond-725bcad1/@ducktape-industries/pages/1799050801";
    let mark = |kind: &str| Op::SetLinkKind {
        task: 1104,
        link: spec.into(),
        kind: kind.into(),
    };
    let kinds = || match ask(
        &host,
        Query::LinkKinds {
            task: 1104,
            page: page(),
        },
    ) {
        Reply::LinkKinds(kinds) => kinds.items,
        other => panic!("{other:?}"),
    };
    let before = steps(&host, 1104).len();
    send(&host, TECH, mark("")).unwrap();
    assert_eq!(steps(&host, 1104).len(), before, "no kind to clear");
    send(&host, TECH, mark("Specification")).unwrap();
    send(&host, TECH, mark(" Specification ")).unwrap();
    assert_eq!(kinds(), [(spec.to_owned(), "Specification".to_owned())]);
    let written = steps(&host, 1104);
    assert_eq!(written.len(), before + 2);
    assert_eq!(written[before], What::Linked(spec.into()));
    let marked = What::Kind {
        link: spec.into(),
        kind: "Specification".into(),
    };
    assert_eq!(written[before + 1], marked);
    send(&host, TECH, mark("")).unwrap();
    assert!(kinds().is_empty());
    send(&host, TECH, mark("Related chat")).unwrap();
    send(
        &host,
        TECH,
        Op::Unlink {
            task: 1104,
            link: spec.into(),
        },
    )
    .unwrap();
    assert!(kinds().is_empty());
    let written = steps(&host, 1104);
    let cleared = What::Kind {
        link: spec.into(),
        kind: String::new(),
    };
    assert_eq!(written[before + 2], cleared);
    assert_eq!(written.len(), before + 5);
}

#[test]
fn kinded_links_answers_every_link_with_its_kind_or_none() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let spec = "duck://duckpond-725bcad1/@ducktape-industries/pages/1799050801";
    let plain = "duck://duckpond-725bcad1/@ducktape-industries/pages/1799050802";
    let link = Op::Link {
        task: 1104,
        link: plain.into(),
    };
    send(&host, TECH, link).unwrap();
    let mark = Op::SetLinkKind {
        task: 1104,
        link: spec.into(),
        kind: "Specification".into(),
    };
    send(&host, TECH, mark).unwrap();
    let asked = Query::KindedLinks {
        task: 1104,
        page: page(),
    };
    let Reply::KindedLinks(links) = ask(&host, asked) else {
        panic!("KindedLinks answers its own reply");
    };
    let kinded = [
        (PAGE.to_owned(), None),
        (spec.to_owned(), Some("Specification".to_owned())),
        (plain.to_owned(), None),
    ];
    assert_eq!(links.items, kinded);
}

#[test]
fn kinded_links_of_answers_the_links_asked_that_the_task_holds_in_their_order() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let spec = "duck://duckpond-725bcad1/@ducktape-industries/pages/1799050801";
    let gone = "duck://duckpond-725bcad1/@ducktape-industries/pages/1799050802";
    let mark = Op::SetLinkKind {
        task: 1104,
        link: spec.into(),
        kind: "Specification".into(),
    };
    send(&host, TECH, mark).unwrap();
    let asked = Query::KindedLinksOf {
        task: 1104,
        links: vec![gone.into(), spec.into(), PAGE.into()],
        page: page(),
    };
    let Reply::KindedLinks(links) = ask(&host, asked) else {
        panic!("KindedLinksOf answers KindedLinks");
    };
    let kinded = [
        (spec.to_owned(), Some("Specification".to_owned())),
        (PAGE.to_owned(), None),
    ];
    assert_eq!(links.items, kinded);
}

fn open_under(parent: &str) -> Op {
    Op::OpenUnder {
        title: "file tasks where they were asked".into(),
        owner: Some(TECH),
        requester: Some(ORTHORY),
        now: "reading the workspace's File".into(),
        links: Vec::new(),
        brief: "A task made in a room sits under it in the workspace.".into(),
        parent: parent.into(),
    }
}

#[test]
fn a_task_opened_under_a_parent_is_registered_as_task_with_that_parent_to_file_it_under() {
    let host = host_numbered_from(1590);
    send(&host, ORTHORY, open_under(ASKED_IN)).unwrap();
    let told: Vec<_> = (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == WORKSPACE)
        .collect();
    assert!(
        told.iter().all(|told| told.as_its_emitter()),
        "task registers as itself, never as its opener"
    );
    let ops: Vec<hierarchy::Op> = (told.iter())
        .map(|told| abi::decode(&told.message.payload).unwrap())
        .collect();
    let under = hierarchy::Parent::Entry(ASKED_IN.into());
    assert_eq!(
        ops,
        [registered_under(1590, under)],
        "where it sits is the workspace's to decide, so the open never waits on it"
    );
    assert_eq!(task(&host, 1590).title, "file tasks where they were asked");
}

fn registered_under(task: u32, under: hierarchy::Parent) -> hierarchy::Op {
    let resources = vec![hierarchy::Registration {
        address: format!("@ducktape-industries/task/{task}"),
        members: Vec::new(),
        under: Some(under),
    }];
    hierarchy::Op::Register { resources }
}

#[test]
fn a_task_opened_with_no_parent_is_registered_and_filed_nowhere() {
    let host = host_numbered_from(1590);
    open(&host, "no parent").unwrap();
    assert_eq!(told_the_workspace(&host), [registered(&[1590])]);
}

fn registered(tasks: &[u32]) -> hierarchy::Op {
    let resources = (tasks.iter())
        .map(|task| hierarchy::Registration {
            address: format!("@ducktape-industries/task/{task}"),
            members: Vec::new(),
            under: None,
        })
        .collect();
    hierarchy::Op::Register { resources }
}

fn told_the_workspace(host: &MockHost) -> Vec<hierarchy::Op> {
    (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == WORKSPACE)
        .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
        .collect()
}

fn register_existing(host: &MockHost, after: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let list = PageRequest {
        after,
        limit: Some(2),
    };
    send(host, ORTHORY, Op::RegisterExisting { list }).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

#[test]
fn the_tasks_opened_before_are_registered_a_page_at_a_time_then_task_registers_all() {
    let host = host_numbered_from(1590);
    for title in ["one", "two", "three"] {
        open(&host, title).unwrap();
    }
    told_the_workspace(&host);
    let next = register_existing(&host, None);
    assert!(next.is_some());
    assert_eq!(told_the_workspace(&host), [registered(&[1590, 1591])]);
    assert_eq!(register_existing(&host, next), None);
    assert_eq!(
        told_the_workspace(&host),
        [registered(&[1592]), hierarchy::Op::RegistersAll]
    );
}

#[test]
fn a_network_filling_no_hierarchy_role_opens_a_task_under_a_parent_and_tells_no_one() {
    let host = host_numbered_from(1590);
    let env = Env {
        roles: roles_filling_no_workspace(),
        ..env()
    }
    .signed(b"key-15".to_vec(), Some(ORTHORY));
    host.attempt(|| Task::execute(&host.exec(env), open_under(ASKED_IN)))
        .unwrap();
    assert_eq!(told_the_workspace(&host), Vec::<hierarchy::Op>::new());
    assert_eq!(task(&host, 1590).title, "file tasks where they were asked");
}

#[test]
fn a_task_links_standing_is_its_status_and_waits_on_a_person_who_owns_it() {
    use ::program::preview::Tone;
    use store::standings::{LinkStandings, On, Stage};

    let host = host_numbered_from(1104);
    open(&host, "watched").unwrap();
    let stands = |path: &str| {
        let asked = Query::LinkStandings(LinkStandings {
            paths: vec![vec![path.into()]],
            page: page(),
        });
        let Reply::LinkStandings(page) = ask(&host, asked) else {
            panic!("how a task stands")
        };
        page.items[0].1.clone().map(|standing| standing.stage)
    };
    let becomes = |status| {
        let op = Op::SetStatus { task: 1104, status };
        send(&host, TECH, op).unwrap();
    };
    let over = |word: &str, tone| Stage::Over {
        word: word.into(),
        tone,
    };
    becomes(Status::Todo);
    let todo = Stage::Unstarted {
        word: "Todo".into(),
    };
    assert_eq!(stands("1104"), Some(todo));
    becomes(Status::Active);
    assert_eq!(stands("1104"), Some(Stage::UnderWay));
    let to_a_person = Op::Assign {
        task: 1104,
        owner: Some(ORTHORY),
    };
    send(&host, TECH, to_a_person).unwrap();
    let on_a_person = Stage::Waiting {
        on: On::Account(ORTHORY),
    };
    assert_eq!(stands("1104"), Some(on_a_person));
    becomes(Status::Done);
    assert_eq!(stands("1104"), Some(over("Done", Tone::Good)));
    becomes(Status::Cancelled);
    assert_eq!(stands("1104"), Some(over("Cancelled", Tone::Quiet)));
    assert_eq!(stands("9"), None);
    assert_eq!(stands("river"), None);
}

#[test]
fn a_task_link_names_the_tasks_conversation() {
    let host = host_numbered_from(1104);
    let asked = |tail: &[&str]| {
        let tail = tail.iter().map(|part| part.to_string()).collect();
        let Reply::Link(linked) = ask(&host, Query::Link { tail }) else {
            panic!("what a link names")
        };
        linked.map(|linked| (linked.kind, linked.id, linked.seq))
    };
    let named = Some((TASK.to_owned(), "1104".to_owned(), None));
    assert_eq!(asked(&["1104"]), named);
    assert_eq!(asked(&["1104", "steps"]), None);
    assert_eq!(asked(&["river"]), None);
}
