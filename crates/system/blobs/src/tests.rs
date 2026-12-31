// The program natively over `program::MockHost`, with a real valset seated as the validators role.

use ::program::{Blob, Cause, Env, Error, HashKind, MockHost, Origin, Program, code};
use abi::BlobId;
use valset::{Genesis, Member, Valset};

use crate::rules::RELEASE_PAGE;
use crate::{Blobs, Bundle, Custody, Entry, Holding, Op, PROGRAM, Query, Released, Reply};
use blob::contract::index_key;

mod putters;
mod storages;
mod taken;

fn key(n: u8) -> Vec<u8> {
    vec![n; 32]
}

fn seated(validators: &[u8]) -> MockHost {
    let valset = MockHost::default();
    let genesis = Genesis {
        validators: validators
            .iter()
            .map(|n| Member {
                key: key(*n),
                address: None,
                halo: format!("node-{n}.example.org:9100"),
            })
            .collect(),
        member_cap: 16,
        queries: validators_role::QueryPolicy::Signed,
    };
    Valset::init(
        &valset.exec(MockHost::env(valset::PROGRAM).root()),
        &abi::encode(&genesis),
    )
    .unwrap();
    valset
}

fn host(validators: &[u8]) -> MockHost {
    let host = MockHost::default();
    host.sibling::<Valset>(valset::PROGRAM, &seated(validators));
    Blobs::init(&host.exec(at(0)), &[]).unwrap();
    host
}

fn entry(kind: &str, body: &[u8]) -> Entry {
    let framed = blob::frame(kind, body).unwrap();
    Entry::of(&framed).unwrap()
}

fn at(height: u64) -> Env {
    Env {
        height,
        ..MockHost::env(PROGRAM)
    }
}

fn put(host: &MockHost, blobs: Vec<Entry>) -> Result<u64, Error> {
    host.attempt(|| Blobs::execute(&host.exec(at(5)), Op::Put { blobs }))?;
    Ok(abi::decode(&host.take_output()).unwrap())
}

fn receipt(host: &MockHost, by: u8, bundle: u64) -> Result<(), Error> {
    let env = at(7).signed(key(by), None);
    host.attempt(|| Blobs::execute(&host.exec(env), Op::Receipt { bundle }))
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Blobs::query(&host.query(MockHost::env(PROGRAM)), query).unwrap()
}

fn held(host: &MockHost, blob: BlobId) -> Option<Holding> {
    let Reply::Held(holding) = ask(host, Query::Held { blob }) else {
        panic!("Held answers Held");
    };
    holding
}

fn bundle(host: &MockHost, n: u64) -> Option<Bundle> {
    let Reply::Bundle(bundle) = ask(host, Query::Bundle { n }) else {
        panic!("Bundle answers Bundle");
    };
    bundle
}

#[test]
fn an_account_puts_numbered_bundles_and_a_bare_key_or_an_empty_put_is_refused() {
    let host = host(&[1]);
    let pack = entry("pack", b"PACK");
    let code_blob = entry("program", b"\0asm");
    assert_eq!(put(&host, vec![pack.clone(), code_blob.clone()]), Ok(0));
    assert_eq!(put(&host, vec![pack.clone()]), Ok(1));
    let first = bundle(&host, 0).unwrap();
    assert_eq!(first.putter, 1);
    assert_eq!(first.height, 5);
    assert_eq!(first.blobs, vec![pack.clone(), code_blob]);
    assert_eq!(first.custody, Custody::Receipted(Vec::new()));

    let bare = at(5).signed(key(9), None);
    let refused = host.refused(|| {
        Blobs::execute(
            &host.exec(bare),
            Op::Put {
                blobs: vec![pack.clone()],
            },
        )
    });
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(
        put(&host, Vec::new()).unwrap_err().code,
        code::INVALID_INPUT
    );
    assert_eq!(bundle(&host, 2), None);
}

