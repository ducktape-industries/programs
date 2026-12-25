//! Who is on a page now: the live room of a page everyone reads, which ends as the page is kept or
//! removed, and the account that keeps its own place to itself.
use std::cell::Cell;
use std::rc::Rc;

use ::program::live::{Grant, key};
use ::program::{MockHost, code};
use identity_contract::mock::{HostIdentity as _, Roster};
use identity_contract::{Category, Kind as Whose, Profile, Standing};

use crate::tests_kept::{
    ORTHORY, TECH, ask, beside_a_workspace, make, orthory_keeps_page_seven, send, told,
};
use crate::*;

fn no_page_is_kept(request: &[u8]) -> Vec<u8> {
    let hierarchy::Query::Kept { children } = abi::decode(request).unwrap() else {
        panic!("pages asks the workspace only whom it keeps a page for");
    };
    let kept = children.into_iter().map(|child| (child, None)).collect();
    abi::encode(&hierarchy::Reply::Kept(kept))
}

struct Seat {
    host: MockHost,
    keeps: Rc<Cell<bool>>,
}

fn page_seven() -> Seat {
    let keeps = Rc::new(Cell::new(false));
    let kept = keeps.clone();
    let host = beside_a_workspace(move |request| match kept.get() {
        true => orthory_keeps_page_seven(request),
        false => Ok(no_page_is_kept(request)),
    });
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    Seat { host, keeps }
}

fn presence(host: &MockHost, account: u64) -> Option<Presence> {
    match ask(host, account, Query::Presence { page: 7, account }).unwrap() {
        Reply::Presence(presence) => presence.map(|presence| presence.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn grant(host: &MockHost) -> Option<Grant> {
    let reads = host.query(MockHost::env(PROGRAM));
    reads.record(key("page/7", None)).unwrap()
}

#[test]
fn on_an_open_page_each_says_its_own_place_and_hears_everyone() {
    let Seat { host, .. } = page_seven();
    let there = Presence {
        room: "page/7".into(),
        shown: true,
    };
    assert_eq!(presence(&host, TECH), Some(there));
    assert_eq!(grant(&host), None, "nobody has opened it");
    send(&host, TECH, Op::PrepareLive { page: 7 }).unwrap();
    assert_eq!(grant(&host), Some(pages_contract::presence::grant()));
}

#[test]
fn a_page_shows_nobody_while_a_personal_workspace_keeps_it() {
    let Seat { host, keeps } = page_seven();
    send(&host, TECH, Op::PrepareLive { page: 7 }).unwrap();
    keeps.set(true);
    told(&host, 7).unwrap();
    assert_eq!(grant(&host), None);
    assert_eq!(presence(&host, ORTHORY), None);
    for account in [ORTHORY, TECH] {
        assert!(send(&host, account, Op::PrepareLive { page: 7 }).is_err());
    }
    keeps.set(false);
    told(&host, 7).unwrap();
    assert!(grant(&host).is_some());
    assert!(presence(&host, TECH).is_some());
}

#[test]
fn a_removed_page_shows_nobody() {
    let Seat { host, .. } = page_seven();
    send(&host, TECH, Op::PrepareLive { page: 7 }).unwrap();
    send(&host, ORTHORY, Op::RemovePage { page: 7 }).unwrap();
    assert_eq!(grant(&host), None);
    assert_eq!(presence(&host, ORTHORY), None);
    let refused = send(&host, TECH, Op::PrepareLive { page: 7 }).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

#[test]
fn an_account_keeps_its_own_place_to_itself_until_it_shows_it_again() {
    let Seat { host, .. } = page_seven();
    let shown = |account| presence(&host, account).expect("the page is open").shown;
    for _ in 0..2 {
        send(&host, TECH, Op::ShowPlace { shown: false }).unwrap();
    }
    assert!(!shown(TECH));
    assert!(shown(ORTHORY));
    send(&host, TECH, Op::ShowPlace { shown: true }).unwrap();
    assert!(shown(TECH));
}

#[test]
fn an_agent_which_nobody_sees_on_a_page_is_sent_to_the_person_it_does_it_for() {
    let Seat { host, .. } = page_seven();
    let agent = Whose::Program {
        manager: ORTHORY,
        category: Category::Agent,
        standing: Standing::Active,
        script: None,
    };
    let people = [(ORTHORY, Whose::User), (TECH, agent)];
    let profiles = people.map(|(number, kind)| Profile {
        number,
        name: format!("a{number}"),
        kind,
    });
    host.identity(Roster::from(profiles.to_vec()));
    let refused = send(&host, TECH, Op::ShowPlace { shown: false }).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let ends = MockHost::env(PROGRAM).ask_to_sign(::program::WHOEVER_ASKED, "this op");
    assert!(refused.to_string().ends_with(&ends), "{refused}");
    send(&host, ORTHORY, Op::ShowPlace { shown: false }).unwrap();
}
