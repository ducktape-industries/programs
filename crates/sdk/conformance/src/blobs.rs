//! The blobs role: a bundle an account puts is held by a quorum's receipts, or as it is put where
//! held bundles name each of its blobs, until its putter ends that. The kernel asks `Held`, and a
//! node reads the rows `blob::contract` names, kept as written there. [`run`] checks every rule.

use abi::{AccountNumber, Blob, BlobId};
use blob::contract::{
    Bundle, Custody, Entry, Holding, NEXT, Op, Query, Released, Reply, bundle_key, index_key,
    index_prefix, quorum,
};
use program::{Env, Error, MockHost, Origin, Principal, Program, Range, code};

use crate::{ask, env, execute, same_bytes, seat_validators};

pub trait Fixture {
    type Program: Program;

    // a founded host; the suite answers for its validators role
    fn host(&self) -> MockHost;
}

pub fn run(fixture: &impl Fixture) {
    the_role_is_the_first_variants(fixture);
    a_put_is_kept_in_the_rows_a_node_reads(fixture);
    a_key_that_acts_as_no_account_puts_nothing(fixture);
    only_a_current_validators_key_receipts_a_bundle_and_once(fixture);
    a_quorum_of_receipts_holds_a_bundle(fixture);
    a_put_of_blobs_held_already_is_held_at_once_and_outlives_the_one_before(fixture);
    only_its_putter_says_a_blob_is_taken(fixture);
    a_blob_no_program_holds_stays_in_custody(fixture);
    a_release_ends_one_kind_in_the_senders_own_bundles(fixture);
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

pub fn the_role_is_the_first_variants<F: Fixture>(_: &F) {
    let blobs = vec![entry("pack", b"PACK")];
    let id = blobs[0].id;
    for op in [
        Op::Put {
            blobs: blobs.clone(),
        },
        Op::Receipt { bundle: 3 },
        Op::Taken { blobs: vec![id] },
        Op::Release {
            from: 1,
            to: 4,
            kind: "pack".into(),
        },
    ] {
        same_bytes::<<M<F> as Program>::Op>("blobs", "Op", &op);
    }
    for query in [Query::Held { blob: id }, Query::Bundle { n: 3 }] {
        same_bytes::<<M<F> as Program>::Query>("blobs", "Query", &query);
    }
    let holding = Holding {
        bundle: 3,
        len: 4,
        kind: "pack".into(),
        since: 5,
    };
    let bundle = Bundle {
        putter: PUTTER,
        height: 5,
        blobs,
        custody: Custody::Held { since: 6 },
    };
    for reply in [
        Reply::Held(None),
        Reply::Held(Some(holding)),
        Reply::Bundle(Some(bundle)),
    ] {
        same_bytes::<<M<F> as Program>::Reply>("blobs", "Reply", &reply);
    }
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
