//! What pages answers of a page to whoever talks about it, and that no network's older comments are
//! left behind by a change of its code.
use ::program::{BlobId, MockHost, Principal, Program, QueryCtx, Upgrade};

use crate::*;

const ADA: u64 = 1;
const BO: u64 = 2;
const PAGE: PageId = 7;

fn ask(host: &MockHost, query: Query) -> Result<Reply, ::program::Error> {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    Pages::query(&ctx, query)
}

fn made() -> MockHost {
    let host = MockHost::default();
    let page = Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "Notes".into(),
    };
    let signed = MockHost::env(PROGRAM).signed([ADA as u8; 32], Some(ADA));
    Pages::execute(&host.exec(signed), page).unwrap();
    host
}

#[test]
fn a_page_is_heard_by_default_by_whoever_made_it_and_its_conversation_uses_no_threads() {
    let host = made();
    let hearing = |id: String| match ask(
        &host,
        Query::Hearing {
            kind: "page".into(),
            id,
        },
    )
    .unwrap()
    {
        Reply::Hearing(hearing) => hearing,
        other => panic!("Hearing answers who hears a page, not {other:?}"),
    };
    let owned = resource_trait::Hearing {
        owner: Some(ADA),
        level: resource_trait::Level::All,
    };
    assert_eq!(hearing(PAGE.to_string()), Some(owned));
    assert_eq!(hearing("404".into()), None);
    let ctx = host.query(MockHost::env(PROGRAM));
    let access = <Pages as resource_trait::Resources>::access(&ctx, "page", &PAGE.to_string());
    assert!(!access.unwrap().expect("a page is talked about").threads);
}

#[test]
fn a_page_link_names_its_page_and_nothing_else() {
    let host = made();
    let link = |tail: &[&str]| match ask(
        &host,
        Query::Link {
            tail: tail.iter().map(|part| part.to_string()).collect(),
        },
    )
    .unwrap()
    {
        Reply::Link(named) => named,
        other => panic!("Link answers what a page link names, not {other:?}"),
    };
    let page = Some(resource_trait::before::Linked {
        kind: "page".to_owned(),
        id: PAGE.to_string(),
        seq: None,
    });
    assert_eq!(link(&[&PAGE.to_string()]), page);
    assert_eq!(link(&["seven"]), None);
    assert_eq!(link(&[&PAGE.to_string(), "run", "3"]), None);
    assert_eq!(link(&[]), None);
}

#[test]
fn a_home_page_takes_posts_from_its_owner_alone() {
    let host = MockHost::default();
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Home(ADA),
        parent: None,
        title: "Mine".into(),
    };
    let signed = MockHost::env(PROGRAM).signed([ADA as u8; 32], Some(ADA));
    Pages::execute(&host.exec(signed), made).unwrap();
    let may = |who: u64| match ask(
        &host,
        Query::MayPost {
            kind: "page".into(),
            id: PAGE.to_string(),
            sender: Principal::Account(who),
        },
    )
    .unwrap()
    {
        Reply::MayPost(may) => may,
        other => panic!("MayPost answers a bool, not {other:?}"),
    };
    assert!(may(ADA));
    assert!(!may(BO));
}

#[test]
fn a_network_whose_pages_still_keep_comments_goes_on_with_the_code_that_hands_them_over() {
    let host = made();
    let upgraded = || {
        let ctx = host.exec(MockHost::env(PROGRAM));
        Pages::upgraded(Upgrade::new(ctx, BlobId::Sha256([0; 32])))
    };
    upgraded().unwrap();
    for kept in ["notes/7", "follower/7", "handed-through"] {
        let ctx = host.exec(MockHost::env(PROGRAM));
        ctx.set(kept.as_bytes().to_vec(), vec![1]);
        let refused = upgraded().unwrap_err();
        assert_eq!(refused.code, ::program::code::WRONG_STATE, "{refused:?}");
        ctx.delete(kept.as_bytes().to_vec());
    }
    upgraded().unwrap();
}
