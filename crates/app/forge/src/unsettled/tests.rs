//! The rows a collection goes by, over the mock host: what is stored is unsettled, what a block names
//! while one is open is not let go of, and nothing goes while what stays is in doubt.
use gitcore::{Commit, Hash, Kind, Object, Oid, Signature, WriteObjects};
use program::{ExecCtx, MockHost, code};

use super::{begun, covered, doubted, may_go, named, settle, stays, told_apart, unsettle};
use crate::collect::reaches;
use crate::objects::{ObjectWriter, hash_kind_of, oid_of};
use crate::state::{BOUNDS, LINKS, OBJECTS, SORTED, STAYING, Sorted, UNREACHED, UNSETTLED};
use crate::{Bounds, Collecting, Unreached};

fn at(host: &MockHost, height: u64) -> ExecCtx {
    let mut env = MockHost::env("forge");
    env.height = height;
    host.exec(env)
}

fn host() -> MockHost {
    let host = MockHost::default();
    let ctx = at(&host, 1);
    let bounds = Bounds {
        max_objects: 64,
        max_delta_depth: 8,
        max_object_size: 1 << 20,
        push_walk: 64,
        fetch_walk: 64,
        merge_cost: 64,
        page_size: 16,
        log_walk: 64,
        tree_walk: 64,
        diff_bytes: 1 << 20,
        blob_bytes: 1 << 20,
        record_bytes: 1 << 16,
    };
    BOUNDS.put(&ctx, &bounds);
    begun(&ctx);
    host
}

fn opened(ctx: &ExecCtx) {
    let open = Collecting {
        at: ctx.env().height,
        gone: 1,
    };
    let state = Unreached {
        gone: 1,
        open: Some(open),
        ..Unreached::default()
    };
    UNREACHED.put(ctx, &state);
}

fn key(oid: &Oid) -> Vec<u8> {
    oid.as_bytes().to_vec()
}

fn kept(ctx: &ExecCtx, kind: Kind, body: Vec<u8>) -> Oid {
    let oid = gitcore::oid_of(Hash::Sha1, kind, &body).unwrap();
    let mut writer = ObjectWriter::new(ctx, Hash::Sha1).unwrap();
    writer.keep(oid, Object::new(kind, body)).unwrap();
    writer.flush().unwrap();
    oid
}

fn blob(ctx: &ExecCtx, body: &[u8]) -> Oid {
    kept(ctx, Kind::Blob, body.to_vec())
}

fn commit_body(tree: Oid, parents: &[Oid]) -> Vec<u8> {
    let by = Signature {
        name: b"Ada".to_vec(),
        email: b"ada@example.com".to_vec(),
        time: 1,
        offset_minutes: 0,
    };
    let commit = Commit {
        tree,
        parents: parents.to_vec(),
        author: by.clone(),
        committer: by,
        extra: Vec::new(),
        message: b"one\n".to_vec(),
    };
    commit.serialize()
}

#[test]
fn a_name_is_noted_only_while_a_collection_is_open_and_only_of_what_is_unsettled() {
    let host = host();
    let (first, settled) = (blob(&at(&host, 2), b"first"), blob(&at(&host, 2), b"other"));
    settle(&at(&host, 3), &[key(&settled)]).unwrap();
    named(&at(&host, 4), [&first]).unwrap();
    let noted = |oid: &Oid| UNSETTLED.get(&at(&host, 9), &key(oid)).unwrap();
    assert_eq!(noted(&first), Some(2));
    opened(&at(&host, 5));
    named(&at(&host, 6), [&first, &settled]).unwrap();
    assert_eq!((noted(&first), noted(&settled)), (Some(6), None));
    assert_eq!(blob(&at(&host, 7), b"first"), first);
    assert_eq!(noted(&first), Some(7), "a push names what it brings again");
}

