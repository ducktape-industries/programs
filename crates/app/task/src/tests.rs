//! task over a MockHost, beside fakes of conversations, forge, crosspond and the subscriptions role: numbering from params,
//! a step per change, links kept as addresses and heard as their owners name them, and a finished
//! task closed to posts with harness told to close what is bound there.
use ::program::{
    Blob, BlobId, Env, Error, HashKind, MessageId, MockHost, Outcome, Program, ProgramId, blob_id,
    interface_code,
};
use std::sync::LazyLock;
use store::ends::{LinkEnds, WaitEnd};
use subscriptions_contract::{Announcement, Op as Subscribing};

use crate::*;

mod cleared;
mod ends;
mod kept_open;
mod recommended;
mod story;
mod two_writers;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const PAGE: &str = "duck://duckpond-725bcad1/@ducktape-industries/pages/1795920001";
const PAGE_TALK: &str = "duck://net-725bcad1/@ducktape-industries/conversations/%40ducktape-industries/pages/page/1795920001";
const BLOCK_TALK: &str = "duck://net-725bcad1/@ducktape-industries/conversations/%40ducktape-industries/pages/page/1795920001/block%3A5";
const BLOCK: &str = "duck://net-725bcad1/@ducktape-industries/pages/1795920001/5/comments";
const ROOM: &str = "duck://net-725bcad1/@ducktape-industries/chat/general";
pub(crate) const MESSAGE: &str = "duck://net-725bcad1/@ducktape-industries/chat/general/3";
const REPLY: &str = "duck://net-725bcad1/@ducktape-industries/chat/general/6";
const NEXT_MESSAGE: &str = "duck://net-725bcad1/@ducktape-industries/chat/general/5";
const DIRECT_MESSAGE: &str = "duck://net-725bcad1/@ducktape-industries/chat/dm-15-21/4";
const CHAT_RENAMED: &str = "o/chat";
const RENAMED_MESSAGE: &str = "duck://net-725bcad1/@o/chat/general/3";
const OTHER_TASK: &str = "duck://net-725bcad1/@ducktape-industries/task/1105";

const WORKSPACE: &str = "workspace-tree";
const ASKED_IN: &str = "chat/general";
const SUBSCRIPTIONS: &str = "subscriptions";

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
            MockHost::roles_and(
                roles_filling_the_workspace(),
                notifications_contract::ROLE,
                attribution::PROGRAM,
            ),
            subscriptions_contract::ROLE,
            SUBSCRIPTIONS,
        ),
        ..MockHost::env(PROGRAM)
    }
}

fn general() -> conversations::Resource {
    conversations::Resource::new("ducktape-industries/chat", "room", "general")
}

fn general_renamed() -> conversations::Resource {
    conversations::Resource::new(CHAT_RENAMED, "room", "general")
}

fn direct() -> conversations::Resource {
    conversations::Resource::new("ducktape-industries/chat", "room", "dm-15-21")
}

fn at_block(id: &str) -> conversations::Address {
    let block = conversations::Part::new("block", id);
    conversations::Address::at(the_page(), vec![block])
}

fn named(link: &str) -> Option<(conversations::Address, Option<u64>)> {
    match link {
        PAGE_TALK => Some((conversations::Address::of(the_page()), None)),
        BLOCK_TALK | BLOCK => Some((at_block("5"), None)),
        MESSAGE => Some((
            conversations::Address::in_thread(general(), Some(3)),
            Some(3),
        )),
        RENAMED_MESSAGE => Some((
            conversations::Address::in_thread(general_renamed(), Some(3)),
            Some(3),
        )),
        REPLY => Some((
            conversations::Address::in_thread(general(), Some(3)),
            Some(6),
        )),
        NEXT_MESSAGE => Some((
            conversations::Address::in_thread(general(), Some(5)),
            Some(5),
        )),
        DIRECT_MESSAGE => Some((
            conversations::Address::in_thread(direct(), Some(4)),
            Some(4),
        )),
        OTHER_TASK => Some((conversations::Address::of(resource(1105)), None)),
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

pub(crate) fn conversations_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    match abi::decode(asked) {
        Ok(conversations::Query::PlaceLabel { at }) => {
            let label = (at.resource == general()).then(|| conversations::Label {
                title: "General".into(),
                path: vec!["general".into()],
            });
            Ok(abi::encode(&conversations::Reply::Label(label)))
        }
        Ok(conversations::Query::LinkedAt { link }) => {
            Ok(abi::encode(&conversations::Reply::LinkedAt(named(&link))))
        }
        Ok(conversations::Query::MessageById { message_id }) => {
            let row = notice_once_sent(&message_id);
            Ok(abi::encode(&conversations::Reply::Message(row)))
        }
        Ok(conversations::Query::LinkEnds(ask)) => {
            let by_an_act = ending(ask, Some(WaitEnd::AnAct));
            Ok(abi::encode(&conversations::Reply::LinkEnds(by_an_act)))
        }
        _ => Err(::program::invalid(
            "this conversations answers LinkedAt, PlaceLabel, MessageById and LinkEnds alone",
        )),
    }
}

fn ending(ask: LinkEnds, end: Option<WaitEnd>) -> store::ends::Endings {
    let end = end.map(abi::open::Open::from);
    PageResponse {
        height: 77,
        items: (ask.paths.into_iter())
            .map(|path| (path, end.clone()))
            .collect(),
        next: None,
    }
}

fn merged_commit() -> String {
    "cd".repeat(20)
}

fn forge_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    if let Ok(forge::Query::LinkEnds(ask)) = abi::decode(asked) {
        let to_come = ending(ask, Some(WaitEnd::Comes));
        return Ok(abi::encode(&forge::Reply::LinkEnds(to_come)));
    }
    let Ok(forge::Query::Change { repo, n, .. }) = abi::decode(asked) else {
        return Err(::program::invalid(
            "this forge answers Change and LinkEnds alone",
        ));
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

pub(crate) fn crosspond_answers(_: Env, _: &[u8]) -> Result<Vec<u8>, Error> {
    let mut genesis = [0u8; 32];
    genesis[..4].copy_from_slice(&[0x72, 0x5b, 0xca, 0xd1]);
    Ok(abi::encode(&crosspond_contract::Reply::Home(genesis)))
}

static CODES: LazyLock<Vec<(&str, BlobId, Blob)>> = LazyLock::new(|| {
    let codes = [
        (forge::PROGRAM, interface_code::<forge::Forge>()),
        (
            conversations::PROGRAM,
            interface_code::<conversations::Conversations>(),
        ),
        (ends::CHECKS, interface_code::<ends::Checks>()),
        (ends::OLDER, interface_code::<ends::Older>()),
    ];
    let coded = codes.map(|(program, body)| {
        let kind = "program".to_owned();
        let code = blob_id(HashKind::Sha256, &kind, &body).unwrap();
        (program, code, Blob { kind, body })
    });
    coded.into()
});

fn code_of(program: &str) -> BlobId {
    let runs = |name: &str| CODES.iter().find(|(coded, ..)| *coded == name);
    let (_, code, _) = runs(program).or_else(|| runs(ends::OLDER)).unwrap();
    *code
}

pub(crate) fn runs_programs(host: &MockHost) {
    let mut held = host.borrow_mut();
    for (_, code, blob) in CODES.iter() {
        held.blobs.insert(*code, blob.clone());
    }
    held.siblings
        .insert("programs".into(), Box::new(programs_answers));
}

fn programs_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    if let Ok(programs::Query::Owner(_)) = abi::decode(asked) {
        let reply = programs::Reply::Owner {
            height: 77,
            holder: Some(programs::Holder::Account(TECH)),
        };
        return Ok(abi::encode(&reply));
    }
    let Ok(programs::Query::Program(asked)) = abi::decode(asked) else {
        return Err(::program::invalid(
            "this programs answers Owner and Program alone",
        ));
    };
    let program = match asked == "forge" {
        true => forge::PROGRAM.to_owned(),
        false => asked,
    };
    let entry = Some(programs::Entry {
        code: code_of(&program),
        program,
        params: Vec::new(),
    });
    Ok(abi::encode(&programs::Reply::Program { height: 77, entry }))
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
        siblings.insert(
            identity_contract::PROGRAM.into(),
            Box::new(identity_answers),
        );
    }
    runs_programs(&host);
    host
}

fn host_numbered_from(first: TaskId) -> MockHost {
    let host = hosted();
    host.attempt(|| {
        let ctx = host.exec(env());
        Task::init(&ctx, &[])?;
        state::NEXT.put(&ctx, &first);
        Ok(())
    })
    .unwrap();
    host.take_emitted();
    host
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    send_at(host, account, env().time, op)
}

