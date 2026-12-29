//! Each shape read back by the end it is for, and by nobody else.
use abi::BlobId;
use abi::open::Later;
use notifications_contract::{
    Actor, Cause, Change, Kind, Notice, Object, Reason, Said, Sealed as Sealing, Source, Strength,
    Told as Answered, Words,
};

use super::*;

#[test]
fn the_signed_header_reads_back_from_its_http_header_and_nothing_else_does() {
    let signed = Signed {
        header: Header {
            path: Path::Local {
                network: b"net".to_vec(),
            },
            destination: [1; 32],
            sequence: 4,
            bytes: 9,
            digest: [2; 32],
        },
        signature: vec![3; 64],
    };
    assert_eq!(read_header(&header_value(&signed)), Some(signed));
    assert_eq!(read_header("not base64!"), None);
    assert_eq!(read_header("AAAA"), None);
}

#[test]
fn a_sealed_token_opens_only_at_the_relay_and_only_for_its_network() {
    let seed = [8; 32];
    let relay = ed25519_dalek::SigningKey::from_bytes(&seed)
        .verifying_key()
        .to_bytes();
    let token = Token {
        network: b"net".to_vec(),
        address: Address::Android { token: "t1".into() },
    };
    let random = delivery::Seeds {
        ephemeral: [1; delivery::KEY],
        file_key: [2; delivery::FILE_KEY],
        nonce: [3; delivery::PAYLOAD_NONCE],
    };
    let sealed = token.seal(&relay, &random).unwrap();
    assert_eq!(
        Token::open(&seed, b"net", &sealed.bytes),
        Some(token.address.clone())
    );
    assert_eq!(Token::open(&seed, b"other", &sealed.bytes), None);
    assert_eq!(Token::open(&[9; 32], b"net", &sealed.bytes), None);
}

#[test]
fn a_token_an_app_from_before_open_sealed_still_opens_at_the_relay() {
    let seed = [8; 32];
    let relay = ed25519_dalek::SigningKey::from_bytes(&seed)
        .verifying_key()
        .to_bytes();
    let recipient = delivery::node_recipient(&relay).unwrap();
    let address = Address::Web {
        endpoint: "https://push.example.org/ada".into(),
        p256dh: vec![4; 65],
        auth: vec![5; 16],
    };
    for network in [&b"net"[..], b""] {
        let token = Token {
            network: network.to_vec(),
            address: address.clone(),
        };
        let bare = delivery::seal(recipient, &seeds(1), &abi::encode(&token)).unwrap();
        let open = token.seal(&relay, &seeds(1)).unwrap().bytes;
        let grown = grown(abi::encode(&Open::of(&token)));
        let grown = delivery::seal(recipient, &seeds(1), &grown).unwrap();
        for sealed in [bare, open, grown] {
            assert_eq!(Token::open(&seed, network, &sealed), Some(address.clone()));
            assert_eq!(Token::open(&seed, b"other", &sealed), None);
        }
    }
}

#[test]
fn an_installed_app_reads_its_registration_in_the_bytes_it_was_built_for() {
    let row = Registration {
        generation: 7,
        sender: [1; 32],
        order: 2,
        sealed: vec![9],
    };
    let answered = abi::encode(&Reply::Registration(Some(row)));
    let as_installed = [vec![3, 1], abi::encode(&(7u64, [1u8; 32], 2u64, vec![9u8]))];
    assert_eq!(answered, as_installed.concat());
}

