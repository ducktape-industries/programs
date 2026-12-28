//! What an ask says of its answer while it forms, across builds, and the lines its words go out as.
use std::collections::VecDeque;

use model_wire::forming::{Forming, HEADER, Hears, Lands, Lines, joined, line, spoken};
use model_wire::{Block, Event};

fn sent(value: &str) -> Forming {
    Forming::of(&[(HEADER.to_uppercase(), value.to_owned())])
}

#[test]
fn an_ask_that_says_nothing_or_nothing_this_build_reads_has_every_event_land_and_nobody_hear() {
    let pieces = Forming {
        lands: Lands::Pieces,
        hears: Hears::Nobody,
    };
    for forming in [Forming::of(&[]), sent("{}"), sent("not json")] {
        assert_eq!(forming, pieces);
    }
    assert_eq!(sent("{\"lands\":\"by_hand\",\"later\":1}"), pieces);
    let some = "{\"lands\":\"whole\",\"hears\":\"a_few\"}";
    assert_eq!(sent(some), pieces);
}

#[test]
fn an_ask_is_read_back_as_it_was_said() {
    for hears in [
        Hears::Nobody,
        Hears::Everyone,
        Hears::Accounts(vec![15, 18]),
    ] {
        let forming = Forming {
            lands: Lands::Whole,
            hears,
        };
        assert_eq!(Forming::of(&[forming.header()]), forming);
    }
}

#[test]
fn the_accounts_an_ask_names_hear_and_no_other_does() {
    assert!(Hears::Everyone.admits(7));
    assert!(!Hears::Nobody.admits(7));
    let named = Hears::Accounts(vec![15, 18]);
    assert_eq!([18, 7].map(|account| named.admits(account)), [true, false]);
}

#[test]
fn a_block_that_comes_whole_opens_empty_then_grows_and_no_seal_is_said() {
    let call = Event::Block {
        index: 2,
        block: Block::ToolUse {
            id: "c".into(),
            name: "post".into(),
            input: "{}".into(),
        },
    };
    let opened = Event::Block {
        index: 2,
        block: Block::ToolUse {
            id: "c".into(),
            name: "post".into(),
            input: String::new(),
        },
    };
    let grown = Event::Delta {
        index: 2,
        text: "{}".into(),
    };
    assert_eq!(spoken(&call), [opened, grown]);
    let thought = Event::Block {
        index: 0,
        block: Block::Reasoning {
            text: String::new(),
            sealed: Some("s".into()),
        },
    };
    let bare = Event::Block {
        index: 0,
        block: Block::Reasoning {
            text: String::new(),
            sealed: None,
        },
    };
    assert_eq!(spoken(&thought), [bare]);
}

#[test]
fn deltas_of_one_block_that_follow_each_other_are_one() {
    let grown = |index, text: &str| Event::Delta {
        index,
        text: text.into(),
    };
    let mut unsaid = VecDeque::new();
    for event in [grown(0, "He"), grown(0, "llo"), grown(1, "you")] {
        joined(&mut unsaid, event);
    }
    assert_eq!(unsaid, [grown(0, "Hello"), grown(1, "you")]);
}

#[test]
fn lines_cut_anywhere_are_read_back_as_the_events_they_were() {
    let said = [
        Event::Delta {
            index: 0,
            text: "\u{1}é한\n".into(),
        },
        Event::End { index: 0 },
    ];
    let bytes: Vec<u8> = said.iter().flat_map(line).collect();
    for size in 1..=bytes.len() {
        let mut lines = Lines::default();
        let pieces = bytes.chunks(size);
        let heard: Vec<Event> = pieces.flat_map(|piece| lines.read(piece)).collect();
        assert_eq!(heard, said, "in pieces of {size}");
    }
}

#[test]
fn a_line_of_a_later_build_is_an_event_unknown_here_and_costs_no_other() {
    let end = Event::End { index: 3 };
    let bytes = [b"{\"sung\":{\"tune\":1}}\nnot json\n".to_vec(), line(&end)].concat();
    let heard = Lines::default().read(&bytes);
    assert_eq!(heard, [Event::Unknown, Event::Unknown, end]);
}
