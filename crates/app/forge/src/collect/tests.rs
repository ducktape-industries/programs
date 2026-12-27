//! The chain side of a collection over the mock host: roots gone count for each repository until Open
//! takes them in, Let lets go of what forge holds and counts it, and Close covers the gone count.
use gitcore::{Hash, Kind, Object, Oid, WriteObjects};
use program::{ExecCtx, MockHost, Work, code};
use runtime::price;

use super::{
    LET_A_RUN, closed, current, given_up, let_go, opened, reaches, root_gone, so_far, staged,
};
use crate::objects::{ObjectWriter, blob_id_of};
use crate::state::{
    BOUNDS, MERGE_BY_COMMIT, MERGE_PLACE, MERGE_STAGED, MERGE_TESTED, OBJECTS, OnSpine, ROOTS_GONE,
    SPINES, STAGED_BY, STAGED_IN, UNSETTLED,
};
use crate::{Bounds, Collecting, MergeTested, Principal, StagedMerge, Unreached};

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
    BOUNDS.put(&at(&host, 1), &bounds());
    crate::unsettled::begun(&at(&host, 1));
    host
}

fn at(host: &MockHost, height: u64) -> ExecCtx {
    let mut env = MockHost::env("forge");
    env.height = height;
    host.exec(env)
}

fn stored(ctx: &ExecCtx, body: &[u8]) -> Oid {
    let oid = gitcore::oid_of(Hash::Sha1, Kind::Blob, body).unwrap();
    let mut writer = ObjectWriter::new(ctx, Hash::Sha1).unwrap();
    writer
        .keep(oid, Object::new(Kind::Blob, body.to_vec()))
        .unwrap();
    writer.flush().unwrap();
    oid
}

fn with_a_place(ctx: &ExecCtx, id: &Oid) {
    let place = OnSpine {
        depth: 0,
        below: None,
        jump: blob_id_of(id),
        holds: 1,
        reaches_a_root: true,
        tree: blob_id_of(id),
        brought: vec![blob_id_of(id)],
    };
    SPINES.put(ctx, &id.as_bytes().to_vec(), &place);
}

fn gone() -> Unreached {
    Unreached {
        gone: 1,
        ..Unreached::default()
    }
}

fn holds(host: &MockHost, oid: &Oid) -> bool {
    let forge = MockHost::env("forge").program;
    (host.borrow().holders.get(&blob_id_of(oid))).is_some_and(|holders| holders.contains(&forge))
}

#[test]
fn roots_gone_count_for_each_repository_until_open_takes_them_in() {
    let host = host();
    let ctx = at(&host, 5);
    for repo in ["one", "other", "one"] {
        root_gone(&ctx, repo).unwrap();
    }
    assert_eq!(so_far(&ctx).unwrap().gone, 3);
    let mut state = Unreached::default();
    opened(&ctx, &mut state).unwrap();
    assert_eq!(state.open, Some(Collecting { at: 5, gone: 3 }));
    assert!(ROOTS_GONE.all(&ctx).unwrap().is_empty());
    root_gone(&ctx, "one").unwrap();
    closed(&ctx, &mut state).unwrap();
    assert_eq!((state.gone, state.done, state.open), (3, 3, None));
    opened(&ctx, &mut state).unwrap();
    assert_eq!(state.gone, 4);
}

#[test]
fn open_needs_a_ref_gone_since_the_last_and_none_open() {
    let host = host();
    let ctx = at(&host, 5);
    let mut covered = Unreached::default();
    assert_eq!(
        opened(&ctx, &mut covered).unwrap_err().code,
        code::WRONG_STATE
    );
    let mut state = gone();
    opened(&ctx, &mut state).unwrap();
    assert_eq!(state.open, Some(Collecting { at: 5, gone: 1 }));
    assert_eq!(
        opened(&ctx, &mut state).unwrap_err().code,
        code::WRONG_STATE
    );
}

#[test]
fn let_lets_go_of_what_forge_holds_and_counts_it_once() {
    let host = host();
    let ctx = at(&host, 5);
    let unreached = stored(&ctx, b"unreached\n");
    let kept = stored(&ctx, b"kept\n");
    let mut state = gone();
    opened(&ctx, &mut state).unwrap();
    let page = vec![unreached.as_bytes().to_vec(), vec![9; 20]];
    let_go(&ctx, &mut state, 5, (&page, &[])).unwrap();
    let_go(&ctx, &mut state, 5, (&page, &[])).unwrap();
    assert_eq!(state.released, 1);
    assert_eq!(state.released_bytes, b"unreached\n".len() as u64);
    assert!(!OBJECTS.has(&ctx, &unreached.as_bytes().to_vec()));
    assert!(!holds(&host, &unreached));
    assert!(OBJECTS.has(&ctx, &kept.as_bytes().to_vec()));
    assert!(holds(&host, &kept));
}

