//! Tasks kept in a Personal Workspace over a MockHost: the owner alone reads and changes one, its
//! conversation is read by the owner alone, the workspace's Kept retells it, and a task is one
//! account's alone only when that account asked for it, owns it and alone has changed it.
use ::program::implements::Called;
use std::collections::BTreeMap;

use ::program::{Env, Error, MockHost, Program, Sibling};
use identity_role::mock::{HostIdentity as _, Roster};
use store::things::Thing;

use crate::tests::TALKS;
use crate::*;

const WORKSPACE: &str = "workspace-tree";
const CHAT: &str = "ducktape-industries/chat";
const SUBSCRIPTIONS: &str = "subscriptions";
const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const KEPT_TASK: &str = "@ducktape-industries/task/1";
const KEEPS_OUTSIDE: &str = "keeps-outside";
const SITE: &str = "https://example.org/bread";

fn key(account: u64) -> Vec<u8> {
    vec![account as u8; 32]
}

fn with_workspace(env: Env) -> Env {
    let roles = (env.roles.iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (hierarchy_trait::NAME.to_owned(), WORKSPACE.to_owned()),
            (
                subscriptions_trait::NAME.to_owned(),
                SUBSCRIPTIONS.to_owned(),
            ),
        ])
        .collect();
    Env {
        height: 77,
        roles,
        ..env
    }
}

fn orthory_keeps_task_one(request: &[u8]) -> Result<Vec<u8>, Error> {
    let keeper = |address: &str| (address == KEPT_TASK).then_some(ORTHORY);
    Ok(hierarchy_trait::mock::kept(request, keeper))
}

fn host() -> MockHost {
    let host = MockHost::default();
    host.identity(Roster {
        keys: BTreeMap::from([(key(ORTHORY), ORTHORY), (key(TECH), TECH)]),
        profiles: BTreeMap::new(),
    });
    let workspace: Sibling = Box::new(|_, request| orthory_keeps_task_one(request));
    host.borrow_mut()
        .siblings
        .insert(WORKSPACE.into(), workspace);
    let crosspond: Sibling = Box::new(crate::tests::crosspond_answers);
    host.borrow_mut()
        .siblings
        .insert("crosspond".into(), crosspond);
    let outside: Sibling = Box::new(|_, asked| {
        match Called::opened::<outside_trait::Op, outside_trait::Query>(asked) {
            Some(_) => Ok(outside_trait::mock::answers(asked, &[])),
            None => crate::tests::described(KEEPS_OUTSIDE, asked),
        }
    });
    host.borrow_mut()
        .siblings
        .insert(KEEPS_OUTSIDE.into(), outside);
    host
}

fn host_that_links() -> MockHost {
    let host = host();
    let talks: Sibling = Box::new(crate::tests::talks_answer);
    let chat: Sibling = Box::new(|_, asked| crate::tests::described(CHAT, asked));
    for (program, answers) in [(TALKS, talks), (CHAT, chat)] {
        host.borrow_mut().siblings.insert(program.into(), answers);
    }
    crate::tests::runs_programs(&host);
    host
}