#[test]
fn an_object_named_after_a_page_was_read_refuses_the_page() {
    let host = host();
    let object = key(&blob(&at(&host, 2), b"first"));
    let ctx = at(&host, 9);
    assert!(may_go(&ctx, &object, 2).unwrap());
    let refused = may_go(&ctx, &object, 1).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    settle(&ctx, std::slice::from_ref(&object)).unwrap();
    assert!(!may_go(&ctx, &object, 9).unwrap());
}

#[test]
fn a_parent_forge_lacks_or_has_not_settled_stays_once_its_child_is_settled() {
    let host = host();
    let ctx = at(&host, 2);
    let tree = kept(&ctx, Kind::Tree, Vec::new());
    let held = kept(&ctx, Kind::Commit, commit_body(tree, &[]));
    let missing = Oid::from_bytes(Hash::Sha1, &[9; 20]).unwrap();
    let child = kept(&ctx, Kind::Commit, commit_body(tree, &[held, missing]));
    settle(&ctx, &[key(&child)]).unwrap();
    let mut both = vec![key(&held), key(&missing)];
    both.sort();
    assert_eq!(STAYING.all(&ctx).unwrap(), both);
    settle(&ctx, &[key(&held), key(&missing)]).unwrap();
    assert_eq!(STAYING.all(&ctx).unwrap(), [key(&missing)]);
}

#[test]
fn what_a_change_landed_as_stays_until_it_is_settled() {
    let host = host();
    let ctx = at(&host, 2);
    let landed = blob(&ctx, b"landed");
    stays(&ctx, &[landed]).unwrap();
    assert!(STAYING.has(&ctx, &key(&landed)));
    settle(&ctx, &[key(&landed)]).unwrap();
    stays(&ctx, &[landed]).unwrap();
    assert!(!STAYING.has(&ctx, &key(&landed)), "it is settled");
    doubted(&ctx).unwrap();
    stays(&ctx, &[landed]).unwrap();
    assert!(STAYING.has(&ctx, &key(&landed)), "it may be unsettled yet");
}

#[test]
fn nothing_goes_from_a_doubt_to_the_close_of_a_collection_opened_after_it() {
    let host = host();
    let object = key(&blob(&at(&host, 2), b"first"));
    told_apart(&at(&host, 2)).unwrap();
    let refused = unsettle(&at(&host, 2), std::slice::from_ref(&object)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);

    doubted(&at(&host, 5)).unwrap();
    assert_eq!(
        told_apart(&at(&host, 5)).unwrap_err().code,
        code::WRONG_STATE
    );
    assert!(!covered(&at(&host, 7), 4).unwrap(), "opened before it");
    assert!(told_apart(&at(&host, 7)).is_err());
    assert!(!covered(&at(&host, 8), 5).unwrap(), "it let go of nothing");
    told_apart(&at(&host, 8)).unwrap();
    assert!(covered(&at(&host, 9), 8).unwrap());
}

#[test]
fn what_a_collection_takes_back_is_a_doubt_that_the_next_one_ends() {
    let host = host();
    let object = key(&blob(&at(&host, 2), b"first"));
    doubted(&at(&host, 5)).unwrap();
    settle(&at(&host, 6), std::slice::from_ref(&object)).unwrap();
    unsettle(&at(&host, 7), std::slice::from_ref(&object)).unwrap();
    assert!(UNSETTLED.has(&at(&host, 7), &object));
    assert!(!covered(&at(&host, 8), 6).unwrap());
    let still = told_apart(&at(&host, 8));
    assert!(still.is_err(), "a walk from before 7 may count on it");
    let nothing_new = [object, vec![9; 20]];
    unsettle(&at(&host, 10), &nothing_new).unwrap();
    assert!(!covered(&at(&host, 11), 9).unwrap());
    told_apart(&at(&host, 11)).unwrap();
}

