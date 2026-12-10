//! Misplaced over the mock host: the query lists only the keys under PLACES' prefix that are no
//! PLACES row, the op deletes them and counts each once, refuses a page naming a PLACES row or a
//! key outside the prefix without deleting any, and takes at most push_walk keys.
use program::{BlobId, ExecCtx, MockHost, code};

use super::{misplaced, unplace};
use crate::state::{BOUNDS, PLACES, Place};
use crate::{Bounds, ObjectKind};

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

fn host() -> ExecCtx {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("forge"));
    BOUNDS.put(&ctx, &bounds());
    ctx
}

fn placed(ctx: &ExecCtx, byte: u8) -> Vec<u8> {
    let oid = vec![byte; 20];
    let place = Place {
        pack: BlobId::Sha256([7; 32]),
        offset: 0,
        end: 8,
        kind: ObjectKind::Blob,
        len: 8,
        base: None,
        depth: 0,
    };
    PLACES.put(ctx, &oid, &place);
    PLACES.key(&oid)
}

fn left(ctx: &ExecCtx, n: u64) -> Vec<u8> {
    let mut key = b"e/core\0\0refs/heads/dev\0\0".to_vec();
    key.extend_from_slice(&n.to_be_bytes());
    ctx.set(key.clone(), Vec::new());
    key
}

#[test]
fn the_query_lists_only_keys_that_are_no_places_row() {
    let ctx = host();
    let place = placed(&ctx, 9);
    let stray = left(&ctx, 646);
    let (keys, next) = misplaced(&ctx, None, WALK).unwrap();
    assert_eq!(keys, vec![stray]);
    assert_eq!(next, None);
    assert!(ctx.get(&place).is_some());
}

#[test]
fn the_query_pages_by_raw_key_and_takes_a_limit_of_at_least_one() {
    let ctx = host();
    let first = left(&ctx, 1);
    let second = left(&ctx, 2);
    let (keys, next) = misplaced(&ctx, None, 1).unwrap();
    assert_eq!(keys, vec![first]);
    let (keys, next) = misplaced(&ctx, next.as_deref(), WALK).unwrap();
    assert_eq!(keys, vec![second]);
    assert_eq!(next, None);
    assert_eq!(
        misplaced(&ctx, None, 0).unwrap_err().code,
        code::INVALID_INPUT
    );
}

#[test]
fn the_op_deletes_keys_that_are_no_places_row_and_counts_each_once() {
    let ctx = host();
    let stray = left(&ctx, 646);
    let page = vec![stray.clone(), b"e/gone".to_vec()];
    assert_eq!(unplace(&ctx, &page).unwrap(), 1);
    assert!(ctx.get(&stray).is_none());
    assert_eq!(unplace(&ctx, &page).unwrap(), 0);
}

#[test]
fn the_op_refuses_a_page_naming_a_places_row_and_deletes_none() {
    let ctx = host();
    let stray = left(&ctx, 646);
    let place = placed(&ctx, 9);
    let refused = unplace(&ctx, &[stray.clone(), place.clone()]).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(ctx.get(&stray).is_some());
    assert!(ctx.get(&place).is_some());
}

#[test]
fn the_op_refuses_a_key_outside_places_prefix() {
    let ctx = host();
    let stray = left(&ctx, 646);
    let outside = b"bounds".to_vec();
    let refused = unplace(&ctx, &[stray.clone(), outside.clone()]).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(ctx.get(&stray).is_some());
    assert!(ctx.get(&outside).is_some());
}

#[test]
fn the_op_takes_at_most_push_walk_keys() {
    let ctx = host();
    let page: Vec<Vec<u8>> = (0..=WALK).map(|n| left(&ctx, n)).collect();
    assert_eq!(unplace(&ctx, &page).unwrap_err().code, code::INVALID_INPUT);
    assert!(page.iter().all(|key| ctx.get(key).is_some()));
}
