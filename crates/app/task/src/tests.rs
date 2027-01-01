//! task over a MockHost, beside fakes of the messaging role, forge, crosspond and the subscriptions
//! role: numbering from params, a step per change, links kept as addresses and heard as their owners
//! name them, and a finished task closed to posts.
use ::program::implements::Called;
use ::program::{
    BlobId, Env, Error, HashKind, MessageId, MockHost, Outcome, Program, ProgramId, blob_id,
    carried_in, interface_code,
};
use std::sync::LazyLock;
use store::ends::{LinkEnds, WaitEnd};
use subscriber_trait::Announcement;
use subscriptions_trait::{Op as Subscribing, Place};

use messaging_trait::{Address, News, Notice, Post, Resource, Said};

use crate::*;

mod cleared;
mod decisions;
mod ends;
mod kept_open;
mod kept_to;
mod sized;
mod story;
mod two_writers;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const PAGE: &str = "duck://duckpond-725bcad1/@ducktape-industries/pages/1795920001";
pub(crate) const PAGE_TALK: &str = "duck://net-725bcad1/@ducktape-industries/conversations/%40ducktape-industries/pages/page/1795920001";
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
/// The program that keeps the conversations, in `MockHost`'s roles.
pub(crate) const TALKS: &str = "ducktape-industries/conversations";

fn roles_filling_no_workspace() -> abi::Roles {
    MockHost::roles_with(abi::role::CROSSPOND, "crosspond")
}

fn roles_filling_the_workspace() -> abi::Roles {
    roles_filling_no_workspace()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(hierarchy_trait::NAME.to_owned(), WORKSPACE.to_owned())])
        .collect()
}

fn env() -> Env {
    Env {
        time: 1_800_000_000_000,
        height: 77,
        roles: MockHost::roles_and(
            MockHost::roles_and(
                roles_filling_the_workspace(),
                notifications_trait::NAME,
                attribution::PROGRAM,
            ),
            subscriptions_trait::NAME,
            SUBSCRIPTIONS,
        ),
        ..MockHost::env(PROGRAM)
    }
}

fn general() -> messaging_trait::Resource {
    messaging_trait::Resource::new("ducktape-industries/chat", "room", "general")
}

fn general_renamed() -> messaging_trait::Resource {
    messaging_trait::Resource::new(CHAT_RENAMED, "room", "general")
}

fn at_block(id: &str) -> messaging_trait::Address {
    let block = messaging_trait::Part::new("block", id);
    messaging_trait::Address::at(the_page(), vec![block])
}

/// The place a link's words after its program name, and the message there: what whoever keeps the
/// conversations, a room or a page answers of its own.
fn named(program: &str, tail: &[&str]) -> Option<(Address, Option<u64>)> {
    if program == TALKS {
        let (at, seq) = messaging_trait::link::of(tail)?;
        let Some(seq) = seq else {
            return Some((at, None));
        };
        let its_reply = 6;
        let thread = if seq == its_reply { 3 } else { seq };
        return Some((Address::in_thread(at.resource, Some(thread)), Some(seq)));
    }
    match tail {
        [page, block, "comments"] => {
            let block = vec![messaging_trait::Part::new("block", block)];
            let page = Resource::new(program, "page", page);
            Some((Address::at(page, block), None))
        }
        [room, seq] => {
            let room = Resource::new(program, "room", room);
            Some((Address::of(room), seq.parse().ok()))
        }
        _ => None,
    }
}

fn head() -> String {
    "ab".repeat(20)
}

fn notice_once_sent(message_id: &str) -> Option<messaging_trait::Message> {
    let step: u64 = message_id.strip_prefix("task-1104-step-")?.parse().ok()?;
    let notice = Notice {
        kind: TASK.into(),
        group: "task-1104".into(),
        subject: "task view".into(),
        link: None,
        status: messaging_trait::Status::Note,
        detail: "new message".into(),
        concerns: vec![TECH],
    };
    Some(messaging_trait::Message {
        message_id: message_id.to_owned(),
        at: Address::of(resource(1104)),
        seq: 100 + step,
        author: ::program::Principal::Account(165),
        time: 0,
        blocks: vec![messaging_trait::Block::Notice(notice)],
        deleted: false,
        edited: false,
        replies: 0,
        client: None,
        place: Some(messaging_trait::Place {
            label: None,
            threads: false,
            closed: false,
            sealed: false,
        }),
    })
}

/// What `program` answers when it is asked by the `resource` trait what a link of its own names, or
/// by its own name in the workspace.
pub(crate) fn described(program: &str, asked: &[u8]) -> Result<Vec<u8>, Error> {
    use resource_trait::{Described, Query, Reply, What};
    let asked = Called::opened::<resource_trait::Op, Query>(asked);
    let Some(Query::Describe { what }) = asked else {
        return Err(::program::invalid(format!("this {program} only describes")));
    };
    let described = match what {
        What::Link { tail } => {
            let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
            named(program, &tail).map(|(at, seq)| Described {
                at,
                seq,
                label: None,
            })
        }
        What::Object { kind, id, .. } => {
            let is_a_room = kind == general().kind;
            is_a_room.then(|| Described {
                at: Address::of(Resource::new(program, &kind, &id)),
                seq: None,
                label: Some(messaging_trait::Label {
                    title: id.clone(),
                    path: vec![id],
                }),
            })
        }
        What::Item { .. } => None,
    };
    Ok(abi::encode(&Reply::Described(described)))
}

pub(crate) fn talks_answer(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    use messaging_trait::{Query, Reply};
    if let Some(asked) = Called::opened::<messaging_trait::Op, Query>(asked) {
        let reply = match asked {
            Query::Message { message_id, .. } => Reply::Message(notice_once_sent(&message_id)),
            Query::Messages {
                at,
                around: Some(seq),
                ..
            } => Reply::Messages(PageResponse {
                height: 77,
                items: question_said(at, seq).into_iter().collect(),
                next: None,
            }),
            asked => panic!("task reads a message by its id or its place: {asked:?}"),
        };
        return Ok(abi::encode(&reply));
    }
    if let Ok(conversations::Query::LinkEnds(ask)) = abi::decode(asked) {
        let by_an_act = ending(ask, Some(WaitEnd::AnAct));
        return Ok(abi::encode(&conversations::Reply::LinkEnds(by_an_act)));
    }
    described(TALKS, asked)
}

