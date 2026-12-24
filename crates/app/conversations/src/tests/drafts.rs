//! What an account has begun to write, kept for its devices: each write names the one it replaces,
//! and one that names another is refused with nothing written.
use ::program::code;

use super::*;
use crate::{DraftWrite, KeptDraft};

const HERE: [u8; 32] = [7; 32];
const THERE: [u8; 32] = [8; 32];

fn write(place: [u8; 32], over: Option<u64>, sealed: Option<&[u8]>) -> DraftWrite {
    DraftWrite {
        place,
        over,
        sealed: sealed.map(<[u8]>::to_vec),
    }
}

fn keep(drafts: Vec<DraftWrite>) -> Op {
    Op::KeepDrafts { drafts }
}

fn kept(chat: &Talk, account: u64) -> Vec<Option<KeptDraft>> {
    let asked = Query::KeptDrafts {
        account,
        places: vec![HERE, THERE],
    };
    match chat.ask(asked) {
        Reply::KeptDrafts(kept) => kept,
        other => panic!("{other:?}"),
    }
}

fn draft(at: u64, sealed: &[u8]) -> Option<KeptDraft> {
    let sealed = sealed.to_vec();
    Some(KeptDraft { at, sealed })
}

#[test]
fn a_draft_is_kept_for_its_writer_a_row_a_place() {
    let mut chat = Talk::default();
    let both = vec![
        write(HERE, None, Some(b"one")),
        write(THERE, None, Some(b"two")),
    ];
    chat.ok(&ADA, keep(both));
    assert_eq!(kept(&chat, 1), [draft(1, b"one"), draft(2, b"two")]);
    assert_eq!(kept(&chat, 2), [None, None]);
    chat.ok(&ADA, keep(vec![write(HERE, Some(1), Some(b"three"))]));
    assert_eq!(kept(&chat, 1), [draft(3, b"three"), draft(2, b"two")]);
}

#[test]
fn a_device_that_has_not_taken_in_what_another_kept_is_refused_whole() {
    let mut chat = Talk::default();
    chat.ok(&ADA, keep(vec![write(HERE, None, Some(b"desktop"))]));
    for over in [None, Some(9)] {
        let late = vec![
            write(THERE, None, Some(b"beside")),
            write(HERE, over, Some(b"phone")),
        ];
        assert_eq!(chat.refused(&ADA, keep(late)), code::STALE);
    }
    let takes_away = vec![write(HERE, None, None)];
    assert_eq!(chat.refused(&ADA, keep(takes_away)), code::STALE);
    assert_eq!(kept(&chat, 1), [draft(1, b"desktop"), None]);
}

#[test]
fn a_draft_taken_away_and_begun_again_is_not_taken_for_the_earlier_one() {
    let mut chat = Talk::default();
    chat.ok(&ADA, keep(vec![write(HERE, None, Some(b"one"))]));
    chat.ok(&ADA, keep(vec![write(HERE, Some(1), None)]));
    assert_eq!(kept(&chat, 1), [None, None]);
    chat.ok(&ADA, keep(vec![write(HERE, None, Some(b"two"))]));
    assert_eq!(kept(&chat, 1), [draft(2, b"two"), None]);
    let late = vec![write(HERE, Some(1), Some(b"three"))];
    assert_eq!(chat.refused(&ADA, keep(late)), code::STALE);
}

#[test]
fn a_place_named_twice_is_refused() {
    let mut chat = Talk::default();
    let twice = vec![
        write(HERE, None, Some(b"one")),
        write(HERE, Some(1), Some(b"two")),
    ];
    assert_eq!(chat.refused(&ADA, keep(twice)), code::INVALID_INPUT);
    assert_eq!(kept(&chat, 1), [None, None]);
}
