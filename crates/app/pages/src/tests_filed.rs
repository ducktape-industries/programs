//! Pages over a `MockChain` beside the program that keeps where each page sits: a page made under
//! one in its maker's Personal Workspace is that maker's alone from its first moment, and what no
//! one may file there is not made. A page brought back is filed and read as it was before.
use ::program::{Blob, BlobId, Error, MockChain, MockHost, Origin, Program, interface_code};
use hierarchy::{Child, Filing, Hierarchy, Parent, Spot};

use crate::state::{PAGES, SPOT, TREE};
use crate::*;

/// The code a chain with no roster names for every program on it.
const EVERYONES: BlobId = BlobId::Sha256([0; 32]);
const AN_OLDER_BUILD: BlobId = BlobId::Sha256([1; 32]);
pub(crate) const ORTHORY: u64 = 15;
pub(crate) const TECH: u64 = 21;

pub(crate) fn signed(account: u64) -> Origin {
    Origin::Signed(vec![account as u8; 32])
}

fn chain() -> MockChain {
    arranged_by::<Hierarchy>(hierarchy::PROGRAM)
}

/// Pages where this program keeps where each thing sits.
pub(crate) fn arranged_by<P: Program>(arranger: &str) -> MockChain {
    let roles = MockHost::roles_with(hierarchy_trait::NAME, arranger);
    let mut chain = MockChain::founded(roles);
    identity_role::mock::answer_identity(&chain);
    chain.seat::<Pages>(PROGRAM);
    chain.seat::<P>(arranger);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    let seated = [PROGRAM, arranger, conversations::PROGRAM];
    for (program, number) in seated.into_iter().zip(900..) {
        chain.register(program, number);
    }
    for account in [ORTHORY, TECH] {
        chain.hold(vec![account as u8; 32], account);
    }
    let code = Blob {
        kind: "program".into(),
        body: interface_code::<Pages>(),
    };
    let pages = chain.host(PROGRAM);
    pages.borrow_mut().blobs.insert(EVERYONES, code);
    chain.init(PROGRAM, &()).unwrap();
    chain
}

pub(crate) fn make(
    chain: &MockChain,
    by: u64,
    page: PageId,
    parent: Option<PageId>,
) -> Result<(), Error> {
    let made = Op::CreatePage {
        page,
        place: Place::Shared,
        parent,
        title: format!("page {page}"),
    };
    chain.submit(signed(by), PROGRAM, &made).map(drop)
}

pub(crate) fn address(page: PageId) -> String {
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

pub(crate) fn reads(chain: &MockChain, account: u64, page: PageId) -> bool {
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

fn discussed_by(chain: &MockChain, page: PageId) -> resource_trait::Readers {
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
            let its_makers = resource_trait::Readers::Peers(vec![ORTHORY]);
            assert_eq!(discussed_by(&chain, page), its_makers, "{page} {when}");
        }
    };
    all_stay_orthorys("once deleted");
    as_a_build_before_kept_rows_left_it(&chain, &[7, 9, 11]);
    all_stay_orthorys("while not learned");
    make(&chain, TECH, 30, None).unwrap();
    all_stay_orthorys("once learned");
}

fn filed_under(chain: &MockChain, page: PageId) -> Option<Parent> {
    let asked = hierarchy::Query::Where {
        addresses: vec![address(page)],
    };
    let answer = chain.query_as(signed(ORTHORY), hierarchy::PROGRAM, &asked);
    match answer.unwrap() {
        hierarchy::Reply::Where(filed) => filed[0].1.clone(),
        other => panic!("{other:?}"),
    }
}

fn left_filed_nowhere(chain: &MockChain, pages: impl IntoIterator<Item = PageId>) {
    let addresses = pages.into_iter().map(address).collect();
    let unfile = hierarchy::Op::Unfile { addresses };
    chain
        .submit(signed(ORTHORY), hierarchy::PROGRAM, &unfile)
        .unwrap();
}