fn that_links(env: Env) -> Env {
    let env = with_workspace(env);
    let roles = MockHost::roles_and(env.roles.clone(), abi::role::CROSSPOND, "crosspond");
    let roles = MockHost::roles_and(roles, outside_trait::NAME, KEEPS_OUTSIDE);
    Env { roles, ..env }
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let env = that_links(MockHost::env(PROGRAM).signed(key(account), Some(account)));
    host.attempt(|| Task::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, account: u64, query: Query) -> Result<Reply, Error> {
    let env = with_workspace(MockHost::env(PROGRAM).signed(key(account), None));
    Task::query(&host.query(env), query)
}

fn told(host: &MockHost, task: TaskId) -> Result<(), Error> {
    let from_the_workspace = with_workspace(MockHost::env(PROGRAM).from_program(WORKSPACE, None));
    let kept = Op::Kept {
        rest: task.to_string(),
    };
    host.attempt(|| Task::execute(&host.exec(from_the_workspace), kept))
}

fn open(owner: u64, requester: u64) -> Op {
    Op::Open {
        title: format!("asked by {requester}"),
        owner: Some(owner),
        requester: Some(requester),
        now: String::new(),
        links: Vec::new(),
        brief: String::new(),
    }
}

fn tasks_of(host: &MockHost, account: u64, listing: fn(PageRequest) -> Query) -> Vec<TaskId> {
    let page = PageRequest {
        after: None,
        limit: Some(20),
    };
    let Reply::Tasks(listed) = ask(host, account, listing(page)).unwrap() else {
        panic!("the listing answers tasks");
    };
    listed.items.iter().map(|row| row.id).collect()
}

fn river(host: &MockHost, account: u64) -> Vec<TaskId> {
    tasks_of(host, account, |page| Query::River { page })
}

fn unfinished(host: &MockHost, account: u64) -> Vec<TaskId> {
    tasks_of(host, account, |page| Query::Unfinished { page })
}

fn found(host: &MockHost, account: u64) -> Vec<TaskId> {
    let page = PageRequest {
        after: None,
        limit: Some(20),
    };
    let text = "asked".into();
    let Reply::Tasks(listed) = ask(host, account, Query::Search { text, page }).unwrap() else {
        panic!("a search answers tasks");
    };
    listed.items.iter().map(|row| row.id).collect()
}

fn lines(host: &MockHost, account: u64) -> Vec<TaskId> {
    let page = PageRequest {
        after: None,
        limit: Some(20),
    };
    let query = Query::Candidates { skip: None, page };
    let Reply::Candidates(listed) = ask(host, account, query).unwrap() else {
        panic!("candidates answers candidates");
    };
    let key = |one: &abi::open::Open<crate::Candidate>| one.read()?.key.parse().ok();
    listed.items.iter().filter_map(key).collect()
}

fn alone(host: &MockHost, task: TaskId, account: u64) -> bool {
    let query = Query::Alone {
        rest: task.to_string(),
        account,
    };
    let the_workspace = with_workspace(MockHost::env(PROGRAM).from_program(WORKSPACE, None));
    match Task::query(&host.query(the_workspace), query).unwrap() {
        Reply::Alone(alone) => alone,
        other => panic!("{other:?}"),
    }
}

fn hook(host: &MockHost, query: Query) -> Reply {
    asked_by(host, TALKS, query)
}

fn asked_by(host: &MockHost, program: &str, query: Query) -> Reply {
    let env = MockHost::env(PROGRAM).from_program(program, None);
    Task::query(&host.query(with_workspace(env)), query).unwrap()
}

#[test]
fn a_program_that_shows_what_is_done_there_is_told_who_reads_a_kept_task_and_never_its_title() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    told(&host, 1).unwrap();
    let (kind, id) = ("task".to_owned(), "1".to_owned());
    let runs_agents = "ducktape-industries/harness";
    let who_reads_it = Query::Discussable {
        kind: kind.clone(),
        id: id.clone(),
    };
    let Reply::Discussable(Some(access)) = asked_by(&host, runs_agents, who_reads_it) else {
        panic!("told of no task, it would show everyone the work done there");
    };
    assert_eq!(
        access.readers,
        resource_trait::Readers::Peers(vec![ORTHORY])
    );
    let title = asked_by(&host, runs_agents, Query::Label { kind, id });
    assert!(matches!(title, Reply::Label(None)));
}

#[test]
fn a_program_that_opened_work_here_hears_how_it_stands_and_nothing_of_a_kept_task() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    send(&host, TECH, open(TECH, ORTHORY)).unwrap();
    told(&host, 1).unwrap();
    let stands = |task| {
        let env = MockHost::env(PROGRAM).from_program("acme/shop", None);
        <Task as tasks_trait::Tasks>::stands(&host.query(with_workspace(env)), task)
    };
    assert!(stands(1).is_err());
    assert_eq!(stands(3).unwrap(), None);
    let owner = Some(TECH);
    let while_open = tasks_trait::Stands { owner, over: None };
    assert_eq!(stands(2).unwrap(), Some(while_open));
    for (status, over) in [
        (Status::Waiting, None),
        (Status::Done, Some(tasks_trait::Over::Done)),
        (Status::Cancelled, Some(tasks_trait::Over::Dropped)),
    ] {
        send(&host, TECH, Op::SetStatus { task: 2, status }).unwrap();
        assert_eq!(stands(2).unwrap().unwrap().over, over);
    }
}

