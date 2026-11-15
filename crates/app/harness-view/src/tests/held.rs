//! A conversation holds the frames its list draws and a page on each side, and a read result only
//! while its frame is held: what scrolls far off is let go, and read again when it comes back.
use super::*;
use view::methods::BlobGet;
use view::wire::{Event, ListOffset, ListRequest, ListScroll, Node};

const BLOB: BlobId = BlobId::Sha256([9; 32]);

fn opened(cx: &mut TestAppContext) {
    for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
}

fn noted(net: &mut Net, seqs: std::ops::RangeInclusive<u64>) -> Vec<Written> {
    net.threads[0].frames = *seqs.end();
    let mut written = vec![Written::Thread(7)];
    for seq in seqs {
        net.frames.push((7, post(seq, &format!("note {seq}"))));
        written.push(Written::Frame { thread: 7, seq });
    }
    written
}

fn list_shows(
    cx: &mut TestAppContext,
    rows: std::ops::Range<usize>,
    visible: std::ops::Range<usize>,
) {
    let Node::List {
        request_handler,
        scroll_handler: Some(scroll_handler),
        item_count,
        ..
    } = *cx.node("thread-transcript")
    else {
        panic!("the transcript is a list that hears where it stands");
    };
    cx.tick(vec![Event::ListRequest {
        handler: request_handler,
        request: ListRequest {
            start: rows.start,
            end: rows.end,
        },
    }]);
    cx.run_until_parked();
    cx.tick(vec![Event::ListScroll {
        handler: scroll_handler,
        event: ListScroll {
            visible_start: visible.start,
            visible_end: visible.end,
            count: item_count,
            is_scrolled: true,
            is_following_tail: false,
            offset: ListOffset {
                item_ix: visible.start,
                offset_in_item: 0.,
            },
        },
    }]);
    cx.run_until_parked();
}

fn frames_read_from(cx: &TestAppContext, from: u64) -> usize {
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let reads = asked.iter().filter(
        |query| matches!(query, harness::Query::FramesFrom { from: at, .. } if *at == from),
    );
    reads.count()
}

fn result_reads(cx: &TestAppContext) -> usize {
    let named = format!("sha256:{}", "09".repeat(32));
    let asked = cx.host().requests::<BlobGet>();
    asked.iter().filter(|id| **id == named).count()
}

#[test]
fn a_busy_conversation_lets_go_of_the_frames_scrolled_far_off_and_reads_them_again_on_return() {
    let mut net = Net::default();
    noted(&mut net, 4..=300);
    let (mut cx, _) = seated(net, EDDY);
    opened(&mut cx);
    assert!(cx.has_text("note 300"), "{:?}", cx.texts());
    assert_eq!(
        frames_read_from(&cx, 278),
        1,
        "the first screenful, read once"
    );
    list_shows(&mut cx, 0..24, 0..10);
    assert!(cx.has_text("note 5"), "{:?}", cx.texts());
    assert!(!cx.has_text("note 300"), "{:?}", cx.texts());
    list_shows(&mut cx, 277..301, 290..300);
    assert!(cx.has_text("note 300"), "{:?}", cx.texts());
    assert_eq!(
        frames_read_from(&cx, 278),
        2,
        "the tail was let go while the top was on screen"
    );
}

#[test]
fn a_read_result_is_let_go_with_its_frame_and_read_again_when_it_comes_back() {
    let mut net = Net::default();
    let (_, read) = net
        .frames
        .iter_mut()
        .find(|(thread, frame)| *thread == 7 && frame.seq == 3)
        .unwrap();
    read.body = Body::Read {
        call: "toolu_01".into(),
        tool: "forge_log".into(),
        blob: BLOB,
        len: 80,
        at: 9_003,
    };
    let (mut cx, shared) = seated(net, EDDY);
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    opened(&mut cx);
    assert_eq!(result_reads(&cx), 1, "{:?}", cx.texts());
    let written = noted(&mut shared.borrow_mut(), 4..=300);
    changes.send(Some(Change {
        height: 10,
        keys: written.iter().map(Written::key).collect(),
    }));
    cx.run_until_parked();
    assert!(cx.has_text("note 300"), "{:?}", cx.texts());
    list_shows(&mut cx, 277..301, 290..300);
    list_shows(&mut cx, 0..24, 0..10);
    assert_eq!(result_reads(&cx), 2, "the result was let go with its frame");
}
