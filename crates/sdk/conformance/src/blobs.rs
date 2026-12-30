//! The blobs role: a bundle an account puts is held by a quorum's receipts, or as it is put where
//! held bundles name each of its blobs, until its putter ends that; and once the network keeps bodies in
//! a storage, a quorum moves the pass over what was held before, and the storage's program says how it
//! does. The kernel asks `Held`, and a node reads the rows `blob::contract` names, kept as written there.
//! [`run`] checks every rule but those of storages, where the program leaves that feature out.

use abi::open::Open;
use abi::stowed::{HeldAs, Unstowed};
use abi::{AccountNumber, Blob, BlobId};
use blob::contract::storage::{
    COPIES, Page, STOWING, Standing, Storage, Storages, Stowing, said_key, standing_key,
    storage_key,
};
use blob::contract::{NEXT, bundle_key, index_key, index_prefix};
use blobs_role::{Bundle, Entry, Holding, Op, Query, Released, Reply, quorum};
use program::{Cause, Env, Error, HashKind, MockHost, Origin, Principal, Program, Range, code};

use crate::{ask, env, execute, has, seat_validators};

pub trait Fixture {
    type Program: Program;

    // a founded host; the suite answers for its validators role
    fn host(&self) -> MockHost;

    /// Has the network keep `copies` of each body in `storage` from now on, by the program's own ops. It
    /// is asked only of a program with the feature `storages`.
    fn keeps_in(&self, host: &MockHost, storage: Storage, copies: u32);
}

pub fn run<F: Fixture>(fixture: &F) {
    a_put_is_kept_in_the_rows_a_node_reads(fixture);
    a_key_that_acts_as_no_account_puts_nothing(fixture);
    only_a_current_validators_key_receipts_a_bundle_and_once(fixture);
    a_quorum_of_receipts_holds_a_bundle(fixture);
    a_put_of_blobs_held_already_is_held_at_once_and_outlives_the_one_before(fixture);
    only_its_putter_says_a_blob_is_taken(fixture);
    a_blob_no_program_holds_stays_in_custody(fixture);
    a_release_ends_one_kind_in_the_senders_own_bundles(fixture);
    a_put_ends_as_it_is_held_or_let_go(fixture);
    if !has::<blobs_role::Contract, M<F>>("storages") {
        return;
    }
    bodies_stay_with_the_validators_until_a_storage_is_listed(fixture);
    a_storage_stands_as_the_program_that_runs_it_says(fixture);
    a_quorum_that_says_one_page_stows_it_and_moves_the_pass(fixture);
}

type M<F> = <F as Fixture>::Program;

const HEIGHT: u64 = 7;
const PUTTER: AccountNumber = 1;
const OTHER: AccountNumber = 2;
const VALIDATORS: u8 = 4;
const STRANGER: u8 = 9;

fn program() -> String {
    MockHost::role(abi::role::BLOBS)
}

fn key(n: u8) -> Vec<u8> {
    vec![n; 32]
}

fn founded<F: Fixture>(fixture: &F) -> MockHost {
    let host = fixture.host();
    seat_validators(&host, (0..VALIDATORS).map(key).collect());
    host
}

fn acting(by: AccountNumber) -> Env {
    let signed = Origin::Signed(b"an account's key".to_vec());
    env(&program(), HEIGHT, signed, Some(Principal::Account(by)))
}

fn node(n: u8) -> Env {
    env(&program(), HEIGHT, Origin::Signed(key(n)), None)
}

fn entry(kind: &str, body: &[u8]) -> Entry {
    let framed = blob::frame(kind, body).expect("a kind is one word");
    Entry::of(&framed).expect("a framed blob names itself")
}

fn send<F: Fixture>(host: &MockHost, env: Env, op: &Op) -> Result<(), Error> {
    host.take_output();
    host.attempt(|| execute::<M<F>>(host, env, op))
}

