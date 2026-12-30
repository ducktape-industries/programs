//! A conversation's frames read the same whether each is kept by itself or in a run with others.
use super::*;
use crate::state::{FRAMES, THREADS};
use crate::transcript::{gather_page, hold_reads_page};
use crate::{Asking, Body, Context, Frame, ThreadRow};
use ::program::{BlobId, ExecCtx, HashKind, MockHost, QueryCtx, Range};
use std::collections::BTreeMap;
use store::Map;

type Kept = BTreeMap<(u64, u64), Frame>;

pub(super) fn walked(ctx: &QueryCtx, range: Range) -> Vec<((u64, u64), Frame)> {
    let walk = FRAMES.walk(ctx, range).unwrap();
    walk.collect::<Result<_, _>>().unwrap()
}

pub(super) fn row(id: u64) -> ThreadRow {
    ThreadRow {
        id,
        agent: 12,
        manager: 7,
        place: String::new(),
        title: String::new(),
        opened: 1,
        closed: false,
        frames: 0,
        last_input: 0,
        seen: 0,
        last_stop: None,
        asking: Asking::Idle,
        open_calls: 0,
        held: 0,
        sealed: 0,
        base: 0,
        tail_from: 0,
        summary: None,
        context: Context::Measured(0),
        compact_before: None,
        last_height: 1,
        last_time: 1,
    }
}

fn frame(seq: u64, letters: usize) -> Frame {
    Frame {
        seq,
        height: seq,
        time: 1000 * seq,
        body: Body::Notice {
            text: format!("frame {seq} ").repeat(letters),
        },
    }
}

fn of_every_size(seq: u64) -> Frame {
    frame(
        seq,
        match (seq, seq % 11) {
            (77, _) => 12_000,
            (_, 0) => 4000,
            (_, 4) => 900,
            _ => 3,
        },
    )
}

fn reads_as(ctx: &ExecCtx, kept: &Kept) {
    let all: Vec<_> = kept.clone().into_iter().collect();
    let every = Range::prefix(FRAMES.key(&()));
    assert_eq!(walked(ctx, every.clone()), all);
    for (at, frame) in kept {
        assert_eq!(FRAMES.get(ctx, at).unwrap().as_ref(), Some(frame));
    }
    assert_eq!(FRAMES.get(ctx, &(7, 100_000)).unwrap(), None);
    assert_eq!(FRAMES.get(ctx, &(6, 40)).unwrap(), None);
    for (from, to, limit) in [
        ((7, 0), (7, 9999), 1),
        ((7, 5), (7, 70), 20),
        ((7, 31), (7, 34), 9),
        ((7, 64), (9, 40), 100),
        ((8, 1), (8, 2), 5),
        ((7, 90), (9, 9999), 0),
    ] {
        let range = Range::new(FRAMES.key(&from), Some(FRAMES.key(&to))).limit(limit);
        let within = all.iter().filter(|(at, _)| *at >= from && *at < to);
        let rising = walked(ctx, range.clone());
        assert!(rising.iter().eq(within.clone().take(limit as usize)));
        let falling = walked(ctx, range.reverse());
        assert!(falling.iter().eq(within.rev().take(limit as usize)));
    }
    let mut paged = Vec::new();
    let mut page = PageRequest::first(9);
    loop {
        let read = FRAMES.range_of(ctx, &(), &page).unwrap();
        paged.extend(read.items);
        match read.next {
            Some(next) => page = PageRequest::resume(Some(next), 9),
            None => break,
        }
    }
    assert_eq!(paged, all);
    for thread in [7, 8, 9] {
        for newest in [9999, 90, 40, 39, 1] {
            let up_to = kept.range((thread, 0)..=(thread, newest)).rev();
            let up_to: Vec<_> = up_to.map(|(_, frame)| frame.clone()).collect();
            let begins = up_to.first().map_or(newest, |frame| frame.seq);
            assert_eq!(walked_back(ctx, thread, begins), up_to);
        }
    }
}

fn walked_back(ctx: &ExecCtx, thread: u64, newest: u64) -> Vec<Frame> {
    let mut back = FRAMES.back_from(thread, newest);
    std::iter::from_fn(|| back.next(ctx).unwrap()).collect()
}

fn rows(host: &MockHost, prefix: &str) -> usize {
    let state = &host.borrow().state;
    (state.keys())
        .filter(|key| key.starts_with(prefix.as_bytes()))
        .count()
}

#[test]
fn frames_are_gathered_into_runs_as_they_come_and_read_as_they_were_written() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let mut kept = Kept::new();
    for seq in 1..=200 {
        for thread in [7, 9] {
            FRAMES
                .append(&ctx, &row(thread), &of_every_size(seq))
                .unwrap();
            kept.insert((thread, seq), of_every_size(seq));
        }
    }
    reads_as(&ctx, &kept);
    let alone = rows(&host, "frame/") + rows(&host, "frame-blob/");
    assert_eq!(alone, 2 * (200 - 160), "the newest stay by themselves");
    assert!(rows(&host, "frame-run/") < 2 * 160 / 4);
    let held = rows(&host, "frame-run/") + rows(&host, "frame-blob/");
    assert!(
        host.borrow().blobs.len() <= held,
        "a gathered frame's own blob goes"
    );
}