fn send_at(host: &MockHost, account: u64, time: u64, op: Op) -> Result<(), Error> {
    let key = format!("key-{account}").into_bytes();
    let env = Env { time, ..env() }.signed(key, Some(account));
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
    let op = Op::Open {
        title: title.into(),
        owner: Some(TECH),
        requester: Some(ORTHORY),
        now: "reading the spec".into(),
        links: vec![PAGE.into()],
        brief: String::new(),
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
    let mut whole = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, ..page() };
        let Reply::Steps(steps) = ask(host, Query::Steps { task: id, page }) else {
            panic!("not steps");
        };
        whole.extend(steps.items.into_iter().map(|step| step.what));
        after = steps.next;
        if after.is_none() {
            return whole;
        }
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
fn a_network_numbers_its_tasks_from_one() {
    let host = hosted();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    open(&host, "first").unwrap();
    assert_eq!(task(&host, 1).title, "first");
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

fn upgraded(host: &MockHost) {
    let before = ::program::BlobId::Sha256([0; 32]);
    host.attempt(|| Task::upgraded(::program::Upgrade::new(host.exec(env()), before)))
        .unwrap();
}

fn hearing_registered(host: &MockHost) -> usize {
    sent_to(host, conversations::PROGRAM)
        .iter()
        .filter_map(|payload| abi::decode::<conversations::Op>(payload).ok())
        .filter(|op| matches!(op, conversations::Op::RegisterHearing { .. }))
        .count()
}

#[test]
fn init_and_an_upgrade_register_hearing_and_the_owner_hears_all_of_its_conversation() {
    let host = MockHost::default();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    assert_eq!(hearing_registered(&host), 1);
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    upgraded(&host);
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
    let op = Op::Open {
        title: "t".into(),
        owner: None,
        requester: None,
        now: String::new(),
        links: vec!["https://example.com".into()],
        brief: String::new(),
    };
    assert!(send(&host, TECH, op).is_err());
    let bare = Op::Open {
        title: "t".into(),
        owner: None,
        requester: None,
        now: String::new(),
        links: vec!["duck://".into()],
        brief: String::new(),
    };
    assert!(send(&host, TECH, bare).is_err());
    assert!(matches!(
        ask(&host, Query::Task { task: 1104 }),
        Reply::Task(None)
    ));
}

#[test]
fn a_link_that_opens_nothing_is_refused_with_how_one_is_written_here() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let without_salt = "duck://net/@ducktape-industries/pages/7";
    let path = "@ducktape-industries/pages/7";
    let written =
        "starts duck://net-725bcad1/, like duck://net-725bcad1/@ducktape-industries/task/1";
    for link in [without_salt, path] {
        let linked = Op::Link {
            task: 1104,
            link: link.into(),
        };
        let marked = Op::SetLinkKind {
            task: 1104,
            link: link.into(),
            kind: "Budget".into(),
        };
        let opened = Op::Open {
            title: "Budget".into(),
            owner: None,
            requester: None,
            now: String::new(),
            links: vec![link.into()],
            brief: String::new(),
        };
        for op in [opened, linked, marked] {
            let refused = send(&host, TECH, op).unwrap_err();
            assert!(refused.message.contains(written), "{}", refused.message);
        }
        let refused = await_on(&host, 1104, link, None).unwrap_err();
        assert!(refused.message.contains(written), "{}", refused.message);
    }
    let elsewhere = "duck://duckpond-725bcad1/@ducktape-industries/pages/7";
    let refused = await_on(&host, 1104, elsewhere, None).unwrap_err();
    assert!(refused.message.contains(written), "{}", refused.message);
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
    let taken_back = harness::Op::TakeBack {
        resource: crate::resource(1104),
        agent: TECH,
        by: ORTHORY,
    };
    assert_eq!(to_harness(&host), [bound_for(ORTHORY), taken_back]);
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
fn a_step_asks_identity_once_whom_it_wakes_however_many_take_part() {
    use std::cell::Cell;
    use std::rc::Rc;
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let asked = Rc::new(Cell::new(0));
    let counted = asked.clone();
    let answers = move |env: Env, request: &[u8]| {
        counted.set(counted.get() + 1);
        identity_answers(env, request)
    };
    let identity = identity_contract::PROGRAM.into();
    (host.borrow_mut().siblings).insert(identity, Box::new(answers));
    let note = |account: u64| {
        asked.set(0);
        let text = format!("a note of {account}");
        send(&host, account, Op::Note { task: 1104, text }).unwrap();
        asked.get()
    };
    let two_take_part = note(TECH);
    for account in [17, 18, REVIEWER] {
        note(account);
    }
    assert_eq!(note(TECH), two_take_part);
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
    let mut both = linked(&host, 1104);
    both.sort();
    assert_eq!(both, [PAGE.to_owned(), change.to_owned()]);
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
    assert_eq!(ids(ask(&host, newest_in(Status::Todo))), [1106, 1104]);
    assert_eq!(ids(ask(&host, newest_in(Status::Active))), [1105]);
    assert_eq!(
        ids(ask(&host, Query::River { page: page() })),
        [1106, 1105, 1104]
    );
    let two = PageRequest {
        after: None,
        limit: Some(2),
    };
    let candidates = |skip: Option<Vec<Status>>| {
        let page = two.clone();
        match ask(&host, Query::Candidates { skip, page }) {
            Reply::Candidates(found) => found,
            other => panic!("{other:?}"),
        }
    };
    let every = candidates(None);
    let first = every.items[0].read().expect("a task this build wrote");
    assert_eq!(
        (first.key.as_str(), first.text.as_str()),
        ("1104", "reading the spec")
    );
    assert!(first.name.ends_with(" · todo"), "{}", first.name);
    assert_eq!(every.items.len(), 2);
    assert!(every.next.is_some());
    let open = candidates(Some(vec![Status::Todo]));
    let keys: Vec<String> = (open.items.iter())
        .filter_map(|one| one.read().map(|one| one.key))
        .collect();
    assert_eq!(keys, ["1105"]);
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
    let filed = [
        (Status::Todo, 1),
        (Status::Active, 1),
        (Status::Waiting, 1),
        (Status::Done, 0),
        (Status::Cancelled, 0),
    ];
    let file = |after, limit| {
        let page = PageRequest::resume(after, limit);
        crate::rules::file_a_page(&host.exec(env()), &page).unwrap()
    };
    let walking = file(None, 2);
    assert!(walking.is_some());
    assert!(file(walking, 2).is_none());
    assert_eq!(counts(&host), filed);
    assert!(file(None, 5).is_none());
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

fn finished_of(host: &MockHost, account: u64, since: u64) -> Vec<TaskId> {
    let page = page();
    ids(ask(
        host,
        Query::Finished {
            account,
            since,
            page,
        },
    ))
}

#[test]
fn finished_tasks_are_read_from_the_last_back_to_a_moment_by_owner_and_requester() {
    let host = host_numbered_from(1104);
    for title in ["yesterday", "first", "dropped", "open"] {
        open(&host, title).unwrap();
    }
    let day = env().time;
    let end = |task, status, time| {
        send_at(&host, TECH, time, Op::SetStatus { task, status }).unwrap();
    };
    end(1104, Status::Done, day - 1);
    end(1105, Status::Done, day);
    end(1106, Status::Cancelled, day + 5);
    for account in [TECH, ORTHORY] {
        assert_eq!(finished_of(&host, account, day), [1106, 1105]);
        assert_eq!(finished_of(&host, account, 0), [1106, 1105, 1104]);
        assert!(finished_of(&host, account, day + 6).is_empty());
    }
    assert!(finished_of(&host, 33, 0).is_empty());

    let first = Query::Finished {
        account: TECH,
        since: day,
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    };
    let Reply::Tasks(first) = ask(&host, first) else {
        panic!("not tasks");
    };
    let rest = Query::Finished {
        account: TECH,
        since: day,
        page: PageRequest {
            after: first.next,
            limit: Some(5),
        },
    };
    let Reply::Tasks(rest) = ask(&host, rest) else {
        panic!("not tasks");
    };
    assert_eq!(first.items[0].id, 1106);
    assert_eq!(
        rest.items.len(),
        1,
        "the page that meets an older task ends there"
    );
    assert_eq!(rest.next, None);
}

#[test]
fn a_finished_task_follows_its_new_owner_and_leaves_the_list_reopened() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    let day = env().time;
    let status = |status| Op::SetStatus { task: 1104, status };
    let owned_by = |owner| Op::Assign { task: 1104, owner };
    send(&host, TECH, status(Status::Done)).unwrap();
    send(&host, ORTHORY, owned_by(Some(33))).unwrap();
    assert!(finished_of(&host, TECH, day).is_empty());
    assert_eq!(finished_of(&host, 33, day), [1104]);
    send(&host, ORTHORY, owned_by(Some(ORTHORY))).unwrap();
    send(&host, ORTHORY, owned_by(None)).unwrap();
    assert_eq!(
        finished_of(&host, ORTHORY, day),
        [1104],
        "the requester stays"
    );
    send_at(&host, TECH, day + 9, status(Status::Cancelled)).unwrap();
    assert!(
        finished_of(&host, ORTHORY, day + 1).is_empty(),
        "it finished once"
    );
    send(&host, TECH, status(Status::Active)).unwrap();
    assert!(finished_of(&host, ORTHORY, 0).is_empty());
}

#[test]
fn a_filing_walk_lists_what_finished_before_the_list_was_kept() {
    let host = host_numbered_from(1104);
    open(&host, "before").unwrap();
    open(&host, "open").unwrap();
    let done = Op::SetStatus {
        task: 1104,
        status: Status::Done,
    };
    send(&host, TECH, done).unwrap();
    let ctx = host.exec(env());
    for account in [TECH, ORTHORY] {
        state::FINISHED.remove(&ctx, &(account, u64::MAX - env().time, 1104));
    }
    assert!(finished_of(&host, ORTHORY, 0).is_empty());
    crate::rules::file_a_page(&host.exec(env()), &page()).unwrap();
    assert_eq!(finished_of(&host, ORTHORY, 0), [1104]);
    assert_eq!(finished_of(&host, TECH, 0), [1104]);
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
const OTHER_CHANGE: &str = "duck://net-725bcad1/forge/programs/change/1501";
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
    abi::decode(&host.take_output()).unwrap()
}

fn last(host: &MockHost, id: TaskId) -> What {
    steps(host, id).pop().unwrap()
}

fn activity(address: &str, kind: &str, by: Option<u64>) -> Announcement {
    Announcement {
        n: 1,
        addresses: vec![address.to_owned()],
        kind: kind.to_owned(),
        by,
        height: 77,
        text: format!("{kind} at {address}"),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: vec![7],
    }
}

fn announce(host: &MockHost, activity: Announcement) -> Result<(), Error> {
    from_program(host, SUBSCRIPTIONS, Op::Announced(activity))
}

fn address_of(link: &str) -> String {
    let parsed = ducklink::Link::parse(link).unwrap();
    let tail: Vec<&str> = parsed.tail.iter().map(String::as_str).collect();
    let program = match parsed.program.as_str() {
        "forge" => forge::PROGRAM,
        named => named,
    };
    ducklink::path(program, &tail).unwrap()
}

fn spoken(at: conversations::Resource, thread: Option<u64>) -> String {
    spoken_in(&conversations::Address::of(at), thread)
}

fn spoken_in(at: &conversations::Address, thread: Option<u64>) -> String {
    let tail = conversations::link::path(at, thread);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(conversations::PROGRAM, &tail).unwrap()
}

fn reviewed(by: u64) -> Announcement {
    Announcement {
        asks: true,
        ..activity(&address_of(CHANGE), "reviewed", Some(by))
    }
}

fn merged(by: u64) -> Announcement {
    Announcement {
        settles: true,
        closed: true,
        ..activity(&address_of(CHANGE), "merged", Some(by))
    }
}

fn posted(at: conversations::Resource, thread: Option<u64>, by: u64) -> Announcement {
    activity(&spoken(at, thread), conversations::POSTED_KIND, Some(by))
}

fn posted_in(at: &conversations::Address, by: u64) -> Announcement {
    activity(&spoken_in(at, None), conversations::POSTED_KIND, Some(by))
}

fn announced(activity: &Announcement, link: Option<&str>) -> What {
    What::Happened {
        link: link.map(str::to_owned),
        happened: Happened::Announced {
            address: activity.addresses[0].clone(),
            kind: activity.kind.clone(),
            text: activity.text.clone(),
            settles: activity.settles,
            asks: activity.asks,
            event: activity.event.clone(),
        },
    }
}

fn woke(host: &MockHost) -> (Vec<u64>, Vec<conversations::Notice>) {
    let mut told = Vec::new();
    let mut notices = Vec::new();
    for emitted in host.take_emitted() {
        let to = |program: &str| emitted.message.target == program;
        let payload = &emitted.message.payload;
        let tell = match to(harness::PROGRAM) {
            true => abi::decode::<harness::Op>(payload).ok(),
            false => None,
        };
        if let Some(harness::Op::Tell { agent, .. }) = tell {
            told.push(agent);
        }
        let notify = match to(conversations::PROGRAM) {
            true => abi::decode::<conversations::Op>(payload).ok(),
            false => None,
        };
        if let Some(conversations::Op::Notify { notice, .. }) = notify {
            notices.push(notice);
        }
    }
    (told, notices)
}

fn quiet(host: &MockHost) -> bool {
    let (told, notices) = woke(host);
    told.is_empty() && notices.is_empty()
}

fn await_on(host: &MockHost, id: TaskId, link: &str, awaited: Option<u64>) -> Result<(), Error> {
    let op = Op::Await {
        task: id,
        link: link.into(),
        awaited,
    };
    send(host, TECH, op)
}

fn await_also(host: &MockHost, id: TaskId, link: &str, awaited: Option<u64>) {
    let op = Op::AwaitAlso {
        task: id,
        link: link.into(),
        awaited,
    };
    send(host, TECH, op).unwrap();
}

fn waited_on(host: &MockHost, id: TaskId) -> Vec<(String, WaitState)> {
    let asked = Query::Waits {
        tasks: vec![id],
        page: page(),
    };
    let Reply::Waits(listed) = ask(host, asked) else {
        panic!("waits");
    };
    let read = |(_, wait): (TaskId, Wait)| (wait.link, wait.state);
    listed.items.into_iter().map(read).collect()
}

fn wait_state(host: &MockHost, id: TaskId) -> Option<WaitState> {
    let asked = Query::Waits {
        tasks: vec![id],
        page: page(),
    };
    match ask(host, asked) {
        Reply::Waits(mut listed) => listed.items.pop().map(|(_, wait)| wait.state),
        other => panic!("{other:?}"),
    }
}

fn telling(host: &MockHost) -> Vec<(u64, (TaskId, bool))> {
    crate::state::TELLING.all(&host.query(env())).unwrap()
}

fn answer_tell(host: &MockHost, outcome: Outcome) {
    let waiting = telling(host);
    assert_eq!(waiting.len(), 1, "one Tell waits on its answer");
    let told = MessageId {
        program: harness::PROGRAM.into(),
        seq: waiting[0].0,
    };
    host.attempt(|| Task::reply(&host.exec(env()), &told, &outcome))
        .unwrap();
}

fn subscriptions_sent(host: &MockHost) -> Vec<(bool, String)> {
    let mut sent = Vec::new();
    for payload in sent_to(host, SUBSCRIPTIONS) {
        match abi::decode::<Subscribing>(&payload) {
            Ok(Subscribing::Subscribe { address, .. }) => sent.push((true, address)),
            Ok(Subscribing::Unsubscribe { address }) => sent.push((false, address)),
            _ => {}
        }
    }
    sent
}

fn announced_at(host: &MockHost) -> Vec<subscriptions_contract::Announced> {
    let mut said = Vec::new();
    for payload in sent_to(host, SUBSCRIPTIONS) {
        if let Ok(Subscribing::Announce(announced)) = abi::decode(&payload) {
            said.push(announced);
        }
    }
    said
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
    assert_eq!(linked(&host, id), [PAGE.to_owned(), old]);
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
    announce(&host, reviewed(REVIEWER)).unwrap();
    announce(&host, posted(resource(id), None, 18)).unwrap();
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
fn who_takes_part_in_many_tasks_is_read_at_once_in_the_order_asked_the_first_few_of_each() {
    let host = host_numbered_from(1104);
    let noted = open_linking(&host, CHANGE);
    let plain = open_linking(&host, CHANGE);
    let note = Op::Note {
        task: noted,
        text: "go".into(),
    };
    send(&host, 17, note).unwrap();
    let people = |each| {
        let asked = Query::ParticipantsOf {
            tasks: vec![plain, noted],
            each,
            page: page(),
        };
        let Reply::AccountsOf(listed) = ask(&host, asked) else {
            panic!("accounts of the tasks");
        };
        listed.items
    };
    let every = [
        (plain, vec![ORTHORY, TECH]),
        (noted, vec![ORTHORY, 17, TECH]),
    ];
    assert_eq!(people(5), every);
    let first = [(plain, vec![ORTHORY, TECH]), (noted, vec![ORTHORY, 17])];
    assert_eq!(people(2), first);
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
                    Ok(harness::Op::TakeBack { agent, by, .. }) => {
                        Some(format!("take from {agent} by {by}"))
                    }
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
    assert_eq!(
        given_and_told(&host),
        ["take from 21 by 15", "give 17 by 15", "tell [17, 21]"],
        "the work leaves the agent that had it before it is given to the next"
    );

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
        ["take from 17 by 21", "tell [17]"],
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
        [
            "bind 4666 for 17",
            "take from 15 by 17",
            "give 21 by 17",
            "tell [21]"
        ],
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
fn an_ask_at_a_linked_change_is_a_step_that_tells_the_agent_owner_through_harness() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    let review = reviewed(REVIEWER);
    announce(&host, review.clone()).unwrap();
    assert_eq!(last(&host, id), announced(&review, Some(CHANGE)));
    assert_eq!(task(&host, id).updated.by, REVIEWER);
    let (told, notices) = woke(&host);
    assert_eq!(told, [TECH]);
    assert!(notices.is_empty(), "the owner told is sent no notice too");
}

#[test]
fn an_ask_the_owner_made_is_a_step_no_one_is_told_of() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    let review = reviewed(TECH);
    announce(&host, review.clone()).unwrap();
    assert_eq!(last(&host, id), announced(&review, Some(CHANGE)));
    assert!(quiet(&host));
}

#[test]
fn an_end_at_a_link_nothing_waits_on_is_a_notice_to_agents_involved_and_tells_no_one() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    let merge = merged(REVIEWER);
    announce(&host, merge.clone()).unwrap();
    assert_eq!(last(&host, id), announced(&merge, Some(CHANGE)));
    let (told, notices) = woke(&host);
    assert!(told.is_empty());
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].concerns, [TECH]);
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
    announce(&host, reviewed(REVIEWER)).unwrap();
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
    announce(&host, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, finished);
    assert!(quiet(&host));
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
    announce(&host, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, reopened + 1);
}