fn put<F: Fixture>(host: &MockHost, by: AccountNumber, blobs: Vec<Entry>) -> u64 {
    send::<F>(host, acting(by), &Op::Put { blobs })
        .unwrap_or_else(|e| panic!("blobs: an account's put is taken: {e:?}"));
    abi::decode(&host.take_output())
        .unwrap_or_else(|e| panic!("blobs: Put answers its bundle's number: {e}"))
}

fn receipt<F: Fixture>(host: &MockHost, by: u8, bundle: u64) -> Result<(), Error> {
    send::<F>(host, node(by), &Op::Receipt { bundle })
}

fn hold<F: Fixture>(host: &MockHost, bundle: u64) {
    for by in 0..quorum(usize::from(VALIDATORS)) as u8 {
        receipt::<F>(host, by, bundle)
            .unwrap_or_else(|e| panic!("blobs: validator {by}'s receipt is taken: {e:?}"));
    }
}

fn held<F: Fixture>(host: &MockHost, blob: BlobId) -> Option<Holding> {
    match ask::<M<F>, Reply>(host, &program(), HEIGHT, &Query::Held { blob }) {
        Ok(Reply::Held(holding)) => holding,
        other => panic!("blobs: Held is answered by Held, not {other:?}"),
    }
}

fn row(host: &MockHost, key: impl AsRef<[u8]>) -> Option<Vec<u8>> {
    host.query(node(0)).get(key)
}

fn recorded(host: &MockHost, n: u64) -> Option<Bundle> {
    row(host, bundle_key(n)).map(|row| {
        abi::decode(&row)
            .unwrap_or_else(|e| panic!("blobs: the row under `bundle_key({n})` is a Bundle: {e}"))
    })
}

fn claimed(host: &MockHost, blob: BlobId) -> bool {
    let claims = Range::prefix(index_prefix(&blob));
    !host.query(node(0)).scan(claims).is_empty()
}

pub fn a_put_is_kept_in_the_rows_a_node_reads<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let (pack, chunk) = (entry("pack", b"PACK"), entry("chunk", b"CHUNK"));
    let first = put::<F>(&host, PUTTER, vec![pack.clone(), chunk.clone()]);
    let second = put::<F>(&host, OTHER, vec![chunk.clone()]);
    assert_eq!(
        (first, second),
        (0, 1),
        "blobs: bundles count up from 0, as a node walks them"
    );
    let next: Option<u64> = row(&host, NEXT).map(|row| abi::decode(&row).unwrap());
    assert_eq!(
        next,
        Some(2),
        "blobs: `NEXT` names the first bundle no one put"
    );
    let bundle = recorded(&host, first).expect("blobs: a put's bundle is under `bundle_key`");
    assert_eq!(bundle.putter, PUTTER, "blobs: a bundle names its putter");
    let answered = ask::<M<F>, Reply>(&host, &program(), HEIGHT, &Query::Bundle { n: first });
    assert_eq!(answered, Ok(Reply::Bundle(Some(bundle.clone()))));
    assert_eq!(bundle.blobs, [pack.clone(), chunk.clone()]);
    assert!(!bundle.held(), "blobs: no one has receipted it");
    for (blob, n) in [(pack.id, first), (chunk.id, first), (chunk.id, second)] {
        assert!(
            row(&host, index_key(&blob, n)).is_some(),
            "blobs: {blob:?} is claimed for bundle {n} under `index_key`, where the kernel looks \
             before it drops a blob"
        );
    }
}

pub fn a_key_that_acts_as_no_account_puts_nothing<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let pack = entry("pack", b"PACK");
    let bare = Op::Put {
        blobs: vec![pack.clone()],
    };
    let refused = send::<F>(&host, node(STRANGER), &bare).map_err(|e| e.code);
    assert_eq!(
        refused,
        Err(code::UNAUTHORIZED.into()),
        "blobs: a put is an account's"
    );
    assert!(!claimed(&host, pack.id), "blobs: a refused put claims none");
}

