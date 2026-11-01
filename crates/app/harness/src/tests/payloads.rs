//! Transcript payload identity, conversion and lifetime preserve complete frame contents.
use super::*;
use crate::state::{FRAMES, HELD, LIVE, Live};
use crate::{Body, Frame};
use ::program::{MockHost, Range};
use store::Map;

fn result(seq: u64, text: String) -> Frame {
    Frame {
        seq,
        height: 3,
        time: 4,
        body: Body::Result {
            call: "call".into(),
            tool: "network_query".into(),
            text,
            failed: false,
        },
    }
}

#[test]
fn complete_frames_live_in_held_blobs_not_committed_values() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let frame = result(1, "évidence".repeat(131072));
    FRAMES.put(&ctx, &(7, 1), &frame).unwrap();
    let state = host.borrow();
    assert!(!state.state.keys().any(|key| key.starts_with(b"frame/")));
    assert!(state.state.values().all(|value| value.len() < 128));
    drop(state);
    assert_eq!(FRAMES.get(&ctx, &(7, 1)).unwrap(), Some(frame));
    ctx.blob_release_lines([7u64.to_be_bytes().as_slice(), b"/"].concat());
    assert!(FRAMES.get(&ctx, &(7, 1)).unwrap().is_some());
}

#[test]
fn physical_conversion_is_bounded_resumable_and_idempotent() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let old: Map<(u64, u64), Frame> = Map::new("frame/");
    for seq in 1..=3 {
        old.put(&ctx, &(7, seq), &result(seq, format!("full {seq}")));
    }
    FRAMES
        .put(&ctx, &(7, 2), &result(2, "new full 2".into()))
        .unwrap();
    let before = FRAMES.scan(&ctx, FRAMES.prefix_of(&7u64)).unwrap();
    crate::payloads::store_transcripts(&ctx, None, 1).unwrap();
    assert_eq!(old.scan(&ctx, Range::prefix("frame/")).unwrap().len(), 1);
    assert_eq!(FRAMES.scan(&ctx, FRAMES.prefix_of(&7u64)).unwrap(), before);
    crate::payloads::store_transcripts(&ctx, None, 1).unwrap();
    crate::payloads::store_transcripts(&ctx, None, 1).unwrap();
    assert!(old.all(&ctx).unwrap().is_empty());
    assert_eq!(FRAMES.scan(&ctx, FRAMES.prefix_of(&7u64)).unwrap(), before);
}

#[test]
fn conversion_cursor_resumes_across_pending_payload_tables() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let body = result(1, "complete pending result".into()).body;
    let held: Map<(u64, u64), Body> = Map::new("held/");
    let live: Map<(u64, u64), Live> = Map::new("live/");
    held.put(&ctx, &(7, 0), &body);
    live.put(
        &ctx,
        &(7, 0),
        &Live {
            call: "call".into(),
            outcome: Some(body.clone()),
        },
    );
    crate::payloads::store_transcripts(&ctx, None, 1).unwrap();
    let cursor: Option<Vec<u8>> = abi::decode(&host.borrow().output).unwrap();
    assert_eq!(cursor, Some(held.key(&(7u64, 0u64))));
    assert_eq!(HELD.get(&ctx, &(7, 0)).unwrap(), Some(body.clone()));
    crate::payloads::store_transcripts(&ctx, cursor, 1).unwrap();
    assert_eq!(
        LIVE.get(&ctx, &(7, 0)).unwrap().unwrap().outcome,
        Some(body)
    );
    assert!(held.all(&ctx).unwrap().is_empty());
    assert!(live.all(&ctx).unwrap().is_empty());
    HELD.remove(&ctx, &(7, 0));
    assert_eq!(HELD.get(&ctx, &(7, 0)).unwrap(), None);
    assert!(LIVE.get(&ctx, &(7, 0)).unwrap().is_some());
}

