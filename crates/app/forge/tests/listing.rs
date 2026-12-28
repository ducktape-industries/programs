//! What forge's listings read of each repository: how many are not archived, one owner's own by
//! ownership's record, and the counts on a card, each kept as repositories, refs, changes and
//! owners move, and made once for the repositories from before forge kept them.
use crate::common;
use common::*;

use forge::tables::{
    CHANGES, CUSTODY, OPEN_CHANGES_BY_SOURCE, REFS, REPO_COUNT, REPO_INDEX, REPOS_BY_OWNER,
    REPOS_INDEXED,
};
use forge::{RepoCard, Revision};
use ownership::Party;
use program::{schema, section};

const ADA: Party = Party::Account(11);
const BO: Party = Party::Account(12);

fn owning() -> MemorySandbox {
    let mut sandbox = MemorySandbox::default();
    sandbox
        .chain
        .seat::<ownership::Ownership>(ownership::PROGRAM);
    sandbox.chain.register(ownership::PROGRAM, 903);
    sandbox.chain.init(forge::PROGRAM, &bounds()).unwrap();
    sandbox
}

fn make(sandbox: &MemorySandbox, who: &[u8], height: u64, repo: &str) {
    let create = Op::Create {
        repo: repo.into(),
        hash: HashKind::Sha1,
    };
    signed_op(sandbox, who, height, &create).unwrap();
}

fn archive(sandbox: &MemorySandbox, who: &[u8], height: u64, repo: &str, archived: bool) {
    let archive = Op::Archive {
        repo: repo.into(),
        archived,
    };
    signed_op(sandbox, who, height, &archive).unwrap();
}

fn hand(sandbox: &MemorySandbox, who: &[u8], repo: &str, to: Party) {
    let transfer = ownership::Op::Transfer {
        program: forge::PROGRAM.into(),
        key: CUSTODY.key(&repo.to_owned()),
        to,
    };
    sandbox
        .chain
        .submit(Origin::Signed(who.to_vec()), ownership::PROGRAM, &transfer)
        .unwrap();
}

fn count(sandbox: &MemorySandbox) -> u64 {
    let Reply::RepoCount { repos, .. } = sandbox
        .chain
        .query(forge::PROGRAM, &Query::RepoCount)
        .unwrap()
    else {
        panic!("RepoCount answers the count")
    };
    repos
}

fn owned_page(
    sandbox: &MemorySandbox,
    owner: &Party,
    page: PageRequest,
) -> (Vec<String>, PageRequest) {
    let asked = Query::OwnedRepos {
        owner: owner.clone(),
        page,
    };
    let Reply::OwnedRepos { page, .. } = sandbox.chain.query(forge::PROGRAM, &asked).unwrap()
    else {
        panic!("OwnedRepos answers cards")
    };
    let names = page.items.into_iter().map(|card| card.name).collect();
    let next = PageRequest {
        after: page.next,
        limit: Some(1),
    };
    (names, next)
}

fn owned(sandbox: &MemorySandbox, owner: &Party) -> Vec<String> {
    owned_page(sandbox, owner, PageRequest::first(128)).0
}

fn card(sandbox: &MemorySandbox, repo: &str) -> RepoCard {
    let mut page = PageRequest::first(128);
    let card = loop {
        let asked = Query::RepoCards { page };
        let Reply::RepoCards { page: listed, .. } =
            sandbox.chain.query(forge::PROGRAM, &asked).unwrap()
        else {
            panic!("RepoCards answers cards")
        };
        if let Some(card) = listed.items.into_iter().find(|card| card.name == repo) {
            break card;
        }
        page = PageRequest {
            after: Some(listed.next.expect("a listed repository")),
            limit: Some(128),
        };
    };
    let alone = Query::RepoCard { repo: repo.into() };
    let alone: Reply = sandbox.chain.query(forge::PROGRAM, &alone).unwrap();
    assert_eq!(alone, Reply::RepoCard(card.clone()));
    card
}

fn counts(card: &RepoCard) -> (u64, u64, u64) {
    (card.branches, card.tags, card.open_changes)
}

fn before_the_index(sandbox: &MemorySandbox) {
    let prefixes = [
        REPO_INDEX.prefix().as_bytes().to_vec(),
        REPOS_BY_OWNER.prefix().as_bytes().to_vec(),
        REPO_COUNT.key(),
        REPOS_INDEXED.key(),
    ];
    let mut host = sandbox.forge.borrow_mut();
    let kept = |key: &Vec<u8>| !prefixes.iter().any(|prefix| key.starts_with(prefix));
    host.state.retain(|key, _| kept(key));
}

