//! The cards the sender moves: each move said once to every card that still stands, the last word of
//! what is over, nothing where its program is silent, and a card nothing can be sent to dropped.
use abi::open::Later;
use push_contract::EnrolledCard;
use push_contract::cards::{ROOM, Turn};
use store::progress::{Over, ProgressAsk, StageMark, Tone, look};

use super::*;
use crate::cards::MOVED;

pub(super) const OF: &str = "task";
const ADDRESS: &str = "task/7";
const OTHER: &str = "task/8";
const HAS: u32 = 900;
const ASKS: ProgressAsk = ProgressAsk { query: 3, reply: 4 };

pub(super) fn answered(progress: Option<Progress>) -> Vec<u8> {
    let page: Progresses = PageResponse {
        items: vec![(vec!["7".into()], progress.map(Open::from))],
        next: None,
        height: 1,
    };
    abi::encode(&(ASKS.reply, page))
}

fn going() -> Progress {
    let stage = |name: &str| StageMark {
        name: name.into(),
        icon: None,
        color: None,
    };
    Progress {
        title: "notes".into(),
        who: Some(ADA),
        line: "reading".into(),
        stages: vec![stage("read"), stage("write")],
        at: 1,
        running: None,
        over: None,
        drawn: Later(None),
    }
}

fn over(stays: u64) -> Progress {
    Progress {
        over: Some(Over {
            word: "Done".into(),
            tone: Tone::Good,
            stays,
        }),
        ..going()
    }
}

fn says(progress: Option<Option<Progress>>) {
    ON.with_borrow_mut(|node| node.progress = progress);
}

fn raises(key: u8, stands: bool) {
    raises_at(ADDRESS, key, stands);
}

fn raises_at(address: &str, key: u8, stands: bool) {
    raises_with(address, key, stands, HAS);
}

fn raises_with(address: &str, key: u8, stands: bool, room: u32) {
    raises_drawn(address, key, stands, (room, false));
}

fn raises_drawn(address: &str, key: u8, stands: bool, (room, draws): (u32, bool)) {
    let enrollment = Enrollment::Card(EnrolledCard {
        holder: Holder {
            network: b"net".to_vec(),
            account: ADA,
            key: vec![key],
            generation: 0,
        },
        address: address.into(),
        sender: NODE,
        words: Reads::new([key; 32]),
        token: Sealed::new(vec![key]),
        room,
        draws: Later(draws),
    });
    let card = Card {
        account: ADA,
        key: vec![key],
        address: address.into(),
        asks: ASKS,
        registration: Registration {
            generation: 0,
            sender: NODE,
            order: u64::from(key),
            sealed: abi::encode(&Open::of(&enrollment)),
        },
        stands,
    };
    ON.with_borrow_mut(|node| node.cards.push(card));
}

fn row(order: u64) -> (Vec<u8>, Vec<u8>) {
    (MOVED.key(&ADDRESS.to_owned()), abi::encode(&order))
}

fn moves(order: u64) -> Event {
    let (key, order) = row(order);
    changed(CARDED, vec![(key, Some(order))])
}

fn dropped() -> Vec<Vec<u8>> {
    ON.with_borrow_mut(|node| std::mem::take(&mut node.dropped))
}

fn shown() -> Vec<(u8, Shown, Option<Progress>)> {
    let read = |letter: Vec<u8>| match letter.is_empty() {
        true => None,
        false => told::<Open<Progress>>(&letter).read(),
    };
    ON.with_borrow_mut(|node| std::mem::take(&mut node.shown))
        .into_iter()
        .map(|(key, shown, letter)| (key[0], shown, read(letter)))
        .collect()
}

#[test]
fn a_move_is_told_to_each_card_that_stands_and_each_later_than_the_last() {
    let chain = started();
    says(Some(Some(going())));
    raises(1, true);
    raises(2, false);
    hears(&chain, moves(3)).unwrap();
    let first = shown();
    assert_eq!(first.len(), 1, "the second raised it under another sender");
    assert_eq!(dropped(), [vec![2]]);
    let (key, said, words) = &first[0];
    assert_eq!((*key, said.at, said.turn), (1, 1, Turn::Moves));
    assert_eq!(*words, Some(going()));
    hears(&chain, moves(4)).unwrap();
    assert!(shown()[0].1.time > said.time);
}

#[test]
fn what_is_over_is_told_and_comes_down_once_it_stayed() {
    let chain = started();
    raises(1, true);
    says(Some(Some(over(900_000))));
    let batches = || ON.with_borrow(|node| node.numbers.len());
    let before = batches();
    hears(&chain, moves(2)).unwrap();
    assert_eq!(
        batches() - before,
        2,
        "the relay hands one batch's all at once"
    );
    let last = shown();
    let turns: Vec<Turn> = last.iter().map(|(_, shown, _)| shown.turn).collect();
    let [Turn::Tells, Turn::Ends { down }] = turns[..] else {
        panic!("{turns:?}")
    };
    assert!(last[0].1.time < last[1].1.time);
    says(Some(Some(over(0))));
    hears(&chain, moves(3)).unwrap();
    let [(_, at_once, Some(_))] = &shown()[..] else {
        panic!("an end that does not stay is one push")
    };
    let Turn::Ends { down: at_once } = at_once.turn else {
        panic!("{at_once:?}")
    };
    assert_eq!(down - at_once, 900);
}

#[test]
fn a_card_that_moves_while_no_computer_answers_is_told_how_its_thing_stands_by_then() {
    let chain = started();
    raises(1, true);
    phone(1, 1);
    relay([Relay::IsSilent]);
    for (order, line) in [(2, "reading"), (3, "writing"), (4, "asking")] {
        says(Some(Some(Progress {
            line: line.into(),
            ..going()
        })));
        hears(&chain, moves(order)).unwrap();
    }
    alerts(RECORD, 1, None);
    hears(&chain, changed(FOLLOWED, Vec::new())).unwrap();
    let lines = shown().into_iter().map(|(.., words)| words.unwrap().line);
    assert_eq!(lines.collect::<Vec<_>>(), ["reading", "asking"]);
}

