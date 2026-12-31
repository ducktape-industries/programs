// Which changes wait to bring code, in what order, and which validators prepared it: who may sign,
// what the kernel is told of the codes it names and of no other, and when a code's signatures go.

use super::*;
use ::program::Error;
use abi::carrier;
use abi::kernel::{self, programs as asked};

const SEATED: [u8; 4] = [11, 12, 13, 14];

pub(super) fn seat_validators(store: &MockHost, seated: &[u8]) {
    let member = |n: &u8| valset::Member {
        key: vec![*n; 32],
        address: None,
        halo: "validator.example.org:9100".into(),
    };
    let genesis = valset::Genesis {
        validators: seated.iter().map(member).collect(),
        member_cap: 8,
        queries: valset::QueryPolicy::Signed,
    };
    let valset = MockHost::default();
    let root = MockHost::env(valset::PROGRAM).root();
    valset::Valset::init(&valset.exec(root), &abi::encode(&genesis)).unwrap();
    store.sibling::<valset::Valset>(MockHost::role(abi::role::VALIDATORS), &valset);
}

fn seated() -> (MockHost, BlobId) {
    let (store, code) = founded();
    seat_validators(&store, &SEATED);
    (store, code)
}

#[test]
fn this_code_comes_in_only_beside_validators_that_answer_what_every_landing_asks() {
    let (store, code) = founded();
    store
        .borrow_mut()
        .siblings
        .remove(&MockHost::role(abi::role::VALIDATORS));
    let comes_in = || {
        let landing = store.exec(env(2, Origin::Root));
        Programs::upgraded(::program::Upgrade::new(landing, code))
    };
    assert!(store.attempt(comes_in).is_err());
    seat_validators(&store, &SEATED);
    store.attempt(comes_in).unwrap();
}

fn sign(store: &MockHost, n: u8, code: BlobId) -> Result<(), Error> {
    sign_at(store, 1, n, code)
}

pub(super) fn sign_at(store: &MockHost, height: u64, n: u8, code: BlobId) -> Result<(), Error> {
    let env = env(height, Origin::Signed(vec![n; 32]));
    let act = carrier::Act::Programs(carrier::programs::Act::Prepared { code });
    store.attempt(|| Programs::carrier(&store.exec(env), act))
}

fn asked(store: &MockHost, read: asked::Read) -> asked::Reply {
    let query = store.query(env(1, Origin::Root));
    let bytes = Programs::kernel_read(&query, kernel::Read::Programs(read)).unwrap();
    abi::decode(&bytes).unwrap()
}

pub(super) fn signers(store: &MockHost, codes: &[BlobId]) -> Vec<Option<Vec<u8>>> {
    let asked::Reply::Prepared(told) = asked(store, asked::Read::Prepared(codes.to_vec())) else {
        panic!()
    };
    let initial = |keys: Vec<Vec<u8>>| keys.iter().map(|key| key[0]).collect();
    told.into_iter().map(|told| told.map(initial)).collect()
}

fn waiting(store: &MockHost) -> Vec<asked::Waiting> {
    let mut all: Vec<asked::Waiting> = Vec::new();
    loop {
        let after = all.last().map(|it| it.place.clone());
        let asked::Reply::Waiting(page) = asked(store, asked::Read::Waiting(after)) else {
            panic!()
        };
        if page.is_empty() {
            return all;
        }
        assert!(page.len() <= store::LISTED as usize);
        all.extend(page);
    }
}

fn set(code: BlobId) -> Change {
    Change::Set(entry("o/new", code))
}

fn schedule_as(store: &MockHost, by: Env, height: u64, change: Change) {
    let op = Op::ScheduleOver {
        scheduled: Scheduled { height, change },
        expected: None,
    };
    let op = over_what_runs(store, &by, op);
    Programs::execute(&store.exec(by), op).unwrap();
}

fn account(height: u64) -> Env {
    Env {
        sender: Some(::program::Principal::Account(7)),
        ..env(height, Origin::Signed(vec![70; 32]))
    }
}