fn upgraded(sandbox: &MemorySandbox) {
    let is_walk = |key: &[u8]| key.starts_with(b"moves/");
    let mut host = sandbox.forge.borrow_mut();
    host.state.retain(|key, _| !is_walk(key));
}

fn walk(sandbox: &MemorySandbox) {
    signed_op(sandbox, STRANGER, 20, &Op::CarryOn).unwrap();
}

fn index(sandbox: &MemorySandbox) {
    for _ in 0..12 {
        walk(sandbox);
    }
}

fn indexed(sandbox: &MemorySandbox, repo: &str) -> bool {
    let row = REPO_INDEX.key(&repo.to_owned());
    sandbox.forge.borrow().state.contains_key(&row)
}

#[test]
fn the_count_is_of_the_repositories_not_archived() {
    let sandbox = owning();
    assert_eq!(count(&sandbox), 0);
    for (height, repo) in [(1, "one"), (2, "two"), (3, "three")] {
        make(&sandbox, OWNER, height, repo);
    }
    assert_eq!(count(&sandbox), 3);
    archive(&sandbox, OWNER, 4, "two", true);
    assert_eq!(count(&sandbox), 2);
    let settings = Settings::default();
    let written = Op::Configure {
        repo: "one".into(),
        settings,
    };
    signed_op(&sandbox, OWNER, 5, &written).unwrap();
    assert_eq!(count(&sandbox), 2);
    archive(&sandbox, OWNER, 6, "two", false);
    assert_eq!(count(&sandbox), 3);
}

#[test]
fn an_owners_repositories_are_listed_by_latest_activity_a_page_at_a_time() {
    let sandbox = owning();
    make(&sandbox, OWNER, 1, "one");
    make(&sandbox, OWNER, 2, "two");
    make(&sandbox, WRITER, 3, "theirs");
    make(&sandbox, OWNER, 4, "three");
    assert_eq!(owned(&sandbox, &ADA), ["three", "two", "one"]);
    assert_eq!(owned(&sandbox, &BO), ["theirs"]);
    let written = Op::Configure {
        repo: "one".into(),
        settings: Settings::default(),
    };
    signed_op(&sandbox, OWNER, 5, &written).unwrap();
    let mut walked = Vec::new();
    let mut page = PageRequest::first(1);
    loop {
        let (names, next) = owned_page(&sandbox, &ADA, page);
        assert_eq!(names.len(), 1);
        walked.extend(names);
        page = next;
        if page.after.is_none() {
            break;
        }
    }
    assert_eq!(walked, ["one", "three", "two"]);
    archive(&sandbox, OWNER, 6, "three", true);
    assert_eq!(owned(&sandbox, &ADA), ["one", "two"]);
    archive(&sandbox, OWNER, 7, "three", false);
    assert_eq!(owned(&sandbox, &ADA), ["three", "one", "two"]);
}

#[test]
fn a_repository_handed_over_is_listed_under_its_new_owner() {
    let sandbox = owning();
    make(&sandbox, OWNER, 1, "one");
    make(&sandbox, OWNER, 2, "two");
    hand(&sandbox, OWNER, "one", BO);
    assert_eq!(owned(&sandbox, &ADA), ["two"]);
    assert_eq!(owned(&sandbox, &BO), ["one"]);
    assert_eq!(card(&sandbox, "one").repo.owner, person(OWNER));
    let group = ownership::Op::CreateGroup {
        name: "team".into(),
        manager: BO,
        members: vec![11, 12],
    };
    let made = Origin::Signed(WRITER.to_vec());
    let made = sandbox
        .chain
        .submit(made, ownership::PROGRAM, &group)
        .unwrap();
    let team = Party::Group(abi::decode(&made).unwrap());
    hand(&sandbox, WRITER, "one", team.clone());
    assert_eq!(owned(&sandbox, &BO), [""; 0]);
    assert_eq!(owned(&sandbox, &team), ["one"]);
    archive(&sandbox, OWNER, 3, "two", true);
    hand(&sandbox, OWNER, "two", BO);
    assert_eq!(owned(&sandbox, &BO), [""; 0]);
    archive(&sandbox, OWNER, 4, "two", false);
    assert_eq!(owned(&sandbox, &BO), ["two"]);
    assert_eq!(count(&sandbox), 2);
}

#[test]
fn a_program_is_the_account_it_acts_as() {
    let sandbox = owning();
    make(&sandbox, OWNER, 1, "one");
    hand(
        &sandbox,
        OWNER,
        "one",
        Party::Program(common::sandbox::WATCHER.into()),
    );
    let watcher = Party::Account(901);
    assert_eq!(owned(&sandbox, &watcher), ["one"]);
    assert_eq!(
        owned(&sandbox, &Party::Program(common::sandbox::WATCHER.into())),
        ["one"]
    );
}

