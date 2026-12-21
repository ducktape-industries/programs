//! Pages kept in a Personal Workspace over a MockHost: the owner alone reads and changes one, its
//! conversation is read by the owner alone, the workspace's Kept retells it, and a page is one
//! account's alone only when that account made it and alone has written it.
use std::collections::BTreeMap;

use ::program::{Env, Error, ExecCtx, MockHost, Program, Sibling};
use identity_contract::mock::{HostIdentity as _, Roster};
use store::PageRequest;

use crate::state::{WRITERS, WRITERS_PASS, WRITTEN_THROUGH, WritersPass};
use crate::*;

const WORKSPACE: &str = "workspace-tree";
const ORTHORY: u64 = 15;
const TECH: u64 = 21;
const KEPT_PAGE: &str = "@ducktape-industries/pages/7";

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

fn orthory_keeps_page_seven(request: &[u8]) -> Result<Vec<u8>, Error> {
    let hierarchy::Query::Kept { children } = abi::decode(request).unwrap() else {
        panic!("pages asks the workspace only whom it keeps a page for");
    };
    let kept = (children.into_iter())
        .map(|child| {
            let is_page_seven = child == hierarchy::Child::Entry(KEPT_PAGE.into());
            (child, is_page_seven.then_some(ORTHORY))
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
    let workspace: Sibling = Box::new(|_, request| orthory_keeps_page_seven(request));
    host.borrow_mut()
        .siblings
        .insert(WORKSPACE.into(), workspace);
    host
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let env = with_workspace(MockHost::env(PROGRAM).signed(key(account), Some(account)));
    host.attempt(|| Pages::execute(&host.exec(env), op))
}

fn ask(host: &MockHost, account: u64, query: Query) -> Result<Reply, Error> {
    let env = with_workspace(MockHost::env(PROGRAM).signed(key(account), None));
    Pages::query(&host.query(env), query)
}

fn make(page: PageId, place: Place) -> Op {
    Op::CreatePage {
        page,
        place,
        parent: None,
        title: format!("page {page}"),
    }
}

fn write(page: PageId) -> Op {
    Op::WriteMarkdown {
        page,
        parent: None,
        after: None,
        tag: 1,
        text: "a line".into(),
    }
}

fn placed(host: &MockHost, account: u64) -> Vec<PageId> {
    let list = PageRequest {
        after: None,
        limit: Some(20),
    };
    let query = Query::Placed {
        place: Place::Shared,
        list,
    };
    let Reply::Pages(listed) = ask(host, account, query).unwrap() else {
        panic!("placed answers pages");
    };
    let mut pages: Vec<PageId> = listed.items.iter().map(|row| row.page.id).collect();
    pages.sort_unstable();
    pages
}

fn alone(host: &MockHost, page: PageId, account: u64) -> bool {
    let query = Query::Alone {
        rest: page.to_string(),
        account,
    };
    match ask(host, TECH, query).unwrap() {
        Reply::Alone(alone) => alone,
        other => panic!("{other:?}"),
    }
}

fn readers(host: &MockHost, page: PageId) -> conversations::Readers {
    let query = Query::Discussable {
        kind: "page".into(),
        id: page.to_string(),
    };
    match ask(host, TECH, query).unwrap() {
        Reply::Discussable(Some(access)) => access.readers,
        other => panic!("{other:?}"),
    }
}

fn index_writers(host: &MockHost) -> bool {
    send(host, TECH, Op::IndexWriters { limit: 1 }).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

fn index_every_writer(host: &MockHost) {
    while !index_writers(host) {}
}

fn retitle(page: PageId) -> Op {
    Op::Edit {
        page,
        tag: 1,
        edits: vec![BlockEdit::EditText {
            block: TITLE,
            rev: 0,
            edits: vec![Splice {
                at: 0,
                delete: 0,
                insert: "the ".into(),
            }],
        }],
    }
}

fn state(host: &MockHost) -> ExecCtx {
    host.exec(MockHost::env(PROGRAM).signed(key(TECH), Some(TECH)))
}

fn under_a_build_that_kept_no_writers(host: &MockHost, account: u64, page: PageId, op: Op) {
    let ctx = state(host);
    let writers_before = WRITERS.scan(&ctx, WRITERS.prefix_of(&page)).unwrap();
    let written_through_before = WRITTEN_THROUGH.get(&ctx, &page).unwrap();
    send(host, account, op).unwrap();
    let ctx = state(host);
    for writer in WRITERS.scan(&ctx, WRITERS.prefix_of(&page)).unwrap() {
        let kept_before = writers_before.contains(&writer);
        if !kept_before {
            WRITERS.remove(&ctx, &writer);
        }
    }
    match written_through_before {
        Some(seq) => WRITTEN_THROUGH.put(&ctx, &page, &seq),
        None => WRITTEN_THROUGH.remove(&ctx, &page),
    }
}

fn walking(host: &MockHost) -> Option<WritersPass> {
    WRITERS_PASS.get(&state(host)).unwrap()
}

#[test]
fn a_kept_page_is_read_and_changed_by_its_owner_alone() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();

    assert!(ask(&host, ORTHORY, Query::Page { page: 7 }).is_ok());
    assert!(ask(&host, TECH, Query::Page { page: 7 }).is_err());
    assert!(ask(&host, TECH, Query::Page { page: 8 }).is_ok());
    assert_eq!(placed(&host, ORTHORY), [7, 8]);
    assert_eq!(placed(&host, TECH), [8]);

    assert!(send(&host, TECH, write(7)).is_err());
    assert!(send(&host, ORTHORY, write(7)).is_ok());
    assert!(send(&host, TECH, write(8)).is_ok());

    assert_eq!(
        readers(&host, 7),
        conversations::Readers::Peers(vec![ORTHORY])
    );
    assert_eq!(readers(&host, 8), conversations::Readers::Anyone);
}

#[test]
fn the_workspace_alone_tells_pages_a_page_went_in_or_came_out() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    assert!(send(&host, TECH, Op::Kept { rest: "7".into() }).is_err());
    host.take_emitted();

    let from_the_workspace = with_workspace(MockHost::env(PROGRAM).from_program(WORKSPACE, None));
    let kept = Op::Kept { rest: "7".into() };
    host.attempt(|| Pages::execute(&host.exec(from_the_workspace), kept))
        .unwrap();
    let retold: Vec<conversations::Op> = (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == conversations::PROGRAM)
        .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
        .collect();
    let retells_page_seven = matches!(
        retold.as_slice(),
        [conversations::Op::Retell { kind, id }] if kind == "page" && id == "7"
    );
    assert!(retells_page_seven, "{retold:?}");
}

#[test]
fn a_page_is_ones_alone_when_it_made_it_and_alone_wrote_it() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    send(&host, ORTHORY, write(8)).unwrap();
    send(&host, ORTHORY, make(9, Place::Home(ORTHORY))).unwrap();
    send(&host, TECH, make(10, Place::Shared)).unwrap();

    assert!(alone(&host, 9, ORTHORY), "a Home page of its own");
    assert!(
        alone(&host, 8, ORTHORY),
        "a page made and written under this build has its writers whole from the start"
    );
    assert!(!alone(&host, 8, TECH));
    assert!(!alone(&host, 10, ORTHORY));

    send(&host, TECH, write(8)).unwrap();
    assert!(!alone(&host, 8, ORTHORY));
}