#[test]
fn a_card_enrolls_as_itself_and_its_words_open_with_the_seed_it_keeps_alone() {
    use store::progress::Progress;

    let sender = ed25519_dalek::SigningKey::from_bytes(&[8; 32]);
    let card = EnrolledCard {
        holder: holder(),
        address: ADDRESS.into(),
        sender: sender.verifying_key().to_bytes(),
        words: Reads::new(phone(4).recipient()),
        token: Sealed::new(vec![1]),
        room: 900,
        draws: Later(true),
    };
    let sealed = Enrollment::Card(card.clone())
        .seal(PROGRAM, &seeds(2))
        .unwrap();
    let plain = delivery::open_as_node(&[8; 32], &sealed.bytes).unwrap();
    let (_, opened): (String, Vec<u8>) = abi::decode(&plain).unwrap();
    let read = |address: &str| Enrollment::card(&opened, &holder(), address, &card.sender);
    assert_eq!(read(ADDRESS), Some(card.clone()));
    assert_eq!(read("task/7"), None);
    let mut before = abi::encode(&Enrollment::Card(card.clone()));
    assert_eq!(before.pop(), Some(1));
    let before = abi::encode(&Open::<Enrollment>::carried(before));
    let before = Enrollment::card(&before, &holder(), ADDRESS, &card.sender);
    assert!(!before.unwrap().draws.0, "a device from before it draws");
    assert_eq!(Enrollment::of(&opened, &holder(), &card.sender), None);

    let progress = Progress {
        title: "notes".into(),
        who: Some(21),
        line: "reading".into(),
        stages: Vec::new(),
        at: 0,
        running: None,
        over: None,
        drawn: Later(None),
    };
    let letter = sealed_to(&phone(4), &abi::encode(&Open::of(&progress)));
    assert_eq!(words([4; 32], &letter), Some(progress));
    assert_eq!(words([5; 32], &letter), None);
}

fn seeds(byte: u8) -> delivery::Seeds {
    delivery::Seeds {
        ephemeral: [byte; delivery::KEY],
        file_key: [byte; delivery::FILE_KEY],
        nonce: [byte; delivery::PAYLOAD_NONCE],
    }
}

fn holder() -> Holder {
    Holder {
        network: b"net".to_vec(),
        account: 18,
        key: vec![3; 32],
        generation: 7,
    }
}

fn sealed_to(phone: &delivery::Pending, plain: &[u8]) -> Vec<u8> {
    delivery::seal(phone.recipient(), &seeds(9), plain).unwrap()
}

fn phone(seed: u8) -> delivery::Pending {
    delivery::Pending::from_seed([seed; 32])
}

#[test]
fn a_letter_reads_only_on_the_device_it_is_sealed_to_and_says_when_it_does_not_read_there() {
    let rung = What::Ring {
        by: Some("ada".into()),
    };
    for what in [What::Notice, rung, What::Over { added: 41 }] {
        let letter = Letter::Told(Told::new(holder(), 43, what.clone()));
        let sealed = sealed_to(&phone(19), &letter.written());
        assert_eq!(
            Letter::open(phone(19), &sealed, &holder()),
            Some(Opened::Told {
                change: 43,
                what,
                says: None,
                in_short: None,
            })
        );
        assert_eq!(Letter::open(phone(29), &sealed, &holder()), None);
        let before = Holder {
            generation: 6,
            ..holder()
        };
        assert_eq!(
            Letter::open(phone(19), &sealed, &before),
            Some(Opened::Unread)
        );
    }
    let later = sealed_to(&phone(19), &[250, 1, 2]);
    assert_eq!(
        Letter::open(phone(19), &later, &holder()),
        Some(Opened::Unread)
    );
}

fn notice() -> Told {
    Told::new(holder(), 43, What::Notice)
}

fn says(text: &str, sealed: Option<Sealing>) -> Says {
    let change = Change {
        seq: 43,
        source: Source {
            program: "org/talk".into(),
            object: Object::new("message", "design-7").unwrap(),
        },
        revision: 1,
        recipient: 18,
        reason: Reason::Mention,
        kind: Kind::Added,
        detail: Vec::new(),
        actor: Actor::Account(5),
        cause: Cause::Direct,
        height: 6,
    };
    let said = Said {
        by: Some(5),
        room: Some("#design".into()),
        text: text.into(),
        picture: None,
        answer: Some(vec![7]),
        sealed: Later(sealed),
    };
    let words = Words {
        title: "#design".into(),
        body: format!("ada: {text}"),
        link: Some("@org/talk/design/7".into()),
        filed: None,
        leave: None,
        waits: false,
    };
    Says {
        notice: Open::from(Notice {
            change,
            strength: Strength::Alert,
        }),
        words: Open::from(words),
        said: Some(("org/talk".into(), Open::from(said))),
        by: Some(SaidBy {
            name: "ada".into(),
            face: Some(BlobId::Sha256([4; 32])),
            agent: false,
        }),
    }
}

fn told_by(letter: &[u8]) -> Told {
    let Letter::Told(told) = abi::decode::<Open<Letter>>(letter).unwrap().read().unwrap();
    told
}

fn read(letter: &[u8]) -> Option<Says> {
    let says = told_by(letter).says.0;
    says.map(|says| says.read().unwrap())
}

