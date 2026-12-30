use ::mail::sealing::{KEY, Kept, RANDOM, To, public_of};
use conversations_contract::{Block, group_id};
use email_contract::{Envelope, Keyring, MAILBOX, PROGRAM, Person, Sender, Under};
use mls_member::Member;
use thing_keys::{At, Lent, NONCE, SCHEME, ThingKey, Words, notice_of};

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

fn mailed(envelope: &Envelope) -> Sealed {
    let to = To::Mailbox {
        key: 3,
        public: &public_of(SECRET),
    };
    Sealed {
        form: EarlierMail::FORM.into(),
        message: borsh::to_vec(&noted(to, envelope)).unwrap(),
    }
}

fn noted(to: To, envelope: &Envelope) -> EarlierMail {
    let address = "support@example.org";
    let kept = Kept {
        network: NETWORK,
        program: PROGRAM,
        address,
        mail: [7; 32],
    };
    let made = kept.mail(to, envelope, b"the mail".to_vec(), &[1; RANDOM]);
    EarlierMail {
        mailbox: 1,
        address: address.into(),
        sealed: email_contract::Sealed {
            body: Vec::new(),
            ..made.unwrap().sealed
        },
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

const LENDER: &str = "acme/encryption";
const ANOTHER: [u8; KEY] = [4; KEY];
const LEDGER: &str = "acme/ledger";

fn lent(version: u32) -> Lent {
    Lent {
        bound_to: LEDGER.into(),
        kind: "book".into(),
        id: "7".into(),
        version,
        key: ANOTHER,
    }
}

fn of_a_mailbox(id: &str, versions: &[(u32, [u8; KEY])]) -> Vec<u8> {
    let namesake = Lent {
        kind: MAILBOX.into(),
        id: "1".into(),
        ..lent(2)
    };
    let of_it = versions.iter().map(|(version, key)| Lent {
        bound_to: "acme/email".into(),
        kind: MAILBOX.into(),
        id: id.into(),
        version: *version,
        key: *key,
    });
    let lent: Vec<Lent> = [namesake].into_iter().chain(of_it).collect();
    borsh::to_vec(&lent).unwrap()
}

#[test]
fn a_mail_under_a_version_of_its_mailboxs_key_opens_with_what_was_lent_of_that_one() {
    let under = Under {
        bound_to: "acme/email".into(),
        version: 2,
        scheme: SCHEME.into(),
        public: ThingKey::new(SECRET).public(),
    };
    let to = To::Under {
        mailbox: 1,
        under: &under,
    };
    let noted = OfMail {
        by: LENDER.into(),
        mail: noted(to, &envelope(Sender::Confirmed, "Mina Park")),
    };
    let mail = Sealed {
        form: OfMail::FORM.into(),
        message: borsh::to_vec(&noted).unwrap(),
    };
    assert_eq!(lent_as(&mail), Some(mls_keys::keys_of(LENDER)));
    let lent = of_a_mailbox("1", &[(1, ANOTHER), (2, SECRET)]);
    let said = opened(&lent, &mail, &outside()).unwrap();
    assert_eq!(said.by.as_deref(), Some("Mina Park"));
    for other in [
        of_a_mailbox("1", &[(1, SECRET)]),
        of_a_mailbox("1", &[(2, ANOTHER)]),
        of_a_mailbox("2", &[(2, SECRET)]),
        keys(1, &[(2, SECRET)]),
    ] {
        assert_eq!(opened(&other, &mail, &outside()), None);
    }
}

fn entered(by: Option<&str>) -> Sealed {
    let words = Words {
        by: by.map(str::to_owned),
        text: "Paid the printer".into(),
    };
    let at = At {
        network: NETWORK,
        bound_to: LEDGER,
        kind: "book",
        id: "7",
        version: 2,
    };
    let (key, name) = (ThingKey::new(ANOTHER), notice_of("3"));
    let bytes = key.encrypt(&at, &name, &words.to_plain(), [1; NONCE]);
    let noted = OfItem {
        by: LENDER.into(),
        kind: "book".into(),
        id: "7".into(),
        item: "3".into(),
        sealed: encryption_contract::Sealed {
            version: 2,
            bytes: bytes.unwrap(),
        },
    };
    Sealed {
        form: OfItem::FORM.into(),
        message: borsh::to_vec(&noted).unwrap(),
    }
}

#[test]
fn any_programs_notice_opens_with_the_version_lent_of_its_thing() {
    let notice = entered(None);
    assert_eq!(lent_as(&notice), Some(mls_keys::keys_of(LENDER)));
    let keys = borsh::to_vec(&vec![lent(1), lent(2)]).unwrap();
    let said = Opened {
        by: None,
        text: "Paid the printer".into(),
    };
    assert_eq!(opened(&keys, &notice, &from(1, "3")), Some(said));
    let of_another = Lent {
        id: "8".into(),
        ..lent(2)
    };
    for other in [lent(1), of_another] {
        let other = borsh::to_vec(&vec![other]).unwrap();
        assert_eq!(opened(&other, &notice, &from(1, "3")), None);
    }
}

#[test]
fn a_notice_names_its_author_only_where_the_network_knows_none() {
    let keys = borsh::to_vec(&vec![lent(2)]).unwrap();
    let notice = entered(Some("Mina Park"));
    let by = |said: &Said| opened(&keys, &notice, said).unwrap().by;
    assert_eq!(by(&outside()).as_deref(), Some("Mina Park"));
    assert_eq!(by(&from(1, "3")), None, "account 1 passes for nobody else");
}