#[test]
fn a_frame_written_again_after_it_was_gathered_reads_as_it_is_now() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let mut kept = Kept::new();
    for seq in 1..=100 {
        FRAMES.append(&ctx, &row(7), &of_every_size(seq)).unwrap();
        kept.insert((7, seq), of_every_size(seq));
    }
    for (seq, letters) in [(12, 1), (40, 2000)] {
        FRAMES.put(&ctx, &(7, seq), &frame(seq, letters)).unwrap();
        kept.insert((7, seq), frame(seq, letters));
    }
    reads_as(&ctx, &kept);
    for seq in 101..=200 {
        FRAMES.append(&ctx, &row(7), &of_every_size(seq)).unwrap();
        kept.insert((7, seq), of_every_size(seq));
    }
    reads_as(&ctx, &kept);
}

#[test]
fn a_walk_back_opens_each_run_once() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    for seq in 1..=200 {
        FRAMES.append(&ctx, &row(7), &frame(seq, 3)).unwrap();
    }
    let runs = rows(&host, "frame-run/") as u64;
    let opened = || host.borrow().work.blob_gets;
    let before = opened();
    assert_eq!(walked_back(&ctx, 7, 200).len(), 200);
    assert_eq!(opened() - before, runs);
}

#[test]
fn a_walk_over_every_frame_reads_each_run_and_each_frame_kept_by_itself_once() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    for thread in [7, 9] {
        for seq in 1..=192 {
            FRAMES.append(&ctx, &row(thread), &frame(seq, 150)).unwrap();
        }
    }
    let (runs, alone) = (rows(&host, "frame-run/"), rows(&host, "frame-blob/"));
    assert_eq!((runs, alone), (2 * 5, 2 * 32));
    let opened = || host.borrow().work.blob_gets;
    let before = opened();
    let mut after = None;
    loop {
        after = hold_reads_page(&ctx, after, 32).unwrap();
        if after.is_none() {
            break;
        }
    }
    assert_eq!(opened() - before, (runs + alone) as u64);
}

#[test]
fn a_copied_conversation_is_gathered_at_once_from_whichever_frame_it_begins() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let mut kept = Kept::new();
    for seq in 45..=300 {
        FRAMES.put(&ctx, &(7, seq), &of_every_size(seq)).unwrap();
        kept.insert((7, seq), of_every_size(seq));
    }
    FRAMES.settle(&ctx, 7, 300).unwrap();
    let alone = rows(&host, "frame/") + rows(&host, "frame-blob/");
    assert_eq!(alone, 256 - 7 * 32, "the newest stay by themselves");
    reads_as(&ctx, &kept);
}

#[test]
fn a_walk_gathers_what_an_earlier_build_kept_a_frame_at_a_time() {
    let world = world();
    let first = world.opened("m1", "hello", Some(WINDOW));
    let chain = &world.chain;
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let inline: Map<(u64, u64), Frame> = Map::new("frame/");
    let mut kept = Kept::new();
    for (thread, frames) in [(first, 40), (first + 1, 150), (first + 2, 300)] {
        for seq in 1..=frames {
            let frame = of_every_size(seq);
            match seq % 2 {
                0 => inline.put(&ctx, &(thread, seq), &frame),
                _ => FRAMES.put(&ctx, &(thread, seq), &frame).unwrap(),
            }
        }
        let mut row = THREADS.get(&ctx, &first).unwrap().unwrap();
        row.id = thread;
        row.frames = frames;
        THREADS.put(&ctx, &thread, &row);
    }
    kept.extend(walked(&ctx, FRAMES.prefix_of(&())));
    assert_eq!(kept.len(), 490);
    let mut after = None;
    let mut pages = 0;
    loop {
        let runs = rows(host, "frame-run/");
        after = gather_page(&ctx, after, 64).unwrap();
        assert!(rows(host, "frame-run/") - runs <= 64);
        let read = walked(&ctx, FRAMES.prefix_of(&()));
        assert!(read.into_iter().eq(kept.clone()));
        pages += 1;
        if after.is_none() {
            break;
        }
    }
    assert!(pages > 5);
    let alone = rows(host, "frame/") + rows(host, "frame-blob/");
    assert!(alone < 3 * 64);
    assert_eq!(gather_page(&ctx, None, 64).unwrap(), None);
}

fn read(seq: u64, blob: BlobId) -> Frame {
    Frame {
        seq,
        height: seq,
        time: 1000 * seq,
        body: Body::Read {
            call: format!("toolu_{seq}"),
            tool: "files_read".to_owned(),
            blob,
            len: 9,
            at: seq,
        },
    }
}

#[test]
fn reads_an_earlier_build_left_on_their_bundles_are_held_by_their_frames_a_bounded_page_a_run() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let mut answers = Vec::new();
    for thread in [7, 9] {
        for seq in 1..=100 {
            let kept = match seq % 2 {
                0 => frame(seq, 3),
                _ => {
                    let answer = format!("read {thread}/{seq}");
                    let bundle = format!("bundle/{thread}/{seq}");
                    let put = ctx.blob_put_on(HashKind::Sha256, "read", answer, bundle);
                    let blob = put.unwrap();
                    answers.push(blob);
                    read(seq, blob)
                }
            };
            FRAMES.append(&ctx, &row(thread), &kept).unwrap();
        }
    }
    let held = || {
        let lines = &host.borrow().lines;
        let by_frames = |line: &&Vec<u8>| line.starts_with(b"frame-read/");
        lines.keys().map(|(_, line)| line).filter(by_frames).count()
    };
    assert_eq!(held(), answers.len());
    ctx.blob_release_lines("frame-read/");
    let mut after = None;
    let mut before = 0;
    loop {
        after = hold_reads_page(&ctx, after, 96).unwrap();
        assert!(held() - before <= 32, "a page holds a bounded count");
        before = held();
        if after.is_none() {
            break;
        }
    }
    ctx.blob_release_lines("bundle/");
    for blob in answers {
        assert!(ctx.blob_stat(blob).is_some(), "its frame alone holds it");
    }
}
