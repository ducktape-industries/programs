//! Pages over a `MockChain` beside the program that keeps where each page sits: a page made under
//! one in its maker's Personal Workspace is that maker's alone from its first moment, and what no
//! one may file there is not made.
use ::program::{Error, MockChain, MockHost, Origin};
use hierarchy::{Child, Filing, Hierarchy, Parent, Spot};

use crate::*;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;

fn signed(account: u64) -> Origin {
    Origin::Signed(vec![account as u8; 32])
}

fn chain() -> MockChain {
    let roles = MockHost::roles_with(hierarchy::ROLE, hierarchy::PROGRAM);
    let mut chain = MockChain::founded(roles);
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<Pages>(PROGRAM);
    chain.seat::<Hierarchy>(hierarchy::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    let seated = [PROGRAM, hierarchy::PROGRAM, conversations::PROGRAM];
    for (program, number) in seated.into_iter().zip(900..) {
        chain.register(program, number);
    }
    for account in [ORTHORY, TECH] {
        chain.hold(vec![account as u8; 32], account);
    }
    chain.submit(signed(TECH), PROGRAM, &Op::Discuss).unwrap();
    chain
}

fn make(chain: &MockChain, by: u64, page: PageId, parent: Option<PageId>) -> Result<(), Error> {
    let made = Op::CreatePage {
        page,
        place: Place::Shared,
        parent,
        title: format!("page {page}"),
    };
    chain.submit(signed(by), PROGRAM, &made).map(drop)
}

fn address(page: PageId) -> String {
    format!("@{PROGRAM}/{page}")
}

fn keep_alone(chain: &MockChain, by: u64, page: PageId) {
    let folder = hierarchy::Op::CreateKept {
        name: "Mine".into(),
        description: String::new(),
        spot: Spot::Last,
    };
    let folder = (chain.submit(signed(by), hierarchy::PROGRAM, &folder)).unwrap();
    let filing = Filing {
        address: address(page),
        parent: Parent::Folder(abi::decode(&folder).unwrap()),
        spot: Spot::Last,
    };
    let filings = vec![filing];
    let file = hierarchy::Op::File { filings };
    chain.submit(signed(by), hierarchy::PROGRAM, &file).unwrap();
}

fn reads(chain: &MockChain, account: u64, page: PageId) -> bool {
    let list = PageRequest {
        after: None,
        limit: Some(20),
    };
    let is_answered = |query: Query| {
        chain
            .query_as::<_, Reply>(signed(account), PROGRAM, &query)
            .is_ok()
    };
    let its_row = is_answered(Query::Page { page });
    let its_text = is_answered(Query::Blocks { page, list });
    assert_eq!(its_row, its_text, "one reader of all of page {page}");
    its_text
}

fn discussed_by(chain: &MockChain, page: PageId) -> conversations::Readers {
    let asked = Query::Discussable {
        kind: "page".into(),
        id: page.to_string(),
    };
    match chain.query_as(signed(ORTHORY), PROGRAM, &asked).unwrap() {
        Reply::Discussable(Some(access)) => access.readers,
        other => panic!("{other:?}"),
    }
}

fn as_a_build_before_kept_rows_left_it(chain: &MockChain, pages: &[PageId]) {
    let state = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::state::KEEPERS.learned.remove(&state);
    for page in pages {
        crate::state::KEEPERS.kept.remove(&state, page);
    }
}

fn kept_for(chain: &MockChain, page: PageId) -> Option<u64> {
    let children = vec![Child::Entry(address(page))];
    let asked = hierarchy::Query::Kept { children };
    match chain.query(hierarchy::PROGRAM, &asked).unwrap() {
        hierarchy::Reply::Kept(kept) => kept[0].1,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_page_made_under_a_private_page_is_its_makers_alone_from_the_first() {
    let chain = chain();
    make(&chain, ORTHORY, 7, None).unwrap();
    keep_alone(&chain, ORTHORY, 7);
    make(&chain, ORTHORY, 9, Some(7)).unwrap();

    assert!(reads(&chain, ORTHORY, 9));
    assert!(!reads(&chain, TECH, 9), "read by someone else");
    assert_eq!(kept_for(&chain, 9), Some(ORTHORY));
}

#[test]
fn a_deleted_private_page_and_the_pages_under_it_stay_their_makers_alone() {
    let chain = chain();
    make(&chain, ORTHORY, 7, None).unwrap();
    keep_alone(&chain, ORTHORY, 7);
    make(&chain, ORTHORY, 9, Some(7)).unwrap();
    make(&chain, ORTHORY, 11, Some(9)).unwrap();

    let remove = Op::RemovePage { page: 7 };
    chain.submit(signed(ORTHORY), PROGRAM, &remove).unwrap();

    let all_stay_orthorys = |when: &str| {
        for page in [7, 9, 11] {
            assert!(reads(&chain, ORTHORY, page), "{page} {when}");
            assert!(!reads(&chain, TECH, page), "{page} {when}");
            assert_eq!(kept_for(&chain, page), Some(ORTHORY), "{page} {when}");
            let its_makers = conversations::Readers::Peers(vec![ORTHORY]);
            assert_eq!(discussed_by(&chain, page), its_makers, "{page} {when}");
        }
    };
    all_stay_orthorys("once deleted");
    as_a_build_before_kept_rows_left_it(&chain, &[7, 9, 11]);
    all_stay_orthorys("while not learned");
    make(&chain, TECH, 30, None).unwrap();
    all_stay_orthorys("once learned");
}

#[test]
fn a_page_under_anothers_private_page_is_not_made() {
    let chain = chain();
    make(&chain, ORTHORY, 7, None).unwrap();
    keep_alone(&chain, ORTHORY, 7);

    assert!(make(&chain, TECH, 9, Some(7)).is_err());
    let made = chain.query::<_, Reply>(PROGRAM, &Query::Page { page: 9 });
    assert!(!matches!(made, Ok(Reply::Page(Some(_)))), "{made:?}");
}

#[test]
fn a_page_made_under_a_shared_page_is_filed_there_and_read_by_everyone() {
    let chain = chain();
    make(&chain, ORTHORY, 7, None).unwrap();
    make(&chain, TECH, 9, Some(7)).unwrap();

    assert!(reads(&chain, ORTHORY, 9));
    let asked = hierarchy::Query::Where {
        addresses: vec![address(9)],
    };
    let filed: hierarchy::Reply = chain.query(hierarchy::PROGRAM, &asked).unwrap();
    let hierarchy::Reply::Where(filed) = filed else {
        panic!("{filed:?}");
    };
    assert_eq!(filed[0].1, Some(Parent::Entry(address(7))));
}