#[test]
fn an_object_held_and_never_listed_is_listed_as_it_is_named_and_puts_what_stays_in_doubt() {
    let host = host();
    let object = blob(&at(&host, 2), b"first");
    let forget = || {
        OBJECTS.remove(&at(&host, 3), &key(&object));
        UNSETTLED.remove(&at(&host, 3), &key(&object));
        let whole = Sorted {
            doubted: 3,
            walked: Some(3),
        };
        SORTED.put(&at(&host, 3), &whole);
    };
    let tree = |ctx: &ExecCtx| {
        let entry = gitcore::TreeEntry {
            mode: gitcore::Mode::Regular,
            name: b"first".to_vec(),
            id: object,
        };
        let body = gitcore::Tree {
            entries: vec![entry],
        };
        let body = body.serialize();
        let id = gitcore::oid_of(Hash::Sha1, Kind::Tree, &body).unwrap();
        let mut writer = ObjectWriter::new(ctx, Hash::Sha1).unwrap();
        writer.make(id, Object::new(Kind::Tree, body)).unwrap();
        writer.flush().unwrap();
    };
    let by_a_root = |ctx: &ExecCtx| named(ctx, [&object]).unwrap();
    for names in [&tree as &dyn Fn(&ExecCtx), &by_a_root] {
        forget();
        told_apart(&at(&host, 4)).unwrap();
        names(&at(&host, 4));
        assert!(OBJECTS.has(&at(&host, 4), &key(&object)));
        assert!(UNSETTLED.has(&at(&host, 4), &key(&object)));
        assert!(told_apart(&at(&host, 4)).is_err());
    }
}

#[test]
fn an_object_another_program_holds_is_listed_with_a_hold_of_forges_own() {
    let host = host();
    let other = host.exec(MockHost::env("other"));
    let kind = Kind::Blob.as_str();
    let id = (other.blob_put(hash_kind_of(Hash::Sha1), kind, b"first".to_vec())).unwrap();
    let object = oid_of(&id);
    named(&at(&host, 2), [&object]).unwrap();
    other.blob_release(id);
    let read = reaches(&at(&host, 3), &[key(&object)]).unwrap();
    assert_eq!(read, [Vec::<Vec<u8>>::new()], "forge still reads it");
}

#[test]
fn a_page_of_one_reads_what_a_commit_without_its_row_names() {
    let host = host();
    let ctx = at(&host, 1);
    let bounds = BOUNDS.get(&ctx).unwrap().unwrap();
    let of_one = Bounds {
        push_walk: 1,
        ..bounds
    };
    BOUNDS.put(&ctx, &of_one);
    let tree = kept(&ctx, Kind::Tree, Vec::new());
    let commit = key(&kept(&ctx, Kind::Commit, commit_body(tree, &[])));
    LINKS.remove(&ctx, &commit);
    assert_eq!(reaches(&ctx, &[commit]).unwrap(), [[key(&tree)]]);
}

#[test]
fn a_commit_another_program_holds_is_listed_with_what_it_names() {
    let host = host();
    let other = host.exec(MockHost::env("other"));
    let ctx = at(&host, 2);
    let tree = kept(&ctx, Kind::Tree, Vec::new());
    let missing = Oid::from_bytes(Hash::Sha1, &[9; 20]).unwrap();
    let body = commit_body(tree, &[missing]);
    let id = (other.blob_put(hash_kind_of(Hash::Sha1), Kind::Commit.as_str(), body)).unwrap();
    let commit = key(&oid_of(&id));
    named(&ctx, [&oid_of(&id)]).unwrap();
    assert!(LINKS.has(&ctx, &commit));
    settle(&ctx, &[commit]).unwrap();
    assert_eq!(STAYING.all(&ctx).unwrap(), [key(&missing)]);
}

#[test]
fn a_forge_that_holds_nothing_starts_with_nothing_in_doubt() {
    let host = host();
    told_apart(&at(&host, 1)).unwrap();
    blob(&at(&host, 2), b"first");
    begun(&at(&host, 3));
    assert!(told_apart(&at(&host, 3)).is_err());
}