#[test]
fn a_bundle_is_held_once_a_quorum_of_current_validators_receipts_it() {
    let host = host(&[1, 2, 3, 4]);
    let pack = entry("pack", b"PACK");
    let n = put(&host, vec![pack.clone()]).unwrap();

    assert_eq!(receipt(&host, 9, n).unwrap_err().code, code::UNAUTHORIZED);
    receipt(&host, 1, n).unwrap();
    assert_eq!(receipt(&host, 1, n).unwrap_err().code, code::ALREADY_EXISTS);
    receipt(&host, 2, n).unwrap();
    assert_eq!(
        bundle(&host, n).unwrap().custody,
        Custody::Receipted(vec![key(1), key(2)])
    );
    assert_eq!(held(&host, pack.id), None);

    receipt(&host, 3, n).unwrap();
    assert_eq!(
        bundle(&host, n).unwrap().custody,
        Custody::Held { since: 7 }
    );
    assert_eq!(
        held(&host, pack.id),
        Some(Holding {
            bundle: n,
            len: pack.len,
            kind: "pack".into(),
            since: 7,
        })
    );
    assert_eq!(receipt(&host, 4, n).unwrap_err().code, code::WRONG_STATE);
    assert_eq!(receipt(&host, 1, 9).unwrap_err().code, code::NOT_FOUND);
    assert_eq!(held(&host, entry("pack", b"OTHER").id), None);
}

#[test]
fn a_receipt_from_a_key_no_longer_seated_does_not_count_toward_the_quorum() {
    let host = host(&[1, 2, 3, 4]);
    let n = put(&host, vec![entry("pack", b"PACK")]).unwrap();
    receipt(&host, 1, n).unwrap();
    receipt(&host, 2, n).unwrap();
    host.sibling::<Valset>(valset::PROGRAM, &seated(&[2, 3, 4, 5]));
    receipt(&host, 3, n).unwrap();
    assert!(!bundle(&host, n).unwrap().held());
    receipt(&host, 4, n).unwrap();
    assert!(bundle(&host, n).unwrap().held());
}

#[test]
fn a_bundle_whose_receipts_suffice_once_validators_left_is_held_by_a_receipt_sent_again() {
    let host = host(&[1, 2, 3, 4]);
    let n = put(&host, vec![entry("pack", b"PACK")]).unwrap();
    receipt(&host, 1, n).unwrap();
    receipt(&host, 2, n).unwrap();
    assert_eq!(receipt(&host, 1, n).unwrap_err().code, code::ALREADY_EXISTS);
    host.sibling::<Valset>(valset::PROGRAM, &seated(&[1, 2]));
    receipt(&host, 1, n).unwrap();
    assert!(bundle(&host, n).unwrap().held());
}

#[test]
fn a_blob_put_twice_is_held_by_whichever_bundle_reached_its_quorum() {
    let host = host(&[1]);
    let pack = entry("pack", b"PACK");
    let lone = put(&host, vec![pack.clone()]).unwrap();
    let later = put(&host, vec![entry("pack", b"OTHER"), pack.clone()]).unwrap();
    receipt(&host, 1, later).unwrap();
    assert_eq!(
        held(&host, pack.id).map(|holding| holding.bundle),
        Some(later)
    );
    assert!(!bundle(&host, lone).unwrap().held());
}

fn ends_later(host: &MockHost, blobs: Vec<Entry>) -> (u64, bool) {
    let called = Env {
        cause: Cause::Call { ticket: 7 },
        ..at(9)
    };
    host.take_emitted();
    host.attempt(|| Blobs::execute(&host.exec(called), Op::Put { blobs }))
        .unwrap();
    let says_later = !host.take_emitted().is_empty();
    (abi::decode(&host.take_output()).unwrap(), says_later)
}

