use ::mail::sealing::{KEY, Kept, Mailbox, RANDOM, public_of};
use conversations_contract::{Block, group_id};
use email_contract::{Envelope, Keyring, PROGRAM, Person, Sender};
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
        by: Some(by),
        item,
    }
}

fn words(lent: &[u8], sealed: &Sealed, said: &Said) -> Option<String> {
    let opened = opened(lent, sealed, said)?;
    assert_eq!(opened.by, None, "its notice names them");
    Some(opened.text)
}

#[test]
fn a_reader_lent_before_the_posts_opens_each_of_them_in_any_order_and_again() {
    let Two { mut ada, bo } = two();
    let reader = bo.reader(ROOM).unwrap();
    let first = post(&mut ada, "m1", vec![Block::paragraph("lunch at noon?")]);
    let second = post(&mut ada, "m2", vec![Block::paragraph("or one")]);
    assert_eq!(lent_as(&first), Some(group_id(NETWORK, ROOM)));
    for _ in 0..2 {
        let second = words(&reader, &second, &from(1, "m2"));
        assert_eq!(second.as_deref(), Some("or one"));
        let first = words(&reader, &first, &from(1, "m1"));
        assert_eq!(first.as_deref(), Some("lunch at noon?"));
    }
}

#[test]
fn a_sealed_notice_tells_code_only_where_the_post_says_nothing_else() {
    let Two { mut ada, bo } = two();
    let reader = bo.reader(ROOM).unwrap();
    let code = Block::Code {
        lang: None,
        text: "make".into(),
    };
    let both = vec![Block::paragraph("it builds again"), code.clone()];
    let both = post(&mut ada, "m1", both);
    let alone = post(&mut ada, "m2", vec![code]);
    let both = words(&reader, &both, &from(1, "m1"));
    assert_eq!(both.as_deref(), Some("it builds again"));
    let alone = words(&reader, &alone, &from(1, "m2"));
    assert_eq!(alone.as_deref(), Some("make"));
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

const SECRET: [u8; KEY] = [2; KEY];

fn envelope(sender: Sender, name: &str) -> Envelope {
    let from = Person {
        name: name.into(),
        address: "mina@example.com".into(),
    };
    Envelope {
        from,
        sender,
        to: Vec::new(),
        subject: "Invoice for December".into(),
        first_words: "Where do I find my invoice?".into(),
        files: 0,
    }
}

/// A mail as the notice of it carries it, sealed to key 3 of its mailbox.
fn mailed(envelope: &Envelope) -> Sealed {
    let address = "support@example.org";
    let kept = Kept {
        network: NETWORK,
        program: PROGRAM,
        address,
        mail: [7; 32],
    };
    let to = Mailbox {
        key: 3,
        public: &public_of(SECRET),
    };
    let made = kept.mail(to, envelope, b"the mail".to_vec(), &[1; RANDOM]);
    let noted = Noted {
        mailbox: 1,
        address: address.into(),
        sealed: email_contract::Sealed {
            body: Vec::new(),
            ..made.unwrap().sealed
        },
    };
    Sealed {
        form: Noted::FORM.into(),
        message: borsh::to_vec(&noted).unwrap(),
    }
}

/// What Email lends of `mailbox` and one beside it.
fn keys(mailbox: u64, secrets: &[(u32, [u8; KEY])]) -> Vec<u8> {
    let beside = Keyring {
        mailbox: mailbox + 1,
        secrets: [(3, [8; KEY])].into(),
    };
    let secrets = secrets.iter().copied().collect();
    borsh::to_vec(&vec![beside, Keyring { mailbox, secrets }]).unwrap()
}

fn outside() -> Said<'static> {
    Said {
        network: NETWORK,
        by: None,
        item: "9",
    }
}

#[test]
fn a_mails_notice_says_who_wrote_and_what_about_with_the_keys_lent_of_its_mailbox() {
    let mail = mailed(&envelope(Sender::Confirmed, "Mina Park"));
    assert_eq!(lent_as(&mail), Some(mls_keys::keys_of(PROGRAM)));
    let said = Opened {
        by: Some("Mina Park".into()),
        text: "Invoice for December\nWhere do I find my invoice?".into(),
    };
    let both = keys(1, &[(2, [9; KEY]), (3, SECRET)]);
    assert_eq!(opened(&both, &mail, &outside()), Some(said));
    for other in [
        keys(1, &[(2, SECRET)]),
        keys(1, &[(3, [9; KEY])]),
        keys(4, &[(3, SECRET)]),
        b"no keys".to_vec(),
    ] {
        assert_eq!(opened(&other, &mail, &outside()), None);
    }
    let elsewhere = Said {
        network: b"other",
        ..outside()
    };
    assert_eq!(opened(&both, &mail, &elsewhere), None);
}

#[test]
fn a_writer_nobody_vouches_for_is_told_by_their_address() {
    for (sender, name) in [(Sender::NotConfirmed, "Eddy"), (Sender::Confirmed, "")] {
        let mail = mailed(&envelope(sender, name));
        let said = opened(&keys(1, &[(3, SECRET)]), &mail, &outside()).unwrap();
        assert_eq!(said.by.as_deref(), Some("mina@example.com"));
    }
}