#[test]
fn a_wait_on_a_change_ends_once_it_merges_whoever_merges_it_and_not_on_a_review_or_a_check() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    await_on(&host, id, CHANGE, None).unwrap();
    assert_eq!(task(&host, id).status, Status::Waiting);
    let awaits = What::Awaits {
        link: CHANGE.into(),
        awaited: None,
    };
    assert_eq!(last(&host, id), awaits);
    host.take_emitted();
    let head = head();
    let tail = ["programs", "commit", head.as_str(), "check", "tests"];
    let at = ducklink::path(forge::PROGRAM, &tail).unwrap();
    let checked = Announcement {
        settles: true,
        related: vec![address_of(CHANGE)],
        ..activity(&at, "checked", None)
    };
    announce(&host, checked.clone()).unwrap();
    assert_eq!(last(&host, id), announced(&checked, Some(CHANGE)));
    assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    assert!(woke(&host).0.is_empty(), "a check of its head ends no wait");
    announce(&host, reviewed(TECH)).unwrap();
    assert!(woke(&host).0.is_empty(), "his own review tells him nothing");
    announce(&host, reviewed(REVIEWER)).unwrap();
    assert_eq!(woke(&host).0, [TECH]);
    answer_tell(&host, Outcome::Applied { output: vec![] });
    assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    assert_eq!(task(&host, id).status, Status::Waiting);
    announce(&host, merged(TECH)).unwrap();
    assert_eq!(woke(&host).0, [TECH]);
    assert_eq!(wait_state(&host, id), Some(WaitState::Telling));
    let applied = Outcome::Applied { output: vec![] };
    answer_tell(&host, applied);
    assert_eq!(wait_state(&host, id), None);
    assert!(telling(&host).is_empty());
    assert_eq!(task(&host, id).status, Status::Active);
    assert_eq!(last(&host, id), What::Status(Status::Active));
}

#[test]
fn a_tell_harness_refuses_leaves_the_wait_unwoken_with_a_step_saying_why() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    await_on(&host, id, CHANGE, None).unwrap();
    announce(&host, merged(REVIEWER)).unwrap();
    let refused = ::program::invalid("no conversation of agent 21 takes task 1104");
    let refusal = refused.message.clone();
    answer_tell(&host, Outcome::Rejected(refused));
    assert_eq!(wait_state(&host, id), Some(WaitState::Unwoken));
    assert_eq!(task(&host, id).status, Status::Waiting);
    let said = What::Happened {
        link: None,
        happened: Happened::Untold { refusal },
    };
    assert_eq!(last(&host, id), said);
    host.take_emitted();
    announce(&host, merged(REVIEWER)).unwrap();
    assert!(woke(&host).0.is_empty(), "an unwoken wait is told once");
}

fn told_in_words(host: &MockHost) -> String {
    let told = host.take_emitted().into_iter().find_map(|emitted| {
        match abi::decode(&emitted.message.payload) {
            Ok(harness::Op::Tell { text, .. }) => Some(text),
            _ => None,
        }
    });
    told.expect("the owner is told")
}

#[test]
fn the_end_of_the_last_wait_names_who_asked_before_the_task_is_set_done() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    await_on(&host, id, CHANGE, None).unwrap();
    host.take_emitted();
    announce(&host, merged(REVIEWER)).unwrap();
    let told = told_in_words(&host);
    let asked = format!("which ended its wait. Account {ORTHORY} asked for this task: once its");
    assert!(told.contains(&asked), "{told}");
}

#[test]
fn each_of_a_tasks_waits_ends_by_itself_and_the_last_one_makes_it_active() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    await_on(&host, id, CHANGE, None).unwrap();
    await_also(&host, id, MESSAGE, Some(ORTHORY));
    let standing = |link: &str| (link.to_owned(), WaitState::Waiting);
    assert_eq!(waited_on(&host, id), [standing(CHANGE), standing(MESSAGE)]);
    let awaiting = || Query::AwaitedBy {
        account: ORTHORY,
        page: page(),
    };
    assert_eq!(ids(ask(&host, awaiting())), [id]);
    host.take_emitted();
    announce(&host, merged(REVIEWER)).unwrap();
    let told = told_in_words(&host);
    let left = format!("which ended its wait there; it still waits on {MESSAGE}");
    assert!(told.ends_with(&left), "{told}");
    answer_tell(&host, Outcome::Applied { output: vec![] });
    assert_eq!(waited_on(&host, id), [standing(MESSAGE)]);
    assert_eq!(task(&host, id).status, Status::Waiting);
    assert_eq!(last(&host, id), What::Unawaited(CHANGE.into()));
    let unlink = Op::Unlink {
        task: id,
        link: MESSAGE.into(),
    };
    await_also(&host, id, OTHER_CHANGE, None);
    send(&host, TECH, unlink).unwrap();
    assert_eq!(waited_on(&host, id), [standing(OTHER_CHANGE)]);
    assert!(ids(ask(&host, awaiting())).is_empty());
    await_on(&host, id, MESSAGE, Some(ORTHORY)).unwrap();
    assert_eq!(waited_on(&host, id), [standing(MESSAGE)]);
    let active = Op::SetStatus {
        task: id,
        status: Status::Active,
    };
    await_also(&host, id, OTHER_CHANGE, None);
    send(&host, TECH, active).unwrap();
    assert_eq!(waited_on(&host, id), []);
}