#[test]
fn a_letter_says_a_long_message_as_far_as_a_push_holds_it() {
    let short = says("is this ready?", None);
    let written = Letter::Told(notice().saying(short.clone())).written();
    assert_eq!(read(&written), Some(short));

    let long = "가나다 ".repeat(cards::ROOM);
    let written = Letter::Told(notice().saying(says(&long, None))).written();
    let cut = read(&written).unwrap();
    let body = cut.words.read().unwrap().body;
    let text = cut.said.unwrap().1.read().unwrap().text;
    let whole = says(&long, None).words.read().unwrap().body;
    for (kept, whole) in [(body, whole), (text, long)] {
        let kept = kept.strip_suffix('…').unwrap();
        assert!(kept.len() > cards::ROOM / 4, "{}", kept.len());
        assert!(whole.starts_with(kept));
    }
}

#[test]
fn a_message_said_sealed_goes_whole_or_in_the_words_that_stand_for_it() {
    let sealing = |bytes: usize| {
        let sealed = Sealing {
            form: "post".into(),
            message: vec![8; bytes],
        };
        says("Sent you a message", Some(sealed))
    };
    let written = Letter::Told(notice().saying(sealing(900))).written();
    assert_eq!(read(&written), Some(sealing(900)));
    assert!(told_by(&written).in_short.0.is_none());
    let written = Letter::Told(notice().saying(sealing(cards::ROOM))).written();
    assert_eq!(read(&written), None);
    let in_short = told_by(&written).in_short.0.unwrap();
    let words_alone = says("Sent you a message", None);
    assert_eq!(
        in_short.read(),
        Some(words_alone),
        "what stands for it goes"
    );
    assert_eq!(written.len(), cards::ROOM);
}

#[test]
fn a_letters_size_tells_whoever_carries_it_nothing_of_what_it_says() {
    let sealing = Sealing {
        form: "post".into(),
        message: vec![8; 900],
    };
    let rung = What::Ring {
        by: Some("ada".into()),
    };
    let letters = [
        notice(),
        notice().saying(says("ok", None)),
        notice().saying(says(&"가나다 ".repeat(cards::ROOM), None)),
        notice().saying(says("Sent you a message", Some(sealing))),
        Told::new(holder(), 43, rung),
        Told::new(holder(), 43, What::Over { added: 41 }),
    ];
    for told in letters {
        let written = Letter::Told(told).written();
        assert_eq!(written.len(), cards::ROOM);
        let again = abi::decode::<Open<Letter>>(&written).unwrap().read();
        assert_eq!(again.unwrap().written(), written);
    }
}

/// A letter as a sender wrote it, and a phone read it, before one said what its notice does.
#[derive(BorshSerialize, BorshDeserialize)]
enum Before {
    Told(Holder, u64, What),
}

#[test]
fn a_letter_goes_between_an_end_from_before_it_said_the_notice_and_one_from_after() {
    let before = Before::Told(holder(), 43, What::Notice);
    let sealed = sealed_to(&phone(19), &abi::encode(&Open::of(&before)));
    let read = Opened::Told {
        change: 43,
        what: What::Notice,
        says: None,
        in_short: None,
    };
    assert_eq!(Letter::open(phone(19), &sealed, &holder()), Some(read));

    let written = Letter::Told(notice().saying(says("is this ready?", None))).written();
    let letter = abi::decode::<Open<Before>>(&written).unwrap();
    let Some(Before::Told(of, change, what)) = letter.read() else {
        panic!("a phone from before reads it")
    };
    assert_eq!((of, change, what), (holder(), 43, What::Notice));
}

#[test]
fn what_the_role_answers_of_a_notice_taken_back_or_with_no_words_says_nothing() {
    let answered = |stands, words: Option<Open<Words>>| {
        let Says { notice, said, .. } = says("is this ready?", None);
        Says::of(Answered {
            notice,
            stands,
            ends: None,
            words,
            said: Later(said),
            thread: Later(None),
            at: Later(None),
        })
    };
    let words = || Some(says("is this ready?", None).words);
    let expected = Says {
        by: None,
        ..says("is this ready?", None)
    };
    assert_eq!(answered(true, words()), Some(expected));
    assert_eq!(answered(false, words()), None);
    assert_eq!(answered(true, None), None);
}

