//! Each shape read back by the end it is for, and by nobody else.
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
    };
    let sealed = Enrollment::Card(card.clone())
        .seal(PROGRAM, &seeds(2))
        .unwrap();
    let plain = delivery::open_as_node(&[8; 32], &sealed.bytes).unwrap();
    let (_, opened): (String, Vec<u8>) = abi::decode(&plain).unwrap();
    let read = |address: &str| Enrollment::card(&opened, &holder(), address, &card.sender);
    assert_eq!(read(ADDRESS), Some(card.clone()));
    assert_eq!(read("task/7"), None);
    assert_eq!(Enrollment::of(&opened, &holder(), &card.sender), None);

    let progress = Progress {
        title: "notes".into(),
        who: Some(21),
        line: "reading".into(),
        stages: Vec::new(),
        at: 0,
        running: None,
        over: None,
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
        let letter = Letter::Told(Told {
            holder: holder(),
            change: 43,
            what: what.clone(),
        });
        let sealed = sealed_to(&phone(19), &letter.written());
        assert_eq!(
            Letter::open(phone(19), &sealed, &holder()),
            Some(Opened::Told { change: 43, what })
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
    let letter = Letter::Told(Told {
        holder: holder(),
        change: 43,
        what: What::Notice,
    });
    let sealed = sealed_to(&phone(19), &grown(letter.written()));
    let read = Opened::Told {
        change: 43,
        what: What::Notice,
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