#[test]
fn a_task_handed_on_by_the_trait_is_told_as_tasks_own_op_is() {
    let owner = Some(TECH);
    let asked = tasks_trait::Op::Assign { task: 2, owner };
    let sealed = ::program::within::Sealed::of::<tasks_trait::Op>(&asked);
    let own = crate::describe(&Op::Assign { task: 2, owner });
    assert_eq!(crate::describe_by_trait(&sealed.bytes()), Some(own));
}

fn readers(host: &MockHost, task: TaskId) -> resource_trait::Readers {
    let query = Query::Discussable {
        kind: "task".into(),
        id: task.to_string(),
    };
    match hook(host, query) {
        Reply::Discussable(Some(access)) => access.readers,
        other => panic!("{other:?}"),
    }
}

fn set_now(task: TaskId) -> Op {
    Op::SetNow {
        task,
        now: "a new line".into(),
    }
}

#[test]
fn a_kept_task_is_read_and_changed_by_its_owner_alone() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    send(&host, TECH, open(TECH, ORTHORY)).unwrap();
    told(&host, 1).unwrap();

    assert!(ask(&host, ORTHORY, Query::Task { task: 1 }).is_ok());
    assert!(ask(&host, TECH, Query::Task { task: 1 }).is_err());
    assert!(ask(&host, TECH, Query::Task { task: 2 }).is_ok());
    assert_eq!(river(&host, ORTHORY), [2, 1]);
    assert_eq!(river(&host, TECH), [2]);
    assert_eq!(unfinished(&host, ORTHORY), [2, 1]);
    assert_eq!(unfinished(&host, TECH), [2]);
    assert_eq!(lines(&host, ORTHORY), [1, 2]);
    assert_eq!(lines(&host, TECH), [2]);
    assert_eq!(found(&host, ORTHORY), [2, 1]);
    assert_eq!(found(&host, TECH), [2]);

    assert!(send(&host, TECH, set_now(1)).is_err());
    assert!(send(&host, ORTHORY, set_now(1)).is_ok());
    assert!(send(&host, TECH, set_now(2)).is_ok());

    assert_eq!(
        readers(&host, 1),
        resource_trait::Readers::Peers(vec![ORTHORY])
    );
    assert_eq!(readers(&host, 2), resource_trait::Readers::Anyone);
}

#[test]
fn the_workspace_alone_tells_task_a_task_went_in_or_came_out() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    assert!(send(&host, TECH, Op::Kept { rest: "1".into() }).is_err());
    host.take_emitted();

    told(&host, 1).unwrap();
    let retold: Vec<messaging_trait::Op> = (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == TALKS)
        .filter_map(|emitted| Called::opened::<messaging_trait::Op, _>(&emitted.message.payload))
        .collect();
    let retells_task_one = messaging_trait::Op::Changed {
        resource: resource(1),
        news: messaging_trait::News::Access,
    };
    assert_eq!(retold, [retells_task_one]);
}

#[test]
fn the_workspace_is_told_how_a_kept_task_stands_and_no_other_account_is() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    told(&host, 1).unwrap();
    let asked = || {
        Query::LinkStandings(store::standings::LinkStandings {
            paths: vec![vec!["1".into()]],
            page: PageRequest::first(1),
        })
    };
    let stands = |reply: Reply| {
        let Reply::LinkStandings(page) = reply else {
            panic!("LinkStandings answers how each link stands");
        };
        page.items[0].1.is_some()
    };
    let by_the_workspace = with_workspace(MockHost::env(PROGRAM).from_program(WORKSPACE, None));
    let told = Task::query(&host.query(by_the_workspace), asked()).unwrap();
    assert!(stands(told));
    assert!(stands(ask(&host, ORTHORY, asked()).unwrap()));
    assert!(!stands(ask(&host, TECH, asked()).unwrap()));
}

