//! A conversation holds the frames its record draws and a page on each side, which are let go as they
//! scroll far off and read again when they come back, and a read result only while its call is
//! unfolded.
use super::*;
use view::methods::BlobGet;
use view::wire::{Event, ListOffset, ListRequest, ListScroll, Node};

const BLOB: BlobId = BlobId::Sha256([9; 32]);

fn noted(net: &mut Net, seqs: std::ops::RangeInclusive<u64>) {
    net.threads[0].frames = *seqs.end();
    for seq in seqs {
        let said = vec![Said::Text(format!("note {seq}"))];
        let step = super::conversation::turn(seq, said, Stop::ToolUse);
        net.frames.push((7, step));
    }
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
    } = *cx.node("record-steps")
    else {
        panic!("the record is a list that hears where it stands");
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

fn reads_of_frame(cx: &TestAppContext, seq: u64) -> usize {
    let asked = cx.host().requests::<Query<harness::Harness>>();
    let reads = asked.iter().filter(|query| {
        let harness::Query::FramesFrom { from, page, .. } = query else {
            return false;
        };
        let Some(count) = page.limit else {
            return false;
        };
        (*from..*from + count).contains(&seq)
    });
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
    opens_the_conversation(&mut cx);
    assert!(cx.has_text("note 300"), "{:?}", cx.texts());
    assert_eq!(
        reads_of_frame(&cx, 290),
        1,
        "a step in the first screenful is read once"
    );
    list_shows(&mut cx, 0..24, 0..10);
    assert!(cx.has_text("note 5"), "{:?}", cx.texts());
    assert!(!cx.has_text("note 300"), "{:?}", cx.texts());
    list_shows(&mut cx, 277..301, 290..300);
    assert!(cx.has_text("note 300"), "{:?}", cx.texts());
    assert_eq!(
        reads_of_frame(&cx, 290),
        2,
        "the tail was let go while the top was on screen"
    );
}

#[test]
fn a_read_result_is_held_while_its_call_is_unfolded_and_read_again_as_it_is_opened_again() {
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
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    assert_eq!(result_reads(&cx), 0, "nobody looks at it");
    presses(&mut cx, &["step-2-1-press"]);
    assert_eq!(result_reads(&cx), 1, "{:?}", cx.texts());
    list_shows(&mut cx, 0..4, 0..3);
    assert_eq!(
        result_reads(&cx),
        1,
        "it is held while its call is unfolded"
    );
    presses(&mut cx, &["step-2-1-press"]);
    list_shows(&mut cx, 0..4, 0..3);
    presses(&mut cx, &["step-2-1-press"]);
    assert_eq!(result_reads(&cx), 2, "it was let go as its call was folded");
}