#[test]
fn an_enrollment_is_its_own_devices_to_its_own_sender_alone() {
    let seed = [8; 32];
    let sender = ed25519_dalek::SigningKey::from_bytes(&seed)
        .verifying_key()
        .to_bytes();
    let device = Enrolled {
        holder: holder(),
        sender,
        letters: Reads::new([5; 32]),
        token: Sealed::new(vec![7; 16]),
    };
    let enrollment = Enrollment::Device(device.clone());
    let sealed = enrollment.seal("renamed", &seeds(22)).unwrap();
    assert!(delivery::open_as_node(&[9; 32], &sealed.bytes).is_err());
    let plain = delivery::open_as_node(&seed, &sealed.bytes).unwrap();
    let (program, opened): (String, Vec<u8>) = abi::decode(&plain).unwrap();
    assert_eq!(program, "renamed");
    let another = Holder {
        account: 15,
        ..holder()
    };
    assert_eq!(Enrollment::of(&opened, &holder(), &sender), Some(device));
    assert_eq!(Enrollment::of(&opened, &another, &sender), None);
    assert_eq!(Enrollment::of(&opened, &holder(), &[2; 32]), None);
}

#[test]
fn what_a_person_saw_reads_at_its_own_sender_alone_and_a_page_of_it() {
    let seed = [8; 32];
    let sender = ed25519_dalek::SigningKey::from_bytes(&seed)
        .verifying_key()
        .to_bytes();
    let past_a_page = Saw::MOST as u64 + 1;
    let saw = Saw {
        changes: (1..=past_a_page).collect(),
    };
    let sealed = saw.seal("renamed", &sender, &seeds(3)).unwrap();
    assert!(delivery::open_as_node(&[9; 32], &sealed.bytes).is_err());
    let plain = delivery::open_as_node(&seed, &sealed.bytes).unwrap();
    let (program, opened): (String, Vec<u8>) = abi::decode(&plain).unwrap();
    assert_eq!(program, "renamed");
    assert_eq!(Saw::of(&opened), saw.changes[..Saw::MOST]);
    assert!(Saw::of(&[250, 1, 2]).is_empty());
}

#[test]
fn a_letter_comes_out_of_a_payload_as_it_went_in() {
    assert_eq!(uncarried(&carried(&[0, 255, 7])), Some(vec![0, 255, 7]));
    assert_eq!(uncarried("not a letter!"), None);
}

fn grown(sealed: Vec<u8>) -> Vec<u8> {
    let whole: Open<()> = abi::decode(&sealed).unwrap();
    let later = [whole.bytes(), &abi::encode(&"a field added later")].concat();
    abi::encode(&Open::<()>::carried(later))
}

#[test]
fn each_end_reads_what_a_later_one_added_to_and_misses_a_kind_it_does_not_know() {
    let letter = Letter::Told(notice().saying(says("is this ready?", None)));
    let sealed = sealed_to(&phone(19), &grown(letter.written()));
    let read = Opened::Told {
        change: 43,
        what: What::Notice,
        says: Some(Open::from(says("is this ready?", None))),
        in_short: None,
    };
    assert_eq!(Letter::open(phone(19), &sealed, &holder()), Some(read));
    let unknown = abi::encode(&Open::<()>::carried(vec![250, 1, 2]));
    let sealed = sealed_to(&phone(19), &unknown);
    let unread = Letter::open(phone(19), &sealed, &holder());
    assert_eq!(unread, Some(Opened::Unread));

    let device = Enrolled {
        holder: holder(),
        sender: [1; 32],
        letters: Reads::new([5; 32]),
        token: Sealed::new(vec![7; 16]),
    };
    let enrollment = Open::of(&Enrollment::Device(device.clone()));
    let opened = grown(abi::encode(&enrollment));
    let of = Enrollment::of(&opened, &holder(), &[1; 32]);
    assert_eq!(of, Some(device));

    let route = Routed {
        link: None,
        key: [1; 32],
        relay: RelayAt {
            at: "https://push.example.org".into(),
            key: [3; 32],
            web: None,
        },
    };
    let answered = grown(abi::encode(&Open::of(&route)));
    let reply = [
        abi::encode(&Reply::Routed(None))[..1].to_vec(),
        vec![1],
        answered,
    ]
    .concat();
    let Reply::Routed(Some(read)) = abi::decode(&reply).unwrap() else {
        panic!("the route still reads");
    };
    assert_eq!(read.read(), Some(route));
}