#[test]
fn a_task_is_ones_alone_when_it_asked_for_it_owns_it_and_alone_changed_it() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    send(&host, ORTHORY, open(TECH, ORTHORY)).unwrap();
    send(&host, TECH, open(TECH, TECH)).unwrap();

    assert!(alone(&host, 1, ORTHORY));
    assert!(!alone(&host, 1, TECH));
    let to_a_stranger = Query::Alone {
        rest: "1".into(),
        account: ORTHORY,
    };
    let told = ask(&host, TECH, to_a_stranger).unwrap();
    assert_eq!(told, Reply::Alone(false), "a stranger learns nothing of it");
    assert!(!alone(&host, 2, ORTHORY), "owned by another");
    assert!(!alone(&host, 3, ORTHORY));
    assert!(!alone(&host, 9, ORTHORY), "no such task");

    let before_it_was_kept = host.exec(MockHost::env(PROGRAM));
    crate::state::KEEPERS.kept.remove(&before_it_was_kept, &1);
    send(&host, TECH, set_now(1)).unwrap();
    assert!(!alone(&host, 1, ORTHORY), "another changed it before");
}

fn may_post(host: &MockHost, task: TaskId, account: u64) -> bool {
    let query = Query::MayPost {
        kind: "task".into(),
        id: task.to_string(),
        sender: ::program::Principal::Account(account),
    };
    match hook(host, query) {
        Reply::MayPost(may) => may,
        other => panic!("{other:?}"),
    }
}