#[test]
fn only_a_seated_validator_signs_and_only_for_a_code_a_change_waits_to_bring() {
    let (store, code) = seated();
    let running = BlobId::Sha256([1; 32]);
    for unasked in [code, running] {
        let refused = sign(&store, 11, unasked).unwrap_err();
        assert_eq!(refused.code, code::NOT_FOUND);
        assert_eq!(signers(&store, &[unasked]), [None]);
    }
    schedule(&store, 5, set(code)).unwrap();
    assert_eq!(signers(&store, &[code]), [Some(vec![])]);
    assert_eq!(sign(&store, 9, code).unwrap_err().code, code::UNAUTHORIZED);
    for _ in 0..2 {
        sign(&store, 12, code).unwrap();
        assert_eq!(signers(&store, &[code]), [Some(vec![12])]);
    }
    let other = carrier::Act::Valset(carrier::valset::Act::Declare { speaks: Vec::new() });
    let signed = store.exec(env(1, Origin::Signed(vec![12; 32])));
    let refused = store.refused(|| Programs::carrier(&signed, other));
    assert_eq!(refused.code, code::UNSUPPORTED);
}

#[test]
fn the_kernel_is_told_of_the_codes_it_names_in_its_order_and_of_no_other() {
    let (store, blobs) = founded_with_blobs();
    seat_validators(&store, &SEATED);
    let codes = [&b"first"[..], b"second", b"third"].map(|body| readable(&store, &blobs, body));
    for (n, code) in codes.iter().enumerate() {
        let change = Change::Set(entry(&format!("o/app-{n}"), *code));
        schedule(&store, 1_000, change).unwrap();
    }
    sign(&store, 13, codes[2]).unwrap();
    let unknown = BlobId::Sha256([9; 32]);
    let told = signers(&store, &[codes[2], unknown, codes[0]]);
    assert_eq!(told, [Some(vec![13]), None, Some(vec![])]);
    assert_eq!(signers(&store, &[]), []);
}

#[test]
fn a_codes_signatures_stay_while_a_change_waits_to_bring_it_and_go_with_the_last_that_does() {
    let (store, blobs) = founded_with_blobs();
    seat_validators(&store, &SEATED);
    let [first, second] = [&b"first"[..], b"second"].map(|body| readable(&store, &blobs, body));
    schedule(&store, 5, set(first)).unwrap();
    schedule(&store, 6, Change::Set(entry("o/other", first))).unwrap();
    schedule(&store, 7, set(second)).unwrap();
    for code in [first, second] {
        sign(&store, 11, code).unwrap();
    }
    fold_to(&store, 5);
    assert_eq!(signers(&store, &[first]), [Some(vec![11])]);
    fold_to(&store, 6);
    assert_eq!(signers(&store, &[first, second]), [None, Some(vec![11])]);

    schedule(&store, 9, set(first)).unwrap();
    assert_eq!(signers(&store, &[first]), [Some(vec![])], "they went");
    sign(&store, 11, first).unwrap();
    cancel(&store, 9, "o/new").unwrap();
    schedule(&store, 9, set(first)).unwrap();
    assert_eq!(signers(&store, &[first]), [Some(vec![])], "so by a cancel");
}

#[test]
fn a_change_the_vote_overrules_with_the_same_code_keeps_its_signatures() {
    let (store, code) = seated();
    for height in [100, 5] {
        schedule_as(&store, account(1), 100, set(code));
        sign(&store, 11, code).unwrap();
        schedule_as(&store, authority(1), height, set(code));
        assert_eq!(signers(&store, &[code]), [Some(vec![11])]);
        assert_eq!(waiting(&store).len(), 1);
        cancel(&store, height, "o/new").unwrap();
    }
}