#[test]
fn a_wait_nobody_could_be_told_of_stands_last_and_goes_as_another_is_made() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    await_on(&host, id, CHANGE, None).unwrap();
    await_also(&host, id, MESSAGE, Some(ORTHORY));
    announce(&host, merged(REVIEWER)).unwrap();
    let refused = ::program::invalid("no conversation of agent 21 takes task 1104");
    answer_tell(&host, Outcome::Rejected(refused));
    let unwoken = (CHANGE.to_owned(), WaitState::Unwoken);
    let standing = (MESSAGE.to_owned(), WaitState::Waiting);
    assert_eq!(waited_on(&host, id), [standing.clone(), unwoken]);
    await_also(&host, id, OTHER_CHANGE, None);
    let other = (OTHER_CHANGE.to_owned(), WaitState::Waiting);
    assert_eq!(waited_on(&host, id), [standing, other]);
}

#[test]
fn a_wait_on_a_persons_reply_is_listed_for_them_and_their_own_post_there_tells_the_owner() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, MESSAGE);
    await_on(&host, id, MESSAGE, Some(ORTHORY)).unwrap();
    let awaiting = || Query::AwaitedBy {
        account: ORTHORY,
        page: page(),
    };
    assert_eq!(ids(ask(&host, awaiting())), [id]);
    host.take_emitted();
    announce(&host, posted(general(), Some(3), 18)).unwrap();
    assert_eq!(task(&host, id).status, Status::Waiting);
    assert!(quiet(&host), "someone else's post ends no wait");
    announce(&host, posted(general(), Some(3), ORTHORY)).unwrap();
    assert_eq!(woke(&host).0, [TECH]);
    assert_eq!(wait_state(&host, id), Some(WaitState::Telling));
    answer_tell(&host, Outcome::Applied { output: vec![] });
    assert_eq!(wait_state(&host, id), None);
    assert_eq!(task(&host, id).status, Status::Active);
    host.take_emitted();
    announce(&host, posted(general(), Some(3), ORTHORY)).unwrap();
    assert!(quiet(&host), "a post nothing waits on tells no one");
    assert!(ids(ask(&host, awaiting())).is_empty());
}

#[test]
fn a_question_asked_inside_a_task_is_answered_by_a_post_anywhere_in_its_conversation() {
    let itself = "duck://net-725bcad1/@ducktape-industries/task/1104";
    let its_talk = "duck://net-725bcad1/@ducktape-industries/conversations/%40ducktape-industries/task/task/1104";
    for link in [
        format!("{itself}/4"),
        itself.into(),
        format!("{its_talk}/4"),
    ] {
        let host = host_numbered_from(1104);
        let id = open_linking(&host, CHANGE);
        assert!(
            await_on(&host, id, &link, None).is_err(),
            "{link} names no one"
        );
        await_on(&host, id, &link, Some(ORTHORY)).unwrap();
        assert_eq!(
            linked(&host, id),
            [CHANGE],
            "a task links no part of itself"
        );
        host.take_emitted();
        let elsewhere = [
            posted(resource(id), Some(5), 18),
            posted(general(), None, ORTHORY),
        ];
        for post in elsewhere {
            announce(&host, post).unwrap();
            assert_eq!(wait_state(&host, id), Some(WaitState::Waiting), "{link}");
        }
        host.take_emitted();
        announce(&host, posted(resource(id), Some(5), ORTHORY)).unwrap();
        assert_eq!(woke(&host).0, [TECH], "{link}");
        answer_tell(&host, Outcome::Applied { output: vec![] });
        assert_eq!(wait_state(&host, id), None, "{link}");
        assert_eq!(task(&host, id).status, Status::Active);
    }
}

#[test]
fn a_wait_on_a_block_ends_on_a_post_at_that_block_and_on_none_at_another_of_its_page() {
    for link in [BLOCK_TALK, BLOCK] {
        let host = host_numbered_from(1104);
        let id = open_linking(&host, link);
        await_on(&host, id, link, Some(ORTHORY)).unwrap();
        host.take_emitted();
        let before = task(&host, id).steps;
        announce(&host, posted_in(&at_block("6"), ORTHORY)).unwrap();
        announce(&host, posted(the_page(), None, ORTHORY)).unwrap();
        assert!(quiet(&host), "an answer elsewhere on the page wakes no one");
        assert_eq!(task(&host, id).steps, before);
        assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
        announce(&host, posted_in(&at_block("5"), ORTHORY)).unwrap();
        assert_eq!(woke(&host).0, [TECH]);
        assert_eq!(wait_state(&host, id), Some(WaitState::Telling));
    }
}

#[test]
fn a_wait_on_a_whole_page_ends_on_a_post_at_any_of_its_blocks() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE_TALK);
    await_on(&host, id, PAGE_TALK, Some(ORTHORY)).unwrap();
    host.take_emitted();
    announce(&host, posted_in(&at_block("6"), ORTHORY)).unwrap();
    assert_eq!(woke(&host).0, [TECH]);
}

#[test]
fn the_walk_leaves_what_a_links_place_no_longer_names_and_a_standing_wait_goes_on() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, BLOCK_TALK);
    await_on(&host, id, BLOCK_TALK, Some(ORTHORY)).unwrap();
    let whole_page = spoken(the_page(), None);
    let block = spoken_in(&at_block("5"), None);
    host.attempt(|| {
        let ctx = host.exec(env());
        let by_the_link = |path: &str| (path.to_owned(), id, BLOCK_TALK.to_owned());
        crate::state::LISTENED.remove(&ctx, &by_the_link(&block));
        crate::state::LISTENED.insert(&ctx, &by_the_link(&whole_page));
        Ok(())
    })
    .unwrap();
    host.take_emitted();
    let (mut subscribed, mut uncovered) = (Vec::new(), Vec::new());
    let mut after = hear(&host, None);
    while after.is_some() {
        after = hear(&host, after);
    }
    crate::heard::leave_a_page_no_link_names(&host.exec(env()), &page()).unwrap();
    for emitted in host.take_emitted() {
        let payload = &emitted.message.payload;
        if emitted.message.target == SUBSCRIPTIONS {
            subscribed.push(abi::decode::<Subscribing>(payload).unwrap());
        }
        if let Ok(harness::Op::Covers { place, covered, .. }) = abi::decode(payload) {
            uncovered.extend((!covered).then_some(place));
        }
    }
    let heard = subscribed
        .iter()
        .any(|op| matches!(op, Subscribing::Subscribe { address, .. } if *address == block));
    assert!(heard, "the block is listened at");
    let left = Subscribing::Unsubscribe {
        address: whole_page,
    };
    assert_eq!(subscribed.last(), Some(&left));
    let page = harness::Place::Resource {
        resource: the_page(),
        root: None,
    };
    assert_eq!(uncovered, [page]);
    announce(&host, posted_in(&at_block("6"), ORTHORY)).unwrap();
    assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    announce(&host, posted_in(&at_block("5"), ORTHORY)).unwrap();
    assert_eq!(wait_state(&host, id), Some(WaitState::Telling));
}

#[test]
fn an_upgrade_leaves_what_a_links_place_no_longer_names() {
    let host = host_numbered_from(1104);
    let answers = Box::new(attribution_answers);
    let seat = attribution::PROGRAM.into();
    host.borrow_mut().siblings.insert(seat, answers);
    let id = open_linking(&host, BLOCK_TALK);
    let by_the_link = |path: String| (path, id, BLOCK_TALK.to_owned());
    let whole_page = by_the_link(spoken(the_page(), None));
    let block = by_the_link(spoken_in(&at_block("5"), None));
    let ctx = host.exec(env());
    crate::state::LISTENED.remove(&ctx, &block);
    crate::state::LISTENED.insert(&ctx, &whole_page);
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    let listened = crate::state::LISTENED.all(&host.exec(env())).unwrap();
    assert!(listened.contains(&block), "the block is listened at");
    assert!(!listened.contains(&whole_page), "the whole page is let go");
}

#[allow(deprecated)]
#[test]
fn an_upgrade_drops_the_watches_an_earlier_build_kept_once_every_link_is_heard() {
    let host = host_numbered_from(1104);
    let answers = Box::new(attribution_answers);
    let seat = attribution::PROGRAM.into();
    host.borrow_mut().siblings.insert(seat, answers);
    open_linking(&host, BLOCK_TALK);
    host.take_emitted();
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    let sent = host.take_emitted().into_iter();
    let sent: Vec<(ProgramId, Vec<u8>)> = sent
        .map(|emitted| (emitted.message.target, emitted.message.payload))
        .collect();
    let posts = abi::encode(&conversations::Op::DropWatches);
    let dropped = [
        (forge::PROGRAM, abi::encode(&forge::Op::DropWatch)),
        (conversations::PROGRAM, posts),
    ];
    for (program, op) in dropped {
        assert!(sent.contains(&(program.into(), op)), "{program}");
    }
}

#[test]
fn a_place_two_links_of_a_task_name_stays_covered_until_the_last_of_them_goes() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, BLOCK_TALK);
    let link = Op::Link {
        task: id,
        link: BLOCK.into(),
    };
    send(&host, TECH, link).unwrap();
    let block = harness::Place::Part {
        at: at_block("5"),
        root: None,
    };
    assert_eq!(covered(&host, id), [(block.clone(), true)]);
    let unlink = |link: &str| {
        let op = Op::Unlink {
            task: id,
            link: link.into(),
        };
        send(&host, TECH, op).unwrap();
        covered(&host, id)
    };
    assert_eq!(unlink(BLOCK_TALK), []);
    assert_eq!(unlink(BLOCK), [(block, false)]);
}

#[test]
fn a_wait_that_ended_and_woke_no_one_waits_on_its_account_no_more() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    await_on(&host, id, CHANGE, Some(ORTHORY)).unwrap();
    let awaiting = || Query::AwaitedBy {
        account: ORTHORY,
        page: page(),
    };
    assert_eq!(ids(ask(&host, awaiting())), [id]);
    announce(&host, merged(REVIEWER)).unwrap();
    assert!(ids(ask(&host, awaiting())).is_empty(), "nothing is asked");
    let refused = ::program::invalid("no conversation of agent 21 takes task 1104");
    answer_tell(&host, Outcome::Rejected(refused));
    assert_eq!(wait_state(&host, id), Some(WaitState::Unwoken));
    assert!(ids(ask(&host, awaiting())).is_empty());
}