#[test]
fn the_writers_walk_is_pages_own_so_no_call_ends_it_early() {
    let host = host();
    for page in [8, 9] {
        send(&host, ORTHORY, make(page, Place::Shared)).unwrap();
        under_a_build_that_kept_no_writers(&host, ORTHORY, page, write(page));
    }
    assert!(!index_writers(&host), "one row of several is not the end");
    assert!(
        !alone(&host, 9, ORTHORY),
        "nothing answers alone before the walk has read its writers"
    );
    index_every_writer(&host);
    assert!(alone(&host, 8, ORTHORY));
    assert!(alone(&host, 9, ORTHORY));
}

#[test]
fn a_pass_over_pages_whole_already_answers_true_and_a_call_after_starts_another() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    under_a_build_that_kept_no_writers(&host, ORTHORY, 8, write(8));
    let mut calls = 0;
    while !index_writers(&host) {
        calls += 1;
    }
    assert!(calls > 0, "the pass that writes is followed by one more");
    assert!(walking(&host).is_none(), "a pass that ended keeps no place");
    assert!(
        index_writers(&host),
        "a new pass over a page whole already answers true at once"
    );
    assert!(alone(&host, 8, ORTHORY));
}

#[test]
fn an_edit_a_build_keeping_no_writers_made_after_the_walk_ended_is_never_read_as_one_writers() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    send(&host, ORTHORY, write(8)).unwrap();
    index_every_writer(&host);
    assert!(alone(&host, 8, ORTHORY));

    under_a_build_that_kept_no_writers(&host, TECH, 8, write(8));
    assert!(
        !alone(&host, 8, ORTHORY),
        "an edit whose writer pages has not read"
    );
    send(&host, ORTHORY, write(8)).unwrap();
    assert!(
        !alone(&host, 8, ORTHORY),
        "an edit under this build after it leaves the page short still"
    );
    index_every_writer(&host);
    assert!(
        !alone(&host, 8, ORTHORY),
        "the walk reads the writer it missed"
    );
    assert!(!alone(&host, 8, TECH));
}