#[test]
fn mixed_storage_keeps_descending_limits_and_reports_missing_blobs() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let old: Map<(u64, u64), Frame> = Map::new("frame/");
    old.put(&ctx, &(7, 1), &result(1, "first".into()));
    FRAMES
        .put(&ctx, &(7, 2), &result(2, "second".into()))
        .unwrap();
    old.put(&ctx, &(7, 3), &result(3, "third".into()));
    let rows = FRAMES
        .scan(&ctx, FRAMES.prefix_of(&7u64).reverse().limit(2))
        .unwrap();
    assert_eq!(
        rows.iter().map(|(key, _)| key.1).collect::<Vec<_>>(),
        vec![3, 2]
    );
    let id: crate::BlobId = abi::decode(&host.borrow().state[&FRAMES.key(&(7u64, 2u64))]).unwrap();
    host.borrow_mut().blobs.remove(&id);
    assert_eq!(FRAMES.get(&ctx, &(7, 2)).unwrap_err().code, code::CORRUPT);
}

#[test]
fn conversion_op_preserves_public_frames_for_closed_history() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "keep all history", Some(WINDOW));
    let host = chain.host(PROGRAM);
    let ctx = host.exec(MockHost::env(PROGRAM));
    let frame = result(99, "full unicode é result".repeat(8192));
    let old: Map<(u64, u64), Frame> = Map::new("frame/");
    old.put(&ctx, &(thread, 99), &frame);
    let mut row = crate::state::THREADS.get(&ctx, &thread).unwrap().unwrap();
    row.closed = true;
    crate::state::THREADS.put(&ctx, &thread, &row);
    let query = Query::FramesFrom {
        thread,
        from: 99,
        page: PageRequest::every(),
    };
    let before: Reply = chain.query(PROGRAM, &query).unwrap();
    chain
        .submit(
            signed(ADA),
            PROGRAM,
            &Op::StoreTranscripts {
                after: None,
                limit: 100,
            },
        )
        .unwrap();
    let after: Reply = chain.query(PROGRAM, &query).unwrap();
    assert_eq!(after, before);
    assert!(!old.has(&ctx, &(thread, 99)));
    assert_eq!(FRAMES.get(&ctx, &(thread, 99)).unwrap(), Some(frame));
}

#[test]
fn retire_light_rewrites_stored_light_inputs_as_the_posts_they_read_as() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "keep all history", Some(WINDOW));
    let host = chain.host(PROGRAM);
    let ctx = host.exec(MockHost::env(PROGRAM));
    let author = crate::Principal::Account(world.ada);
    let frame = |seq: u64, light: bool| Frame {
        seq,
        height: 3,
        time: 4,
        body: match light {
            true => Body::Light {
                author: author.clone(),
                text: format!("reacted {seq}"),
            },
            false => Body::Post {
                author: author.clone(),
                text: format!("reacted {seq}"),
            },
        },
    };
    FRAMES.put(&ctx, &(thread, 97), &frame(97, true)).unwrap();
    let old: Map<(u64, u64), Frame> = Map::new("frame/");
    old.put(&ctx, &(thread, 98), &frame(98, true));
    HELD.put(&ctx, &(thread, 99), &frame(99, true).body)
        .unwrap();
    let retire = |limit| Op::RetireLight {
        held: false,
        after: None,
        limit,
    };
    assert!(chain.submit(signed(ADA), PROGRAM, &retire(0)).is_err());
    chain.submit(signed(ADA), PROGRAM, &retire(1)).unwrap();
    chain.at(200, 0);
    assert_eq!(
        FRAMES.get(&ctx, &(thread, 97)).unwrap(),
        Some(frame(97, false))
    );
    assert_eq!(
        FRAMES.get(&ctx, &(thread, 98)).unwrap(),
        Some(frame(98, false))
    );
    assert!(!old.has(&ctx, &(thread, 98)));
    assert_eq!(
        HELD.get(&ctx, &(thread, 99)).unwrap(),
        None,
        "a held light input is let go"
    );
    let before = FRAMES.scan(&ctx, FRAMES.prefix_of(&thread)).unwrap();
    chain.submit(signed(ADA), PROGRAM, &retire(1000)).unwrap();
    assert_eq!(
        FRAMES.scan(&ctx, FRAMES.prefix_of(&thread)).unwrap(),
        before
    );
}