#[test]
fn what_waits_is_told_in_the_order_it_was_asked_for_a_page_at_a_time() {
    let (store, code) = seated();
    let changes = 2 * store::LISTED + 1;
    let mut asked = Vec::new();
    for n in 1..=changes {
        let program = format!("o/app-{:02}", changes - n);
        let due = 10_000 - n;
        let change = Change::Set(entry(&program, code));
        schedule_as(&store, account(n), due, change);
        asked.push(asked::Waiting {
            place: (n, due, program),
            code,
            by: Some(7),
        });
    }
    let boot = Change::Remove("boot".into());
    schedule_as(&store, authority(changes), 9_000, boot);
    assert_eq!(waiting(&store), asked, "a removal brings no code");
    schedule_as(&store, authority(changes + 1), 9_000, set(code));
    let last = waiting(&store).pop().unwrap();
    assert_eq!((last.place.0, last.by), (changes + 1, None));
}

#[test]
fn a_code_past_its_height_waits_on_with_its_signatures_until_the_kernel_says_it_landed() {
    let (store, code) = seated();
    schedule(&store, 5, Change::Set(entry("boot", code))).unwrap();
    let rename = Change::Rename {
        from: "boot".into(),
        to: "o/boot".into(),
    };
    schedule(&store, 6, rename).unwrap();
    sign(&store, 11, code).unwrap();
    let tell = |height, waits: &[&str]| {
        let told = asked::Ask::Landed {
            refused: Vec::new(),
            roles: Vec::new(),
            waits: waits.iter().map(|name| (*name).to_owned()).collect(),
        };
        let block = store.exec(env(height, Origin::Root).root());
        Programs::kernel(&block, kernel::Ask::Programs(told)).unwrap();
    };
    for height in [5, 6] {
        tell(height, &["boot"]);
        assert_eq!(signers(&store, &[code]), [Some(vec![11])]);
        assert_eq!(waiting(&store)[0].place, (1, 5, "boot".to_owned()));
    }
    tell(7, &[]);
    assert_eq!(signers(&store, &[code]), [None]);
    assert!(waiting(&store).is_empty());
}

#[test]
fn a_change_scheduled_before_the_order_was_kept_begins_to_wait_as_it_is() {
    let (store, code) = seated();
    schedule(&store, 50, set(code)).unwrap();
    let old = store.exec(env(1, Origin::Root));
    crate::rules::WAITING_KEPT.remove(&old);
    crate::rules::WAITING.remove(&old, &(1, (50, "o/new".to_owned())));
    assert!(waiting(&store).is_empty());
    fold_to(&store, 3);
    assert_eq!(waiting(&store)[0].place, (3, 50, "o/new".to_owned()));
    fold_to(&store, 4);
    assert_eq!(waiting(&store).len(), 1);
}

#[test]
fn a_person_reads_which_code_waits_and_how_many_validators_seated_now_must_sign() {
    let (store, blobs) = founded_with_blobs();
    seat_validators(&store, &SEATED);
    let codes = [&b"first"[..], b"second"].map(|body| readable(&store, &blobs, body));
    schedule_as(&store, account(1), 100, set(codes[0]));
    schedule(&store, 5, Change::Set(entry("o/other", codes[1]))).unwrap();
    for n in [11, 13] {
        sign(&store, n, codes[0]).unwrap();
    }
    seat_validators(&store, &[13, 14]);
    let page = |after| {
        let page = PageRequest {
            after,
            limit: Some(1),
        };
        let query = Query::Preparations { page };
        match Programs::query(&store.query(env(1, Origin::Root)), query).unwrap() {
            Reply::Preparations { needed, page } => (needed, page),
            other => panic!("{other:?}"),
        }
    };
    let (needed, first) = page(None);
    let (_, second) = page(first.next);
    let other = crate::Preparation {
        program: "o/other".into(),
        height: 5,
        code: codes[1],
        by: None,
        signed: Vec::new(),
    };
    let new = crate::Preparation {
        program: "o/new".into(),
        height: 100,
        code: codes[0],
        by: Some(7),
        signed: vec![vec![13; 32]],
    };
    assert_eq!(
        (needed, first.items, second.items),
        (2, vec![other], vec![new])
    );
    assert_eq!(second.next, None);
}
