use conversations_contract::{Block, group_id};
use mls_member::Member;

use super::*;

const NETWORK: &[u8] = b"net";
const ROOM: &str = "dm-1-2";

struct Two {
    ada: Member,
    bo: Member,
}

fn two() -> Two {
    let member = |account| Member::new(NETWORK, account, group_id).unwrap();
    let (mut ada, mut bo) = (member(1), member(2));
    ada.found(ROOM).unwrap();
    let package = bo.key_package(false).unwrap();
    let (_, welcome) = ada.propose(ROOM, &[package], &[]).unwrap();
    ada.settle(ROOM, true).unwrap();
    bo.join(ROOM, &welcome.unwrap()).unwrap();
    Two { ada, bo }
}

fn post(ada: &mut Member, message_id: &str, blocks: Vec<Block>) -> Sealed {
    let said = SealedPost {
        message_id: message_id.into(),
        said: blocks.into(),
    };
    let plain = borsh::to_vec(&said).unwrap();
    Sealed {
        form: SealedPost::FORM.into(),
        message: ada.say(ROOM, &plain).unwrap(),
    }
}

fn from(by: u64, item: &str) -> Said<'_> {
    Said {
        network: NETWORK,
        by,
        item,
    }
}

#[test]
fn a_reader_lent_before_the_posts_opens_each_of_them_in_any_order_and_again() {
    let Two { mut ada, bo } = two();
    let reader = bo.reader(ROOM).unwrap();
    let first = post(&mut ada, "m1", vec![Block::paragraph("lunch at noon?")]);
    let second = post(&mut ada, "m2", vec![Block::paragraph("or one")]);
    assert_eq!(group(&first), Some(group_id(NETWORK, ROOM)));
    for _ in 0..2 {
        let words = words(&reader, &second, &from(1, "m2"));
        assert_eq!(words.as_deref(), Some("or one"));
        let words = super::words(&reader, &first, &from(1, "m1"));
        assert_eq!(words.as_deref(), Some("lunch at noon?"));
    }
}

#[test]
fn words_open_only_as_what_their_author_said_there() {
    let Two { mut ada, bo } = two();
    let reader = bo.reader(ROOM).unwrap();
    let sealed = post(&mut ada, "m1", vec![Block::paragraph("yes")]);
    assert_eq!(words(&reader, &sealed, &from(2, "m1")), None, "by another");
    assert_eq!(words(&reader, &sealed, &from(1, "m9")), None, "of another");
    let elsewhere = Said {
        network: b"other",
        ..from(1, "m1")
    };
    assert_eq!(words(&reader, &sealed, &elsewhere), None);
}

#[test]
fn what_this_build_cannot_read_or_what_holds_no_words_opens_as_nothing() {
    let Two { mut ada, mut bo } = two();
    let before = bo.reader(ROOM).unwrap();
    let wordless = post(&mut ada, "m1", vec![Block::Divider]);
    assert_eq!(words(&before, &wordless, &from(1, "m1")), None);

    let mut later = post(&mut ada, "m2", vec![Block::paragraph("hi")]);
    later.form = "conversations/sealed-post/2".into();
    assert_eq!(words(&before, &later, &from(1, "m2")), None);

    let (commit, _) = ada.propose(ROOM, &[], &[]).unwrap();
    ada.settle(ROOM, true).unwrap();
    let moved = post(&mut ada, "m3", vec![Block::paragraph("after")]);
    assert_eq!(words(&before, &moved, &from(1, "m3")), None);
    bo.hear(ROOM, &commit).unwrap();
    let now = bo.reader(ROOM).unwrap();
    let words = words(&now, &moved, &from(1, "m3"));
    assert_eq!(words.as_deref(), Some("after"));
}