fn change(sandbox: &MemorySandbox, height: u64, from: &str) -> u64 {
    let open = Op::ChangeOpen {
        repo: "one".into(),
        from: Revision::Ref(from.as_bytes().to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Teach a".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    let answer = signed_op(sandbox, OWNER, height, &open).unwrap();
    let forge::OpReply::Change { n, .. } = abi::decode(&answer).unwrap() else {
        panic!("ChangeOpen answers the change")
    };
    n
}

fn worked() -> (MemorySandbox, Oid) {
    let sandbox = owning();
    make(&sandbox, OWNER, 1, "one");
    let mut store = MemoryObjects::new(Hash::Sha1);
    let main = file_commit(&mut store, &[], 1, &[("a", b"1\n")]);
    let feature = file_commit(&mut store, &[main], 2, &[("a", b"2\n")]);
    let zero = Hash::Sha1.zero();
    let refs = [
        (zero, main, "refs/heads/main"),
        (zero, feature, "refs/heads/feature"),
        (zero, feature, "refs/heads/other"),
        (zero, main, "refs/tags/v1"),
        (zero, main, "refs/notes/x"),
    ];
    let pack = pack_of(&store, &all_ids(&store));
    push(&sandbox, OWNER, "one", &refs, &pack).unwrap();
    (sandbox, feature)
}

#[test]
fn a_cards_counts_follow_each_ref_and_change() {
    let (sandbox, feature) = worked();
    assert_eq!(counts(&card(&sandbox, "one")), (3, 1, 0));
    let first = change(&sandbox, 2, "refs/heads/feature");
    change(&sandbox, 3, "refs/heads/other");
    assert_eq!(counts(&card(&sandbox, "one")), (3, 1, 2));
    let close = Op::ChangeClose {
        repo: "one".into(),
        n: first,
    };
    signed_op(&sandbox, OWNER, 4, &close).unwrap();
    assert_eq!(counts(&card(&sandbox, "one")), (3, 1, 1));
    let delete = Op::DeleteBranch {
        repo: "one".into(),
        branch: b"refs/heads/feature".to_vec(),
        expected: feature.to_hex(),
    };
    signed_op(&sandbox, OWNER, 5, &delete).unwrap();
    let kept = card(&sandbox, "one");
    assert_eq!(counts(&kept), (2, 1, 1));
    assert_eq!(kept.repo.refs_count, 4);
    before_the_index(&sandbox);
    assert_eq!(card(&sandbox, "one"), kept);
}

#[test]
fn a_card_shows_the_counts_forge_keeps_and_counts_no_ref_or_change() {
    let (sandbox, _) = worked();
    let n = change(&sandbox, 2, "refs/heads/feature");
    let shown = card(&sandbox, "one");
    assert_eq!(counts(&shown), (3, 1, 1));
    let one = || "one".to_owned();
    let feature = b"refs/heads/feature".to_vec();
    let rows = [
        REFS.key(&(one(), feature.clone())),
        REFS.key(&(one(), b"refs/tags/v1".to_vec())),
        OPEN_CHANGES_BY_SOURCE.key(&(one(), feature, n)),
        CHANGES.key(&(one(), n)),
    ];
    for row in rows {
        let held = sandbox.forge.borrow_mut().state.remove(&row);
        assert!(held.is_some(), "the row was there to count");
    }
    assert_eq!(card(&sandbox, "one"), shown);
}

#[test]
fn repositories_from_before_the_index_are_each_indexed_once() {
    let (sandbox, _) = worked();
    change(&sandbox, 2, "refs/heads/feature");
    make(&sandbox, OWNER, 3, "two");
    make(&sandbox, WRITER, 4, "three");
    hand(&sandbox, WRITER, "three", ADA);
    make(&sandbox, OWNER, 5, "old");
    archive(&sandbox, OWNER, 6, "old", true);
    for n in 0..126 {
        make(&sandbox, STRANGER, 6, &format!("p-{n}"));
    }
    let kept = card(&sandbox, "one");
    before_the_index(&sandbox);
    upgraded(&sandbox);
    let every = Query::OwnedRepos {
        owner: ADA,
        page: PageRequest::first(128),
    };
    for asked in [Query::RepoCount, every] {
        let refused = ask(&sandbox, &asked).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE, "{asked:?}");
    }
    assert_eq!(card(&sandbox, "one"), kept);
    while !indexed(&sandbox, "one") {
        walk(&sandbox);
    }
    assert!(!indexed(&sandbox, "two"), "a page is 128 of them");
    let in_the_walks_block = 20;
    archive(&sandbox, OWNER, in_the_walks_block, "two", true);
    archive(&sandbox, OWNER, in_the_walks_block, "two", false);
    make(&sandbox, OWNER, in_the_walks_block, "new");
    assert!(ask(&sandbox, &Query::RepoCount).is_err());
    index(&sandbox);
    assert_eq!(count(&sandbox), 126 + 4);
    assert_eq!(owned(&sandbox, &ADA), ["new", "two", "three", "one"]);
    assert_eq!(owned(&sandbox, &BO), [""; 0]);
    assert_eq!(card(&sandbox, "one"), kept);
}

fn ownership_bound_after_forge_ran() -> MemorySandbox {
    let mut sandbox = founded();
    sandbox
        .chain
        .seat::<ownership::Ownership>(ownership::PROGRAM);
    sandbox.chain.register(ownership::PROGRAM, 903);
    sandbox
}

#[test]
fn a_walk_already_done_starts_over_when_ownership_begins_telling_forge() {
    let sandbox = ownership_bound_after_forge_ran();
    make(&sandbox, OWNER, 1, "one");
    make(&sandbox, OWNER, 2, "two");
    hand(&sandbox, OWNER, "one", BO);
    upgraded(&sandbox);
    index(&sandbox);
    assert_eq!(owned(&sandbox, &BO), ["one"]);
    assert_eq!(owned(&sandbox, &ADA), ["two"]);
    assert_eq!(count(&sandbox), 2);
    hand(&sandbox, WRITER, "one", ADA);
    assert_eq!(owned(&sandbox, &BO), [""; 0]);
    assert_eq!(owned(&sandbox, &ADA), ["two", "one"]);
}

fn leb(mut left: usize) -> Vec<u8> {
    let mut size = Vec::new();
    while left > 0x7f {
        size.push(left as u8 | 0x80);
        left >>= 7;
    }
    size.push(left as u8);
    size
}

fn code_that_names_these_walks(sandbox: &MemorySandbox) -> program::BlobId {
    let interface = abi::encode(&schema::interface::<Forge>());
    let name = schema::SECTION.as_bytes();
    let body = [&leb(name.len()), name, &interface].concat();
    let module = [section::MODULE, &[section::CUSTOM], &leb(body.len()), &body];
    let put = sandbox.chain.put_blob("program", module.concat());
    put.unwrap()
}

#[test]
fn an_upgrade_has_ownership_tell_forge_and_reads_every_owner_again() {
    let sandbox = ownership_bound_after_forge_ran();
    make(&sandbox, OWNER, 1, "one");
    hand(&sandbox, OWNER, "one", BO);
    assert_eq!(owned(&sandbox, &BO), [""; 0]);
    let walked_already = code_that_names_these_walks(&sandbox);
    sandbox
        .chain
        .upgrade(forge::PROGRAM, walked_already)
        .unwrap();
    assert!(ask(&sandbox, &Query::RepoCount).is_err());
    while ask(&sandbox, &Query::RepoCount).is_err() {
        signed_op(&sandbox, STRANGER, 20, &Op::CarryOn).unwrap();
    }
    assert_eq!(owned(&sandbox, &BO), ["one"]);
    hand(&sandbox, WRITER, "one", ADA);
    assert_eq!(owned(&sandbox, &ADA), ["one"]);
}

#[test]
fn a_repository_handed_over_between_the_upgrade_and_the_walk_is_its_new_owners() {
    let sandbox = ownership_bound_after_forge_ran();
    make(&sandbox, OWNER, 1, "written");
    before_the_index(&sandbox);
    let settings = Settings::default();
    let written = Op::Configure {
        repo: "written".into(),
        settings,
    };
    signed_op(&sandbox, OWNER, 2, &written).unwrap();
    make(&sandbox, OWNER, 3, "made");
    for repo in ["written", "made"] {
        assert!(indexed(&sandbox, repo), "{repo}");
        hand(&sandbox, OWNER, repo, BO);
    }
    upgraded(&sandbox);
    index(&sandbox);
    assert_eq!(owned(&sandbox, &ADA), [""; 0]);
    assert_eq!(owned(&sandbox, &BO), ["made", "written"]);
    assert_eq!(count(&sandbox), 2);
}

#[test]
fn anyone_may_say_a_repository_was_handed_over_and_only_the_record_decides() {
    let sandbox = owning();
    make(&sandbox, OWNER, 1, "one");
    for key in [CUSTODY.key(&"one".to_owned()), b"o/one".to_vec()] {
        let event = ownership::KeyEvent::Transferred { key };
        signed_op(&sandbox, STRANGER, 2, &Op::Transferred { event }).unwrap();
    }
    assert_eq!(owned(&sandbox, &ADA), ["one"]);
    assert_eq!(card(&sandbox, "one").repo.last_activity, 1);
}