#[test]
fn an_end_is_told_once_and_comes_down_once_however_often_the_relay_fails() {
    let chain = started();
    raises(1, true);
    says(Some(Some(over(900_000))));
    let fails = [Relay::IsDown, Relay::TakesUnheard];
    relay([fails, fails, fails].concat());
    hears(&chain, moves(2)).unwrap();
    let turns: Vec<Turn> = shown().iter().map(|(_, shown, _)| shown.turn).collect();
    assert!(matches!(turns[..], [Turn::Tells, Turn::Ends { .. }]));
}

#[test]
fn a_card_of_what_no_one_may_read_any_more_goes_with_no_words() {
    let chain = started();
    raises(1, true);
    says(Some(None));
    hears(&chain, moves(2)).unwrap();
    let [(1, shown, None)] = &shown()[..] else {
        panic!("one end that says nothing")
    };
    assert!(matches!(shown.turn, Turn::Ends { .. }));
}

#[test]
fn a_program_that_does_not_answer_moves_no_card() {
    let chain = started();
    raises(1, true);
    says(None);
    hears(&chain, moves(2)).unwrap();
    assert!(shown().is_empty());
}

#[test]
fn a_card_whose_key_nothing_seals_to_is_dropped_and_holds_up_no_other() {
    let chain = started();
    says(Some(Some(going())));
    raises(0, true);
    raises(1, true);
    hears(&chain, moves(3)).unwrap();
    let [(1, ..)] = &shown()[..] else {
        panic!("the other card alone")
    };
    assert_eq!(dropped(), [vec![0]]);
}

#[test]
fn a_sender_that_starts_again_tells_every_card_how_its_thing_stands() {
    let chain = started();
    says(Some(Some(going())));
    raises(1, true);
    raises_at(OTHER, 2, true);
    let other = |order: u64| (MOVED.key(&OTHER.to_owned()), abi::encode(&order));
    let both = |first: u64| vec![row(first), other(8)];
    let writes = both(9).into_iter().map(|(key, order)| (key, Some(order)));
    refuses(PLACE);
    assert!(hears(&chain, changed(CARDED, writes.collect())).is_err());
    hears(&chain, moves(10)).unwrap();
    assert_eq!(shown().len(), 1, "the address whose order is the highest");
    hears(&chain, seeded(CARDED, both(10))).unwrap();
    let told: Vec<u8> = shown().iter().map(|(key, ..)| *key).collect();
    assert_eq!(told, [1, 2]);
}

#[test]
fn a_move_outlives_a_run_the_node_refused() {
    let chain = started();
    says(Some(Some(going())));
    raises(1, true);
    refuses(PLACE);
    assert!(hears(&chain, moves(2)).is_err());
    let (key, order) = row(2);
    hears(&chain, unanswered(CARDED, vec![(key, Some(order))])).unwrap();
    assert_eq!(shown().len(), 1);
}

#[test]
fn a_card_whose_thing_no_device_shows_any_more_is_not_asked_of() {
    let chain = started();
    says(None);
    hears(&chain, changed(CARDED, vec![(row(1).0, None)])).unwrap();
    assert!(shown().is_empty());
}

#[test]
fn words_are_cut_to_the_room_the_card_s_device_has_and_no_more_than_a_push_holds() {
    let chain = started();
    let long = Progress {
        line: "가".repeat(ROOM),
        ..going()
    };
    says(Some(Some(long)));
    raises(1, true);
    raises_with(ADDRESS, 2, true, u32::MAX);
    hears(&chain, moves(2)).unwrap();
    let sizes = shown().into_iter().map(|(_, _, words)| {
        let words = words.unwrap();
        assert_eq!(words.stages, going().stages);
        abi::encode(&words).len()
    });
    let sizes: Vec<usize> = sizes.collect();
    let [small, whole] = sizes[..] else {
        panic!("{sizes:?}")
    };
    assert!(small <= HAS as usize, "{small}");
    assert!((HAS as usize..=ROOM).contains(&whole), "{whole}");
}

#[test]
fn a_device_that_draws_is_sent_the_card_its_program_drew_and_one_from_before_the_words() {
    let chain = started();
    says(Some(Some(Progress {
        drawn: Later(Some(look(&going(), Some("ada")))),
        ..going()
    })));
    raises_drawn(ADDRESS, 1, true, (HAS, true));
    raises(2, true);
    hears(&chain, moves(2)).unwrap();
    let told: Vec<Progress> = shown()
        .into_iter()
        .filter_map(|(.., words)| words)
        .collect();
    let [draws, before] = &told[..] else {
        panic!("{told:?}")
    };
    assert_eq!((draws.title.as_str(), draws.at), ("", 1));
    assert_eq!(draws.drawn.0.as_ref().map(Vec::len), Some(3));
    assert_eq!(*before, going());
}

#[test]
fn a_card_s_letter_is_of_one_size_however_few_its_words_are() {
    let chain = started();
    raises(1, true);
    let size_saying = |line: &str, order: u64| {
        says(Some(Some(Progress {
            line: line.into(),
            ..going()
        })));
        hears(&chain, moves(order)).unwrap();
        ON.with_borrow_mut(|node| node.shown.remove(0).2.len())
    };
    let few = size_saying("Done", 2);
    assert_eq!(few, size_saying("Draws the phone's first screen", 3));
    assert_eq!(few, abi::encode(&vec![0u8; HAS as usize]).len());
}
