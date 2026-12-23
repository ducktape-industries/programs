//! The files placement's own choices: who a search is signed by and read for, how much of a
//! stream it reads, what the stream is answered, and the halo secret names its keys are kept under.
use abi::role::halo::{Class, Event, Lane, PLACEMENT, Placement, QUERY, SUBMIT};
use abi::{BLOCK_BYTES, Scheme};
use files_sealed::asking::{self, Answer, PURPOSE, Request, Sealed};
use identity::{Account, Card, Control, Key};
use program::view_sign::statement;
use program::{MockHost, unauthorized};

use crate::{answer, following, past_a_block, reading, secret_name, signer};

const NODE: &[u8] = b"company node";

fn sealed() -> Sealed {
    Sealed {
        wrapped: vec![1],
        nonce: [2; 24],
        body: vec![3],
    }
}

fn request() -> Request {
    Request {
        folder: "/shared/company/board".into(),
        to: [5; 32],
        query: sealed(),
        key: vec![7; 32],
        signature: b"signed".to_vec(),
    }
}

fn holding(key: Vec<u8>) -> Account {
    Account {
        number: 2,
        card: Card {
            name: "bo".into(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control: Control::User {
            keys: vec![Key {
                scheme: Scheme::Ed25519,
                key,
                label: None,
                added_at: 0,
            }],
        },
    }
}

fn signs(node: &[u8], request: &Request) -> Vec<u8> {
    let message = asking::signed(node, &request.folder, &request.to, &request.query).unwrap();
    statement(files::PROGRAM, PURPOSE, &message)
}

fn verified_over(
    want: Vec<u8>,
) -> impl FnOnce(Scheme, Vec<u8>, Vec<u8>) -> Result<bool, error::Error> {
    move |_, statement, signature| Ok(statement == want && signature == b"signed")
}

#[test]
fn a_search_signed_over_this_node_by_a_key_of_its_account_is_that_accounts() {
    let asked = request();
    let acting = Some((2, holding(asked.key.clone())));
    let verify = verified_over(signs(NODE, &asked));
    assert_eq!(signer(NODE, &asked, acting, verify).unwrap(), 2);
}

#[test]
fn a_search_signed_for_another_node_folder_or_reply_key_is_refused() {
    let asked = request();
    let mut elsewhere = asked.clone();
    elsewhere.folder = "/shared/company/other".into();
    let mut rekeyed = asked.clone();
    rekeyed.to = [6; 32];
    for (node, signed) in [
        (b"other node".as_slice(), &asked),
        (NODE, &elsewhere),
        (NODE, &rekeyed),
    ] {
        let acting = Some((2, holding(asked.key.clone())));
        let verify = verified_over(signs(node, signed));
        assert!(signer(NODE, &asked, acting, verify).is_err());
    }
}

#[test]
fn a_search_by_a_key_no_account_holds_or_its_account_does_not_is_refused() {
    let asked = request();
    let verify = verified_over(signs(NODE, &asked));
    assert!(signer(NODE, &asked, None, verify).is_err());
    let acting = Some((2, holding(vec![8; 32])));
    let verify = verified_over(signs(NODE, &asked));
    assert!(signer(NODE, &asked, acting, verify).is_err());
}

#[test]
fn only_a_reader_of_the_folder_is_searched_for() {
    assert!(reading(2, &[2, 3], "/shared/company/board").is_ok());
    assert!(reading(4, &[2, 3], "/shared/company/board").is_err());
}

#[test]
fn a_stream_past_a_block_is_refused_before_it_is_read_further() {
    assert!(past_a_block(BLOCK_BYTES).is_ok());
    assert!(past_a_block(BLOCK_BYTES + 1).is_err());
}

#[test]
fn a_search_is_answered_its_sealed_hits_or_why_it_failed() {
    assert_eq!(answer(Ok(sealed())), Answer::Hits(sealed()));
    let why = "account 2 does not read /shared/company/board";
    assert_eq!(answer(Err(unauthorized(why))), Answer::Failed(why.into()));
}

#[test]
fn a_secret_name_is_one_the_halo_keeps_and_tells_names_apart() {
    let names = [
        "files-seal/device",
        "files-mls/state",
        "files-index//shared/company/board",
        "files-index//shared/company/board/",
    ];
    let kept: Vec<String> = names.iter().map(|name| secret_name(name)).collect();
    for name in &kept {
        let plain = name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte));
        assert!(plain && !name.starts_with('.'), "{name}");
    }
    let distinct: std::collections::BTreeSet<&String> = kept.iter().collect();
    assert_eq!(distinct.len(), names.len());
    assert_eq!(secret_name(names[0]), kept[0]);
}

fn listed(name: &str) -> Lane {
    Lane {
        name: name.into(),
        id: 3,
        cap: Class::Client,
        enabled: true,
        pinned: false,
        since: 1,
    }
}

fn placement() -> Placement {
    Placement {
        id: 4,
        node: vec![1; 32],
        program: files::PROGRAM.into(),
        code: abi::BlobId::Sha256([2; 32]),
        grants: Vec::new(),
        folder: None,
        by: 1,
        since: 1,
    }
}

fn sent_on_loading(lane: Option<Lane>) -> Vec<Vec<u8>> {
    let placed = Event::Placed { id: 4 };
    let (ran, calls) = MockHost::default().run_placed::<crate::FilesHalo>(&placed, |call| {
        Ok(match call.target.as_str() {
            PLACEMENT => abi::encode(&placement()),
            QUERY => abi::encode(&halo_contract::Reply::Lane(lane.clone())),
            _ => Vec::new(),
        })
    });
    ran.unwrap();
    (calls.into_iter())
        .filter(|call| call.target == SUBMIT)
        .map(|call| call.payload)
        .collect()
}

#[test]
fn a_node_that_loads_files_where_halo_lists_no_search_lane_has_files_open_it() {
    let open = (
        files::PROGRAM.to_owned(),
        abi::encode(&files::Op::OpenLanes),
    );
    assert_eq!(sent_on_loading(None), [abi::encode(&open)]);
    assert!(sent_on_loading(Some(listed(asking::LANE))).is_empty());
}

#[test]
fn the_rows_a_registration_rests_on_are_what_moves_it() {
    let moves = |program: &str, key: Vec<u8>| {
        let asks = following(NODE);
        let mut theirs = asks.iter().filter(|ask| ask.program == program);
        theirs.any(|ask| ask.prefixes.iter().any(|prefix| key.starts_with(prefix)))
    };
    let mine = NODE.to_vec();
    let offered = (mine.clone(), [1; 32], 0u8, [2; 32]);
    let package = mls_groups::DEVICE_KEY_PACKAGES.key(&offered);
    assert!(moves(
        identity::PROGRAM,
        identity::tables::DEVICES.key(&mine)
    ));
    assert!(moves(
        identity::PROGRAM,
        identity::tables::OF_KEY.key(&mine)
    ));
    assert!(moves(files::PROGRAM, package.clone()));
    assert!(!moves(identity::PROGRAM, package));
}