#[test]
fn a_bundle_of_blobs_a_quorum_holds_already_is_held_as_it_is_put_and_outlives_the_one_before() {
    let host = host(&[1, 2, 3, 4]);
    let pack = entry("pack", b"PACK");
    let first = put(&host, vec![pack.clone()]).unwrap();
    receipt(&host, 1, first).unwrap();
    receipt(&host, 2, first).unwrap();
    let (before_the_quorum, says_later) = ends_later(&host, vec![pack.clone()]);
    assert!(says_later);
    assert!(!bundle(&host, before_the_quorum).unwrap().held());

    receipt(&host, 3, first).unwrap();
    let (again, says_later) = ends_later(&host, vec![pack.clone()]);
    assert!(!says_later, "its answer is its end");
    assert_eq!(
        bundle(&host, again).unwrap().custody,
        Custody::Held { since: 9 }
    );
    let with_a_new_one = vec![pack.clone(), entry("pack", b"OTHER")];
    let (with_a_new_one, says_later) = ends_later(&host, with_a_new_one);
    assert!(says_later);
    assert_eq!(
        bundle(&host, with_a_new_one).unwrap().custody,
        Custody::Receipted(Vec::new())
    );

    assert_eq!(release(&host, at(10), first, first + 1, "pack"), 1);
    assert_eq!(
        held(&host, pack.id).map(|holding| holding.bundle),
        Some(again)
    );
}

#[test]
fn a_put_naming_a_blob_a_program_put_with_another_kind_or_length_is_refused() {
    let host = host(&[1]);
    let wasm = b"\0asm".to_vec();
    let put_by_a_program = host.exec(at(4));
    let id = put_by_a_program
        .blob_put(HashKind::Sha256, "program", wasm.clone())
        .unwrap();
    let named = entry("program", &wasm);
    assert_eq!(named.id, id);
    let unframed = Entry {
        len: wasm.len() as u64,
        ..named.clone()
    };
    let other_kind = Entry {
        kind: "part".into(),
        ..named.clone()
    };
    for wrong in [unframed, other_kind] {
        let refused = host.refused(|| {
            Blobs::execute(
                &host.exec(at(5)),
                Op::Put {
                    blobs: vec![named.clone(), wrong],
                },
            )
        });
        assert_eq!(refused.code, code::INVALID_INPUT);
        assert!(refused.message.contains("never be held"), "{refused:?}");
    }
    assert_eq!(bundle(&host, 0), None);
    assert_eq!(put(&host, vec![named.clone()]), Ok(0));
    let uploaded = entry("pack", b"NOT PUT BY A PROGRAM");
    assert_eq!(put(&host, vec![uploaded]), Ok(1));
}