/// The words of the questions these tests ask in a task's conversation; what stands elsewhere is not read here.
fn question_said(at: Address, seq: u64) -> Option<messaging_trait::Message> {
    let lines: &[&str] = match (at.resource.kind.as_str(), seq) {
        (TASK, 4) => &[
            "For person 15: Shall I go ahead as drawn?",
            "The drawing is up.",
        ],
        (TASK, 5) => &["person 15: Shall I go ahead as drawn, and share it?"],
        (TASK, 6) => &["Please draw a choice for me"],
        (TASK, 7) => &["Have you read it?"],
        _ => return None,
    };
    let by = match seq {
        6 => ORTHORY,
        7 => REVIEWER,
        _ => TECH,
    };
    let said = lines.iter().copied().map(messaging_trait::Block::paragraph);
    Some(messaging_trait::Message {
        at,
        seq,
        blocks: said.collect(),
        ..messaging_trait::Message::by(::program::Principal::Account(by))
    })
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

pub(crate) const CROSSPOND: &str = "crosspond";

pub(crate) fn crosspond_answers(_: Env, _: &[u8]) -> Result<Vec<u8>, Error> {
    let mut genesis = [0u8; 32];
    genesis[..4].copy_from_slice(&[0x72, 0x5b, 0xca, 0xd1]);
    Ok(abi::encode(&crosspond_trait::Reply::Here(
        crosspond_trait::mock::home(genesis),
    )))
}

static CODES: LazyLock<Vec<(&str, BlobId, Vec<u8>)>> = LazyLock::new(|| {
    let codes = [
        (forge::PROGRAM, interface_code::<forge::Forge>()),
        (TALKS, interface_code::<conversations::Conversations>()),
        (ends::CHECKS, interface_code::<ends::Checks>()),
        (ends::OLDER, interface_code::<ends::Older>()),
    ];
    let coded = codes.map(|(program, body)| {
        let code = blob_id(HashKind::Sha256, "program", &body).unwrap();
        (program, code, body)
    });
    coded.into()
});

fn code_of(program: &str) -> (BlobId, &'static [u8]) {
    let runs = |name: &str| CODES.iter().find(|(coded, ..)| *coded == name);
    let (_, code, body) = runs(program).or_else(|| runs(ends::OLDER)).unwrap();
    (*code, body)
}

pub(crate) fn runs_programs(host: &MockHost) {
    let mut held = host.borrow_mut();
    held.siblings
        .insert("programs".into(), Box::new(programs_answers));
}

fn programs_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    let now = |asked: &str| match asked == "forge" {
        true => forge::PROGRAM.to_owned(),
        false => asked.to_owned(),
    };
    let reply = match abi::decode(asked) {
        Ok(programs_role::Query::Names { names, .. }) => {
            let holder = programs_role::Holder::Account(TECH);
            programs_role::mock::held(names, Some(holder))
        }
        Ok(programs_role::Query::Program(asked)) => {
            let program = now(&asked);
            let entry = Some(programs_role::Entry {
                code: code_of(&program).0,
                program,
                params: Vec::new(),
            });
            programs_role::Reply::Program { height: 77, entry }
        }
        Ok(programs_role::Query::Carries {
            programs, sections, ..
        }) => programs_role::mock::carries(programs, |program| {
            let (_, code) = code_of(&now(program));
            Some(carried_in(code, &sections))
        }),
        _ => {
            return Err(::program::invalid(
                "this programs answers Names, Program and Carries alone",
            ));
        }
    };
    Ok(abi::encode(&reply))
}

