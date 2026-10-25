//! The order a streamed reply's events fold in: a repeat is dropped, a `seq` back at 0 starts
//! the reply over, a gap breaks it.
use super::*;
use crate::replies::{only_forming_grew, text, text_mut};
use crate::wire::tests::harness::adapted;
use crate::wire::tests::{
    CUT_OFF, ERROR, FORGE_COMMIT, SERVER_TOOLS, TEXT, THINKING, TOOL_USE, events,
};
use crate::{Said, Wire};

fn event(seq: u64, data: &[u8]) -> Event {
    Event {
        id: 1,
        seq,
        data: data.to_vec(),
    }
}

fn through(partial: Partial, events: &[Vec<u8>], seqs: impl IntoIterator<Item = u64>) -> Partial {
    seqs.into_iter().fold(partial, |partial, seq| {
        fold(partial, &event(seq, &events[seq as usize]))
    })
}

#[test]
fn a_repeated_event_is_dropped() {
    let events = events(TEXT);
    let once = through(Partial::new(Wire::AnthropicMessages), &events, 0..8);
    let repeated = through(
        Partial::new(Wire::AnthropicMessages),
        &events,
        [0, 1, 2, 3, 3, 2, 4, 5, 6, 7, 7],
    );
    assert_eq!(repeated, once);
    assert_eq!(once.said, [Said::Text("Hello, world".into())]);
    assert_eq!(once.flow, Flow::Ended);
}

#[test]
fn an_event_back_at_zero_starts_the_reply_over() {
    let events = events(TEXT);
    let first = through(Partial::new(Wire::AnthropicMessages), &events, 0..5);
    assert_eq!(first.said, [Said::Text("Hello, world".into())]);
    let restarted = through(first, &events, 0..4);
    assert_eq!(restarted.said, [Said::Text("Hello".into())]);
    assert_eq!(restarted.next_seq, 4);
    let finished = through(restarted, &events, 4..8);
    assert_eq!(
        finished,
        through(Partial::new(Wire::AnthropicMessages), &events, 0..8)
    );
}

#[test]
fn a_gap_breaks_the_reply_until_it_starts_over() {
    let events = events(TEXT);
    let gapped = through(Partial::new(Wire::AnthropicMessages), &events, [0, 1, 3, 4]);
    assert_eq!(
        gapped.flow,
        Flow::Broken {
            reason: "event 3 arrived where event 2 was due".into()
        }
    );
    let over = through(gapped, &events, 0..8);
    assert_eq!(over.flow, Flow::Ended);
}

fn head_of(whole: &Partial) -> Partial {
    let mut head = whole.clone();
    for said in &mut head.said {
        text_mut(said).clear();
    }
    head
}

fn texts(partial: &Partial) -> Vec<&str> {
    partial.said.iter().map(text).collect()
}

#[test]
fn an_event_that_grows_only_the_forming_block_folds_into_the_head_as_the_whole_reply_folds_it() {
    let fixtures = [
        TEXT,
        THINKING,
        TOOL_USE,
        SERVER_TOOLS,
        FORGE_COMMIT,
        CUT_OFF,
        ERROR,
    ];
    let mut into_the_head = 0;
    for fixture in fixtures {
        for (wire, streamed) in [
            (Wire::AnthropicMessages, events(fixture)),
            (Wire::Harness, adapted(fixture)),
        ] {
            let mut whole = Partial::new(wire);
            for (seq, data) in streamed.iter().enumerate() {
                let event = event(seq as u64, data);
                let head = head_of(&whole);
                let lean = fold(head.clone(), &event);
                let after = fold(whole.clone(), &event);
                let mut unmoved = head_of(&after);
                unmoved.next_seq = whole.next_seq;
                unmoved.usage = whole.usage;
                unmoved.model.clone_from(&whole.model);
                let grew_its_text_alone = unmoved == head && texts(&after) != texts(&whole);
                let folds_lean = only_forming_grew(&head, &lean);
                assert!(
                    folds_lean || !grew_its_text_alone,
                    "event {seq} grows only the forming block's text, yet folds the whole reply"
                );
                if folds_lean {
                    into_the_head += 1;
                    let mut rebuilt = lean;
                    for (said, was) in rebuilt.said.iter_mut().zip(&whole.said) {
                        text_mut(said).insert_str(0, text(was));
                    }
                    assert_eq!(rebuilt, after, "event {seq} folded into the head");
                }
                whole = after;
            }
        }
    }
    assert!(into_the_head > 0);
}