#[test]
fn a_frame_from_a_program_or_the_chain_does_not_receipt() {
    let host = host(&[1]);
    let n = put(&host, vec![entry("pack", b"PACK")]).unwrap();
    for origin in [Origin::Program("forge".into()), Origin::Root] {
        let env = Env { origin, ..at(7) };
        let refused = host.refused(|| Blobs::execute(&host.exec(env), Op::Receipt { bundle: n }));
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
}

fn taken(host: &MockHost, env: Env, blobs: Vec<BlobId>) -> u64 {
    host.attempt(|| Blobs::execute(&host.exec(env), Op::Taken { blobs }))
        .unwrap();
    abi::decode(&host.take_output()).unwrap()
}

#[test]
fn its_putter_ends_a_bundles_custody_only_of_the_blobs_a_program_holds() {
    let host = host(&[1]);
    let wasm = b"\0asm".to_vec();
    let id = host
        .exec(at(4))
        .blob_put(HashKind::Sha256, "program", wasm.clone())
        .unwrap();
    let uploaded_only = entry("pack", b"NOT PUT BY A PROGRAM");
    let n = put(&host, vec![entry("program", &wasm), uploaded_only.clone()]).unwrap();
    receipt(&host, 1, n).unwrap();
    let another_account = Env {
        sender: Some(::program::Principal::Account(2)),
        ..at(9)
    };
    assert_eq!(taken(&host, another_account, vec![id]), 0);
    assert_eq!(held(&host, id).map(|holding| holding.bundle), Some(n));
    let never_put = BlobId::Sha256([9; 32]);
    assert_eq!(
        taken(&host, at(10), vec![id, uploaded_only.id, never_put]),
        1
    );
    assert_eq!(held(&host, id), None);
    assert_eq!(
        held(&host, uploaded_only.id).map(|holding| holding.bundle),
        Some(n)
    );
    let kept = bundle(&host, n).unwrap();
    assert!(kept.held());
    assert_eq!(
        kept.blobs,
        vec![uploaded_only.clone()],
        "the bundle names what it keeps"
    );
    assert_eq!(taken(&host, at(11), vec![id]), 0);
}

#[test]
fn a_blob_only_its_bundles_keep_is_never_taken_from_them() {
    let host = host(&[1]);
    host.sibling::<Blobs>(PROGRAM, &host);
    let body = b"NOT PUT BY A PROGRAM".to_vec();
    let uploaded = entry("pack", &body);
    let id = uploaded.id;
    let blob = Blob {
        kind: "pack".into(),
        body,
    };
    host.borrow_mut().in_custody.insert(id, blob);
    let readable = |height| host.exec(at(height)).blob_stat(id).is_some();
    let first = put(&host, vec![uploaded.clone()]).unwrap();
    assert!(!readable(6), "no quorum holds it yet");
    receipt(&host, 1, first).unwrap();
    put(&host, vec![uploaded.clone()]).unwrap();
    putters::put_as(&host, 2, vec![uploaded]);
    assert!(
        readable(8),
        "its bundles and another account's alone keep it"
    );
    let before = host.borrow().state.clone();
    assert_eq!(taken(&host, at(10), vec![id]), 0);
    assert_eq!(host.borrow().state, before, "every row stands as it was");
    assert!(readable(11));
}

#[test]
fn a_bundle_left_naming_nothing_by_taken_is_gone() {
    let host = host(&[1]);
    let wasm = b"\0asm".to_vec();
    let id = host
        .exec(at(4))
        .blob_put(HashKind::Sha256, "program", wasm.clone())
        .unwrap();
    let n = put(&host, vec![entry("program", &wasm)]).unwrap();
    assert_eq!(taken(&host, at(10), vec![id]), 1);
    assert_eq!(bundle(&host, n), None);
    assert_eq!(held(&host, id), None);
}

fn release_page(host: &MockHost, env: Env, from: u64, to: u64, kind: &str) -> Released {
    let op = Op::Release {
        from,
        to,
        kind: kind.into(),
    };
    host.attempt(|| Blobs::execute(&host.exec(env), op.clone()))
        .unwrap();
    abi::decode(&host.take_output()).unwrap()
}

fn release(host: &MockHost, env: Env, from: u64, to: u64, kind: &str) -> u64 {
    let page = release_page(host, env, from, to, kind);
    assert_eq!(page.next, None, "a short range is walked in one frame");
    page.released
}

#[test]
fn release_walks_a_bounded_page_of_bundles_a_frame_and_names_where_to_go_on() {
    let host = host(&[1]);
    let total = RELEASE_PAGE + 2;
    for n in 0..total {
        put(&host, vec![entry("chunk", &n.to_be_bytes())]).unwrap();
    }
    let per_bundle = 2;
    let per_page = RELEASE_PAGE.div_ceil(per_bundle);
    let first = release_page(&host, at(10), 0, u64::MAX, "other");
    assert_eq!(
        first,
        Released {
            released: 0,
            next: Some(RELEASE_PAGE),
        },
        "a bundle read costs the page even when it names no claim to end"
    );
    let first = release_page(&host, at(11), 0, u64::MAX, "chunk");
    assert_eq!(
        first,
        Released {
            released: per_page,
            next: Some(per_page),
        }
    );
    assert_eq!(bundle(&host, per_page - 1), None);
    assert!(bundle(&host, per_page).is_some(), "past the page is left");
    let second = release_page(&host, at(12), per_page, u64::MAX, "chunk");
    assert_eq!(
        second,
        Released {
            released: per_page,
            next: Some(2 * per_page),
        }
    );
    let rest = release_page(&host, at(13), 2 * per_page, u64::MAX, "chunk");
    assert_eq!(
        rest,
        Released {
            released: total - 2 * per_page,
            next: None,
        }
    );
    assert_eq!(bundle(&host, total - 1), None);
    let empty = release_page(&host, at(12), 5, 5, "chunk");
    assert_eq!(
        empty,
        Released {
            released: 0,
            next: None,
        }
    );
}

#[test]
fn release_counts_each_claim_it_ends_toward_the_page_and_cuts_after_a_whole_bundle() {
    let host = host(&[1]);
    let per_put: u64 = 5;
    let per_page = RELEASE_PAGE.div_ceil(1 + per_put);
    let total = per_page + 1;
    for n in 0..total {
        let mut blobs: Vec<Entry> = (0..per_put)
            .map(|i| entry("chunk", &(n * per_put + i).to_be_bytes()))
            .collect();
        blobs.push(entry("keep", &n.to_be_bytes()));
        put(&host, blobs).unwrap();
    }
    let first = release_page(&host, at(10), 0, u64::MAX, "chunk");
    assert_eq!(
        first,
        Released {
            released: per_page * per_put,
            next: Some(per_page),
        }
    );
    let cut = bundle(&host, per_page - 1).expect("a bundle naming another kind stays");
    assert_eq!(
        cut.blobs.len(),
        1,
        "the last bundle of the page is released whole"
    );
    let past = bundle(&host, per_page).expect("past the page is left");
    assert_eq!(past.blobs.len() as u64, per_put + 1);
    let rest = release_page(&host, at(11), per_page, u64::MAX, "chunk");
    assert_eq!(
        rest,
        Released {
            released: per_put,
            next: None,
        }
    );
}

#[test]
fn its_putter_releases_its_bundles_claims_on_one_kind_over_a_range() {
    let host = host(&[1]);
    let chunk = entry("chunk", b"CHUNK");
    let code_blob = entry("program", b"\0asm");
    let first = put(&host, vec![chunk.clone(), code_blob.clone()]).unwrap();
    let later_chunk = entry("chunk", b"LATER");
    let later = put(&host, vec![later_chunk.clone()]).unwrap();
    for n in [first, later] {
        receipt(&host, 1, n).unwrap();
    }
    let another_account = Env {
        sender: Some(::program::Principal::Account(2)),
        ..at(9)
    };
    let one = Op::Release {
        from: first,
        to: later,
        kind: "chunk".into(),
    };
    let not_theirs = host
        .attempt(|| Blobs::execute(&host.exec(another_account.clone()), one))
        .unwrap_err();
    assert_eq!(not_theirs.code, code::UNAUTHORIZED);
    assert!(not_theirs.message.contains("Ask account "), "{not_theirs}");
    assert_eq!(release(&host, another_account, 0, 2, "chunk"), 0);
    assert_eq!(
        held(&host, chunk.id).map(|holding| holding.bundle),
        Some(first)
    );
    assert_eq!(release(&host, at(10), first, later, "chunk"), 1);
    assert_eq!(held(&host, chunk.id), None);
    assert_eq!(
        held(&host, code_blob.id).map(|holding| holding.bundle),
        Some(first)
    );
    assert_eq!(
        held(&host, later_chunk.id).map(|holding| holding.bundle),
        Some(later)
    );
    assert_eq!(release(&host, at(11), first, later, "chunk"), 0);
    let kept = bundle(&host, first).unwrap();
    assert!(kept.held());
    assert_eq!(
        kept.blobs,
        vec![code_blob],
        "the bundle names what it keeps"
    );
    assert_eq!(release(&host, at(12), later, later + 1, "chunk"), 1);
    assert_eq!(
        bundle(&host, later),
        None,
        "a bundle left naming nothing is gone"
    );
    assert_eq!(held(&host, later_chunk.id), None);
}

#[test]
fn release_unnames_what_an_earlier_release_unindexed() {
    let host = host(&[1]);
    let chunk = entry("chunk", b"CHUNK");
    let pack = entry("pack", b"PACK");
    let n = put(&host, vec![chunk.clone(), pack.clone()]).unwrap();
    receipt(&host, 1, n).unwrap();
    host.attempt(|| {
        host.exec(at(9)).delete(index_key(&chunk.id, n));
        Ok::<(), Error>(())
    })
    .unwrap();
    assert_eq!(bundle(&host, n).unwrap().blobs, vec![chunk, pack.clone()]);
    assert_eq!(release(&host, at(10), n, n + 1, "chunk"), 0);
    assert_eq!(bundle(&host, n).unwrap().blobs, vec![pack]);
}
