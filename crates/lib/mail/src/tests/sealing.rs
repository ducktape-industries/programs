//! A sealed mail opens to its mailbox and a letter to its carrier, each only where it was sealed.
use super::*;
use email_contract::{Person, Sender};

const SECRET: [u8; KEY] = [3; KEY];
const HERE: Kept = Kept {
    network: b"net",
    program: "email",
    address: "support@example.org",
    mail: [5; ID],
};

fn envelope() -> Envelope {
    Envelope {
        from: Person {
            name: "Dana".into(),
            address: "dana@example.com".into(),
        },
        sender: Sender::Confirmed,
        to: vec![Person {
            name: String::new(),
            address: "support@example.org".into(),
        }],
        subject: "The build".into(),
        first_words: "We need a demo account.".into(),
        files: 0,
    }
}

fn random() -> [u8; RANDOM] {
    std::array::from_fn(|at| at as u8)
}

fn made(envelope: &Envelope, body: &[u8]) -> Made {
    let public = public_of(SECRET);
    let to = To::Mailbox {
        key: 2,
        public: &public,
    };
    HERE.mail(to, envelope, body.to_vec(), &random()).unwrap()
}

#[test]
fn a_mail_opens_to_its_mailbox_part_by_part() {
    let body: Vec<u8> = (0..PART + 10).map(|at| at as u8).collect();
    let made = made(&envelope(), &body);
    assert_eq!(made.parts.len(), 2);
    assert_eq!(made.parts[0].len(), blob::parts::SIZE as usize);
    assert_eq!(made.sealed.size, body.len() as u64);
    let content = HERE.content(SECRET, &made.sealed).unwrap();
    assert_eq!(content, made.content);
    assert_eq!(HERE.envelope(&content, &made.sealed), Ok(envelope()));
    assert_eq!(HERE.body(&content, &made.parts), Ok(body));
}

#[test]
fn a_mail_under_a_mailboxs_key_opens_by_the_name_it_has_there() {
    let key = thing_keys::ThingKey::new([7; KEY]);
    let under = Under {
        bound_to: "acme/mail".into(),
        version: 3,
        scheme: SCHEME.into(),
        public: key.public(),
    };
    let sealed_to = |under: &Under| {
        let to = To::Under { mailbox: 4, under };
        HERE.mail(to, &envelope(), b"body".to_vec(), &random())
    };
    let made = sealed_to(&under).unwrap();
    let content_key = made.sealed.under_a_key().expect("it is under a key");
    assert_eq!(content_key.version, 3);
    let at = |id| At {
        network: HERE.network,
        bound_to: "acme/mail",
        kind: MAILBOX,
        id,
        version: 3,
    };
    let name = made.sealed.item();
    let opened = |id| key.decrypt(&at(id), &name, &content_key.bytes);
    assert_eq!(opened("4").as_deref(), Ok(made.content.as_slice()));
    assert!(opened("5").is_err(), "another mailbox's");
    let read = HERE.envelope(&made.content, &made.sealed);
    assert_eq!(read, Ok(envelope()));

    let of_a_later_scheme = Under {
        scheme: "another".into(),
        ..under
    };
    let refused = sealed_to(&of_a_later_scheme).err();
    assert_eq!(refused, Some(Refused::NoSealingKey));
}

#[test]
fn a_part_opens_only_in_its_own_place() {
    let made = made(&envelope(), &vec![1; PART + 1]);
    let swapped = [made.parts[1].clone(), made.parts[0].clone()];
    assert!(HERE.body(&made.content, &swapped).is_err());
    let elsewhere = [
        Kept {
            network: b"other",
            ..HERE
        },
        Kept {
            program: "mail",
            ..HERE
        },
        Kept {
            address: "sales@example.org",
            ..HERE
        },
        Kept {
            mail: [6; ID],
            ..HERE
        },
    ];
    for kept in elsewhere {
        assert!(kept.content(SECRET, &made.sealed).is_err(), "{kept:?}");
        assert!(kept.envelope(&made.content, &made.sealed).is_err());
        assert!(kept.body(&made.content, &made.parts).is_err());
    }
}

#[test]
fn a_letters_key_opens_to_the_carrier_it_was_wrapped_to_alone() {
    let carrier = [8; KEY];
    let made = made(&envelope(), b"letter");
    let wrapped = HERE
        .wrap(
            &public_of(carrier),
            What::ToCarrier,
            &made.content,
            [4; WRAP],
        )
        .unwrap();
    assert_eq!(
        HERE.unwrap(carrier, What::ToCarrier, &wrapped),
        Ok(made.content)
    );
    assert!(HERE.unwrap([9; KEY], What::ToCarrier, &wrapped).is_err());
    assert!(
        HERE.unwrap(carrier, What::ToMailbox { key: 2 }, &wrapped)
            .is_err()
    );
}

#[test]
fn an_envelope_to_a_crowd_still_fits_its_row() {
    let mut crowded = envelope();
    crowded.subject = "가".repeat(4000);
    crowded.to = vec![
        Person {
            name: "Somebody".into(),
            address: "somebody@example.com".into(),
        };
        2000
    ];
    let made = made(&crowded, b"");
    assert!(made.sealed.envelope.len() <= ENVELOPE);
    let opened = HERE.envelope(&made.content, &made.sealed).unwrap();
    assert_eq!(opened.from, crowded.from);
    assert!(!opened.to.is_empty());
    assert!(crowded.subject.starts_with(&opened.subject));
}

#[test]
fn a_letter_for_an_app_opens_to_the_readers_and_to_the_carrier_and_is_another_each_time() {
    let (key, carrier) = (thing_keys::ThingKey::new([7; KEY]), [8; KEY]);
    let with = SealedWith {
        network: HERE.network.to_vec(),
        program: HERE.program.into(),
        address: HERE.address.into(),
        mailbox: 4,
        under: Under {
            bound_to: "acme/mail".into(),
            version: 3,
            scheme: SCHEME.into(),
            public: key.public(),
        },
        opens: public_of(carrier),
    };
    let filling = Filling {
        app: "example/bookings".into(),
        words: "Table booked".into(),
        to: "mina@example.com".into(),
        blanks: vec![("guest".into(), "Mina Park".into())],
    };
    let drawn = |from: u8| slip(&with, &filling, &std::array::from_fn(|at| from ^ at as u8));
    let one = drawn(0).unwrap();
    let kept = Kept {
        mail: one.id,
        ..HERE
    };
    let content = kept
        .unwrap(carrier, What::ToCarrier, &one.to_carrier)
        .unwrap();
    let opened = kept.open(&content, What::Filling, &one.filling).unwrap();
    assert_eq!(abi::decode(&opened), Ok(filling.clone()));
    let at = At {
        network: HERE.network,
        bound_to: "acme/mail",
        kind: MAILBOX,
        id: "4",
        version: one.key,
    };
    let for_readers = key.decrypt(&at, &item(&one.id), &one.content);
    assert_eq!(for_readers.as_deref(), Ok(content.as_slice()));

    let another = drawn(1).unwrap();
    assert_ne!(another.id, one.id);
    assert_ne!(another.filling, one.filling);
}