pub fn only_a_current_validators_key_receipts_a_bundle_and_once<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let n = put::<F>(&host, PUTTER, vec![entry("pack", b"PACK")]);
    let refused = receipt::<F>(&host, STRANGER, n).map_err(|e| e.code);
    assert_eq!(
        refused,
        Err(code::UNAUTHORIZED.into()),
        "blobs: a receipt is a current validator's"
    );
    receipt::<F>(&host, 0, n).expect("blobs: a validator's receipt is taken");
    receipt::<F>(&host, 0, n).expect_err("blobs: a validator receipts a bundle once");
    let bundle = recorded(&host, n).expect("the bundle is kept");
    assert!(
        bundle.receipted_by(&key(0)) && !bundle.receipted_by(&key(STRANGER)),
        "blobs: the bundle's row names the keys that receipted it, which a node reads before it \
         sends its own"
    );
    assert!(!bundle.held(), "blobs: one receipt of four holds nothing");
}

pub fn a_quorum_of_receipts_holds_a_bundle<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let pack = entry("pack", b"PACK");
    let n = put::<F>(&host, PUTTER, vec![pack.clone()]);
    let last = quorum(usize::from(VALIDATORS)) as u8 - 1;
    for by in 0..last {
        receipt::<F>(&host, by, n).expect("blobs: a validator's receipt is taken");
        assert_eq!(
            held::<F>(&host, pack.id),
            None,
            "blobs: a blob is not held before a quorum receipts its bundle"
        );
    }
    receipt::<F>(&host, last, n).expect("blobs: a validator's receipt is taken");
    let holding = Holding {
        bundle: n,
        len: pack.len,
        kind: pack.kind,
        since: HEIGHT,
    };
    assert_eq!(
        held::<F>(&host, pack.id),
        Some(holding),
        "blobs: a quorum's receipts hold it from that block"
    );
    assert_eq!(
        recorded(&host, n).and_then(|bundle| bundle.held_since()),
        Some(HEIGHT),
        "blobs: the bundle's row says so too"
    );
    assert_eq!(held::<F>(&host, entry("pack", b"OTHER").id), None);
}

pub fn a_put_of_blobs_held_already_is_held_at_once_and_outlives_the_one_before<F: Fixture>(
    fixture: &F,
) {
    let host = founded(fixture);
    let pack = entry("pack", b"PACK");
    let first = put::<F>(&host, PUTTER, vec![pack.clone()]);
    hold::<F>(&host, first);
    let again = put::<F>(&host, OTHER, vec![pack.clone()]);
    assert_eq!(
        recorded(&host, again).and_then(|bundle| bundle.held_since()),
        Some(HEIGHT),
        "blobs: a quorum said already that it holds each blob, so nobody receipts it again"
    );
    let with_a_new_one = vec![pack.clone(), entry("pack", b"OTHER")];
    let n = put::<F>(&host, OTHER, with_a_new_one);
    let bundle = recorded(&host, n).expect("the bundle is kept");
    assert!(
        !bundle.held(),
        "blobs: a bundle waits for its receipts as long as one blob of it is held by none"
    );
    let release = Op::Release {
        from: first,
        to: first + 1,
        kind: "pack".into(),
    };
    send::<F>(&host, acting(PUTTER), &release).expect("blobs: a Release is taken");
    assert_eq!(
        held::<F>(&host, pack.id).map(|holding| holding.bundle),
        Some(again),
        "blobs: the second keeps the blob held as the first is let go"
    );
}

