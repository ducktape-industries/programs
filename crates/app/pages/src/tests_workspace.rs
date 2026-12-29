//! What pages tells the program filling the hierarchy role: a made page registered for everyone or
//! filed under its parent for its maker in the same act, a removed page ended, and the pages made
//! before a page at a time, then registers_all; landing beside that program, from the block after.
use ::program::{Env, Error, MockHost, Program};
use store::PageRequest;

use crate::*;

const WORKSPACE: &str = "workspace-tree";
const ORTHORY: u64 = 15;

fn env() -> Env {
    let signed = MockHost::env(PROGRAM).signed([ORTHORY as u8; 32], Some(ORTHORY));
    let roles = (signed.roles.iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(hierarchy_trait::NAME.to_owned(), WORKSPACE.to_owned())])
        .collect();
    Env {
        height: 77,
        roles,
        ..signed
    }
}

fn nothing_kept(request: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(hierarchy_trait::mock::kept(request, |_| None))
}

fn host() -> MockHost {
    let host = MockHost::default();
    let workspace: ::program::Sibling = Box::new(|_, request| nothing_kept(request));
    host.borrow_mut()
        .siblings
        .insert(WORKSPACE.into(), workspace);
    host
}

fn send(host: &MockHost, op: Op) -> Result<(), Error> {
    host.attempt(|| Pages::execute(&host.exec(env()), op))
}

fn make(page: PageId) -> Op {
    make_under(page, None)
}

fn make_under(page: PageId, parent: Option<PageId>) -> Op {
    Op::CreatePage {
        page,
        place: Place::Shared,
        parent,
        title: format!("page {page}"),
    }
}

fn told(host: &MockHost) -> Vec<hierarchy_trait::Op> {
    (host.take_emitted().into_iter())
        .filter(|emitted| emitted.message.target == WORKSPACE)
        .map(|emitted| {
            assert!(
                emitted.as_its_emitter(),
                "pages tells the workspace as itself"
            );
            hierarchy_trait::mock::told(&emitted.message.payload)
        })
        .collect()
}

fn made_now(address: &str, under: Option<&str>) -> hierarchy_trait::Op {
    hierarchy_trait::Op::Made(vec![hierarchy_trait::Made {
        address: address.into(),
        members: Vec::new(),
        under: under.map(str::to_owned),
        by: Some(ORTHORY),
    }])
}

fn registered(addresses: &[&str]) -> hierarchy_trait::Op {
    let made = (addresses.iter())
        .map(|address| hierarchy_trait::Made {
            address: (*address).into(),
            members: Vec::new(),
            under: None,
            by: None,
        })
        .collect();
    hierarchy_trait::Op::Made(made)
}

#[test]
fn a_page_an_earlier_build_kept_a_parent_for_is_registered_under_it_before_its_parent_is_let_go() {
    let host = host();
    for page in [7, 8, 9] {
        send(&host, make(page)).unwrap();
    }
    let mut row = crate::state::PAGES
        .get(&host.exec(env()), &9)
        .unwrap()
        .unwrap();
    row.parent = Some(7);
    crate::state::PAGES.put(&host.exec(env()), &9, &row);
    told(&host);
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    let once_the_parent_is_let_go = registered(&[
        "@ducktape-industries/pages/7",
        "@ducktape-industries/pages/8",
        "@ducktape-industries/pages/9",
    ]);
    let mut expected = once_the_parent_is_let_go.clone();
    if let hierarchy_trait::Op::Made(made) = &mut expected {
        let parent = "@ducktape-industries/pages/7".into();
        made[2].under = Some(parent);
    }
    let registered: Vec<_> = (told(&host).into_iter())
        .filter(|op| matches!(op, hierarchy_trait::Op::Made(_)))
        .collect();
    assert_eq!(registered, [expected, once_the_parent_is_let_go]);
    let kept = || {
        let row = crate::state::PAGES.get(&host.exec(env()), &9).unwrap();
        row.unwrap().parent
    };
    assert_eq!(kept(), None);

    row.parent = Some(7);
    crate::state::PAGES.put(&host.exec(env()), &9, &row);
    let with_no_workspace = MockHost::env(PROGRAM);
    moves::walked(
        || host.exec(with_no_workspace.clone()),
        crate::upgrade::MOVES,
    );
    assert_eq!(kept(), Some(7), "a parent no workspace was told of stays");
}

fn walk(host: &MockHost, after: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let list = PageRequest {
        after,
        limit: Some(2),
    };
    crate::workspace::register_existing_page(&host.exec(env()), list).unwrap()
}

#[test]
fn a_made_page_is_registered_for_everyone_and_a_removed_page_ended_until_it_is_back() {
    let host = host();
    send(&host, make(7)).unwrap();
    assert_eq!(
        told(&host),
        [made_now("@ducktape-industries/pages/7", None)]
    );
    send(&host, Op::RemovePage { page: 7 }).unwrap();
    let ended = hierarchy_trait::Op::Ended(vec!["@ducktape-industries/pages/7".into()]);
    assert_eq!(told(&host), [ended]);
    send(&host, Op::BringBack { page: 7 }).unwrap();
    let back = hierarchy_trait::Op::BroughtBack("@ducktape-industries/pages/7".into());
    assert_eq!(told(&host), [back], "back, and nothing of where it goes");
}

#[test]
fn a_page_made_under_another_is_filed_there_for_its_maker_and_pages_keeps_no_parent() {
    let host = host();
    send(&host, make(7)).unwrap();
    told(&host);
    send(&host, make_under(9, Some(7))).unwrap();
    let filed = made_now(
        "@ducktape-industries/pages/9",
        Some("@ducktape-industries/pages/7"),
    );
    assert_eq!(told(&host), [filed]);
    let row = crate::state::PAGES.get(&host.exec(env()), &9).unwrap();
    assert_eq!(row.unwrap().parent, None);
    assert!(send(&host, make_under(10, Some(8))).is_err(), "no page 8");
}

#[test]
fn the_pages_made_before_are_registered_a_page_at_a_time() {
    let host = host();
    for page in [7, 8, 9] {
        send(&host, make(page)).unwrap();
    }
    send(&host, Op::RemovePage { page: 8 }).unwrap();
    told(&host);
    let next = walk(&host, None);
    assert!(next.is_some());
    assert_eq!(told(&host), [registered(&["@ducktape-industries/pages/7"])]);
    assert_eq!(walk(&host, next), None);
    assert_eq!(told(&host), [registered(&["@ducktape-industries/pages/9"])]);
}

#[test]
fn pages_landing_in_the_block_that_fills_the_hierarchy_role_tells_it_from_the_block_after() {
    let host = host();
    Pages::init(&host.exec(MockHost::env(PROGRAM)), &[]).unwrap();
    let sent = host.take_emitted();
    let sent_to = |to: &str| (sent.iter().filter(|sent| sent.message.target == to)).count();
    assert_eq!((sent_to(WORKSPACE), sent_to("scheduler")), (0, 1));
    let mut heard = Vec::new();
    for _ in crate::upgrade::MOVES {
        send(&host, Op::CarryOn).unwrap();
        heard.extend(told(&host));
    }
    assert!(heard.contains(&hierarchy_trait::Op::ToldAll));
}