fn removed_as_told_to(chain: &MockChain, reader: u64) -> PageRows<RemovedPage> {
    let asked = Query::Removed {
        account: ORTHORY,
        list: PageRequest::first(1),
    };
    match chain.query_as(signed(reader), PROGRAM, &asked).unwrap() {
        Reply::Removed(removed) => removed,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_page_brought_back_is_filed_where_it_was_with_the_pages_it_held() {
    let chain = chain();
    make(&chain, ORTHORY, 7, None).unwrap();
    make(&chain, ORTHORY, 9, Some(7)).unwrap();
    make(&chain, TECH, 11, Some(9)).unwrap();
    let under = |page| Some(Parent::Entry(address(page)));

    let send = |op: Op| chain.submit(signed(ORTHORY), PROGRAM, &op).unwrap();
    send(Op::RemovePage { page: 9 });
    assert_eq!([9, 11].map(|page| filed_under(&chain, page)), [None, None]);
    send(Op::BringBack { page: 9 });
    let filed = [9, 11].map(|page| filed_under(&chain, page));
    assert_eq!(filed, [under(7), under(9)]);
    assert_eq!(discussed_by(&chain, 9), resource_trait::Readers::Anyone);
}

#[test]
fn a_private_page_is_brought_back_by_its_maker_and_nobody_else_learns_it_was_there() {
    let chain = chain();
    make(&chain, ORTHORY, 7, None).unwrap();
    keep_alone(&chain, ORTHORY, 7);
    make(&chain, ORTHORY, 9, Some(7)).unwrap();
    let before = filed_under(&chain, 7);
    make(&chain, ORTHORY, 20, None).unwrap();
    for page in [20, 9, 7] {
        let remove = Op::RemovePage { page };
        chain.submit(signed(ORTHORY), PROGRAM, &remove).unwrap();
    }

    let told = removed_as_told_to(&chain, TECH);
    let pages: Vec<PageId> = told.items.iter().map(|removed| removed.page).collect();
    assert_eq!((pages, told.next), (vec![20], None));
    let own = removed_as_told_to(&chain, ORTHORY);
    assert!(own.next.is_some(), "its maker is told of the others too");

    let refusal = |page: PageId| {
        let back = Op::BringBack { page };
        let refused = chain.submit(signed(TECH), PROGRAM, &back).unwrap_err();
        let said = refused.message.replace(&page.to_string(), "N");
        (refused.code, said)
    };
    let never_made = 8;
    assert_eq!(refusal(7), refusal(never_made));

    for page in [9, 7] {
        let back = Op::BringBack { page };
        chain.submit(signed(ORTHORY), PROGRAM, &back).unwrap();
        for private in [7, 9] {
            assert!(
                !reads(&chain, TECH, private),
                "{private} once {page} is back"
            );
        }
    }
    assert!(reads(&chain, ORTHORY, 7));
    assert_eq!(filed_under(&chain, 7), before);
    assert_eq!(filed_under(&chain, 9), Some(Parent::Entry(address(7))));
    let its_makers = resource_trait::Readers::Peers(vec![ORTHORY]);
    assert_eq!(discussed_by(&chain, 7), its_makers);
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

#[test]
fn an_upgrade_files_each_page_filed_nowhere_where_an_earlier_build_kept_it() {
    let chain = chain();
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for page in 6..=12 {
        make(&chain, ORTHORY, page, None).unwrap();
    }
    left_filed_nowhere(&chain, 6..=12);
    chain
        .submit(signed(ORTHORY), PROGRAM, &Op::RemovePage { page: 6 })
        .unwrap();
    let by_hand = Filing {
        address: address(9),
        parent: Parent::Top,
        spot: Spot::Last,
    };
    let filings = vec![by_hand];
    let file = hierarchy::Op::File { filings };
    chain
        .submit(signed(ORTHORY), hierarchy::PROGRAM, &file)
        .unwrap();
    let in_the_tree = [
        (None, 0x80, 7),
        (Some(7), 0x40, 10),
        (Some(7), 0x80, 8),
        (Some(7), 0xc0, 9),
        (Some(6), 0x80, 12),
    ];
    for (parent, pos, page) in in_the_tree {
        TREE.put(&run(), &(None, parent, vec![pos]), &page);
        SPOT.put(&run(), &page, &vec![pos]);
    }
    let mut in_its_row_alone = PAGES.get(&run(), &11).unwrap().unwrap();
    in_its_row_alone.parent = Some(7);
    PAGES.put(&run(), &11, &in_its_row_alone);

    let old_rows_left = || {
        let left = |prefix| !run().scan(::program::Range::prefix(prefix)).is_empty();
        left(TREE.prefix()) || left(SPOT.prefix())
    };
    chain.upgrade(PROGRAM, AN_OLDER_BUILD).unwrap();
    for sent in 0..100 {
        chain.submit(signed(TECH), PROGRAM, &Op::CarryOn).unwrap();
        if !old_rows_left() {
            break;
        }
        assert!(sent < 99, "the walks end");
    }
    let asked = hierarchy::Query::Where {
        addresses: (7..=12).map(address).collect(),
    };
    let answered = chain.query(hierarchy::PROGRAM, &asked).unwrap();
    let hierarchy::Reply::Where(filed) = answered else {
        panic!("Where answers Where")
    };
    let filed: Vec<_> = filed.into_iter().map(|(_, parent)| parent).collect();
    let under_seven = || Some(Parent::Entry(address(7)));
    assert_eq!(
        filed,
        [
            None,
            under_seven(),
            Some(Parent::Top),
            under_seven(),
            under_seven(),
            None
        ]
    );
    let level = hierarchy::Query::Level {
        parent: Parent::Entry(address(7)),
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    };
    let hierarchy::Reply::Level(level) = chain.query(hierarchy::PROGRAM, &level).unwrap() else {
        panic!("Level answers Level")
    };
    let in_order: Vec<_> = (level.items.into_iter())
        .map(|placed| match placed {
            hierarchy::Placed::Entry(entry) => entry.address,
            hierarchy::Placed::Folder(folder) => folder.name,
        })
        .collect();
    assert_eq!(in_order, [address(10), address(8), address(11)]);
}

#[test]
fn a_page_taken_out_after_the_workspace_was_told_where_it_sat_stays_out() {
    let chain = chain();
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for page in [7, 8, 9] {
        make(&chain, ORTHORY, page, None).unwrap();
    }
    left_filed_nowhere(&chain, [7, 8, 9]);
    TREE.put(&run(), &(None, Some(7), vec![0x80]), &8);
    SPOT.put(&run(), &8, &vec![0x80]);
    let mut in_its_row_alone = PAGES.get(&run(), &9).unwrap().unwrap();
    in_its_row_alone.parent = Some(7);
    PAGES.put(&run(), &9, &in_its_row_alone);
    let tell = || {
        chain.upgrade(PROGRAM, AN_OLDER_BUILD).unwrap();
        for _ in 0..12 {
            chain.submit(signed(TECH), PROGRAM, &Op::CarryOn).unwrap();
        }
    };
    let filed = || {
        let asked = hierarchy::Query::Where {
            addresses: vec![address(8), address(9)],
        };
        let answered = chain.query(hierarchy::PROGRAM, &asked).unwrap();
        let hierarchy::Reply::Where(filed) = answered else {
            panic!("Where answers Where")
        };
        let parents: Vec<_> = filed.into_iter().map(|(_, parent)| parent).collect();
        parents
    };
    tell();
    let under_seven = || Some(Parent::Entry(address(7)));
    assert_eq!(filed(), [under_seven(), under_seven()]);
    left_filed_nowhere(&chain, [8, 9]);
    tell();
    assert_eq!(filed(), [None, None]);
}