pub fn only_its_putter_says_a_blob_is_taken<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let pack = entry("pack", b"PACK");
    let n = put::<F>(&host, PUTTER, vec![pack.clone(), entry("pack", b"KEPT")]);
    hold::<F>(&host, n);
    let taken_by_a_program = Blob {
        kind: "pack".into(),
        body: b"PACK".to_vec(),
    };
    host.borrow_mut().blobs.insert(pack.id, taken_by_a_program);
    let taken = Op::Taken {
        blobs: vec![pack.id],
    };
    let _ = send::<F>(&host, acting(OTHER), &taken);
    assert!(
        claimed(&host, pack.id) && held::<F>(&host, pack.id).is_some(),
        "blobs: another account's Taken ends no custody"
    );
    send::<F>(&host, acting(PUTTER), &taken).expect("blobs: its putter's Taken is taken");
    assert!(
        !claimed(&host, pack.id) && held::<F>(&host, pack.id).is_none(),
        "blobs: its putter's ends it, so the blob is its program's alone to keep"
    );
    let rest = recorded(&host, n).expect("blobs: a bundle that still names a blob is kept");
    assert_eq!(rest.blobs, [entry("pack", b"KEPT")]);
}

pub fn a_blob_no_program_holds_stays_in_custody<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let pack = entry("pack", b"PACK");
    let n = put::<F>(&host, PUTTER, vec![pack.clone()]);
    hold::<F>(&host, n);
    let taken = Op::Taken {
        blobs: vec![pack.id],
    };
    let _ = send::<F>(&host, acting(PUTTER), &taken);
    assert!(
        claimed(&host, pack.id) && held::<F>(&host, pack.id).is_some(),
        "blobs: a blob only its bundle keeps readable is not given up by Taken"
    );
}

pub fn a_release_ends_one_kind_in_the_senders_own_bundles<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let (mine, theirs) = (entry("shot", b"MINE"), entry("shot", b"THEIRS"));
    let code = entry("program", b"\0asm");
    put::<F>(&host, PUTTER, vec![mine.clone(), code.clone()]);
    put::<F>(&host, OTHER, vec![theirs.clone()]);
    let later = entry("shot", b"LATER");
    let past = put::<F>(&host, PUTTER, vec![later.clone()]);
    let (mut from, mut released) = (0, 0);
    loop {
        let release = Op::Release {
            from,
            to: past,
            kind: "shot".into(),
        };
        send::<F>(&host, acting(PUTTER), &release).expect("blobs: a Release is taken");
        let page: Released = abi::decode(&host.take_output())
            .unwrap_or_else(|e| panic!("blobs: Release answers Released: {e}"));
        released += page.released;
        let Some(next) = page.next else { break };
        assert!(next > from, "blobs: `next` moves on");
        from = next;
    }
    assert_eq!(released, 1, "blobs: Release counts what it ended");
    assert!(!claimed(&host, mine.id), "blobs: the kind it names goes");
    for (kept, what) in [
        (code, "another kind"),
        (theirs, "another account's"),
        (later, "a bundle from `to` on"),
    ] {
        assert!(claimed(&host, kept.id), "blobs: {what} stays");
    }
}