#[test]
fn a_page_holds_at_most_push_walk_objects_and_stages() {
    let host = host();
    let ctx = at(&host, 5);
    let mut state = gone();
    let page = vec![vec![1; 20]; WALK as usize];
    let stages = vec![vec![2; 20]];
    let refused = let_go(&ctx, &mut state, 5, (&page, &stages)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

// Every read and write of the run at its price, within nine tenths of what the default limits give it.
fn within_a_default_run(host: &MockHost, released: u64) {
    let work = host.borrow().work;
    let charged = (work.gets + work.scanned + work.blob_stats) * price::ROW_READ
        + (work.sets + work.deletes) * price::ROW_WRITTEN
        + released * price::RELEASED;
    let most = abi::kernel::validators::Limits::default().fuel / 10 * 9;
    assert!(charged <= most, "{charged} fuel: {work:?}");
}

#[test]
fn what_a_run_lets_go_of_fits_the_default_limits() {
    let host = host();
    let roomy = Bounds {
        push_walk: 10_000,
        ..bounds()
    };
    let ctx = at(&host, 5);
    BOUNDS.put(&ctx, &roomy);
    let ada = Principal::Account(2);
    let page: Vec<Vec<u8>> = (0..LET_A_RUN)
        .map(|n| {
            let object = stored(&ctx, &n.to_le_bytes());
            staged(&ctx, &ada, "kept", &[object]);
            with_a_place(&ctx, &object);
            object.as_bytes().to_vec()
        })
        .collect();
    let mut state = gone();
    opened(&ctx, &mut state).unwrap();
    host.borrow_mut().work = Work::default();
    let_go(&ctx, &mut state, 5, (&page, &[])).unwrap();
    assert_eq!(state.released, LET_A_RUN);
    within_a_default_run(&host, state.released);
    host.borrow_mut().work = Work::default();
    assert!(given_up(&ctx, &ada, "kept".into()).unwrap());
    within_a_default_run(&host, 0);
}

#[test]
fn what_a_run_settles_and_unsettles_fits_the_default_limits() {
    let host = host();
    let ctx = at(&host, 5);
    let page: Vec<Vec<u8>> = (0..LET_A_RUN)
        .map(|n| stored(&ctx, &n.to_le_bytes()).as_bytes().to_vec())
        .collect();
    crate::unsettled::doubted(&ctx).unwrap();
    for step in [crate::unsettled::settle, crate::unsettled::unsettle] {
        host.borrow_mut().work = Work::default();
        step(&ctx, &page).unwrap();
        within_a_default_run(&host, 0);
    }
}

#[test]
fn what_a_run_lists_late_fits_the_default_limits() {
    let host = host();
    let ctx = at(&host, 5);
    let page: Vec<Vec<u8>> = (0..LET_A_RUN)
        .map(|n| stored(&ctx, &n.to_le_bytes()).as_bytes().to_vec())
        .collect();
    for object in &page {
        OBJECTS.remove(&ctx, object);
        UNSETTLED.remove(&ctx, object);
    }
    crate::unsettled::doubted(&ctx).unwrap();
    host.borrow_mut().work = Work::default();
    crate::unsettled::unsettle(&ctx, &page).unwrap();
    assert_eq!(UNSETTLED.all(&ctx).unwrap().len(), page.len());
    within_a_default_run(&host, LET_A_RUN);
}

#[test]
fn a_stage_stays_however_many_blocks_pass_until_it_lands_or_its_author_drops_it() {
    let host = host();
    let (ada, bo) = (Principal::Account(2), Principal::Account(3));
    let (landed, uploading) = (stored(&at(&host, 5), b"a"), stored(&at(&host, 5), b"b"));
    let of = |oid: &Oid, by: &Principal, repo: &str| {
        let bytes = oid.as_bytes().to_vec();
        (bytes, by.clone(), repo.to_owned())
    };
    staged(&at(&host, 5), &ada, "kept", &[landed, uploading]);
    staged(&at(&host, 5), &ada, "other", &[uploading]);
    staged(&at(&host, 5), &bo, "kept", &[uploading]);
    let ctx = at(&host, 1_000_000);
    let mut state = gone();
    let_go(&ctx, &mut state, 5, (&[], &[landed.as_bytes().to_vec()])).unwrap();
    assert!(!STAGED_BY.has(&ctx, &of(&landed, &ada, "kept")));
    assert!(STAGED_BY.has(&ctx, &of(&uploading, &ada, "kept")));
    let drop = |by: &Principal| given_up(&ctx, by, "kept".into()).unwrap();
    assert!(!drop(&Principal::Account(9)));
    assert_eq!(so_far(&ctx).unwrap().gone, 0, "no root went");
    assert!(!drop(&ada));
    assert!(!STAGED_BY.has(&ctx, &of(&uploading, &ada, "kept")));
    assert!(STAGED_BY.has(&ctx, &of(&uploading, &ada, "other")));
    assert!(
        STAGED_BY.has(&ctx, &of(&uploading, &bo, "kept")),
        "bo's own stage stays"
    );
    assert_eq!(so_far(&ctx).unwrap().gone, 1);
}

#[test]
fn an_upload_past_a_page_is_given_up_a_page_at_a_time() {
    let host = host();
    let ada = Principal::Account(2);
    let ctx = at(&host, 5);
    let page = bounds().push_walk;
    for n in 0..=page {
        let object = stored(&ctx, format!("part {n}").as_bytes());
        staged(&ctx, &ada, "kept", &[object]);
    }
    assert!(given_up(&ctx, &ada, "kept".into()).unwrap(), "one is left");
    assert!(!given_up(&ctx, &ada, "kept".into()).unwrap());
    let theirs = STAGED_IN.prefix_of(&(ada, "kept".to_owned()));
    assert!(STAGED_IN.scan(&ctx, theirs).unwrap().is_empty());
}

#[test]
fn a_step_names_the_collection_that_is_open_and_a_height_it_could_read_at() {
    let host = host();
    let ctx = at(&host, 5);
    let mut state = gone();
    let none = current(&ctx, &state, 5, 5).unwrap_err();
    assert_eq!(none.code, code::WRONG_STATE);
    opened(&ctx, &mut state).unwrap();
    let later = at(&host, 12);
    current(&later, &state, 5, 9).unwrap();
    let other = current(&later, &state, 4, 9).unwrap_err();
    assert_eq!(other.code, code::WRONG_STATE);
    for read in [4, 13] {
        let refused = current(&later, &state, 5, read).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
}

#[test]
fn a_page_with_an_object_named_since_it_was_read_lets_go_of_nothing() {
    let host = host();
    let first = stored(&at(&host, 5), b"first");
    let named_later = stored(&at(&host, 8), b"named later");
    let mut state = gone();
    let page = [first, named_later].map(|oid| oid.as_bytes().to_vec());
    let stale = let_go(&at(&host, 9), &mut state, 7, (&page[1..], &[])).unwrap_err();
    assert_eq!(stale.code, code::WRONG_STATE);
    let_go(&at(&host, 9), &mut state, 7, (&page[..1], &[])).unwrap();
    assert!(!holds(&host, &first) && holds(&host, &named_later));
}

#[test]
fn an_object_forge_holds_but_cannot_read_fails_reaches_and_one_it_lacks_names_nothing() {
    let host = host();
    let ctx = at(&host, 5);
    let lost = stored(&ctx, b"lost\n");
    host.borrow_mut().blobs.remove(&blob_id_of(&lost));
    let unread = reaches(&ctx, &[lost.as_bytes().to_vec()]).unwrap_err();
    assert!(
        unread.message.contains(&lost.to_string()),
        "{}",
        unread.message
    );
    let named = reaches(&ctx, &[vec![9; 20]]).unwrap();
    assert_eq!(named, vec![Vec::<Vec<u8>>::new()]);
}

#[test]
fn only_a_placement_the_vote_made_and_still_rules_chooses_the_node() {
    assert!(super::chosen_by_vote(Some(2), Some(2), true));
    assert!(
        !super::chosen_by_vote(Some(2), Some(2), false),
        "its owner detached it, so the vote can no longer unplace forge there"
    );
    assert!(
        !super::chosen_by_vote(Some(142), Some(2), true),
        "its owner placed it"
    );
    assert!(
        !super::chosen_by_vote(None, Some(2), true),
        "forge is not placed there"
    );
    assert!(
        !super::chosen_by_vote(Some(2), None, true),
        "no program fills the validators role"
    );
}

#[test]
fn an_upgrade_leaves_a_watch_kept_from_before_to_its_program() {
    let host = host();
    let left = ["collection", "collect-again", "collect-swept"];
    for key in left {
        (host.borrow_mut().state).insert(key.as_bytes().to_vec(), vec![5]);
    }
    let kept = [("wake".to_owned(), vec![5])];
    crate::state::WATCHERS.put(&at(&host, 2), &kept[0].0, &kept[0].1);
    moves::walked(|| at(&host, 2), crate::upgrade::MOVES);
    for key in left {
        assert!(!host.borrow().state.contains_key(key.as_bytes()), "{key}");
    }
    assert_eq!(crate::state::WATCHERS.all(&at(&host, 2)).unwrap(), kept);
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

    moves::walked(|| at(&host, 2), crate::upgrade::MOVES);

    let ctx = at(&host, 3);
    let place = ("project".to_owned(), b"main".to_vec(), 3);
    let kept = vec![(place, MergeTested::Staged(staged(7)))];
    assert_eq!(MERGE_TESTED.all(&ctx).unwrap(), kept);
    assert!(MERGE_STAGED.all(&ctx).unwrap().is_empty());
    let of_the_line = MERGE_BY_COMMIT.get(&ctx, &by_commit(7)).unwrap();
    assert_eq!(of_the_line, Some(b"main".to_vec()));
    assert!(!MERGE_BY_COMMIT.has(&ctx, &by_commit(8)));
}