#[test]
fn the_waits_of_many_tasks_are_read_at_once_in_the_order_asked() {
    let host = host_numbered_from(1104);
    let on_a_change = open_linking(&host, CHANGE);
    let on_nothing = open_linking(&host, CHANGE);
    let on_a_reply = open_linking(&host, MESSAGE);
    await_on(&host, on_a_change, CHANGE, None).unwrap();
    await_on(&host, on_a_reply, MESSAGE, Some(ORTHORY)).unwrap();
    let asked = Query::Waits {
        tasks: vec![on_a_reply, on_nothing, on_a_change],
        page: page(),
    };
    let Reply::Waits(listed) = ask(&host, asked) else {
        panic!("waits");
    };
    let read: Vec<(TaskId, &str, Option<u64>)> = (listed.items.iter())
        .map(|(task, wait)| (*task, wait.link.as_str(), wait.awaited))
        .collect();
    let waits = [
        (on_a_reply, MESSAGE, Some(ORTHORY)),
        (on_a_change, CHANGE, None),
    ];
    assert_eq!(read, waits);
}

#[test]
fn a_reviewed_change_is_waited_on_and_neither_a_foreign_one_nor_by_a_finished_task() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    assert!(await_on(&host, id, PAGE, None).is_err(), "another network");
    announce(&host, reviewed(REVIEWER)).unwrap();
    assert!(await_on(&host, id, CHANGE, None).is_ok());
    assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    let done = Op::SetStatus {
        task: id,
        status: Status::Done,
    };
    send(&host, TECH, done).unwrap();
    assert_eq!(wait_state(&host, id), None);
    assert!(await_on(&host, id, CHANGE, None).is_err());
}

#[test]
fn a_post_in_a_tasks_own_conversation_is_a_step_telling_no_one_and_a_notice_is_none() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let plain = posted(resource(id), None, ORTHORY);
    announce(&host, plain.clone()).unwrap();
    assert_eq!(last(&host, id), announced(&plain, None));
    assert!(quiet(&host), "a post is its own message");
    let in_his_thread = posted(resource(id), Some(2), 17);
    announce(&host, in_his_thread.clone()).unwrap();
    assert_eq!(last(&host, id), announced(&in_his_thread, None));
    assert!(quiet(&host), "and so is one in a thread");
    let before = task(&host, id).steps;
    let notice = Announcement {
        by: None,
        ..posted(resource(id), None, ORTHORY)
    };
    announce(&host, notice).unwrap();
    assert_eq!(task(&host, id).steps, before);
    assert!(quiet(&host));
}

#[test]
fn a_post_on_a_page_linked_in_conversations_form_is_a_step_and_one_elsewhere_is_not() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE_TALK);
    let page_of =
        |page: &str| conversations::Resource::new("ducktape-industries/pages", "page", page);
    let linked = posted(page_of("1795920001"), Some(2), REVIEWER);
    announce(&host, linked.clone()).unwrap();
    assert_eq!(last(&host, id), announced(&linked, Some(PAGE_TALK)));
    assert!(quiet(&host), "a post tells no one through task");
    let before = task(&host, id).steps;
    announce(&host, posted(page_of("1"), None, 18)).unwrap();
    assert_eq!(task(&host, id).steps, before);
}

#[test]
fn only_the_subscriptions_role_hands_task_an_activity() {
    let host = host_numbered_from(1104);
    open_linking(&host, CHANGE);
    let review = || Op::Announced(reviewed(REVIEWER));
    assert!(send(&host, ORTHORY, review()).is_err());
    assert!(from_program(&host, forge::PROGRAM, review()).is_err());
}

#[test]
fn the_first_open_task_linking_an_address_subscribes_it_and_the_last_one_lets_it_go() {
    let host = host_numbered_from(1104);
    let open_on = |link: &str| {
        let op = Op::Open {
            title: "task view".into(),
            owner: Some(TECH),
            requester: Some(ORTHORY),
            now: String::new(),
            links: vec![link.into()],
            brief: String::new(),
        };
        send(&host, ORTHORY, op).unwrap();
        subscriptions_sent(&host)
    };
    let change = address_of(CHANGE);
    assert_eq!(open_on(CHANGE), [(true, change.clone())]);
    assert!(open_on(CHANGE).is_empty());
    let unlink = |task: TaskId| {
        let op = Op::Unlink {
            task,
            link: CHANGE.into(),
        };
        send(&host, TECH, op).unwrap();
        subscriptions_sent(&host)
    };
    assert!(unlink(1104).is_empty());
    assert_eq!(unlink(1105), [(false, change)]);
}

fn hear(host: &MockHost, after: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let page = PageRequest::resume(after, 1);
    crate::heard::hear_a_page(&host.exec(env()), &page).unwrap()
}

#[test]
fn an_upgrade_subscribes_links_kept_before_and_lets_the_bridges_go() {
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
    announce(&host, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, before);
    let heard = hear(&host, None);
    assert!(sent_to(&host, forge::PROGRAM).is_empty());
    assert!(hear(&host, heard).is_none());
    let bridged = |root: &str| (false, ducklink::path(root, &[]).unwrap());
    let sent = vec![
        (true, address_of(CHANGE)),
        bridged(forge::PROGRAM),
        bridged(conversations::PROGRAM),
        bridged(compute::PROGRAM),
        bridged(PROGRAM),
    ];
    assert_eq!(subscriptions_sent(&host), sent);
    let left = crate::heard::leave_a_page_no_link_names(&host.exec(env()), &page()).unwrap();
    assert!(left.is_none());
    assert!(
        subscriptions_sent(&host).is_empty(),
        "what a link names is not left"
    );
    announce(&host, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, before + 1);
}

#[test]
fn a_message_link_hears_its_thread_alone_and_a_room_link_nothing_yet() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, MESSAGE);
    let in_thread = posted(general(), Some(3), 18);
    announce(&host, in_thread.clone()).unwrap();
    assert_eq!(last(&host, id), announced(&in_thread, Some(MESSAGE)));
    let before = task(&host, id).steps;
    let at_top = || posted(general(), None, 18);
    announce(&host, at_top()).unwrap();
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
    announce(&host, at_top()).unwrap();
    assert_eq!(task(&host, id).steps, linked);
}

#[test]
fn a_change_link_of_another_network_is_kept_and_unheard() {
    let host = host_numbered_from(1104);
    let elsewhere = "duck://duckpond-725bcad1/forge/programs/change/1500";
    let id = open_linking(&host, elsewhere);
    let before = task(&host, id).steps;
    announce(&host, reviewed(REVIEWER)).unwrap();
    assert_eq!(task(&host, id).steps, before);
}

#[test]
fn a_task_is_announced_as_asked_for_once_another_is_to_do_it_and_is_then_never_one_accounts_alone()
{
    let host = host_numbered_from(1104);
    let kinds = || -> Vec<String> {
        let said = announced_at(&host).into_iter();
        said.map(|said| said.kind).collect()
    };
    let may_be_kept = || {
        let asked = Query::Alone {
            rest: "1104".into(),
            account: ORTHORY,
        };
        ask(&host, asked) == Reply::Alone(true)
    };
    let give = |to| Op::Assign {
        task: 1104,
        owner: Some(to),
    };
    let for_oneself = Op::Open {
        title: "Buy a ring".into(),
        owner: Some(ORTHORY),
        requester: Some(ORTHORY),
        now: String::new(),
        links: Vec::new(),
        brief: String::new(),
    };
    send(&host, ORTHORY, for_oneself).unwrap();
    assert!(kinds().is_empty(), "it was asked of nobody");
    assert!(may_be_kept());

    send(&host, ORTHORY, give(TECH)).unwrap();
    let [_, asked] = <[_; 2]>::try_from(announced_at(&host)).expect("its owner moved, and it");
    let its_own = ducklink::path(PROGRAM, &["1104"]).unwrap();
    assert_eq!(asked.addresses, [its_own]);
    assert_eq!((asked.kind.as_str(), asked.by), ("asked", None));
    let flags = (asked.settles, asked.asks, asked.closed);
    assert_eq!(flags, (false, false, false));
    assert_eq!(asked.text, "task 1104 is now Todo");

    send(&host, TECH, give(ORTHORY)).unwrap();
    assert_eq!(kinds(), ["progress"]);
    assert!(!may_be_kept(), "everyone may read what was announced of it");

    open(&host, "Ship the film").unwrap();
    assert_eq!(kinds(), ["asked"]);
}

#[test]
fn a_status_change_is_announced_at_the_task_ending_when_finished_asking_when_cancelled() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let set = |status: Status| {
        let op = Op::SetStatus { task: id, status };
        send(&host, TECH, op).unwrap();
        announced_at(&host)
    };
    let done = set(Status::Done);
    assert_eq!(done.len(), 1);
    assert_eq!(
        done[0].addresses,
        [ducklink::path(PROGRAM, &["1104"]).unwrap()]
    );
    assert_eq!(done[0].by, Some(TECH));
    assert_eq!((done[0].settles, done[0].asks), (true, false));
    let cancelled = set(Status::Cancelled);
    assert_eq!((cancelled[0].settles, cancelled[0].asks), (true, true));
    let active = set(Status::Active);
    assert_eq!((active[0].settles, active[0].asks), (false, false));
}

#[test]
fn a_task_begun_or_over_is_announced_as_what_was_done_and_any_other_move_as_its_status() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    for (status, kind) in [
        (Status::Active, "started"),
        (Status::Waiting, "status"),
        (Status::Active, "resumed"),
        (Status::Done, "ended"),
        (Status::Active, "reopened"),
        (Status::Cancelled, "withdrawn"),
        (Status::Active, "reopened"),
        (Status::Todo, "status"),
    ] {
        send(&host, TECH, Op::SetStatus { task: id, status }).unwrap();
        let told = announced_at(&host);
        let kinds: Vec<&str> = told.iter().map(|told| told.kind.as_str()).collect();
        assert_eq!(kinds, [kind], "{status:?}");
    }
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
    assert_eq!(opened[0].object.kind(), TASK);
    assert_eq!(opened[0].object.id(), "1");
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
    let held = (source.object.id() == "2").then(|| attribution::Relations {
        source,
        revision: 9,
        relations: Vec::new(),
    });
    Ok(abi::encode(&attribution::Reply::Relations(held)))
}

