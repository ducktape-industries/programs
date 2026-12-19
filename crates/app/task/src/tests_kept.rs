//! Tasks kept in a Personal Workspace over a MockHost: the owner alone reads and changes one, its
//! conversation is read by the owner alone, the workspace's Kept retells it, and a task is one
//! account's alone only when that account asked for it, owns it and alone has changed it.
use std::collections::BTreeMap;

use ::program::{Env, Error, MockHost, Program, Sibling};
use identity_contract::mock::{HostIdentity as _, Roster};

use crate::*;

const WORKSPACE: &str = "workspace-tree";
const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const KEPT_TASK: &str = "@ducktape-industries/task/1";

fn key(account: u64) -> Vec<u8> {
    vec![account as u8; 32]
}

fn with_workspace(env: Env) -> Env {
    let roles = (env.roles.iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(hierarchy::ROLE.to_owned(), WORKSPACE.to_owned())])
        .collect();
    Env {
        height: 77,
        roles,
        ..env
    }
}

fn orthory_keeps_task_one(request: &[u8]) -> Result<Vec<u8>, Error> {
    let hierarchy::Query::Kept { children } = abi::decode(request).unwrap() else {
        panic!("task asks the workspace only whom it keeps a task for");
    };
    let kept = (children.into_iter())
        .map(|child| {
            let is_task_one = child == hierarchy::Child::Entry(KEPT_TASK.into());
            (child, is_task_one.then_some(ORTHORY))
        })
        .collect();
    Ok(abi::encode(&hierarchy::Reply::Kept(kept)))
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
    host
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let env = with_workspace(MockHost::env(PROGRAM).signed(key(account), Some(account)));
    host.attempt(|| Task::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, account: u64, query: Query) -> Result<Reply, Error> {
    let env = with_workspace(MockHost::env(PROGRAM).signed(key(account), None));
    Task::query(&host.query(env), query)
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

fn river(host: &MockHost, account: u64) -> Vec<TaskId> {
    let page = PageRequest {
        after: None,
        limit: Some(20),
    };
    let Reply::Tasks(listed) = ask(host, account, Query::River { page }).unwrap() else {
        panic!("the river answers tasks");
    };
    listed.items.iter().map(|row| row.id).collect()
}

fn lines(host: &MockHost, account: u64) -> Vec<TaskId> {
    let page = PageRequest {
        after: None,
        limit: Some(20),
    };
    let Reply::Lines(listed) = ask(host, account, Query::Lines { page }).unwrap() else {
        panic!("lines answers lines");
    };
    listed.items.iter().map(|line| line.id).collect()
}

fn alone(host: &MockHost, task: TaskId, account: u64) -> bool {
    let query = Query::Alone {
        rest: task.to_string(),
        account,
    };
    match ask(host, TECH, query).unwrap() {
        Reply::Alone(alone) => alone,
        other => panic!("{other:?}"),
    }
}

fn readers(host: &MockHost, task: TaskId) -> conversations::Readers {
    let query = Query::Discussable {
        kind: "task".into(),
        id: task.to_string(),
    };
    match ask(host, TECH, query).unwrap() {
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

    assert!(ask(&host, ORTHORY, Query::Task { task: 1 }).is_ok());
    assert!(ask(&host, TECH, Query::Task { task: 1 }).is_err());
    assert!(ask(&host, TECH, Query::Task { task: 2 }).is_ok());
    assert_eq!(river(&host, ORTHORY), [2, 1]);
    assert_eq!(river(&host, TECH), [2]);
    assert_eq!(lines(&host, ORTHORY), [1, 2]);
    assert_eq!(lines(&host, TECH), [2]);

    assert!(send(&host, TECH, set_now(1)).is_err());
    assert!(send(&host, ORTHORY, set_now(1)).is_ok());
    assert!(send(&host, TECH, set_now(2)).is_ok());

    assert_eq!(
        readers(&host, 1),
        conversations::Readers::Peers(vec![ORTHORY])
    );
    assert_eq!(readers(&host, 2), conversations::Readers::Anyone);
}

#[test]
fn the_workspace_alone_tells_task_a_task_went_in_or_came_out() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    assert!(send(&host, TECH, Op::Kept { rest: "1".into() }).is_err());
    host.take_emitted();

    let from_the_workspace = with_workspace(MockHost::env(PROGRAM).from_program(WORKSPACE, None));
    let kept = Op::Kept { rest: "1".into() };
    host.attempt(|| Task::execute(&host.exec(from_the_workspace), kept))
        .unwrap();
    let retold: Vec<conversations::Op> = (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == conversations::PROGRAM)
        .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
        .collect();
    let retells_task_one = matches!(
        retold.as_slice(),
        [conversations::Op::Retell { kind, id }] if kind == "task" && id == "1"
    );
    assert!(retells_task_one, "{retold:?}");
}

#[test]
fn a_task_is_ones_alone_when_it_asked_for_it_owns_it_and_alone_changed_it() {
    let host = host();
    send(&host, ORTHORY, open(ORTHORY, ORTHORY)).unwrap();
    send(&host, ORTHORY, open(TECH, ORTHORY)).unwrap();
    send(&host, TECH, open(TECH, TECH)).unwrap();

    assert!(alone(&host, 1, ORTHORY));
    assert!(!alone(&host, 1, TECH));
    assert!(!alone(&host, 2, ORTHORY), "owned by another");
    assert!(!alone(&host, 3, ORTHORY));
    assert!(!alone(&host, 9, ORTHORY), "no such task");

    let tech_changed_it = with_workspace(MockHost::env(PROGRAM).signed(key(TECH), Some(TECH)));
    let roles_without_the_workspace = MockHost::env(PROGRAM).roles;
    let before_it_was_kept = Env {
        roles: roles_without_the_workspace,
        ..tech_changed_it
    };
    host.attempt(|| Task::execute(&host.exec(before_it_was_kept), set_now(1)))
        .unwrap();
    assert!(!alone(&host, 1, ORTHORY), "another changed it before");
}

fn may_post(host: &MockHost, task: TaskId, account: u64) -> bool {
    let query = Query::MayPost {
        kind: "task".into(),
        id: task.to_string(),
        sender: ::program::Principal::Account(account),
    };
    match ask(host, TECH, query).unwrap() {
        Reply::MayPost(may) => may,
        other => panic!("{other:?}"),
    }
}

fn label(host: &MockHost, account: u64, task: TaskId) -> Option<conversations::Label> {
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
    let query = Query::Discussable {
        kind: "task".into(),
        id: "1".into(),
    };
    let Reply::Discussable(Some(access)) = ask(&host, TECH, query).unwrap() else {
        panic!("a task is discussable");
    };
    assert_eq!(access.posting, conversations::Posting::Asked);
    assert!(may_post(&host, 1, ORTHORY));
    assert!(!may_post(&host, 1, TECH), "no one else posts in it");
    assert!(
        !may_post(&host, 2, TECH),
        "a task no one keeps lets anyone post, so it is never asked"
    );
    assert!(crate::discussed::hooks().may_post.is_some());

    assert!(label(&host, TECH, 1).is_none());
    assert!(label(&host, ORTHORY, 1).is_some());
    assert!(label(&host, TECH, 2).is_some());
}