fn label(host: &MockHost, account: u64, task: TaskId) -> Option<messaging_trait::Label> {
    let query = Query::Label {
        kind: "task".into(),
        id: task.to_string(),
    };
    match ask(host, account, query).unwrap() {
        Reply::Label(label) => label,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_kept_tasks_conversation_and_title_are_its_owners_alone() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    send(&host, TECH, open(TECH, ORTHORY)).unwrap();
    told(&host, 1).unwrap();
    let query = Query::Discussable {
        kind: "task".into(),
        id: "1".into(),
    };
    let Reply::Discussable(Some(access)) = hook(&host, query) else {
        panic!("a task is discussable");
    };
    assert_eq!(access.posting, resource_trait::Posting::Asked);
    assert!(may_post(&host, 1, ORTHORY));
    assert!(!may_post(&host, 1, TECH), "no one else posts in it");
    assert!(
        !may_post(&host, 2, TECH),
        "a task no one keeps lets anyone post, so it is never asked"
    );

    assert!(label(&host, TECH, 1).is_none());
    assert!(label(&host, ORTHORY, 1).is_some());
    assert!(label(&host, TECH, 2).is_some());
    let title = Query::Label {
        kind: "task".into(),
        id: "1".into(),
    };
    let told = matches!(hook(&host, title), Reply::Label(Some(_)));
    assert!(told, "conversations shows it to the owner");
}

#[test]
fn a_task_told_kept_stays_its_owners_once_the_hierarchy_role_is_empty() {
    let host = host();
    crate::search::TITLED.begun(&host.exec(MockHost::env(PROGRAM)));
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    send(&host, ORTHORY, set_now(1)).unwrap();
    let done = Op::SetStatus {
        task: 1,
        status: Status::Done,
    };
    send(&host, ORTHORY, done).unwrap();
    told(&host, 1).unwrap();
    let page = || PageRequest {
        after: None,
        limit: Some(20),
    };
    let named = || {
        let (kind, id) = ("task".to_owned(), "1".to_owned());
        [
            Query::Task { task: 1 },
            Query::Brief { task: 1 },
            Query::Steps {
                task: 1,
                page: page(),
            },
            Query::Participants {
                task: 1,
                page: page(),
            },
            Query::ParticipantsOf {
                tasks: vec![1],
                each: 5,
                page: page(),
            },
            Query::River { page: page() },
            Query::Candidates {
                skip: None,
                page: page(),
            },
            Query::LinkSaid(store::said::LinkSaid {
                path: vec!["1".into()],
                page: page(),
            }),
            Query::FinishedBetween {
                from: 0,
                until: u64::MAX,
                page: page(),
            },
            Query::Search {
                text: "asked".into(),
                page: page(),
            },
            Query::LinksFound(store::found::LinksFound {
                text: "1".into(),
                page: page(),
            }),
            Query::Label {
                kind: kind.clone(),
                id: id.clone(),
            },
            Query::Discussable {
                kind: kind.clone(),
                id: id.clone(),
            },
            Query::Hearing { kind, id },
        ]
    };
    let shows = |reply: Result<Reply, Error>| match reply {
        Err(_) => false,
        Ok(Reply::Tasks(tasks)) => !tasks.items.is_empty(),
        Ok(Reply::AccountsOf(people)) => !people.items.is_empty(),
        Ok(Reply::Candidates(found)) => !found.items.is_empty(),
        Ok(Reply::LinkSaid(said)) => !said.items.is_empty(),
        Ok(Reply::LinksFound(links)) => !links.items.is_empty(),
        Ok(Reply::FinishedAt(finished)) => !finished.items.is_empty(),
        Ok(Reply::Label(label)) => label.is_some(),
        Ok(Reply::Discussable(access)) => access.is_some(),
        Ok(Reply::Hearing(hearing)) => hearing.is_some(),
        Ok(_) => true,
    };
    let with_no_workspace = |account: u64, query: Query| {
        let env = MockHost::env(PROGRAM).signed(key(account), None);
        Task::query(&host.query(env), query)
    };
    for query in named() {
        assert!(!shows(ask(&host, TECH, query.clone())), "{query:?}");
        assert!(!shows(with_no_workspace(TECH, query.clone())), "{query:?}");
        assert!(
            shows(with_no_workspace(ORTHORY, query.clone())),
            "{query:?}"
        );
    }
}

#[test]
fn a_kept_task_is_not_shown_where_it_was_asked_for() {
    let host = host_that_links();
    let link = |task: TaskId| Op::Link {
        task,
        link: crate::tests::MESSAGE.into(),
    };
    for task in [1, 2] {
        send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
        send(&host, ORTHORY, link(task)).unwrap();
    }
    told(&host, 1).unwrap();
    let shown = || -> Vec<_> {
        let general = messaging_trait::Resource::new("ducktape-industries/chat", "room", "general");
        let asked = Query::Linking {
            at: messaging_trait::Address::of(general),
            between: vec![resource_trait::Between::one(3)],
            page: PageRequest::every(),
        };
        let env = that_links(MockHost::env(PROGRAM).from_program(TALKS, None));
        let Reply::Linking(told) = Task::query(&host.query(env), asked).unwrap() else {
            panic!("Linking answers what links the messages asked about");
        };
        (told.items.into_iter())
            .map(|one| one.read().unwrap().link)
            .collect()
    };
    assert_eq!(shown(), ["duck://net-725bcad1/@ducktape-industries/task/2"]);
}

#[test]
fn a_panel_leaves_out_a_task_kept_for_another_account() {
    let host = host();
    for _ in ["kept", "shared"] {
        send(&host, ORTHORY, open(TECH, ORTHORY)).unwrap();
    }
    let own = |account: u64| -> Vec<_> {
        let of = notifier_trait::PanelsFor { account, rows: 3 };
        let env = crate::tests::asked_by_the_seat(with_workspace(MockHost::env(PROGRAM)));
        let Reply::Panels(made) = Task::query(&host.query(env), Query::Panels(of)).unwrap() else {
            panic!("Panels answers panels");
        };
        let own = made[1].read().unwrap().rows;
        own.into_iter()
            .map(|row| row.read().unwrap().link)
            .collect()
    };
    assert_eq!(own(TECH), [ducklink::path(PROGRAM, &["2"])]);
}

fn whether_each_progress_closes(host: &MockHost) -> Vec<bool> {
    let mut told = Vec::new();
    for emitted in host.take_emitted() {
        if emitted.message.target != SUBSCRIPTIONS {
            continue;
        }
        let sent = Called::opened::<subscriptions_trait::Op, _>(&emitted.message.payload);
        if let Some(subscriptions_trait::Op::Announce { announced, .. }) = sent {
            told.extend((announced.kind == "progress").then_some(announced.closed));
        }
    }
    told
}

fn progress(host: &MockHost, account: u64) -> bool {
    let asked = store::progress::LinkProgress {
        paths: vec![vec!["1".into()]],
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    };
    match ask(host, account, Query::LinkProgress(asked)).unwrap() {
        Reply::LinkProgress(page) => page.items[0].1.is_some(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_task_going_in_is_told_once_so_what_shows_it_comes_down_and_nothing_after_is() {
    let host = host();
    let reach = |at| Op::ReachStage { task: 1, at };
    let stage = store::progress::StageMark {
        name: "read".into(),
        icon: None,
        color: None,
    };
    let stages = Op::SetStages {
        task: 1,
        stages: vec![stage],
        at: 0,
    };
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    host.take_emitted();
    told(&host, 1).unwrap();
    assert_eq!(
        whether_each_progress_closes(&host),
        [true],
        "nothing more is told of it"
    );
    assert!(progress(&host, ORTHORY));
    assert!(!progress(&host, TECH));
    send(&host, ORTHORY, stages).unwrap();
    send(&host, ORTHORY, reach(1)).unwrap();
    send(&host, ORTHORY, set_now(1)).unwrap();
    assert!(whether_each_progress_closes(&host).is_empty());
    assert!(send(&host, TECH, reach(0)).is_err());
}

fn glance(host: &MockHost, account: u64) -> Option<String> {
    let asked = store::glance::LinkGlances {
        paths: vec![Vec::new()],
        page: PageRequest::every(),
    };
    let Reply::LinkGlances(page) = ask(host, account, Query::LinkGlances(asked)).unwrap() else {
        panic!("glances answer glances");
    };
    let glance = page.items[0].1.as_ref()?.read().unwrap();
    assert_eq!(glance.mark, store::glance::GlanceMark::Due);
    Some(glance.words)
}

#[test]
fn a_glance_counts_what_waits_on_whoever_reads_it_and_not_what_is_kept_from_them() {
    let host = host_that_links();
    let kept_from_tech = (1, None);
    let shared = [(2, Some("1 waits on you")), (3, Some("2 wait on you"))];
    for (task, says) in std::iter::once(kept_from_tech).chain(shared) {
        send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
        let waits = Op::Await {
            task,
            link: crate::tests::MESSAGE.into(),
            awaited: Some(TECH),
        };
        let env = MockHost::env(PROGRAM).signed(key(ORTHORY), Some(ORTHORY));
        host.attempt(|| Task::execute(&host.exec(that_links(env)), waits))
            .unwrap();
        assert_eq!(glance(&host, TECH).as_deref(), says, "task {task}");
    }
    assert_eq!(glance(&host, ORTHORY), None, "nothing waits on its owner");
}

#[test]
fn an_answer_recommended_on_a_kept_task_is_written_and_read_by_its_owner_alone() {
    let host = host_that_links();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    let as_one_that_links = |account: u64, op: Op| {
        let env = MockHost::env(PROGRAM).signed(key(account), Some(account));
        host.attempt(|| Task::execute(&host.exec(that_links(env)), op))
    };
    let link = crate::tests::MESSAGE;
    let waits = Op::Await {
        task: 1,
        link: link.into(),
        awaited: Some(ORTHORY),
    };
    as_one_that_links(ORTHORY, waits).unwrap();
    let recommend = || Op::Recommend {
        task: 1,
        link: link.into(),
        recommended: Some(Recommended {
            answer: "Yes".into(),
            can_be_undone: true,
            parts: Vec::new(),
        }),
        over: None,
    };
    assert!(as_one_that_links(TECH, recommend()).is_err());
    as_one_that_links(ORTHORY, recommend()).unwrap();
    let told = |account: u64| {
        let asked = Query::Recommendations {
            tasks: vec![1],
            page: PageRequest::every(),
        };
        let Reply::Recommendations(listed) = ask(&host, account, asked).unwrap() else {
            panic!("recommendations");
        };
        listed.items.len()
    };
    assert_eq!((told(ORTHORY), told(TECH)), (1, 0));
}

#[test]
fn nothing_ends_a_wait_on_a_kept_task_whose_status_is_announced_to_no_one() {
    let host = host();
    for _ in 0..2 {
        send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    }
    let end = |id: &str| {
        let asked = store::ends::LinkEnds {
            paths: vec![vec![id.to_owned()]],
            page: crate::PageRequest::default(),
        };
        let Ok(Reply::LinkEnds(page)) = ask(&host, ORTHORY, Query::LinkEnds(asked)) else {
            panic!("what ends a wait on a task");
        };
        let (_, end) = page.items.into_iter().next().unwrap();
        end.map(|end| end.read().unwrap())
    };
    assert_eq!(end("1"), None, "its owner alone is told of it");
    assert_eq!(end("2"), Some(store::ends::WaitEnd::Comes));
}

fn reader(account: u64) -> Env {
    with_workspace(MockHost::env(PROGRAM).signed(key(account), None))
}

#[test]
fn a_link_into_a_task_leads_to_its_line_and_one_another_keeps_leaves_every_list() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    told(&host, 1).unwrap();
    let said =
        |account, paths: &[&[&str]]| conformance::things::of::<Task>(&host, reader(account), paths);
    let task = |title: &str| Thing::named(vec!["1".into()], title);
    let line = Some(task("📝 T-1 · asked by 15").found());
    let nowhere = Some(Thing::default());
    assert_eq!(
        said(ORTHORY, &[&["1"], &["1", "4"], &["9"], &["mine"], &[]]),
        [line.clone(), line, None, nowhere.clone(), nowhere]
    );
    let gone = Some(task("").leaves_lists());
    assert_eq!(said(TECH, &[&["1"], &["1", "4"]]), [gone.clone(), gone]);
}

#[test]
fn what_is_not_finished_is_listed_newest_first_whatever_its_status_and_to_whom_it_is_shown() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    told(&host, 1).unwrap();
    for _ in 2..=5 {
        send(&host, TECH, open(TECH, TECH)).unwrap();
    }
    let stands = [(2, Status::Active), (3, Status::Done), (4, Status::Waiting)];
    for (task, status) in stands {
        send(&host, TECH, Op::SetStatus { task, status }).unwrap();
    }
    let shown = [
        "📝 T-5 · asked by 21",
        "⏳ T-4 · asked by 21",
        "🛠️ T-2 · asked by 21",
    ];
    let its_keeper_too = [&shown[..], &["📝 T-1 · asked by 15"]].concat();
    for limit in [1, 2, 20] {
        let titles = |account| -> Vec<String> {
            let listed = conformance::things::listed::<Task>(&host, reader(account), limit);
            listed.into_iter().map(|thing| thing.title).collect()
        };
        assert_eq!(titles(TECH), shown, "{limit} at a time");
        assert_eq!(titles(ORTHORY), its_keeper_too, "{limit} at a time");
    }
}

fn taken_away(host: &MockHost, account: u64, tail: &[&str]) -> Option<Op> {
    let by_the_workspace = MockHost::env(PROGRAM).from_program(WORKSPACE, None);
    let tail: Vec<String> = tail.iter().map(|part| (*part).to_owned()).collect();
    let ctx = host.query(with_workspace(by_the_workspace));
    let removal = <Task as resource_trait::Resources>::removal(&ctx, &tail, account).unwrap()?;
    assert_eq!(
        removal.leaves,
        resource_trait::Leaves::Itself,
        "a cancelled task stands where it is filed"
    );
    Some(abi::decode(&removal.op).unwrap())
}

#[test]
fn whoever_opened_a_task_ends_it_with_its_folder_and_what_others_opened_goes_on() {
    let host = host();
    send(&host, ORTHORY, open(TECH, TECH)).unwrap();
    send(&host, TECH, open(ORTHORY, ORTHORY)).unwrap();
    let cancels = |task| Op::SetStatus {
        task,
        status: Status::Cancelled,
    };
    assert_eq!(taken_away(&host, ORTHORY, &["1"]), Some(cancels(1)));
    assert_eq!(taken_away(&host, ORTHORY, &["2"]), None);
    assert_eq!(taken_away(&host, TECH, &["2"]), Some(cancels(2)));
    send(&host, ORTHORY, cancels(1)).unwrap();
    for tail in [&["1"][..], &["3"], &["a task"], &["2", "4"], &[]] {
        assert_eq!(taken_away(&host, ORTHORY, tail), None);
    }
}

/// What whoever keeps outside things was told since the last look: the task, who linked there, and what.
fn told_outside(host: &MockHost) -> Vec<(String, u64, Vec<String>)> {
    let sent = host.take_emitted().into_iter();
    let sent = sent.filter(|emitted| emitted.message.target == KEEPS_OUTSIDE);
    let told = sent.map(|emitted| outside_trait::mock::told(&emitted.message.payload));
    told.map(|told| match told {
        outside_trait::Op::Links { at, by, links } => (at.resource.id, by, links),
        other => panic!("task tells what it links: {other:?}"),
    })
    .collect()
}

fn linking_site(owner: u64, parent: &str) -> Op {
    Op::OpenUnder {
        title: "Order the flour".into(),
        owner: Some(owner),
        requester: Some(ORTHORY),
        now: String::new(),
        links: vec![SITE.into()],
        brief: String::new(),
        parent: parent.into(),
    }
}

#[test]
fn what_a_kept_task_links_outside_is_told_once_everyone_reads_it() {
    let host = host_that_links();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    let linked = |link: String| Op::Link { task: 1, link };
    send(&host, ORTHORY, linked(SITE.into())).unwrap();
    assert_eq!(told_outside(&host), []);
    let long = format!("{SITE}/{}", "a".repeat(300));
    let refused = send(&host, ORTHORY, linked(long)).unwrap_err();
    assert!(refused.message.contains("too long"), "{refused:?}");
    let awaits = Op::Await {
        task: 1,
        link: SITE.into(),
        awaited: None,
    };
    let refused = send(&host, ORTHORY, awaits).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE, "{refused:?}");

    let kept_for = |owner: Option<u64>| {
        let env = that_links(MockHost::env(PROGRAM).from_program(WORKSPACE, None));
        let told = host.attempt(|| crate::kept::kept_for(&host.exec(env), "1", owner));
        told.unwrap();
    };
    let its_link = format!("duck://net-725bcad1/{KEEPS_OUTSIDE}/https%3A/example.org/bread");
    let of_task_one = |links: Vec<String>| [("1".to_owned(), ORTHORY, links)];
    kept_for(None);
    assert_eq!(told_outside(&host), of_task_one(vec![its_link]));
    kept_for(Some(ORTHORY));
    assert_eq!(told_outside(&host), of_task_one(Vec::new()));
}

#[test]
fn a_task_opened_where_its_opener_alone_reads_tells_nothing_of_what_it_links_outside() {
    let host = host_that_links();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    send(&host, ORTHORY, linking_site(ORTHORY, KEPT_TASK)).unwrap();
    assert_eq!(told_outside(&host), []);
    send(&host, ORTHORY, linking_site(TECH, KEPT_TASK)).unwrap();
    let told = ("3".to_owned(), ORTHORY, vec![SITE.to_owned()]);
    assert_eq!(told_outside(&host), [told]);
}

/// Everything that everyone read and that linked the site is gone, so its row stands and nobody looks.
#[test]
fn a_kept_task_waits_at_no_thing_outside_that_nobody_looks_at_any_more() {
    let host = host_that_links();
    let left: Sibling = Box::new(|_, asked| {
        let left = |address: &str| {
            Some(outside_trait::Thing {
                is_left: true,
                ..outside_trait::mock::thing(address)
            })
        };
        Ok(outside_trait::mock::answers_with(asked, left))
    });
    host.borrow_mut()
        .siblings
        .insert(KEEPS_OUTSIDE.into(), left);
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    let awaits = Op::Await {
        task: 1,
        link: SITE.into(),
        awaited: None,
    };
    let refused = send(&host, ORTHORY, awaits).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE, "{refused:?}");
    let until = Op::KeepOpen {
        task: 1,
        until: Some(SITE.into()),
    };
    let refused = send(&host, ORTHORY, until).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE, "{refused:?}");
}

#[test]
fn a_link_stands_though_whoever_keeps_outside_things_refuses_what_it_is_told() {
    let host = host_that_links();
    let env = that_links(MockHost::env(PROGRAM).from_program(KEEPS_OUTSIDE, None));
    let told = ::program::MessageId {
        program: PROGRAM.into(),
        seq: 1,
    };
    let refused = ::program::Outcome::Rejected(::program::invalid("not now"));
    assert_eq!(Task::reply(&host.exec(env), &told, &refused), Ok(()));
}