#[test]
fn the_walk_reports_each_open_task_attribution_holds_nothing_for_once_as_the_program() {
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

    let mut emitted = Vec::new();
    let mut from = None;
    for _ in 0..8 {
        from = crate::attributed::report_a_page(&host.exec(env()), from, Some(1)).unwrap();
        emitted.extend(host.take_emitted());
        if from.is_none() {
            break;
        }
    }
    assert!(
        from.is_none(),
        "the walk ends once it passes every open status"
    );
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
    let ids: Vec<&str> = reported.iter().map(|update| update.object.id()).collect();
    assert_eq!(ids, ["1", "4"], "held and finished tasks are not reported");
    let requester = attribution::Reason::Defined(REQUESTER.into());
    for update in &reported {
        assert_eq!(
            update.actor,
            attribution::Actor::Program(ProgramId::from(PROGRAM))
        );
        let id: TaskId = update.object.id().parse().unwrap();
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
fn the_walk_deletes_the_notice_once_sent_for_each_post_and_for_no_other_step() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let first_post = u64::from(task(&host, id).steps);
    for _ in 0..2 {
        announce(&host, posted(resource(id), None, ORTHORY)).unwrap();
    }
    host.take_emitted();
    let mut deleted = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest::resume(after, 2);
        after = crate::discussed::withdraw_a_page(&host.exec(env()), &page).unwrap();
        for payload in sent_to(&host, conversations::PROGRAM) {
            match abi::decode::<conversations::Op>(&payload) {
                Ok(conversations::Op::Delete { resource: at, seq }) => deleted.push((at, seq)),
                _ => panic!("a withdrawing walk sends Delete alone"),
            }
        }
        if after.is_none() {
            break;
        }
    }
    let notice_of = |step: u64| (resource(id), 100 + step);
    assert_eq!(deleted, [notice_of(first_post), notice_of(first_post + 1)]);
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
    let kinds = || kinds_of(&host, 1104);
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

const MESSAGE_PATH: &str = "@ducktape-industries/chat/general/3";
const ITS_ROOM: &str = "@ducktape-industries/chat/general";

fn linked(host: &MockHost, id: TaskId) -> Vec<String> {
    (kinded(host, id).into_iter())
        .map(|(link, _)| link)
        .collect()
}

pub(crate) fn kinds_of(host: &MockHost, id: TaskId) -> Vec<(String, String)> {
    (kinded(host, id).into_iter())
        .filter_map(|(link, kind)| Some((link, kind?)))
        .collect()
}

fn kinded(host: &MockHost, id: TaskId) -> Vec<(String, Option<String>)> {
    let asked = Query::KindedLinks {
        task: id,
        page: page(),
    };
    let Reply::KindedLinks(links) = ask(host, asked) else {
        panic!("KindedLinks answers a task's links, each with its kind");
    };
    links.items
}

const EVERY: conversations::Between = conversations::Between {
    from: 0,
    before: None,
};

fn linking_page(
    host: &MockHost,
    room: conversations::Resource,
    between: &[conversations::Between],
    page: PageRequest,
) -> crate::PageRows<abi::open::Open<conversations::Linking>> {
    let asked = Query::Linking {
        at: conversations::Address::of(room),
        between: between.to_vec(),
        page,
    };
    let Reply::Linking(told) = ask(host, asked) else {
        panic!("Linking answers what links the messages asked about");
    };
    told
}

fn read_open(one: abi::open::Open<conversations::Linking>) -> (u64, u64, String) {
    let one = one.read().unwrap();
    (one.root, one.seq, one.link)
}

fn told_between(
    host: &MockHost,
    room: conversations::Resource,
    between: &[conversations::Between],
) -> Vec<(u64, u64, String)> {
    let told = linking_page(host, room, between, page());
    told.items.into_iter().map(read_open).collect()
}

fn linking(host: &MockHost) -> Vec<(u64, u64, String)> {
    told_between(host, general(), &[EVERY])
}

fn shown(id: TaskId) -> (u64, u64, String) {
    let link = format!("duck://net-725bcad1/@ducktape-industries/task/{id}");
    (3, 3, link)
}

#[test]
fn a_task_opened_under_a_message_links_it_and_sits_under_what_it_was_said_in() {
    let host = host_numbered_from(1590);
    send(&host, ORTHORY, open_under(MESSAGE_PATH)).unwrap();
    let under = hierarchy::Parent::Entry(ITS_ROOM.into());
    assert_eq!(told_the_workspace(&host), [registered_under(1590, under)]);
    assert_eq!(linked(&host, 1590), [MESSAGE]);
    assert!(steps(&host, 1590).contains(&What::Linked(MESSAGE.into())));
    assert_eq!(linking(&host), [shown(1590)]);
}

#[test]
fn a_message_its_opener_links_too_is_linked_once() {
    let host = host_numbered_from(1590);
    let Op::OpenUnder {
        title,
        owner,
        requester,
        now,
        brief,
        parent,
        ..
    } = open_under(MESSAGE_PATH)
    else {
        panic!("open_under opens under a parent");
    };
    let links = vec![PAGE.to_owned(), MESSAGE.to_owned()];
    let op = Op::OpenUnder {
        title,
        owner,
        requester,
        now,
        links,
        brief,
        parent,
    };
    send(&host, ORTHORY, op).unwrap();
    let mut kept = linked(&host, 1590);
    kept.sort();
    assert_eq!(kept, [PAGE, MESSAGE]);
}

#[test]
fn a_task_asked_for_in_a_direct_room_links_the_message_and_is_filed_nowhere() {
    let host = host_numbered_from(1590);
    let asked_by = "@ducktape-industries/chat/dm-15-21/4";
    send(&host, ORTHORY, open_under(asked_by)).unwrap();
    assert_eq!(told_the_workspace(&host), [registered(&[1590])]);
    assert_eq!(linked(&host, 1590), [DIRECT_MESSAGE]);
}

#[test]
fn a_linked_message_answers_with_its_tasks_finished_ones_too_until_they_unlink_it() {
    let host = host_numbered_from(1104);
    let first = open_linking(&host, MESSAGE);
    let second = open_linking(&host, MESSAGE);
    open_linking(&host, PAGE_TALK);
    assert_eq!(linking(&host), [shown(first), shown(second)]);
    let done = Op::SetStatus {
        task: first,
        status: Status::Done,
    };
    send(&host, TECH, done).unwrap();
    assert_eq!(linking(&host), [shown(first), shown(second)]);
    let unlink = Op::Unlink {
        task: first,
        link: MESSAGE.into(),
    };
    send(&host, TECH, unlink).unwrap();
    assert_eq!(linking(&host), [shown(second)]);
}

#[test]
fn a_rename_of_the_rooms_program_loses_no_task_of_its_messages() {
    let host = host_numbered_from(1104);
    let before = open_linking(&host, MESSAGE);
    let ctx = host.exec(env());
    <Task as Program>::renamed(&ctx, general().program.as_str(), CHAT_RENAMED).unwrap();
    let after = open_linking(&host, RENAMED_MESSAGE);
    let both = [shown(before), shown(after)];
    assert_eq!(told_between(&host, general_renamed(), &[EVERY]), both);
    assert_eq!(linking(&host), both, "the name it had reaches them too");
}

#[test]
fn a_reply_is_found_with_the_message_its_thread_opened_on_a_page_at_a_time() {
    let host = host_numbered_from(1104);
    let of_the_reply = open_linking(&host, REPLY);
    let of_its_root = open_linking(&host, MESSAGE);
    let of_the_next = open_linking(&host, NEXT_MESSAGE);
    open_linking(&host, DIRECT_MESSAGE);
    let row = |root: u64, seq: u64, id: TaskId| (root, seq, shown(id).2);
    let thread = [row(3, 3, of_its_root), row(3, 6, of_the_reply)];
    let next = row(5, 5, of_the_next);
    let one = conversations::Between::one;
    let before = |before: u64| conversations::Between {
        from: 0,
        before: Some(before),
    };
    assert_eq!(told_between(&host, general(), &[one(3)]), thread);
    assert_eq!(told_between(&host, general(), &[before(5)]), thread);
    assert_eq!(told_between(&host, general(), &[one(6)]), []);
    let next_first = [next, thread[0].clone(), thread[1].clone()];
    let asked = [one(5), before(4)];
    assert_eq!(told_between(&host, general(), &asked), next_first);
    let mut after = None;
    let mut read = Vec::new();
    loop {
        let page = PageRequest {
            after,
            limit: Some(1),
        };
        let told = linking_page(&host, general(), &asked, page);
        read.extend(told.items.into_iter().map(read_open));
        after = told.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(read, next_first);
}

#[test]
fn an_upgrade_notes_the_messages_linked_before_they_were_noted() {
    let host = host_numbered_from(1104);
    let answers = Box::new(attribution_answers);
    let seat = attribution::PROGRAM.into();
    host.borrow_mut().siblings.insert(seat, answers);
    let id = open_linking(&host, MESSAGE);
    open(&host, "one that stays open").unwrap();
    let done = Op::SetStatus {
        task: id,
        status: Status::Done,
    };
    send(&host, TECH, done).unwrap();
    let ctx = host.exec(env());
    crate::said::forget(&ctx, id, MESSAGE).unwrap();
    assert!(linking(&host).is_empty());
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    assert_eq!(linking(&host), [shown(id)]);
}

#[test]
fn an_upgrade_finds_the_messages_kept_under_the_name_conversations_keeps_their_program_under() {
    let host = host_numbered_from(1104);
    let answers = Box::new(attribution_answers);
    let seat = attribution::PROGRAM.into();
    host.borrow_mut().siblings.insert(seat, answers);
    let id = open_linking(&host, MESSAGE);
    let ctx = host.exec(env());
    crate::said::forget(&ctx, id, MESSAGE).unwrap();
    let room = conversations::Resource::new("chat", "room", "general");
    let place = (conversations::Address::of(room).root_key(), 3);
    let link = MESSAGE.to_owned();
    let row = (place.clone(), 3, id, link.clone());
    crate::state::LINKING.insert(&ctx, &row);
    crate::state::MESSAGES_LINKED.put(&ctx, &(id, link), &(place, 3));
    assert!(linking(&host).is_empty());
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    assert_eq!(linking(&host), [shown(id)]);
    assert!(!crate::state::LINKING.has(&host.query(env()), &row));
}

#[test]
fn conversations_is_told_whom_to_ask_for_the_tasks_of_a_message() {
    let host = hosted();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    let told: Vec<_> = sent_to(&host, conversations::PROGRAM)
        .iter()
        .filter_map(|payload| match abi::decode(payload) {
            Ok(conversations::Op::RegisterLinking { linking }) => Some(linking),
            _ => None,
        })
        .collect();
    let [tags] = told.as_slice() else {
        panic!("one registration: {told:?}");
    };
    let asked = [
        vec![tags.query],
        abi::encode(&(
            conversations::Address::of(general()),
            vec![EVERY],
            PageRequest::every(),
        )),
    ];
    let query: Query = abi::decode(&asked.concat()).unwrap();
    let answer = abi::encode(&ask(&host, query));
    assert_eq!(answer[0], tags.reply);
}

#[test]
fn an_upgrade_tells_conversations_all_it_may_ask_as_a_founding_does() {
    let registered = |host: &MockHost| -> Vec<conversations::Op> {
        let sent = sent_to(host, conversations::PROGRAM).into_iter();
        let ops = sent.map(|payload| abi::decode(&payload).unwrap());
        let registers = |op: &conversations::Op| {
            matches!(
                op,
                conversations::Op::Register { .. }
                    | conversations::Op::RegisterHearing { .. }
                    | conversations::Op::RegisterLinking { .. }
            )
        };
        ops.filter(registers).collect()
    };
    let host = hosted();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    let founding = registered(&host);
    assert_eq!(founding.len(), 3);
    let old = ::program::blob_id(abi::HashKind::Sha256, "program", b"old").unwrap();
    <Task as Program>::upgraded(::program::Upgrade::new(host.exec(env()), old)).unwrap();
    assert_eq!(registered(&host), founding);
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
    crate::filed::register_a_page(&host.exec(env()), &list).unwrap()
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
    let said = Some((TASK.to_owned(), "1104".to_owned(), Some(7)));
    assert_eq!(asked(&["1104", "7"]), said, "a message of it");
    assert_eq!(asked(&["1104", "steps"]), None);
    assert_eq!(asked(&["river"]), None);
}

#[test]
fn a_waiting_tasks_link_stands_as_its_recorded_wait_until_that_ends() {
    use store::standings::{LinkStandings, On, Stage, Standing};

    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    let stands = || {
        let asked = Query::LinkStandings(LinkStandings {
            paths: vec![vec![id.to_string()]],
            page: page(),
        });
        let Reply::LinkStandings(mut page) = ask(&host, asked) else {
            panic!("how a task stands")
        };
        let stood: Option<Standing> = page.items.remove(0).1;
        stood.map(|standing| standing.stage)
    };
    await_on(&host, id, MESSAGE, Some(ORTHORY)).unwrap();
    let on_a_person = Stage::Waiting {
        on: On::Account(ORTHORY),
    };
    assert_eq!(stands(), Some(on_a_person));
    open(&host, "the task it waits on").unwrap();
    await_on(&host, id, OTHER_TASK, None).unwrap();
    let on_a_task = Stage::Waiting {
        on: On::Link(OTHER_TASK.into()),
    };
    assert_eq!(stands(), Some(on_a_task));
    let hold = Op::Hold {
        task: id,
        link: MESSAGE.into(),
        until: ORTHORY,
    };
    let active = Op::SetStatus {
        task: id,
        status: Status::Active,
    };
    send(&host, TECH, active).unwrap();
    send(&host, TECH, hold).unwrap();
    let on_no_answer = Stage::Waiting {
        on: On::Link(MESSAGE.into()),
    };
    assert_eq!(stands(), Some(on_no_answer), "a hold asks nobody");
    await_on(&host, id, CHANGE, None).unwrap();
    host.take_emitted();
    announce(&host, merged(REVIEWER)).unwrap();
    let refused = ::program::invalid("no conversation of agent 21 takes task 1104");
    answer_tell(&host, Outcome::Rejected(refused));
    assert_eq!(wait_state(&host, id), Some(WaitState::Unwoken));
    assert_eq!(stands(), Some(Stage::UnderWay), "nothing holds it any more");
}

#[test]
fn an_upgrade_files_the_tasks_an_earlier_build_kept_and_books_its_own_next_run() {
    let host = host_numbered_from(1104);
    for title in ["first", "second", "third"] {
        open(&host, title).unwrap();
    }
    let ctx = host.exec(env());
    for id in 1104..1107 {
        state::NEWEST_BY_STATUS.remove(&ctx, &(Status::Todo.tag(), TaskId::MAX - id));
    }
    state::COUNTS.remove(&ctx, &Status::Todo.tag());
    for each in crate::upgrade::MOVES {
        let row = [
            b"moves/".as_slice(),
            &store::KeyCodec::key_bytes(&each.name.to_owned()),
        ];
        ctx.delete(row.concat());
    }
    host.take_emissions();
    assert!(ids(ask(&host, newest_in(Status::Todo))).is_empty());
    let from = ::program::blob_id(abi::HashKind::Sha256, "program", b"old").unwrap();
    <Task as Program>::upgraded(::program::Upgrade::new(ctx, from)).unwrap();
    assert_eq!(ids(ask(&host, newest_in(Status::Todo))), [1106, 1105, 1104]);
    let scheduler = MockHost::role(abi::role::SCHEDULER);
    let booked = host
        .take_emissions()
        .into_iter()
        .filter(|sent| sent.target == scheduler);
    assert_eq!(booked.count(), 1);
}

#[test]
fn task_landing_in_the_block_that_fills_the_roles_it_asks_tells_them_from_the_block_after() {
    let host = hosted();
    let landing = Env {
        roles: roles_filling_no_workspace(),
        ..env()
    };
    host.attempt(|| Task::init(&host.exec(landing), &[]))
        .unwrap();
    let sent = host.take_emitted();
    let sent_to = |to: &str| (sent.iter().filter(|sent| sent.message.target == to)).count();
    assert_eq!((sent_to(WORKSPACE), sent_to(SUBSCRIPTIONS)), (0, 0));
    assert_eq!(sent_to("scheduler"), 1);
    let mut told = Vec::new();
    for _ in crate::upgrade::MOVES {
        send(&host, ORTHORY, Op::CarryOn).unwrap();
        told.extend(host.take_emitted());
    }
    let payloads = |to: &str| -> Vec<Vec<u8>> {
        let to_it = told.iter().filter(|sent| sent.message.target == to);
        to_it.map(|sent| sent.message.payload.clone()).collect()
    };
    let subscribes = payloads(SUBSCRIPTIONS).iter().any(|payload| {
        let op = abi::decode::<subscriptions_contract::Op>(payload).unwrap();
        matches!(op, subscriptions_contract::Op::Subscribe { .. })
    });
    assert!(subscribes);
    let filed: Vec<hierarchy::Op> = (payloads(WORKSPACE).iter())
        .map(|payload| abi::decode(payload).unwrap())
        .collect();
    let keeps = |op: &hierarchy::Op| matches!(op, hierarchy::Op::Keep { .. });
    assert!(filed.iter().any(keeps));
    assert!(filed.contains(&hierarchy::Op::RegistersAll));
}

fn send_in(host: &MockHost, height: u64, account: u64, op: Op) {
    let key = format!("key-{account}").into_bytes();
    let env = Env {
        height,
        ..env().signed(key, Some(account))
    };
    host.attempt(|| Task::execute(&host.exec(env), op)).unwrap();
}

fn asked_of(host: &MockHost, height: u64, title: &str, owner: u64) -> TaskId {
    let op = Op::Open {
        title: title.into(),
        owner: Some(owner),
        requester: Some(ORTHORY),
        now: String::new(),
        links: Vec::new(),
        brief: String::new(),
    };
    send_in(host, height, ORTHORY, op);
    abi::decode(&host.take_output()).unwrap()
}

fn moved(host: &MockHost, height: u64, task: TaskId, status: Status) {
    send_in(host, height, TECH, Op::SetStatus { task, status });
}

type Line = (Option<u64>, String, notifications_contract::PanelMark);

pub(crate) fn asked_by_the_seat(env: Env) -> Env {
    let seat = attribution::PROGRAM;
    Env {
        roles: MockHost::roles_and(env.roles, notifications_contract::ROLE, seat),
        origin: ::program::Origin::Program(seat.into()),
        ..env
    }
}

fn panels_of(host: &MockHost, account: u64) -> Vec<notifications_contract::Panel> {
    let of = notifications_contract::PanelsFor { account, rows: 3 };
    let env = asked_by_the_seat(env());
    let Reply::Panels(made) = Task::query(&host.query(env), Query::Panels(of)).unwrap() else {
        panic!("Panels answers panels");
    };
    made.iter().map(|panel| panel.read().unwrap()).collect()
}

fn made(host: &MockHost, account: u64, name: &str) -> notifications_contract::Panel {
    let mut made = panels_of(host, account).into_iter();
    made.find(|panel| panel.name == name).unwrap()
}

fn rows(host: &MockHost, account: u64, name: &str) -> Vec<notifications_contract::PanelRow> {
    let panel = made(host, account, name);
    (panel.rows.iter()).map(|row| row.read().unwrap()).collect()
}

fn panel(host: &MockHost, account: u64, name: &str) -> (Option<String>, Vec<Line>) {
    let lines = rows(host, account, name).into_iter();
    let lines = lines.map(|row| (row.who, row.text, row.mark)).collect();
    (made(host, account, name).count, lines)
}

#[test]
fn what_agents_do_for_an_account_leads_with_what_is_at_work_and_ends_with_what_is_done() {
    use crate::state::SHELVES;
    use notifications_contract::PanelMark;
    let host = host_numbered_from(1);
    let notes = asked_of(&host, 80, "write the release notes", TECH);
    let review = asked_of(&host, 81, "read change 1089", REVIEWER);
    asked_of(&host, 82, "book the room", 18);
    let dropped = asked_of(&host, 83, "try the old one", TECH);
    moved(&host, 84, dropped, Status::Cancelled);
    moved(&host, 85, notes, Status::Active);
    let works = (
        Some(TECH),
        "write the release notes".to_owned(),
        PanelMark::Works,
    );
    let rests = (
        Some(REVIEWER),
        "read change 1089".to_owned(),
        PanelMark::Rests,
    );
    let (count, lines) = panel(&host, ORTHORY, "agents");
    assert_eq!((count.as_deref(), lines), (Some("1"), vec![works, rests]));
    let asked = SHELVES.all(&host.exec(env())).unwrap();
    let stands = asked
        .iter()
        .filter(|(account, _, _, _)| *account == ORTHORY);
    assert_eq!(
        stands.count(),
        2,
        "what a person was asked for is no agent's"
    );
    moved(&host, 86, review, Status::Done);
    let (_, lines) = panel(&host, ORTHORY, "agents");
    let done = lines.last().unwrap();
    assert_eq!((done.0, done.2), (Some(REVIEWER), PanelMark::Done));
    assert_eq!(panel(&host, 18, "agents").1, []);
}

#[test]
fn an_accounts_own_panel_counts_what_it_has_to_do_and_ends_with_what_it_finished() {
    use notifications_contract::PanelMark;
    let host = host_numbered_from(1);
    let drafts = asked_of(&host, 80, "look at the drafts", 18);
    let invitation = asked_of(&host, 81, "write the invitation", 18);
    let waited = open_linking(&host, MESSAGE);
    await_on(&host, waited, MESSAGE, Some(18)).unwrap();
    let title = task(&host, waited).title;
    let due = |text: &str| (None, text.to_owned(), PanelMark::Due);
    let asked = (Some(TECH), title, PanelMark::Due);
    let (count, lines) = panel(&host, 18, "own");
    assert_eq!(count.as_deref(), Some("3"));
    let open = [
        asked.clone(),
        due("write the invitation"),
        due("look at the drafts"),
    ];
    assert_eq!(lines, open);
    moved(&host, 90, drafts, Status::Done);
    let (count, lines) = panel(&host, 18, "own");
    assert_eq!(count.as_deref(), Some("2"));
    let finished = (None, "look at the drafts".to_owned(), PanelMark::Done);
    assert_eq!(
        lines,
        [asked.clone(), due("write the invitation"), finished.clone()]
    );
    moved(&host, 91, invitation, Status::Waiting);
    let (count, lines) = panel(&host, 18, "own");
    assert_eq!(
        count.as_deref(),
        Some("1"),
        "what waits on another is not due"
    );
    let held = (None, "write the invitation".to_owned(), PanelMark::Waits);
    assert_eq!(lines, [asked, held, finished]);
}

#[test]
fn an_agent_at_many_tasks_takes_one_row_before_another_agent_is_shown() {
    let host = host_numbered_from(1);
    asked_of(&host, 80, "read change 1089", REVIEWER);
    for (at, title) in [(81, "one"), (83, "two"), (85, "three")] {
        let task = asked_of(&host, at, title, TECH);
        moved(&host, at + 1, task, Status::Active);
    }
    asked_of(&host, 87, "four", TECH);
    let rows = rows(&host, ORTHORY, "agents");
    let first = rows.iter().map(|row| (row.who, row.text.as_str()));
    let first: Vec<_> = first.collect();
    let expected = [
        (Some(TECH), "three"),
        (Some(REVIEWER), "read change 1089"),
        (Some(TECH), "two"),
    ];
    assert_eq!(first, expected);
    let more: Vec<u32> = rows.iter().map(|row| row.more.0).collect();
    assert_eq!(more, [2, 0, 0], "two more of tech's are at work");
    assert_eq!(panel(&host, ORTHORY, "agents").0.as_deref(), Some("3"));
}

#[test]
fn what_was_done_in_the_last_day_is_drawn_by_the_hour_and_nothing_is_shown_without_any() {
    use notifications_contract::{PanelFrame, PanelPiece};
    const HOUR: u64 = 60 * 60 * 1000;
    let host = host_numbered_from(1);
    let ends = |title: &str, hours: u64, status: Status| {
        let task = asked_of(&host, 80, title, TECH);
        let at = env().time - hours * HOUR;
        send_at(&host, TECH, at, Op::SetStatus { task, status }).unwrap();
    };
    let shown = || {
        let panels = panels_of(&host, ORTHORY).into_iter();
        panels.filter(|panel| panel.name == "finished").count()
    };
    ends("read change 1089", 30, Status::Done);
    ends("try the old one", 1, Status::Cancelled);
    assert_eq!(shown(), 0);
    ends("write the release notes", 2, Status::Done);
    ends("book the room", 0, Status::Done);
    let panel = made(&host, ORTHORY, "finished");
    assert_eq!(panel.count.as_deref(), Some("2"));
    let titles: Vec<_> = (panel.rows.iter())
        .map(|row| row.read().unwrap().text)
        .collect();
    assert_eq!(titles, ["book the room", "write the release notes"]);
    let drawn = panel.drawn.0.iter().map(|drawn| drawn.read().unwrap());
    let drawn: Vec<_> = drawn.collect();
    let small = drawn.iter().find(|drawn| drawn.frame == PanelFrame::Small);
    let Some(PanelPiece::Group(small)) = small.unwrap().piece.read() else {
        panic!("a small one stands as pieces under one another");
    };
    let bars = small.of.iter().find_map(|piece| match piece.read() {
        Some(PanelPiece::Graph { values, .. }) => Some(values),
        _ => None,
    });
    let mut hours = vec![0; 24];
    (hours[21], hours[23]) = (1, 1);
    assert_eq!(bars, Some(hours));
}

#[test]
fn an_upgrade_shelves_a_finished_task_apart_from_the_open_ones_of_its_agent() {
    use crate::state::SHELVES;
    let host = host_numbered_from(1);
    let done = asked_of(&host, 80, "read change 1089", REVIEWER);
    asked_of(&host, 81, "write the release notes", TECH);
    moved(&host, 82, done, Status::Done);
    let shelved = |host: &MockHost| SHELVES.all(&host.exec(env())).unwrap();
    let as_now = shelved(&host);
    let ctx = host.exec(env());
    for place in &as_now {
        SHELVES.remove(&ctx, place);
    }
    SHELVES.insert(&ctx, &(ORTHORY, 0, u64::MAX - 82, done));
    let walked = crate::panels::shelve_a_page(&ctx, &page()).unwrap();
    assert_eq!(walked, None);
    let stale = (ORTHORY, 0, u64::MAX - 82, done);
    let kept = shelved(&host).into_iter().filter(|place| *place != stale);
    assert_eq!(kept.collect::<Vec<_>>(), as_now);
}

/// The numbers of the messages that register its panels and what waits.
fn panels_registered(host: &MockHost) -> Vec<u64> {
    let of = notifications_contract::PanelsFor {
        account: ORTHORY,
        rows: 1,
    };
    let registering = |payload: &[u8]| match abi::decode(payload) {
        Ok(notifications_contract::Op::RegisterPanels { ask }) => {
            assert_eq!(abi::encode(&Query::Panels(of))[0], ask.query);
            assert_eq!(abi::encode(&Reply::Panels(Vec::new()))[0], ask.reply);
            true
        }
        Ok(notifications_contract::Op::RegisterAsks { ask }) => {
            assert_eq!(abi::encode(&Query::Asks(of))[0], ask.query);
            assert_eq!(abi::encode(&Reply::Asks(Vec::new()))[0], ask.reply);
            true
        }
        _ => false,
    };
    (host.take_emitted().iter().enumerate())
        .filter(|(_, sent)| registering(&sent.message.payload))
        .map(|(nth, _)| nth as u64)
        .collect()
}

#[test]
fn an_opened_task_registers_its_panels_and_a_seat_without_them_refuses_no_task() {
    let host = host_numbered_from(1);
    open(&host, "first").unwrap();
    let registered = panels_registered(&host);
    assert_eq!(registered.len(), 2, "its panels and what waits");
    for seq in registered {
        let unknown = Outcome::Rejected(::program::invalid("no such op"));
        let id = MessageId {
            program: PROGRAM.into(),
            seq,
        };
        Task::reply(&host.exec(env()), &id, &unknown).unwrap();
    }
}

#[test]
fn an_upgrade_registers_what_waits_before_another_task_is_opened() {
    let host = host_numbered_from(1);
    open(&host, "first").unwrap();
    host.take_emitted();
    upgraded(&host);
    assert_eq!(panels_registered(&host).len(), 2);
}

fn stage(name: &str) -> store::progress::StageMark {
    store::progress::StageMark {
        name: name.into(),
        icon: None,
        color: None,
    }
}

fn set_stages(host: &MockHost, names: &[&str], at: u32) -> Result<(), Error> {
    let op = Op::SetStages {
        task: 1104,
        stages: names.iter().map(|name| stage(name)).collect(),
        at,
    };
    send(host, TECH, op)
}

fn stages(host: &MockHost) -> Option<Stages> {
    let Reply::Stages(stages) = ask(host, Query::Stages { task: 1104 }) else {
        panic!("a task's stages")
    };
    stages.and_then(|stages| stages.read())
}

fn progress(host: &MockHost) -> Option<store::progress::Progress> {
    let asked = store::progress::LinkProgress {
        paths: vec![vec!["1104".into()]],
        page: page(),
    };
    let Reply::LinkProgress(mut page) = ask(host, Query::LinkProgress(asked)) else {
        panic!("how far along a task is")
    };
    page.items.remove(0).1.and_then(|progress| progress.read())
}

#[test]
fn a_tasks_stages_are_named_reached_and_cleared_and_each_change_is_announced_and_no_step() {
    let host = host_numbered_from(1104);
    open(&host, "watched").unwrap();
    host.take_emitted();
    assert_eq!(stages(&host), None);
    let refused = send(&host, TECH, Op::ReachStage { task: 1104, at: 1 }).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
    let steps = task(&host, 1104).steps;
    set_stages(&host, &[" read ", "write"], 0).unwrap();
    let told = announced_at(&host);
    assert_eq!(told.len(), 1);
    assert_eq!(
        told[0].addresses,
        [ducklink::path(PROGRAM, &["1104"]).unwrap()]
    );
    assert_eq!(
        (told[0].by, told[0].settles, told[0].asks),
        (None, false, false)
    );
    let named = Stages {
        all: vec![stage("read"), stage("write")],
        at: 0,
    };
    assert_eq!(stages(&host), Some(named.clone()));
    send(&host, TECH, Op::ReachStage { task: 1104, at: 2 }).unwrap();
    assert_eq!(announced_at(&host).len(), 1);
    assert_eq!(stages(&host), Some(Stages { at: 2, ..named }));
    send(&host, TECH, Op::ReachStage { task: 1104, at: 2 }).unwrap();
    assert!(announced_at(&host).is_empty(), "nothing moved");
    let past = send(&host, TECH, Op::ReachStage { task: 1104, at: 3 }).unwrap_err();
    assert_eq!(past.code, ::program::code::INVALID_INPUT);
    let blank = set_stages(&host, &["read", " "], 0).unwrap_err();
    assert_eq!(blank.code, ::program::code::INVALID_INPUT);
    set_stages(&host, &[], 0).unwrap();
    assert_eq!(stages(&host), None);
    assert_eq!(task(&host, 1104).steps, steps);
}

#[test]
fn a_task_links_progress_is_its_words_and_stages_and_its_end_once_finished() {
    use store::progress::Tone;

    let host = host_numbered_from(1104);
    open(&host, "watched").unwrap();
    set_stages(&host, &["read", "write"], 1).unwrap();
    let now = Op::SetNow {
        task: 1104,
        now: "reading".into(),
    };
    host.take_emitted();
    send(&host, TECH, now).unwrap();
    assert_eq!(announced_at(&host).len(), 1, "its words moved");
    let shown = progress(&host).unwrap();
    assert_eq!((shown.title.as_str(), shown.who), ("watched", Some(TECH)));
    assert_eq!((shown.line.as_str(), shown.at), ("reading", 1));
    assert_eq!(shown.stages, [stage("read"), stage("write")]);
    assert_eq!((shown.running, shown.over), (None, None));
    let now = Op::SetNow {
        task: 1104,
        now: "**Asked** <@18> [when it ships](duck://example-0a1b2c3d/chat/lab/7).".into(),
    };
    send(&host, TECH, now).unwrap();
    assert_eq!(
        progress(&host).unwrap().line,
        "Asked @person 18 when it ships.",
        "a card outside the app shows the words alone"
    );
    let ends = |status| {
        let op = Op::SetStatus { task: 1104, status };
        send(&host, TECH, op).unwrap();
        let shown = progress(&host).unwrap();
        let over = shown.over.unwrap();
        (shown.at, over.word, over.tone)
    };
    assert_eq!(
        ends(Status::Cancelled),
        (1, "Cancelled".into(), Tone::Quiet)
    );
    assert_eq!(ends(Status::Done), (2, "Done".into(), Tone::Good));
    assert_eq!(
        stages(&host).unwrap().at,
        2,
        "done has every stage behind it"
    );
}