/// The awaits role hears that a put goes on after its answer, and by the same work that it ended: once a
/// quorum holds the bundle, or its putter lets it go before. One that is held as it is put says neither.
pub fn a_put_ends_as_it_is_held_or_let_go<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let ticket = 5;
    let called = Env {
        cause: Cause::Call { ticket },
        ..acting(PUTTER)
    };
    let awaits = MockHost::role(abi::role::AWAITS);
    let told = || -> Vec<awaits_role::Op> {
        let told = host.take_emissions().into_iter();
        let told = told.filter(|message| message.target == awaits);
        told.map(|message| abi::decode(&message.payload).expect("awaits reads what it is told"))
            .collect()
    };
    let later = |blobs: &[Entry]| {
        host.take_emissions();
        let blobs = blobs.to_vec();
        send::<F>(&host, called.clone(), &Op::Put { blobs }).expect("blobs: a put is taken");
        let n: u64 = abi::decode(&host.take_output()).expect("blobs: a put answers its number");
        match told().as_slice() {
            [
                awaits_role::Op::Later {
                    ticket: of, work, ..
                },
            ] if *of == ticket => (n, Some(work.clone())),
            [] => (n, None),
            other => panic!("blobs: a put says once that it goes on, not {other:?}"),
        }
    };
    let ended = || -> Vec<Vec<u8>> {
        let told = told().into_iter();
        told.map(|op| match op {
            awaits_role::Op::End { work, .. } => work,
            other => panic!("blobs: a put's work ends, not {other:?}"),
        })
        .collect()
    };
    let (pack, shot) = (entry("pack", b"PACK"), entry("shot", b"SHOT"));
    let (held, first) = later(std::slice::from_ref(&pack));
    let (dropped, second) = later(std::slice::from_ref(&shot));
    let (first, second) = (first.expect("it waits"), second.expect("it waits"));
    assert_ne!(first, second, "blobs: each put is a work of its own");
    hold::<F>(&host, held);
    assert_eq!(ended(), [first], "blobs: it ended as a quorum holds it");
    let release = Op::Release {
        from: dropped,
        to: dropped + 1,
        kind: "shot".into(),
    };
    send::<F>(&host, acting(PUTTER), &release).expect("blobs: a Release is taken");
    assert_eq!(ended(), [second], "blobs: nothing of it is left to hold");
    let (_, at_once) = later(&[pack]);
    assert_eq!(at_once, None, "blobs: a held put has nothing to wait for");
}

const LABEL: [u8; 32] = [1; 32];
const RUNS: &str = "folder";
const KIND: &str = "chunk";

fn storage() -> Storage {
    Storage {
        name: "nas".into(),
        label: LABEL,
        program: RUNS.into(),
        node: key(STRANGER),
        lane: "folder/bodies".into(),
    }
}

fn storages<F: Fixture>(host: &MockHost) -> Storages {
    match ask::<M<F>, Reply>(host, &program(), HEIGHT, &Query::Storages) {
        Ok(Reply::Storages(storages)) => storages.read().expect("blobs: the storages read"),
        other => panic!("blobs: Storages is answered by Storages, not {other:?}"),
    }
}

fn by_program(name: &str) -> Env {
    env(&program(), HEIGHT, Origin::Program(name.into()), None)
}

fn stand(stopped: Option<&str>) -> Op {
    Op::Stand {
        label: LABEL,
        stopped: stopped.map(str::to_owned),
    }
}

/// A network lists no storage as it begins: it answers none, and no pass over what is held moves.
pub fn bodies_stay_with_the_validators_until_a_storage_is_listed<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let none = Storages {
        copies: 0,
        stowing: None,
        storages: Vec::new(),
    };
    assert_eq!(storages::<F>(&host), none);
    let whole = Page {
        after: None,
        last: None,
        kinds: 0,
        blobs: Vec::new(),
    };
    for (env, op) in [
        (by_program(RUNS), stand(None)),
        (node(0), Op::Stow { page: whole }),
    ] {
        let refused = send::<F>(&host, env, &op);
        assert!(refused.is_err(), "blobs: no storage is listed for {op:?}");
    }
    assert_eq!(storages::<F>(&host), none);
}

