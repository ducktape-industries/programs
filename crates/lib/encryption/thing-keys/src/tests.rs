use seal::account::Opening;

use super::*;

const SEED: [u8; KEY] = [7; KEY];
const PLAIN: &[u8] = b"The invoice for November";

fn at(version: u32) -> At<'static> {
    At {
        network: b"pond",
        bound_to: "ducktape-industries/email",
        kind: "mailbox",
        id: "4",
        version,
    }
}

fn elsewhere() -> [At<'static>; 5] {
    let here = at(4);
    [
        At {
            network: b"other",
            ..here
        },
        At {
            bound_to: "ledger",
            ..here
        },
        At {
            kind: "folder",
            ..here
        },
        At { id: "5", ..here },
        At { version: 3, ..here },
    ]
}

fn copy(key: &ThingKey, public: &[u8]) -> Result<Vec<u8>, Refused> {
    let to = Reader {
        account: 18,
        under: 2,
        public,
    };
    key.copy(&at(4), &to, [3; RANDOM])
}

fn shown(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn digest(bytes: &[u8]) -> String {
    shown(&<Sha256 as sha2::Digest>::digest(bytes))
}

#[test]
fn a_copy_opens_to_the_account_it_is_for_as_the_copy_it_is_alone() {
    let account = Opening::of(&SEED);
    let key = ThingKey::new([1; KEY]);
    let copy = copy(&key, &account.sealing_key()).unwrap();
    assert_eq!(copy.len(), COPY);
    let open = |at: &At, number: u64, under: u32| {
        let sealed_for = account::At {
            network: at.network,
            account: number,
            version: under,
            label: &at.copy_label(),
        };
        account.open(&copy, &sealed_for)
    };
    assert_eq!(open(&at(4), 18, 2).unwrap(), key.secret());
    assert!(open(&at(4), 15, 2).is_err());
    assert!(open(&at(4), 18, 3).is_err());
    for elsewhere in elsewhere() {
        assert!(open(&elsewhere, 18, 2).is_err());
    }
}

#[test]
fn a_text_opens_under_its_version_and_its_name_whoever_encrypted_it_and_nowhere_else() {
    let key = ThingKey::new([1; KEY]);
    let by_an_opener = key.encrypt(&at(4), "9f3c", PLAIN, [2; NONCE]).unwrap();
    let by_anybody = seal_to(&key.public(), &at(4), "9f3c", PLAIN, [3; RANDOM]).unwrap();
    for sealed in [by_an_opener, by_anybody] {
        assert_eq!(key.decrypt(&at(4), "9f3c", &sealed).unwrap(), PLAIN);
        assert!(key.decrypt(&at(4), "9f3d", &sealed).is_err());
        for elsewhere in elsewhere() {
            assert!(key.decrypt(&elsewhere, "9f3c", &sealed).is_err());
        }
        let another = ThingKey::new([4; KEY]);
        assert!(another.decrypt(&at(4), "9f3c", &sealed).is_err());
    }
    for not_sealed in [vec![], vec![0], vec![1], vec![2; 80]] {
        assert!(key.decrypt(&at(4), "9f3c", &not_sealed).is_err());
    }
}

#[test]
fn a_text_a_key_before_and_a_brought_one_are_never_read_as_each_other() {
    let key = ThingKey::new([1; KEY]);
    let text = key.encrypt(&at(4), "", &[9; KEY], [2; NONCE]).unwrap();
    let back = key
        .back(&at(4), &ThingKey::new([2; KEY]), [2; NONCE])
        .unwrap();
    let brought = key.bring(&at(4), "", &[9; KEY], [2; NONCE]).unwrap();
    assert_eq!((back.len(), brought.len()), (UNDER_A_KEY, UNDER_A_KEY));
    assert!(key.before(&at(4), &text[1..]).is_err());
    assert!(key.before(&at(4), &brought).is_err());
    assert!(key.brought(&at(4), "", &text[1..]).is_err());
    assert!(key.brought(&at(4), "", &back).is_err());
    assert_eq!(key.brought(&at(4), "", &brought), Ok([9; KEY]));
    assert!(key.brought(&at(4), "key/2", &brought).is_err());
}

fn backs(keys: &[ThingKey], brought: &[u32]) -> Vec<Vec<Vec<u8>>> {
    let backs = (1..=4u32).map(|version| {
        let row = version as usize - 1;
        let garbage = keys[row].back(&at(version), &ThingKey::new([99; KEY]), [5; NONCE]);
        let is_brought = version > 1 && brought.contains(&version);
        let before = is_brought.then(|| keys[row].back(&at(version), &keys[row - 1], [2; NONCE]));
        [garbage]
            .into_iter()
            .chain(before)
            .map(Result::unwrap)
            .collect()
    });
    backs.collect()
}

#[test]
fn whoever_opens_a_version_goes_back_to_the_ones_before_it_as_far_as_they_were_brought() {
    let keys: Vec<ThingKey> = (1..=4).map(|n| ThingKey::new([n; KEY])).collect();
    let publics: Vec<Vec<u8>> = keys.iter().map(ThingKey::public).collect();
    let reached = |brought: &[u32], publics: &[Vec<u8>]| {
        let backs = backs(&keys, brought);
        let link = |row: usize| Link {
            version: row as u32 + 1,
            public: &publics[row],
            backs: &backs[row],
        };
        let before = back_from(&at(0), (&link(3), &keys[3]), &[link(2), link(1), link(0)]);
        before
            .iter()
            .map(|key| key.secret()[0])
            .collect::<Vec<u8>>()
    };
    assert_eq!(reached(&[2, 3, 4], &publics), [3, 2, 1]);
    assert_eq!(reached(&[2, 4], &publics), [3], "nobody brought version 2");
    let mut others = publics.clone();
    others[2] = publics[0].clone();
    let none: [u8; 0] = [];
    assert_eq!(
        reached(&[2, 3, 4], &others),
        none,
        "it is not the key the version is told by"
    );
}

#[test]
fn the_words_of_a_notice_read_back() {
    let words = Words {
        by: Some("Mina".to_owned()),
        text: "The invoice for November".to_owned(),
    };
    assert_eq!(Words::of_plain(&words.to_plain()), Some(words));
    assert_eq!(notice_of("9f3c"), "9f3c/notice");
}

#[test]
fn a_public_half_of_another_kind_takes_nothing() {
    let key = ThingKey::new([1; KEY]);
    assert_eq!(copy(&key, &[1; 32]), Err(Refused::NoSealingKey));
    let refused = seal_to(&[1; 32], &at(4), "9f3c", PLAIN, [3; RANDOM]);
    assert_eq!(refused, Err(Refused::NoSealingKey));
}

#[test]
fn the_bytes_a_client_writes_for_itself_stay_as_the_guide_gives_them() {
    let written = [
        "11000000",
        &shown(COPY_LABEL.as_bytes()),
        "04000000706f6e64",
        "190000006475636b746170652d696e64757374726965732f656d61696c",
        "070000006d61696c626f78",
        "0100000034",
        "04000000",
    ];
    assert_eq!(shown(&at(4).copy_label()), written.concat());
    let key = ThingKey::new([1; KEY]);
    let before = ThingKey::new([2; KEY]);
    let copy = copy(&key, &Opening::of(&SEED).sealing_key());
    let anybodys = seal_to(&key.public(), &at(4), "9f3c", PLAIN, [3; RANDOM]);
    let given = [
        ("the public half", digest(&key.public())),
        ("the copy", digest(&copy.unwrap())),
        (
            "the key before",
            shown(&key.back(&at(4), &before, [2; NONCE]).unwrap()),
        ),
        (
            "a brought key",
            shown(&key.bring(&at(4), "key/2", &[9; KEY], [2; NONCE]).unwrap()),
        ),
        (
            "an opener's text",
            shown(&key.encrypt(&at(4), "9f3c", PLAIN, [2; NONCE]).unwrap()),
        ),
        ("anybody's text", digest(&anybodys.unwrap())),
    ];
    let guide = include_str!("../../../../app/encryption/README.md");
    let lacking: Vec<_> = (given.iter())
        .filter(|(_, bytes)| !guide.contains(bytes.as_str()))
        .collect();
    assert!(lacking.is_empty(), "the guide lacks {lacking:#?}");
}