#[test]
fn a_page_its_maker_alone_wrote_under_a_build_keeping_no_writers_is_its_alone_once_walked() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    under_a_build_that_kept_no_writers(&host, ORTHORY, 8, write(8));
    assert!(!alone(&host, 8, ORTHORY));
    index_every_writer(&host);
    assert!(alone(&host, 8, ORTHORY));
}

#[test]
fn an_edit_a_build_keeping_no_writers_made_behind_a_running_walk_is_read_before_it_ends() {
    let host = host();
    for page in [8, 9] {
        send(&host, ORTHORY, make(page, Place::Shared)).unwrap();
        under_a_build_that_kept_no_writers(&host, ORTHORY, page, write(page));
    }
    while walking(&host).map(|pass| pass.page) != Some(9) {
        assert!(!index_writers(&host));
    }
    under_a_build_that_kept_no_writers(&host, TECH, 8, write(8));
    index_every_writer(&host);
    assert!(
        !alone(&host, 8, ORTHORY),
        "a page the walk had passed when the edit landed"
    );
    assert!(alone(&host, 9, ORTHORY));
}

#[test]
fn an_edit_a_build_keeping_no_writers_made_behind_the_walks_place_in_a_page_is_read() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    under_a_build_that_kept_no_writers(&host, ORTHORY, 8, write(8));
    under_a_build_that_kept_no_writers(&host, ORTHORY, 8, write(8));
    assert!(!index_writers(&host));
    let pass = walking(&host).unwrap();
    assert_eq!(pass.page, 8, "the walk stands inside page 8");
    assert!(pass.after.is_some(), "past its first author");
    under_a_build_that_kept_no_writers(&host, TECH, 8, retitle(8));
    index_every_writer(&host);
    assert!(
        !alone(&host, 8, ORTHORY),
        "the newer run sorts before where the walk stood"
    );
}

#[test]
fn a_writer_whose_blocks_were_removed_since_is_still_read_by_the_walk() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    under_a_build_that_kept_no_writers(&host, TECH, 8, write(8));
    let removed = Op::Edit {
        page: 8,
        tag: 1,
        edits: vec![BlockEdit::Remove { block: 1 }],
    };
    send(&host, ORTHORY, removed).unwrap();
    index_every_writer(&host);
    assert!(
        !alone(&host, 8, ORTHORY),
        "a run keeps its author when the blocks it wrote go"
    );
}

fn label(host: &MockHost, account: u64, page: PageId) -> Option<conversations::Label> {
    let query = Query::Label {
        kind: "page".into(),
        id: page.to_string(),
    };
    match ask(host, account, query).unwrap() {
        Reply::Label(label) => label,
        other => panic!("{other:?}"),
    }
}

fn may_post(host: &MockHost, page: PageId, account: u64) -> bool {
    let query = Query::MayPost {
        kind: "page".into(),
        id: page.to_string(),
        sender: ::program::Principal::Account(account),
    };
    match ask(host, TECH, query).unwrap() {
        Reply::MayPost(may) => may,
        other => panic!("{other:?}"),
    }
}

#[test]
fn retell_kept_has_conversations_read_each_kept_page_again_and_no_other() {
    let host = host();
    for page in [6, 7, 8] {
        send(&host, ORTHORY, make(page, Place::Shared)).unwrap();
    }
    host.take_emitted();
    let mut after = None;
    loop {
        let list = PageRequest {
            after,
            limit: Some(2),
        };
        send(&host, TECH, Op::RetellKept { list }).unwrap();
        after = abi::decode::<Option<Vec<u8>>>(&host.borrow().output).unwrap();
        if after.is_none() {
            break;
        }
    }
    let retold: Vec<conversations::Op> = (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == conversations::PROGRAM)
        .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
        .collect();
    let retells_page_seven_alone = matches!(
        retold.as_slice(),
        [conversations::Op::Retell { kind, id }] if kind == "page" && id == "7"
    );
    assert!(retells_page_seven_alone, "{retold:?}");
}

#[test]
fn a_kept_pages_conversation_and_title_are_its_owners_alone() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    let query = Query::Discussable {
        kind: "page".into(),
        id: "7".into(),
    };
    let Reply::Discussable(Some(access)) = ask(&host, TECH, query).unwrap() else {
        panic!("a page is discussable");
    };
    assert_eq!(access.posting, conversations::Posting::Asked);
    assert!(may_post(&host, 7, ORTHORY));
    assert!(!may_post(&host, 7, TECH), "no one else posts in it");
    assert!(may_post(&host, 8, TECH));

    assert!(label(&host, TECH, 7).is_none());
    assert!(label(&host, ORTHORY, 7).is_some());
    assert!(label(&host, TECH, 8).is_some());
}
