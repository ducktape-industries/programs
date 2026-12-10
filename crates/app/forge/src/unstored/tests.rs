//! Unstored over the mock host: the query lists only the rows forge holds no bytes for, the op drops
//! them and counts each once, refuses a page naming a stored object without dropping any, and takes
//! at most push_walk oids.
use gitcore::{Hash, Kind, Object, Oid, WriteObjects};
use program::{ExecCtx, MockHost, code};

use super::{forget, unstored};
use crate::Bounds;
use crate::objects::ObjectWriter;
use crate::state::{BOUNDS, OBJECTS};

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

fn stored(ctx: &ExecCtx, body: &[u8]) -> Vec<u8> {
    let oid = gitcore::oid_of(Hash::Sha1, Kind::Blob, body).unwrap();
    let mut writer = ObjectWriter::new(ctx, Hash::Sha1);
    writer
        .keep(oid, Object::new(Kind::Blob, body.to_vec()))
        .unwrap();
    writer.flush().unwrap();
    oid.as_bytes().to_vec()
}

fn walked(ctx: &ExecCtx, byte: u8) -> Vec<u8> {
    let row = Oid::from_bytes(Hash::Sha1, &[byte; 20])
        .unwrap()
        .as_bytes()
        .to_vec();
    OBJECTS.insert(ctx, &row);
    row
}

#[test]
fn the_query_lists_only_rows_forge_holds_no_bytes_for() {
    let ctx = host();
    let kept = stored(&ctx, b"kept\n");
    let never = walked(&ctx, 9);
    let (oids, next) = unstored(&ctx, None, WALK).unwrap();
    assert_eq!(oids, vec![never.clone()]);
    assert_eq!(next, None);
    assert!(OBJECTS.has(&ctx, &kept));
}

#[test]
fn the_query_pages_by_raw_key_and_takes_a_limit_of_at_least_one() {
    let ctx = host();
    let first = walked(&ctx, 1);
    let second = walked(&ctx, 2);
    let (oids, next) = unstored(&ctx, None, 1).unwrap();
    assert_eq!(oids, vec![first]);
    let (oids, next) = unstored(&ctx, next.as_deref(), WALK).unwrap();
    assert_eq!(oids, vec![second]);
    assert_eq!(next, None);
    assert_eq!(
        unstored(&ctx, None, 0).unwrap_err().code,
        code::INVALID_INPUT
    );
}

#[test]
fn the_op_drops_unstored_rows_and_counts_each_once() {
    let ctx = host();
    let never = walked(&ctx, 9);
    let page = vec![never.clone(), vec![7; 20]];
    assert_eq!(forget(&ctx, &page).unwrap(), 1);
    assert!(!OBJECTS.has(&ctx, &never));
    assert_eq!(forget(&ctx, &page).unwrap(), 0);
}

#[test]
fn the_op_refuses_a_page_naming_a_stored_object_and_drops_none() {
    let ctx = host();
    let never = walked(&ctx, 9);
    let kept = stored(&ctx, b"kept\n");
    let refused = forget(&ctx, &[never.clone(), kept.clone()]).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(OBJECTS.has(&ctx, &never));
    assert!(OBJECTS.has(&ctx, &kept));
}

#[test]
fn the_op_takes_at_most_push_walk_oids() {
    let ctx = host();
    let page: Vec<Vec<u8>> = (0..=WALK as u8).map(|byte| walked(&ctx, byte)).collect();
    assert_eq!(forget(&ctx, &page).unwrap_err().code, code::INVALID_INPUT);
    assert!(page.iter().all(|row| OBJECTS.has(&ctx, row)));
}
