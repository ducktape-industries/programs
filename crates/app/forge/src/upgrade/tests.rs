//! What an upgrade leaves of the rows earlier builds kept, each move run twice.
use program::{ExecCtx, MockHost};

use crate::state::{MERGE_BY_COMMIT, MERGE_PLACE, MERGE_STAGED, MERGE_TESTED, WATCHERS};
use crate::upgrade::MOVES;
use crate::{Bounds, MergeTested, StagedMerge};

const WALK: u64 = 4;

fn bounds() -> Bounds {
    Bounds {
        max_objects: 64,
        max_delta_depth: 8,
        max_object_size: 1 << 20,
        push_walk: WALK,
        fetch_walk: 64,
        merge_cost: 64,
        page_size: 16,
        log_walk: 64,
        tree_walk: 64,
        diff_bytes: 1 << 20,
        blob_bytes: 1 << 20,
        record_bytes: 1 << 16,
    }
}

fn host() -> MockHost {
    let host = MockHost::default();
    crate::state::BOUNDS.put(&at(&host, 1), &bounds());
    host
}

fn at(host: &MockHost, height: u64) -> ExecCtx {
    let mut env = MockHost::env("forge");
    env.height = height;
    host.exec(env)
}

#[test]
fn an_upgrade_leaves_a_watch_kept_from_before_to_its_program() {
    let host = host();
    let left = ["collection", "collect-again", "collect-swept"];
    for key in left {
        (host.borrow_mut().state).insert(key.as_bytes().to_vec(), vec![5]);
    }
    let kept = [("wake".to_owned(), vec![5])];
    WATCHERS.put(&at(&host, 2), &kept[0].0, &kept[0].1);
    moves::walked(|| at(&host, 2), MOVES);
    for key in left {
        assert!(!host.borrow().state.contains_key(key.as_bytes()), "{key}");
    }
    assert_eq!(WATCHERS.all(&at(&host, 2)).unwrap(), kept);
}

#[test]
fn an_upgrade_keeps_the_squash_each_line_was_testing_at_its_changes_place() {
    let host = host();
    let ctx = at(&host, 2);
    let line = |branch: &str| ("project".to_owned(), branch.as_bytes().to_vec());
    let staged = |n: u64| StagedMerge {
        n,
        source: format!("source of {n}"),
        base: "the target's head".to_owned(),
        commit: format!("squash of {n}"),
    };
    let by_commit = |n: u64| ("project".to_owned(), staged(n).commit);
    for (branch, n) in [("main", 7), ("gone", 8)] {
        MERGE_STAGED.put(&ctx, &line(branch), &staged(n));
        MERGE_BY_COMMIT.put(&ctx, &by_commit(n), &branch.as_bytes().to_vec());
    }
    MERGE_PLACE.put(&ctx, &("project".to_owned(), 7), &(b"main".to_vec(), 3));

    moves::walked(|| at(&host, 2), MOVES);

    let ctx = at(&host, 3);
    let place = ("project".to_owned(), b"main".to_vec(), 3);
    let kept = vec![(place, MergeTested::Staged(staged(7)))];
    assert_eq!(MERGE_TESTED.all(&ctx).unwrap(), kept);
    assert!(MERGE_STAGED.all(&ctx).unwrap().is_empty());
    let of_the_line = MERGE_BY_COMMIT.get(&ctx, &by_commit(7)).unwrap();
    assert_eq!(of_the_line, Some(b"main".to_vec()));
    assert!(!MERGE_BY_COMMIT.has(&ctx, &by_commit(8)));
}