/// A listed storage stands in the rows a node reads, and only the program it is listed with says whether
/// it works.
pub fn a_storage_stands_as_the_program_that_runs_it_says<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let title = Some("A folder".to_owned());
    let offer = Op::Offer { title };
    let refused = send::<F>(&host, acting(PUTTER), &offer).map_err(|e| e.code);
    assert_eq!(
        refused,
        Err(code::UNAUTHORIZED.into()),
        "blobs: a program says itself that it runs storages"
    );
    send::<F>(&host, by_program(RUNS), &offer).expect("blobs: a program's Offer is taken");
    fixture.keeps_in(&host, storage(), 2);
    let begins = Stowing::Past {
        after: None,
        kinds: 0,
    };
    let listed = storages::<F>(&host);
    assert_eq!(listed.listed(), [(storage(), None)]);
    assert_eq!((listed.copies, listed.pass()), (2, Some(begins)));
    for (at, stands) in [
        (storage_key(&storage().name), abi::encode(&storage())),
        (COPIES.to_vec(), abi::encode(&2u32)),
        (STOWING.to_vec(), abi::encode(&begins)),
    ] {
        assert_eq!(
            row(&host, &at),
            Some(stands),
            "blobs: a node reads it at {at:?}"
        );
    }
    let by_another = send::<F>(&host, by_program("bucket"), &stand(None)).map_err(|e| e.code);
    assert_eq!(by_another, Err(code::UNAUTHORIZED.into()));
    for stopped in [Some("not mounted"), None] {
        send::<F>(&host, by_program(RUNS), &stand(stopped))
            .expect("blobs: its own program says how it does");
        let standing = Standing {
            said: HEIGHT,
            stopped: stopped.map(str::to_owned),
        };
        let kept = row(&host, standing_key(&LABEL));
        assert_eq!(kept, Some(abi::encode(&standing)));
        assert_eq!(storages::<F>(&host).listed(), [(storage(), Some(standing))]);
    }
}

/// The blobs of a page are stowed as a quorum of the validators said the same one, and the pass goes on
/// past them until the last.
pub fn a_quorum_that_says_one_page_stows_it_and_moves_the_pass<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let files = || host.exec(MockHost::env("files"));
    let body = b"A PART OF A FILE";
    let id = files()
        .blob_put(HashKind::Sha256, KIND, body.to_vec())
        .expect("a program holds a blob");
    files().blob_unread(KIND);
    fixture.keeps_in(&host, storage(), 1);
    let first = Page {
        after: None,
        last: Some(id),
        kinds: 1,
        blobs: vec![Unstowed {
            id,
            kind: KIND.into(),
            len: body.len() as u64,
        }],
    };
    let rest = Page {
        after: Some(id),
        last: None,
        kinds: 1,
        blobs: Vec::new(),
    };
    let says = |by: u8, page: &Page| {
        let page = page.clone();
        send::<F>(&host, node(by), &Op::Stow { page })
    };
    let kept = || {
        let blobs = vec![id];
        match ask::<M<F>, Reply>(&host, &program(), HEIGHT, &Query::Stowed { blobs }) {
            Ok(Reply::Stowed(kept)) => kept
                .first()
                .cloned()
                .flatten()
                .as_ref()
                .and_then(Open::read),
            other => panic!("blobs: Stowed is answered by Stowed, not {other:?}"),
        }
    };
    let pass = || storages::<F>(&host).pass();
    let refused = says(STRANGER, &first).map_err(|e| e.code);
    assert_eq!(
        refused,
        Err(code::UNAUTHORIZED.into()),
        "blobs: a page is a current validator's to say"
    );
    says(0, &rest).expect_err("blobs: only the page that is next is said");
    let begins = pass();
    let last = quorum(usize::from(VALIDATORS)) as u8 - 1;
    for by in 0..last {
        says(by, &first).expect("blobs: a validator's page is taken");
        let said = row(&host, said_key(&key(by)));
        assert_eq!(
            said,
            Some(abi::encode(&first.id())),
            "blobs: a node reads whether it said this page"
        );
        assert_eq!((pass(), kept()), (begins, None), "blobs: too few said it");
    }
    says(last, &first).expect("blobs: a validator's page is taken");
    let past = Stowing::Past {
        after: Some(id),
        kinds: 1,
    };
    assert_eq!(pass(), Some(past));
    let kept = kept().expect("blobs: the page's blobs are stowed");
    assert_eq!((kept.kind.as_str(), kept.holding), (KIND, HeldAs::Unread));
    for by in 0..=last {
        assert_eq!(
            row(&host, said_key(&key(by))),
            None,
            "blobs: a page is over"
        );
        says(by, &rest).expect("blobs: a validator's page is taken");
    }
    assert_eq!(pass(), Some(Stowing::Done { kinds: 1 }));
}
