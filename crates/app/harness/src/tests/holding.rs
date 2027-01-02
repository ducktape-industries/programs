//! What a run holds of a conversation of long frames: less than the least memory a network may give
//! it, however many there are. The allocator is every test's here, so it counts only while a run is measured.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use ::program::MockHost;
use abi::kernel::validators::Limits;

use super::gists::{back, kept, turn, uses};
use super::transcript::row;
use super::*;
use crate::state::{FRAMES, WITHHELD};
use crate::transcript::hold_reads_page;
use crate::{Body, Frame};

const KEPT: u64 = 64;
const LONG: usize = 3 << 19;
const HALF_OF_THE_LEAST_A_RUN_IS_GIVEN: usize = Limits::LEAST.memory_bytes as usize / 2;
const LONGER_THAN_A_RUN_MAY_HOLD: usize = HALF_OF_THE_LEAST_A_RUN_IS_GIVEN;

struct Counting;

static MEASURED: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
    static MOST_HELD: Cell<isize> = const { Cell::new(0) };
}

fn holds(change: isize) {
    if MEASURED.load(Ordering::Relaxed) == 0 {
        return;
    }
    let _ = HELD.try_with(|held| {
        held.set(held.get() + change);
        let _ = MOST_HELD.try_with(|most| most.set(most.get().max(held.get())));
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        holds(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        holds(-(layout.size() as isize));
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

#[track_caller]
fn holding_little<T>(run: impl FnOnce() -> T) -> T {
    MEASURED.fetch_add(1, Ordering::Relaxed);
    let before = HELD.get();
    MOST_HELD.set(before);
    let done = run();
    MEASURED.fetch_sub(1, Ordering::Relaxed);
    let most = (MOST_HELD.get() - before) as usize;
    assert!(most < HALF_OF_THE_LEAST_A_RUN_IS_GIVEN, "it held {most}");
    done
}

fn at(seq: u64, body: Body) -> Frame {
    Frame {
        seq,
        height: seq,
        time: 1000 * seq,
        body,
    }
}

fn arrived(text: String) -> Body {
    Body::Arrived {
        call: "toolu".to_owned(),
        tool: "network_call".to_owned(),
        text,
        failed: false,
    }
}

fn refused(text: String) -> Body {
    Body::Result {
        call: "toolu".to_owned(),
        tool: "forge_read".to_owned(),
        text,
        failed: true,
    }
}

#[test]
fn a_run_holds_no_more_of_a_long_conversation_than_a_page() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let thread = crate::ThreadRow {
        frames: KEPT,
        ..row(7)
    };
    for seq in 1..=KEPT {
        let long = at(seq, arrived("a".repeat(LONG)));
        FRAMES.put(&ctx, &(7, seq), &long).unwrap();
        WITHHELD.insert(&ctx, &(7, seq));
    }

    holding_little(|| FRAMES.settle(&ctx, 7, KEPT).unwrap());

    let mut read = Vec::new();
    let mut pages = 0;
    let mut page = PageRequest::first(KEPT);
    loop {
        let answered = holding_little(|| FRAMES.range_of(&ctx, &7u64, &page).unwrap());
        read.extend(answered.items.iter().map(|((_, seq), _)| *seq));
        pages += 1;
        match answered.next {
            Some(next) => page = PageRequest::resume(Some(next), KEPT),
            None => break,
        }
    }
    assert!(read.into_iter().eq(1..=KEPT));
    assert!(pages > 1);

    let mut walked = None;
    loop {
        walked = holding_little(|| hold_reads_page(&ctx, walked, KEPT).unwrap());
        if walked.is_none() {
            break;
        }
    }

    let next = holding_little(|| FRAMES.after(&ctx, 7, 0, KEPT).unwrap());
    assert!((1..KEPT as usize).contains(&next.len()));
    drop(next);

    holding_little(|| crate::tallies::tally(&ctx, 7).unwrap());
    let is_asked = holding_little(|| crate::turns::ends_with_an_input(&ctx, &thread).unwrap());
    assert!(is_asked);
}

#[test]
fn a_walk_that_notes_old_frames_leaves_the_text_of_a_long_answer_unread() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(PROGRAM));
    let long = || "a".repeat(LONGER_THAN_A_RUN_MAY_HOLD);
    let few = || "a few words".to_owned();
    let posted = |text| Body::Notice { text };
    let bodies = [arrived(long()), arrived(few()), refused(long())];
    let left = [
        arrived(String::new()),
        arrived(few()),
        refused(String::new()),
    ];
    let rest = |from: u64| (from..=KEPT).map(move |seq| at(seq, posted(few())));
    let frames = |begin: [Body; 3]| (1..).zip(begin).map(|(seq, body)| at(seq, body));
    for frame in frames(bodies).chain(rest(4)) {
        FRAMES.put(&ctx, &(7, frame.seq), &frame).unwrap();
    }
    let noted = || holding_little(|| FRAMES.after(&ctx, 7, 0, KEPT).unwrap());
    let expected: Vec<Frame> = frames(left).chain(rest(4)).collect();

    assert!(noted() == expected, "each frame kept by itself");
    holding_little(|| FRAMES.settle(&ctx, 7, KEPT).unwrap());
    assert!(noted() == expected, "the older ones gathered");
    assert_eq!(
        holding_little(|| hold_reads_page(&ctx, None, KEPT + 1).unwrap()),
        None
    );
    let whole = FRAMES.get(&ctx, &(7, 3)).unwrap();
    assert!(
        whole == Some(at(3, refused(long()))),
        "asked for, it is whole"
    );
}

#[test]
fn a_walk_over_old_conversations_passes_an_answer_longer_than_a_run_may_hold() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "fetch it", Some(WINDOW));
    let fetches = uses("fetch", "network_call", json!({ "program": "files" }));
    let fetched = json!("a".repeat(LONGER_THAN_A_RUN_MAY_HOLD));
    let came = back("fetch", "network_call", fetched, false);
    kept(chain, thread, vec![turn(vec![fetches]), came]);
    super::moments::unnoted(chain, thread);
    super::stood::unnoted(chain, thread);
    super::sight::unnoted(chain, thread);

    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let walks = [
        crate::moments::note_page,
        crate::stood::note_page,
        crate::private_work::note_page,
    ];
    for walk in walks {
        let next = holding_little(|| walk(&exec, None, KEPT).unwrap());
        assert_eq!(next, None);
    }
    let row = crate::state::THREADS.get(&exec, &thread).unwrap().unwrap();
    assert!(crate::moments::are_noted(&exec, &row).unwrap());
    assert!(crate::stood::now(&exec, thread).unwrap().is_some());
}
