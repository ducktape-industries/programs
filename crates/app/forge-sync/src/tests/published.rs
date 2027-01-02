//! A branch every network may copy as it stands: that branch and no other, and never its history.
use crosspond_contract::lets::network_at;
use forge_sync_protocol::ForgeSync as Serves;
use forge_sync_protocol::Op as Wire;

use super::sharing::{asks_for, pack_of, refs_of, share, told};
use super::*;
use crate::state::NEWEST;
use crate::{PageRequest, Published};

fn publishes(branch: Option<&str>) -> Op {
    Op::Publish {
        repo: REPO.into(),
        branch: branch.map(str::to_owned),
    }
}

fn published(host: &MockHost) -> Vec<Published> {
    let page = PageRequest::default();
    match ForgeSync::query(&host.query(base()), Query::Published { page }).unwrap() {
        Reply::Published(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn newest_of(host: &MockHost, branch: &str, ask: u64) -> Result<u64, Error> {
    host.attempt(|| {
        let ctx = host.exec(delivered());
        let branch = branch.to_owned();
        ForgeSync::pack_newest(&ctx, &peer(), REPO.into(), branch, None, ask).map(|pack| pack.n)
    })
}

fn packs(host: &MockHost, n: u64) {
    run(host, by_node(NODE), Op::Begin { n }).unwrap();
    run(host, by_node(NODE), part_op(n, FIRST)).unwrap();
}

/// Ends a pack whose only commit goes without its parent.
fn built_cut(host: &MockHost, n: u64) -> Result<(), Error> {
    let from = oid('a');
    let cut = vec![from.clone()];
    run(host, by_node(NODE), Op::BuiltCut { n, cut, from })
}

fn given(host: &MockHost, n: u64) -> Option<String> {
    let newest = NEWEST.get(&host.query(base()), &n).unwrap();
    newest.unwrap().given
}

#[test]
fn a_published_branch_is_all_that_a_network_nobody_shared_it_with_copies_of_a_repository() {
    let (host, _) = sharing_nothing();
    refs_of(&host, REPO).unwrap_err();
    let refused = run(&host, signed(STRANGER), publishes(Some("main"))).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let unheld = run(&host, signed(HOLDER), publishes(Some("nowhere"))).unwrap_err();
    assert_eq!(unheld.code, code::NOT_FOUND);
    run(&host, signed(HOLDER), publishes(Some("main"))).unwrap();
    let main = Published {
        repo: REPO.into(),
        branch: "main".into(),
    };
    assert_eq!(published(&host), [main]);
    asks_for(&host, REPO).unwrap();
    assert_eq!(sent(&host).booked, 0, "nobody is asked about it");
    let refs_after = |after: Option<&str>| {
        host.attempt(|| {
            let ctx = host.exec(delivered());
            ForgeSync::refs(&ctx, &peer(), REPO.into(), after.map(str::to_owned), PAGE)
        })
        .unwrap()
    };
    let first = refs_after(None);
    assert_eq!((first.refs, first.next), (vec![proven(MAIN, 'a')], None));
    assert!(refs_after(Some(MAIN)).refs.is_empty());
    for whole in [
        pack_of(&host, REPO, &[MAIN]).unwrap_err(),
        ask_pack(&host, REPO, 5).unwrap_err(),
    ] {
        assert_eq!(whole.code, code::UNSUPPORTED);
        assert!(whole.message.contains("without its history"));
    }
    let another = newest_of(&host, "refs/heads/dev", 5).unwrap_err();
    assert_eq!(another.code, code::NOT_FOUND);
    asks_for(&host, OTHER_REPO).unwrap();
    assert_eq!(sent(&host).booked, 1, "the rest is asked for as ever");
}

#[test]
fn a_pack_of_the_newest_state_is_told_with_the_commits_it_is_cut_at_and_no_other_pack_is_cut() {
    let (host, _) = sharing_nothing();
    run(&host, signed(HOLDER), publishes(Some("main"))).unwrap();
    let n = newest_of(&host, MAIN, 4).unwrap();
    assert_eq!(pack_row(&host, n).unwrap().wants, [oid('a')]);
    packs(&host, n);
    sent(&host);
    built_cut(&host, n).unwrap();
    let told = Wire::PartsCut {
        ask: 4,
        parts: vec![code_of(FIRST)],
        cut: vec![oid('a')],
    };
    assert_eq!(said(&sent(&host).crosspond[1].1), told);
    share(&host, &[REPO]);
    let whole = pack_of(&host, REPO, &[MAIN]).unwrap();
    packs(&host, whole);
    let refused = built_cut(&host, whole).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

/// The node that builds it goes by this and not by what the asker says alone (`halo/src/newest.rs`).
#[test]
fn a_network_is_given_what_came_since_its_last_pack_and_its_role_shut_ends_the_one_under_way() {
    let (host, world) = sharing_nothing();
    run(&host, signed(HOLDER), publishes(Some("main"))).unwrap();
    sent(&host);
    let first = newest_of(&host, MAIN, 4).unwrap();
    let hears = network_at(&CROSSPOND.into(), &THEM).unwrap();
    assert!(sent(&host).subscribed.contains(&hears));
    assert_eq!(given(&host, first), None);
    packs(&host, first);
    let whole = run(&host, by_node(NODE), Op::Built { n: first }).unwrap_err();
    assert_eq!(whole.code, code::INVALID_INPUT);
    built_cut(&host, first).unwrap();
    let second = newest_of(&host, MAIN, 5).unwrap();
    assert_eq!(given(&host, second), Some(oid('a')));
    packs(&host, second);
    built_cut(&host, second).unwrap();
    sent(&host);
    world.borrow_mut().shut = true;
    told(&host, Wire::ROLE, None);
    assert_eq!(pack_row(&host, second), None);
    assert_eq!(withdrawn(&sent(&host)), [FIRST]);
}

#[test]
fn what_is_published_no_longer_is_packed_no_further_and_its_parts_go() {
    let (host, _) = sharing_nothing();
    run(&host, signed(HOLDER), publishes(Some("main"))).unwrap();
    let n = newest_of(&host, MAIN, 5).unwrap();
    packs(&host, n);
    built_cut(&host, n).unwrap();
    sent(&host);
    run(&host, signed(HOLDER), publishes(Some("main"))).unwrap();
    assert!(pack_row(&host, n).is_some());
    run(&host, signed(HOLDER), publishes(None)).unwrap();
    assert_eq!(pack_row(&host, n), None);
    assert_eq!(withdrawn(&sent(&host)), [FIRST]);
    refs_of(&host, REPO).unwrap_err();
    assert!(published(&host).is_empty());
}

#[test]
fn a_network_the_whole_of_it_is_shared_with_no_longer_keeps_the_published_branch_alone() {
    let (host, _) = sharing_nothing();
    run(&host, signed(HOLDER), publishes(Some("main"))).unwrap();
    share(&host, &[REPO]);
    let whole = pack_of(&host, REPO, &[MAIN]).unwrap();
    share(&host, &[]);
    assert_eq!(pack_row(&host, whole), None, "it holds the history");
    share(&host, &[REPO]);
    let newest = newest_of(&host, MAIN, 6).unwrap();
    share(&host, &[]);
    assert!(pack_row(&host, newest).is_some());
}