fn roster() -> identity_role::mock::Roster {
    let person = |number: u64| identity_role::Profile {
        number,
        name: format!("person {number}"),
        kind: identity_role::Kind::User,
    };
    let agent = |number: u64| identity_role::Profile {
        number,
        name: format!("agent {number}"),
        kind: identity_role::Kind::Program {
            manager: 17,
            category: identity_role::Category::Agent,
            standing: identity_role::Standing::Active,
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
    identity_role::mock::Roster::from(profiles)
}

fn identity_answers(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    identity_role::mock::identity_role(&roster(), asked)
}

fn nothing_kept(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(hierarchy_trait::mock::kept(request, |_| None))
}

fn hosted() -> MockHost {
    let host = MockHost::default();
    {
        let mut held = host.borrow_mut();
        let siblings = &mut held.siblings;
        siblings.insert(WORKSPACE.into(), Box::new(nothing_kept));
        siblings.insert(TALKS.into(), Box::new(talks_answer));
        for described_by_itself in [
            "ducktape-industries/chat",
            CHAT_RENAMED,
            "ducktape-industries/pages",
            "ducktape-industries/quickchat",
        ] {
            let answers = move |_: Env, asked: &[u8]| described(described_by_itself, asked);
            siblings.insert(described_by_itself.into(), Box::new(answers));
        }
        siblings.insert(forge::PROGRAM.into(), Box::new(forge_answers));
        siblings.insert(CROSSPOND.into(), Box::new(crosspond_answers));
        siblings.insert(
            MockHost::role(abi::role::IDENTITY),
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

/// What task told whoever keeps the conversations.
fn told_the_talks(host: &MockHost) -> Vec<messaging_trait::Op> {
    let opened = |payload: Vec<u8>| Called::opened::<messaging_trait::Op, _>(&payload);
    let told = sent_to(host, TALKS).into_iter();
    told.map(|payload| opened(payload).expect("task tells it by its trait"))
        .collect()
}

fn retells(id: TaskId) -> messaging_trait::Op {
    messaging_trait::Op::Changed {
        resource: resource(id),
        news: News::Access,
    }
}

fn posting(host: &MockHost, id: TaskId) -> resource_trait::Posting {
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
fn init_says_that_task_keeps_links_and_hears_every_tasks_own_conversation() {
    let host = hosted();
    host.attempt(|| Task::init(&host.exec(env()), &[])).unwrap();
    let mut told = Vec::new();
    let mut heard = Vec::new();
    for emitted in host.take_emitted() {
        let payload = &emitted.message.payload;
        told.extend(Called::opened::<messaging_trait::Op, messaging_trait::Op>(
            payload,
        ));
        if let Some(Subscribing::Subscribe { at, .. }) = subscribing(payload) {
            heard.push(at);
        }
    }
    assert_eq!(told, [messaging_trait::Op::KeepsLinks { keeps: true }]);
    let own = messaging_trait::link::path(&Address::of(resource(0)), None);
    let above = own[..own.len() - 1].to_vec();
    assert_eq!(heard, [Place::at_role::<messaging_trait::Op>(above)]);
}

fn threads(host: &MockHost, id: TaskId) -> bool {
    let access = crate::discussed::access(&host.query(env()), TASK, &id.to_string());
    access.unwrap().expect("anyone may talk about it").threads
}

#[test]
fn a_tasks_conversation_has_no_threads_until_the_holder_of_tasks_name_turns_them_on() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    assert!(!threads(&host, id));
    assert!(send(&host, ORTHORY, Op::SetThreads { on: true }).is_err());
    assert!(!threads(&host, id));
    send(&host, TECH, Op::SetThreads { on: true }).unwrap();
    assert!(threads(&host, id));
}

#[test]
fn the_owner_hears_all_of_its_conversation() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, PAGE);
    let asked = |id: &str| Query::Hearing {
        kind: TASK.into(),
        id: id.into(),
    };
    match ask(&host, asked(&id.to_string())) {
        Reply::Hearing(Some(hearing)) => {
            assert_eq!(hearing.owner, Some(TECH));
            assert_eq!(hearing.level, resource_trait::Level::All);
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
    let followers: Vec<u64> = (told_the_talks(&host).into_iter())
        .filter_map(|told| match told {
            messaging_trait::Op::Changed {
                resource,
                news: News::Joined(account),
            } if resource == crate::resource(1104) => Some(account),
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
#[allow(deprecated)]
fn a_hand_over_is_refused_saying_what_moves_a_conversation_and_who_owns_the_task() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    host.take_emitted();
    let before = task(&host, 1104);
    let hand = Op::Hand {
        task: 1104,
        owner: TECH,
        conversation: 4666,
    };
    let refused = send(&host, TECH, hand).unwrap_err();
    for named in ["harness bind", "assign", "task 1104"] {
        assert!(refused.message.contains(named), "{}", refused.message);
    }
    assert_eq!(task(&host, 1104), before);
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
    let identity = MockHost::role(abi::role::IDENTITY);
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
fn finishing_closes_posting_and_reopening_opens_it() {
    let host = host_numbered_from(1104);
    open(&host, "t").unwrap();
    host.take_emitted();
    let status = |status| Op::SetStatus { task: 1104, status };
    send(&host, TECH, status(Status::Active)).unwrap();
    assert!(!told_the_talks(&host).contains(&retells(1104)));
    assert_eq!(posting(&host, 1104), resource_trait::Posting::Anyone);

    send(&host, TECH, status(Status::Done)).unwrap();
    assert!(told_the_talks(&host).contains(&retells(1104)));
    assert_eq!(posting(&host, 1104), resource_trait::Posting::Closed);
    let finished = task(&host, 1104).finished.unwrap();

    send(&host, TECH, status(Status::Cancelled)).unwrap();
    assert!(!told_the_talks(&host).contains(&retells(1104)));
    assert_eq!(task(&host, 1104).finished, Some(finished));

    send(&host, TECH, status(Status::Active)).unwrap();
    assert!(told_the_talks(&host).contains(&retells(1104)));
    assert_eq!(posting(&host, 1104), resource_trait::Posting::Anyone);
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
    let told = || told_the_talks(&host);
    let notice_and_retell = |told: &[messaging_trait::Op]| {
        let notified = told
            .iter()
            .position(|op| matches!(op, messaging_trait::Op::Post(_)));
        let retold = told.iter().position(|op| *op == retells(id));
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
    let told_of_it = noticed(finishing[notified].clone()).expect("a notice");
    assert_eq!(told_of_it.0.concerns, [17]);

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
fn unfinished_answers_what_is_todo_active_or_waiting_newest_first_across_pages() {
    let host = host_numbered_from(1104);
    for title in ["a", "b", "c", "d", "e", "f"] {
        open(&host, title).unwrap();
    }
    let moves = [
        (1104, Status::Waiting),
        (1105, Status::Done),
        (1106, Status::Active),
        (1108, Status::Cancelled),
        (1109, Status::Waiting),
    ];
    for (task, status) in moves {
        send(&host, TECH, Op::SetStatus { task, status }).unwrap();
    }
    assert_eq!(
        ids(ask(&host, Query::Unfinished { page: page() })),
        [1109, 1107, 1106, 1104]
    );
    let mut paged = Vec::new();
    let mut after = None;
    loop {
        let limit = Some(1);
        let Reply::Tasks(tasks) = ask(
            &host,
            Query::Unfinished {
                page: PageRequest { after, limit },
            },
        ) else {
            panic!("unfinished answers tasks");
        };
        paged.extend(tasks.items.iter().map(|task| task.id));
        after = tasks.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(paged, [1109, 1107, 1106, 1104]);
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

/// The notice a post is, and the words under it.
fn noticed(told: messaging_trait::Op) -> Option<(Notice, Option<String>)> {
    match told {
        messaging_trait::Op::Post(Post {
            at,
            said: Said::Notice { notice, text, .. },
            ..
        }) if at.resource.kind == TASK => Some((notice, text)),
        _ => None,
    }
}

fn told_owner(host: &MockHost) -> Vec<Notice> {
    let told = told_the_talks(host).into_iter();
    told.filter_map(noticed).map(|(notice, _)| notice).collect()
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

fn spoken(at: messaging_trait::Resource, thread: Option<u64>) -> String {
    spoken_in(&messaging_trait::Address::of(at), thread)
}

fn spoken_in(at: &messaging_trait::Address, thread: Option<u64>) -> String {
    let tail = messaging_trait::link::path(at, thread);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(TALKS, &tail).unwrap()
}

/// The key LISTENED keeps what is said there under, whichever program keeps the conversations.
fn talk_key(at: &messaging_trait::Address) -> String {
    let tail = messaging_trait::link::path(at, None);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    format!(":{}", ducklink::path(messaging_trait::NAME, &tail).unwrap())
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

fn posted(at: messaging_trait::Resource, thread: Option<u64>, by: u64) -> Announcement {
    activity(&spoken(at, thread), messaging_trait::POSTED_KIND, Some(by))
}

fn posted_in(at: &messaging_trait::Address, by: u64) -> Announcement {
    activity(&spoken_in(at, None), messaging_trait::POSTED_KIND, Some(by))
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

/// Who was given the turn, and the notices that gave nobody one.
fn woke(host: &MockHost) -> (Vec<u64>, Vec<Notice>) {
    let mut given = Vec::new();
    let mut notices = Vec::new();
    for (notice, text) in told_the_talks(host).into_iter().filter_map(noticed) {
        let words = text.map(|text| messaging_trait::parse_message(&text));
        let words = words.unwrap_or_default();
        let before = given.len();
        given.extend(messaging_trait::mentioned(&words));
        if given.len() == before {
            notices.push(notice);
        }
    }
    (given, notices)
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

fn subscriptions_sent(host: &MockHost) -> Vec<(bool, String)> {
    let mut sent = Vec::new();
    for payload in sent_to(host, SUBSCRIPTIONS) {
        match subscribing(&payload) {
            Some(Subscribing::Subscribe {
                at: Place::Address(address),
                ..
            }) => sent.push((true, address)),
            Some(Subscribing::Unsubscribe {
                at: Place::Address(address),
            }) => sent.push((false, address)),
            _ => {}
        }
    }
    sent
}

fn subscribing(payload: &[u8]) -> Option<Subscribing> {
    Called::opened::<Subscribing, _>(payload)
}

fn announced_at(host: &MockHost) -> Vec<subscriptions_trait::Announced> {
    let mut said = Vec::new();
    for payload in sent_to(host, SUBSCRIPTIONS) {
        if let Some(Subscribing::Announce { announced, .. }) = subscribing(&payload) {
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

fn told_agents(host: &MockHost) -> Vec<Vec<u64>> {
    let notices = told_owner(host).into_iter();
    notices.map(|notice| notice.concerns).collect()
}

/// The work comes to its owner as an assignment the notifications role is told of, which must stand
/// before the notice that says so: whoever runs the agent binds its conversation by it.
#[test]
fn an_agent_is_reported_as_the_tasks_owner_before_it_is_told() {
    let host = host_numbered_from(1104);
    let opened = Op::Open {
        title: "t".into(),
        owner: Some(TECH),
        requester: Some(ORTHORY),
        now: String::new(),
        links: Vec::new(),
        brief: String::new(),
    };
    let assign = |owner| Op::Assign { task: 1104, owner };
    let changes = [
        (ORTHORY, opened, vec![TECH]),
        (ORTHORY, assign(Some(17)), vec![17, TECH]),
        (TECH, assign(Some(TECH)), vec![TECH, 17]),
    ];
    for (by, op, concerns) in changes {
        let said = format!("{op:?}");
        send(&host, by, op).unwrap();
        let emitted = host.borrow().emissions.clone();
        let told = emitted.iter().position(|sent| {
            let told = Called::opened::<messaging_trait::Op, _>(&sent.payload);
            told.and_then(noticed).is_some()
        });
        let mut reported = emitted.iter();
        let reported = reported.position(|sent| sent.target == attribution::PROGRAM);
        assert!(reported.is_some() && reported < told, "{said}");
        assert_eq!(told_agents(&host), [concerns], "{said}");
    }
}

#[test]
fn an_agent_that_gives_itself_a_task_is_told() {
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
    assert_eq!(told_agents(&host), [[TECH]]);

    let note = Op::Note {
        task: 1104,
        text: "on it".into(),
    };
    send(&host, TECH, note).unwrap();
    let noted = told_agents(&host);
    assert!(
        noted.is_empty(),
        "its other own steps tell it nothing: {noted:?}"
    );

    let assign = |owner| Op::Assign { task: 1104, owner };
    send(&host, TECH, assign(None)).unwrap();
    told_agents(&host);
    send(&host, TECH, assign(Some(TECH))).unwrap();
    assert_eq!(told_agents(&host), [[TECH]]);

    let status = |status| Op::SetStatus { task: 1104, status };
    send(&host, TECH, status(Status::Done)).unwrap();
    let finished = told_agents(&host);
    assert!(
        finished.is_empty(),
        "a person hears no status change: {finished:?}"
    );
    send(&host, TECH, status(Status::Active)).unwrap();
    assert_eq!(told_agents(&host), [[TECH]], "reopening gives it back");
    send(&host, TECH, status(Status::Waiting)).unwrap();
    let waiting = told_agents(&host);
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
fn an_ask_at_a_linked_change_is_a_step_that_gives_the_agent_owner_the_turn() {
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
    assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    assert_eq!(task(&host, id).status, Status::Waiting);
    announce(&host, merged(TECH)).unwrap();
    assert_eq!(woke(&host).0, [TECH]);
    assert_eq!(wait_state(&host, id), None);
    assert_eq!(task(&host, id).status, Status::Active);
    assert_eq!(last(&host, id), What::Status(Status::Active));
}

/// Its owner is an agent nobody runs any more.
fn suspends_the_owner(host: &MockHost) {
    let mut roster = roster();
    let owner = roster
        .profiles
        .get_mut(&TECH)
        .expect("the owner has a face");
    let identity_role::Kind::Program { standing, .. } = &mut owner.kind else {
        panic!("the owner is an agent");
    };
    *standing = identity_role::Standing::Suspended;
    let answers = move |_: Env, asked: &[u8]| identity_role::mock::identity_role(&roster, asked);
    let identity = MockHost::role(abi::role::IDENTITY);
    (host.borrow_mut().siblings).insert(identity, Box::new(answers));
}

#[test]
fn a_wait_whose_owner_is_not_at_work_stays_unwoken_with_a_step_saying_why() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    await_on(&host, id, CHANGE, None).unwrap();
    suspends_the_owner(&host);
    announce(&host, merged(REVIEWER)).unwrap();
    assert!(woke(&host).0.is_empty());
    assert_eq!(wait_state(&host, id), Some(WaitState::Unwoken));
    assert_eq!(task(&host, id).status, Status::Waiting);
    let refusal = format!("account {TECH} is no agent at work: it is Suspended");
    let said = What::Happened {
        link: None,
        happened: Happened::Untold { refusal },
    };
    assert_eq!(last(&host, id), said);
    announce(&host, merged(REVIEWER)).unwrap();
    assert_eq!(wait_state(&host, id), Some(WaitState::Unwoken));
}

fn told_in_words(host: &MockHost) -> String {
    let told = told_the_talks(host).into_iter().filter_map(noticed);
    let words: Vec<String> = told.filter_map(|(_, text)| text).collect();
    match <[String; 1]>::try_from(words) {
        Ok([words]) => words,
        Err(other) => panic!("the owner is told once: {other:?}"),
    }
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
    await_also(&host, id, MESSAGE, Some(REVIEWER));
    let standing = |link: &str| (link.to_owned(), WaitState::Waiting);
    assert_eq!(waited_on(&host, id), [standing(CHANGE), standing(MESSAGE)]);
    let awaiting = || Query::AwaitedBy {
        account: REVIEWER,
        page: page(),
    };
    assert_eq!(ids(ask(&host, awaiting())), [id]);
    host.take_emitted();
    announce(&host, merged(REVIEWER)).unwrap();
    let told = told_in_words(&host);
    let left = format!("which ended its wait there; it still waits on {MESSAGE}");
    assert!(told.ends_with(&left), "{told}");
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
    await_on(&host, id, MESSAGE, Some(REVIEWER)).unwrap();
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
    await_also(&host, id, MESSAGE, Some(REVIEWER));
    suspends_the_owner(&host);
    announce(&host, merged(REVIEWER)).unwrap();
    let unwoken = (CHANGE.to_owned(), WaitState::Unwoken);
    let standing = (MESSAGE.to_owned(), WaitState::Waiting);
    assert_eq!(waited_on(&host, id), [standing.clone(), unwoken]);
    await_also(&host, id, OTHER_CHANGE, None);
    let other = (OTHER_CHANGE.to_owned(), WaitState::Waiting);
    assert_eq!(waited_on(&host, id), [standing, other]);
}

#[test]
fn a_wait_on_an_agents_reply_is_listed_for_them_and_their_own_post_there_tells_the_owner() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, MESSAGE);
    await_on(&host, id, MESSAGE, Some(REVIEWER)).unwrap();
    let awaiting = || Query::AwaitedBy {
        account: REVIEWER,
        page: page(),
    };
    assert_eq!(ids(ask(&host, awaiting())), [id]);
    host.take_emitted();
    announce(&host, posted(general(), Some(3), 18)).unwrap();
    assert_eq!(task(&host, id).status, Status::Waiting);
    assert!(quiet(&host), "someone else's post ends no wait");
    announce(&host, posted(general(), Some(3), REVIEWER)).unwrap();
    assert_eq!(woke(&host).0, [TECH]);
    assert_eq!(wait_state(&host, id), None);
    assert_eq!(task(&host, id).status, Status::Active);
    host.take_emitted();
    announce(&host, posted(general(), Some(3), REVIEWER)).unwrap();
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
        await_on(&host, id, &link, Some(REVIEWER)).unwrap();
        assert_eq!(
            linked(&host, id),
            [CHANGE],
            "a task links no part of itself"
        );
        host.take_emitted();
        let elsewhere = [
            posted(resource(id), Some(5), 18),
            posted(general(), None, REVIEWER),
        ];
        for post in elsewhere {
            announce(&host, post).unwrap();
            assert_eq!(wait_state(&host, id), Some(WaitState::Waiting), "{link}");
        }
        host.take_emitted();
        announce(&host, posted(resource(id), Some(5), REVIEWER)).unwrap();
        assert_eq!(woke(&host).0, [TECH], "{link}");
        assert_eq!(wait_state(&host, id), None, "{link}");
        assert_eq!(task(&host, id).status, Status::Active);
    }
}

#[test]
fn a_question_a_message_elsewhere_asks_is_answered_in_the_task_too_and_no_other_wait_is() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, CHANGE);
    await_on(&host, id, CHANGE, Some(REVIEWER)).unwrap();
    await_also(&host, id, BLOCK_TALK, Some(REVIEWER));
    await_also(&host, id, MESSAGE, Some(REVIEWER));
    let hold = Op::Hold {
        task: id,
        link: NEXT_MESSAGE.into(),
        until: REVIEWER,
    };
    send(&host, TECH, hold).unwrap();
    let standing = |link: &str| (link.to_owned(), WaitState::Waiting);
    let to_be_done_there = [CHANGE, BLOCK_TALK].map(standing);
    host.take_emitted();
    announce(&host, posted(resource(id), None, 18)).unwrap();
    assert!(quiet(&host), "someone else's word answers nothing");
    assert_eq!(waited_on(&host, id).len(), 4);
    announce(&host, posted(resource(id), None, REVIEWER)).unwrap();
    let told = told_in_words(&host);
    let which = format!("(the question at {MESSAGE}); it still waits on {CHANGE}");
    assert!(told.contains(&which), "{told}");
    let left = [&to_be_done_there[..], &[standing(NEXT_MESSAGE)]].concat();
    assert_eq!(waited_on(&host, id), left);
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
        assert_eq!(wait_state(&host, id), None);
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
fn a_wait_ends_on_a_post_at_whichever_program_keeps_the_conversations_by_then() {
    const LATER: &str = "acme/talks";
    let host = host_numbered_from(1104);
    let id = open_linking(&host, BLOCK_TALK);
    await_on(&host, id, BLOCK_TALK, Some(ORTHORY)).unwrap();
    let tail = messaging_trait::link::path(&at_block("5"), None);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    let answer = Announcement {
        addresses: vec![ducklink::path(LATER, &tail).unwrap()],
        ..posted_in(&at_block("5"), ORTHORY)
    };
    announce(&host, answer.clone()).unwrap();
    assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    let roles = MockHost::roles_and(env().roles, messaging_trait::NAME, LATER);
    let given = Env { roles, ..env() }.from_program(SUBSCRIPTIONS, Some(9));
    let heard = Op::Announced(answer);
    host.attempt(|| Task::execute(&host.exec(given), heard))
        .unwrap();
    assert_eq!(wait_state(&host, id), None);
}

#[test]
fn the_walk_leaves_what_a_links_place_no_longer_names_and_a_standing_wait_goes_on() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, BLOCK_TALK);
    await_on(&host, id, BLOCK_TALK, Some(ORTHORY)).unwrap();
    let whole_page = spoken(the_page(), None);
    let block = talk_key(&at_block("5"));
    host.attempt(|| {
        let ctx = host.exec(env());
        let by_the_link = |path: &str| (path.to_owned(), id, BLOCK_TALK.to_owned());
        crate::state::LISTENED.remove(&ctx, &by_the_link(&block));
        crate::state::LISTENED.insert(&ctx, &by_the_link(&whole_page));
        Ok(())
    })
    .unwrap();
    host.take_emitted();
    let mut after = hear(&host, None);
    while after.is_some() {
        after = hear(&host, after);
    }
    crate::heard::leave_a_page_no_link_names(&host.exec(env()), &page()).unwrap();
    let sent = sent_to(&host, SUBSCRIPTIONS).into_iter();
    let subscribed: Vec<_> = sent.map(|sent| subscribing(&sent).unwrap()).collect();
    let tail = messaging_trait::link::path(&at_block("5"), None);
    let block = Place::at_role::<messaging_trait::Op>(tail);
    let heard = subscribed
        .iter()
        .any(|op| matches!(op, Subscribing::Subscribe { at, .. } if *at == block));
    assert!(heard, "the block is listened at");
    let left = Subscribing::Unsubscribe {
        at: whole_page.into(),
    };
    assert_eq!(subscribed.last(), Some(&left));
    announce(&host, posted_in(&at_block("6"), ORTHORY)).unwrap();
    assert_eq!(wait_state(&host, id), Some(WaitState::Waiting));
    announce(&host, posted_in(&at_block("5"), ORTHORY)).unwrap();
    assert_eq!(wait_state(&host, id), None);
}

#[test]
fn an_upgrade_leaves_what_a_links_place_no_longer_names() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, BLOCK_TALK);
    let by_the_link = |path: String| (path, id, BLOCK_TALK.to_owned());
    let whole_page = by_the_link(spoken(the_page(), None));
    let block = by_the_link(talk_key(&at_block("5")));
    let ctx = host.exec(env());
    crate::state::LISTENED.remove(&ctx, &block);
    crate::state::LISTENED.insert(&ctx, &whole_page);
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    let listened = crate::state::LISTENED.all(&host.exec(env())).unwrap();
    assert!(listened.contains(&block), "the block is listened at");
    assert!(!listened.contains(&whole_page), "the whole page is let go");
}

#[test]
fn a_place_two_links_of_a_task_name_stays_taken_in_until_the_last_of_them_goes() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, BLOCK_TALK);
    let link = Op::Link {
        task: id,
        link: BLOCK.into(),
    };
    send(&host, TECH, link).unwrap();
    let block = at_block("5");
    assert_eq!(taking_in(&host, &block), [id]);
    let unlink = |link: &str| {
        let op = Op::Unlink {
            task: id,
            link: link.into(),
        };
        send(&host, TECH, op).unwrap();
        taking_in(&host, &block)
    };
    assert_eq!(unlink(BLOCK_TALK), [id]);
    assert!(unlink(BLOCK).is_empty());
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
    suspends_the_owner(&host);
    announce(&host, merged(REVIEWER)).unwrap();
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
    await_on(&host, on_a_reply, MESSAGE, Some(REVIEWER)).unwrap();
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
        (on_a_reply, MESSAGE, Some(REVIEWER)),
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
        |page: &str| messaging_trait::Resource::new("ducktape-industries/pages", "page", page);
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
fn an_upgrade_subscribes_links_kept_before() {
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
    assert_eq!(subscriptions_sent(&host), [(true, address_of(CHANGE))]);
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

fn attributed(host: &MockHost) -> Vec<notifications_trait::Report> {
    sent_to(host, attribution::PROGRAM)
        .iter()
        .filter_map(|payload| Called::opened::<notifications_trait::Op, _>(payload))
        .flat_map(notifications_trait::Op::reported)
        .collect()
}

fn held(update: &notifications_trait::Report) -> Vec<(u64, attribution::Reason)> {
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
    let quiet = Some(notifications_trait::Strength::Quiet);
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

#[test]
fn the_walk_reports_each_open_task_once_as_the_program() {
    let host = host_numbered_from(1);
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
    let reported: Vec<notifications_trait::Report> = emitted
        .iter()
        .filter_map(|sent| Called::opened::<notifications_trait::Op, _>(&sent.message.payload))
        .flat_map(notifications_trait::Op::reported)
        .collect();
    let ids: Vec<&str> = reported.iter().map(|update| update.object.id()).collect();
    assert_eq!(ids, ["2", "1", "4"], "finished tasks are not reported");
    let requester = attribution::Reason::Defined(REQUESTER.into());
    for update in &reported {
        assert_eq!(
            update.actor,
            attribution::Actor::Program(ProgramId::from(PROGRAM))
        );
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

/// The tasks that take what is said at a place for said to them.
fn taking_in(host: &MockHost, at: &Address) -> Vec<TaskId> {
    let asked = std::slice::from_ref(at);
    let taken = crate::heard::taken_in(&host.query(env()), asked).unwrap();
    let by = taken.into_iter().map(|(place, by)| {
        assert_eq!(place, *at);
        by.id.parse().expect("a task by its number")
    });
    by.collect()
}

fn the_page() -> messaging_trait::Resource {
    messaging_trait::Resource::new("ducktape-industries/pages", "page", "1795920001")
}

#[test]
fn a_task_takes_in_the_places_it_links_until_it_unlinks_them_or_finishes() {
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
    let page = Address::of(the_page());
    let thread = Address::in_thread(general(), Some(3));
    let taking_in = |at: &Address| taking_in(&host, at);
    assert_eq!(taking_in(&page), [1104]);
    assert_eq!(taking_in(&thread), [1104]);
    let elsewhere = [Address::of(general()), Address::of(resource(1105))];
    for at in &elsewhere {
        assert!(taking_in(at).is_empty(), "{at:?}");
    }
    let unlink = Op::Unlink {
        task: 1104,
        link: MESSAGE.into(),
    };
    send(&host, TECH, unlink).unwrap();
    assert!(taking_in(&thread).is_empty());
    let status = |status| Op::SetStatus { task: 1104, status };
    send(&host, TECH, status(Status::Done)).unwrap();
    assert!(taking_in(&page).is_empty());
    send(&host, TECH, status(Status::Active)).unwrap();
    assert_eq!(taking_in(&page), [1104]);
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
        for told in told_the_talks(&host) {
            match told {
                messaging_trait::Op::Delete { message_id } => deleted.push(message_id),
                other => panic!("a withdrawing walk sends Delete alone: {other:?}"),
            }
        }
        if after.is_none() {
            break;
        }
    }
    let notice_of = |step: u64| format!("task-{id}-step-{step}");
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
    let ops: Vec<hierarchy_trait::Op> = (told.iter())
        .map(|told| hierarchy_trait::mock::told(&told.message.payload))
        .collect();
    assert_eq!(
        ops,
        [registered_under(1590, ASKED_IN)],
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

const EVERY: resource_trait::Between = resource_trait::Between {
    from: 0,
    before: None,
};

fn linking_page(
    host: &MockHost,
    room: messaging_trait::Resource,
    between: &[resource_trait::Between],
    page: PageRequest,
) -> crate::PageRows<abi::open::Open<resource_trait::Linking>> {
    let asked = Query::Linking {
        at: messaging_trait::Address::of(room),
        between: between.to_vec(),
        page,
    };
    let Reply::Linking(told) = ask(host, asked) else {
        panic!("Linking answers what links the messages asked about");
    };
    told
}

fn read_open(one: abi::open::Open<resource_trait::Linking>) -> (u64, u64, String) {
    let one = one.read().unwrap();
    (one.root, one.seq, one.link)
}

fn told_between(
    host: &MockHost,
    room: messaging_trait::Resource,
    between: &[resource_trait::Between],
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
    assert_eq!(
        told_the_workspace(&host),
        [registered_under(1590, ITS_ROOM)]
    );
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
fn a_task_asked_for_in_a_direct_room_links_the_message_and_names_the_room() {
    let host = host_numbered_from(1590);
    let asked_by = "@ducktape-industries/chat/dm-15-21/4";
    send(&host, ORTHORY, open_under(asked_by)).unwrap();
    let the_room = "@ducktape-industries/chat/dm-15-21";
    assert_eq!(
        told_the_workspace(&host),
        [registered_under(1590, the_room)]
    );
    assert_eq!(linked(&host, 1590), [DIRECT_MESSAGE]);
}

#[test]
fn a_task_asked_for_in_a_quickchat_links_the_message_and_names_whose_place_it_is() {
    let host = host_numbered_from(1590);
    let asked_by =
        "@ducktape-industries/conversations/%40ducktape-industries/quickchat/quickchat/12/3";
    send(&host, ORTHORY, open_under(asked_by)).unwrap();
    let its_program = "@ducktape-industries/quickchat";
    assert_eq!(
        told_the_workspace(&host),
        [registered_under(1590, its_program)]
    );
    let the_message = format!("duck://net-725bcad1/{asked_by}");
    assert_eq!(linked(&host, 1590), [the_message]);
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

fn rename_the_rooms_program(host: &MockHost) {
    let before = general().program;
    let describes = |_: Env, asked: &[u8]| described(CHAT_RENAMED, asked);
    let named = before.clone();
    let follows = move |env: Env, asked: &[u8]| {
        let now = |asked: ProgramId| match asked == named {
            true => CHAT_RENAMED.to_owned(),
            false => asked,
        };
        let asked = match abi::decode(asked).unwrap() {
            programs_role::Query::Program(asked) => programs_role::Query::Program(now(asked)),
            programs_role::Query::Carries {
                programs,
                sections,
                page,
            } => programs_role::Query::Carries {
                programs: programs.into_iter().map(now).collect(),
                sections,
                page,
            },
            other => other,
        };
        programs_answers(env, &abi::encode(&asked))
    };
    {
        let mut held = host.borrow_mut();
        held.siblings.insert(before.clone(), Box::new(describes));
        (held.siblings).insert("programs".into(), Box::new(follows));
    }
    <Task as Program>::renamed(&host.exec(env()), &before, CHAT_RENAMED).unwrap();
}

#[test]
fn a_wait_on_a_message_ends_on_an_answer_after_a_rename_of_the_rooms_program() {
    let host = host_numbered_from(1104);
    let id = open_linking(&host, MESSAGE);
    await_on(&host, id, MESSAGE, Some(REVIEWER)).unwrap();
    host.take_emitted();
    rename_the_rooms_program(&host);
    while !moves::are_done(&host.exec(env()), crate::upgrade::MOVES).unwrap() {
        send(&host, TECH, Op::CarryOn).unwrap();
    }
    let sent = subscriptions_sent(&host);
    assert_eq!(sent, [(true, address_of(RENAMED_MESSAGE))]);
    let hears = |room: Resource| {
        let thread = Address::in_thread(room, Some(3));
        let taken = crate::heard::taken_in(&host.query(env()), &[thread]).unwrap();
        !taken.is_empty()
    };
    assert!(hears(general_renamed()));
    assert!(!hears(general()), "the name it had is let go");
    announce(&host, posted(general_renamed(), Some(3), REVIEWER)).unwrap();
    assert_eq!(wait_state(&host, id), None);
}

#[test]
fn a_rename_stands_though_the_scheduler_books_no_run_for_its_walks() {
    let host = host_numbered_from(1104);
    open_linking(&host, MESSAGE);
    host.take_emissions();
    rename_the_rooms_program(&host);
    let scheduler = MockHost::role(abi::role::SCHEDULER);
    let sent = host.take_emissions().into_iter();
    let booked: Vec<_> = sent.filter(|sent| sent.target == scheduler).collect();
    assert_eq!(booked.len(), 1);
    assert!(booked[0].reply, "a refusal comes to task's reply");
    let refused_by = |program: &str| {
        let ctx = host.exec(env().from_program(program, None));
        let asked = MessageId {
            program: PROGRAM.into(),
            seq: 1,
        };
        let refused = Outcome::Rejected(::program::invalid("not now"));
        <Task as Program>::reply(&ctx, &asked, &refused)
    };
    assert_eq!(refused_by(&scheduler), Ok(()));
    let of_an_announcement = refused_by(SUBSCRIPTIONS);
    assert!(of_an_announcement.is_err(), "it undoes the op it is of");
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
    let one = resource_trait::Between::one;
    let before = |before: u64| resource_trait::Between {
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
    let id = open_linking(&host, MESSAGE);
    let ctx = host.exec(env());
    crate::said::forget(&ctx, id, MESSAGE).unwrap();
    let room = messaging_trait::Resource::new("chat", "room", "general");
    let place = (messaging_trait::Address::of(room).root_key(), 3);
    let link = MESSAGE.to_owned();
    let row = (place.clone(), 3, id, link.clone());
    crate::state::LINKING.insert(&ctx, &row);
    crate::state::MESSAGES_LINKED.put(&ctx, &(id, link), &(place, 3));
    assert!(linking(&host).is_empty());
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    assert_eq!(linking(&host), [shown(id)]);
    assert!(!crate::state::LINKING.has(&host.query(env()), &row));
}

fn registered_under(task: u32, under: &str) -> hierarchy_trait::Op {
    let made = vec![hierarchy_trait::Made {
        address: format!("@ducktape-industries/task/{task}"),
        members: Vec::new(),
        under: Some(under.into()),
        by: None,
    }];
    hierarchy_trait::Op::Made(made)
}

#[test]
fn a_task_opened_with_no_parent_is_registered_with_who_opens_it() {
    let host = host_numbered_from(1590);
    open(&host, "no parent").unwrap();
    let hierarchy_trait::Op::Made(mut made) = registered(&[1590]) else {
        panic!("registered tells what was made");
    };
    made[0].by = Some(ORTHORY);
    assert_eq!(told_the_workspace(&host), [hierarchy_trait::Op::Made(made)]);
}

#[test]
fn work_another_program_opens_stands_at_the_top_as_what_anyone_makes_does() {
    let host = host_numbered_from(1590);
    let work = tasks_trait::Work {
        title: "A paid order is sent within 20 minutes".into(),
        brief: "It broke, for the 1st time.".into(),
        links: vec![PAGE.into()],
        owner: Some(TECH),
    };
    let env = env().from_program("acme/shop", Some(9));
    let opened = || <Task as tasks_trait::Tasks>::open(&host.exec(env), work);
    assert_eq!(host.attempt(opened).unwrap(), 1590);
    let hierarchy_trait::Op::Made(mut made) = registered(&[1590]) else {
        panic!("registered tells what was made");
    };
    made[0].by = Some(9);
    assert_eq!(told_the_workspace(&host), [hierarchy_trait::Op::Made(made)]);
}

#[test]
fn a_task_is_told_of_again_as_it_finishes_and_as_it_opens_again_and_at_no_other_step() {
    let host = host_numbered_from(1590);
    open(&host, "one").unwrap();
    told_the_workspace(&host);
    for (status, times) in [
        (Status::Active, 0),
        (Status::Done, 1),
        (Status::Cancelled, 0),
        (Status::Todo, 1),
    ] {
        send(&host, TECH, Op::SetStatus { task: 1590, status }).unwrap();
        let told = vec![registered(&[1590]); times];
        assert_eq!(told_the_workspace(&host), told, "{status:?}");
    }
}

fn registered(tasks: &[u32]) -> hierarchy_trait::Op {
    let made = (tasks.iter())
        .map(|task| hierarchy_trait::Made {
            address: format!("@ducktape-industries/task/{task}"),
            members: Vec::new(),
            under: None,
            by: None,
        })
        .collect();
    hierarchy_trait::Op::Made(made)
}

fn told_the_workspace(host: &MockHost) -> Vec<hierarchy_trait::Op> {
    (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == WORKSPACE)
        .map(|emitted| hierarchy_trait::mock::told(&emitted.message.payload))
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
fn the_tasks_opened_before_are_registered_a_page_at_a_time() {
    let host = host_numbered_from(1590);
    for title in ["one", "two", "three"] {
        open(&host, title).unwrap();
    }
    told_the_workspace(&host);
    let next = register_existing(&host, None);
    assert!(next.is_some());
    assert_eq!(told_the_workspace(&host), [registered(&[1590, 1591])]);
    assert_eq!(register_existing(&host, next), None);
    assert_eq!(told_the_workspace(&host), [registered(&[1592])]);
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
    assert_eq!(told_the_workspace(&host), Vec::<hierarchy_trait::Op>::new());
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
    await_on(&host, id, CHANGE, Some(ORTHORY)).unwrap();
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
    suspends_the_owner(&host);
    announce(&host, merged(REVIEWER)).unwrap();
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
    let is_walked = || moves::are_done(&host.exec(env()), crate::upgrade::MOVES).unwrap();
    while !is_walked() {
        send(&host, ORTHORY, Op::CarryOn).unwrap();
        told.extend(host.take_emitted());
    }
    let payloads = |to: &str| -> Vec<Vec<u8>> {
        let to_it = told.iter().filter(|sent| sent.message.target == to);
        to_it.map(|sent| sent.message.payload.clone()).collect()
    };
    let subscribes = payloads(SUBSCRIPTIONS)
        .iter()
        .any(|payload| matches!(subscribing(payload), Some(Subscribing::Subscribe { .. })));
    assert!(subscribes);
    let filed: Vec<hierarchy_trait::Op> = (payloads(WORKSPACE).iter())
        .map(|payload| hierarchy_trait::mock::told(payload))
        .collect();
    assert!(filed.contains(&hierarchy_trait::Op::ToldAll));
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

type Line = (Option<u64>, String, notifier_trait::PanelMark);

pub(crate) fn asked_by_the_seat(env: Env) -> Env {
    let seat = attribution::PROGRAM;
    Env {
        roles: MockHost::roles_and(env.roles, notifications_trait::NAME, seat),
        origin: ::program::Origin::Program(seat.into()),
        ..env
    }
}

fn panels_of(host: &MockHost, account: u64) -> Vec<notifier_trait::Panel> {
    let of = notifier_trait::PanelsFor { account, rows: 3 };
    let env = asked_by_the_seat(env());
    let Reply::Panels(made) = Task::query(&host.query(env), Query::Panels(of)).unwrap() else {
        panic!("Panels answers panels");
    };
    made.iter().map(|panel| panel.read().unwrap()).collect()
}

fn made(host: &MockHost, account: u64, name: &str) -> notifier_trait::Panel {
    let mut made = panels_of(host, account).into_iter();
    made.find(|panel| panel.name == name).unwrap()
}

fn rows(host: &MockHost, account: u64, name: &str) -> Vec<notifier_trait::PanelRow> {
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
    use notifier_trait::PanelMark;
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
    use notifier_trait::PanelMark;
    let host = host_numbered_from(1);
    let drafts = asked_of(&host, 80, "look at the drafts", 18);
    let invitation = asked_of(&host, 81, "write the invitation", 18);
    let waited = open_linking(&host, MESSAGE);
    await_on(&host, waited, CHANGE, Some(18)).unwrap();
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
    use notifier_trait::{PanelFrame, PanelPiece};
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

#[test]
fn an_upgrade_says_that_task_has_panels_before_another_task_is_opened() {
    let host = host_numbered_from(1);
    open(&host, "first").unwrap();
    host.take_emitted();
    let before = ::program::BlobId::Sha256([0; 32]);
    let upgrade = ::program::Upgrade::new(host.exec(env()), before);
    Task::upgraded(upgrade).unwrap();
    let introduced = |sent: &::program::Emitted| {
        Called::opened::<notifications_trait::Op, _>(&sent.message.payload)
            == Some(notifications_trait::Op::Report {
                reports: Vec::new(),
            })
    };
    assert!(host.take_emitted().iter().any(introduced));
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
