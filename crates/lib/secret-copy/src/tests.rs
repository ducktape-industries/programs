use super::*;

const SEED: [u8; KEY] = [7; KEY];

fn at(reader: u64) -> At<'static> {
    At {
        network: b"net",
        program: "secrets",
        owner: 1,
        name: "github",
        reader,
        account_key: [9; KEY],
    }
}

fn shown(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn a_copy_opens_for_its_reader_and_as_the_copy_it_is_alone() {
    let opening = Opening::of_account_key(&SEED);
    let sealed = seal(&opening.sealing_key(), b"hunter2", &at(2), [3; RANDOM]).unwrap();
    assert_eq!(opening.open(&sealed, &at(2)).unwrap(), b"hunter2");
    let other = Opening::of_account_key(&[8; KEY]);
    assert_eq!(other.open(&sealed, &at(2)), Err(Refused::Unopenable));
    let elsewhere = [
        at(3),
        At { owner: 2, ..at(2) },
        At {
            name: "gitlab",
            ..at(2)
        },
        At {
            network: b"other",
            ..at(2)
        },
        At {
            program: "other",
            ..at(2)
        },
        At {
            account_key: [8; KEY],
            ..at(2)
        },
    ];
    for elsewhere in elsewhere {
        assert_eq!(opening.open(&sealed, &elsewhere), Err(Refused::Unopenable));
    }
}

#[test]
fn values_of_like_lengths_seal_to_one_size_and_open_as_they_were() {
    let opening = Opening::of_account_key(&SEED);
    let size = |length: usize| {
        let value = vec![0; length];
        let sealed = seal(&opening.sealing_key(), &value, &at(2), [3; RANDOM]).unwrap();
        assert_eq!(opening.open(&sealed, &at(2)).unwrap(), value);
        sealed.len()
    };
    assert_eq!(size(0), ADDED + PADDED_TO);
    assert_eq!(size(252), ADDED + PADDED_TO);
    assert_eq!(size(253), ADDED + 2 * PADDED_TO);
    assert_eq!(
        [len(0), len(252), len(253)],
        [size(0), size(252), size(253)]
    );
}

#[test]
fn a_key_that_is_no_x_wing_key_takes_no_copy() {
    let refused = seal(&[1; 32], b"hunter2", &at(2), [3; RANDOM]);
    assert_eq!(refused, Err(Refused::NoSealingKey));
}

#[test]
fn the_bytes_a_client_writes_for_itself_stay_as_the_guide_gives_them() {
    let opening = Opening::of_account_key(&SEED);
    let digest = |bytes: &[u8]| shown(&<Sha256 as sha2::Digest>::digest(bytes));
    assert_eq!(
        digest(&opening.sealing_key()),
        "27e91e88ee0cc1e1813532e4852d8014f7e26a9db1c8d6b438f53f0b12a4d4e8",
        "copies already sealed open under no other key"
    );
    let public = "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c";
    let byte = |at: usize| u8::from_str_radix(&public[2 * at..2 * at + 2], 16).unwrap();
    let at = At {
        network: b"pond",
        program: "ducktape-industries/secrets",
        owner: 15,
        name: "github",
        reader: 18,
        account_key: std::array::from_fn(byte),
    };
    let info = [
        "18000000",
        &shown(COPY_LABEL.as_bytes()),
        "04000000706f6e64",
        "1b0000006475636b746170652d696e64757374726965732f73656372657473",
        "0f00000000000000",
        "06000000676974687562",
        "1200000000000000",
        public,
    ];
    assert_eq!(shown(&at.info()), info.concat());
    let sealed = seal(&opening.sealing_key(), b"hunter2", &at, [3; RANDOM]).unwrap();
    assert_eq!(sealed.len(), 1392);
    assert_eq!(
        digest(&sealed),
        "69495bcd1f35b7589cc1e600b4dedb09808a573a52c4f38acf3962919292d3df"
    );
}
