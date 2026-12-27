//! `ObjectWriter::flush` over the mock host: an object is stored under the id the pack reader gave it, or the flush fails naming both ids, and one forge holds is not written again. And a question counts its reads at core's prices.

use abi::kernel::validators::Limits;
use gitcore::{Hash, Kind, Object, Objects, Oid, Tag, WriteObjects};
use program::{BlobId, MockHost, Work, code};
use runtime::price;

use super::{
    BUDGET, ObjectStore, ObjectWriter, PIECE, PIECE_BYTES, ROW, ROW_WRITTEN, UNHELD, blob_id_of,
    decoded,
};
use crate::ObjectKind;
use crate::state::{LINKS, OBJECTS, PLACES, Place};

fn oid(hash: Hash, body: &[u8]) -> Oid {
    gitcore::oid_of(hash, Kind::Blob, body).expect("a blob's id")
}

#[test]
fn an_object_kept_under_its_own_id_is_stored_under_it() {
    for hash in [Hash::Sha1, Hash::Sha256] {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("forge"));
        let id = oid(hash, b"hello\n");
        let mut writer = ObjectWriter::new(&ctx, hash).unwrap();
        writer
            .keep(id, Object::new(Kind::Blob, b"hello\n".to_vec()))
            .expect("kept");
        writer.flush().expect("flushed");
        let stored: Vec<BlobId> = host.borrow().blobs.keys().copied().collect();
        assert_eq!(stored, vec![blob_id_of(&id)], "{hash:?}");
    }
}

#[test]
fn an_object_kept_under_another_id_fails_the_flush_naming_both_ids() {
    for hash in [Hash::Sha1, Hash::Sha256] {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("forge"));
        let named = oid(hash, b"other\n");
        let actual = blob_id_of(&oid(hash, b"hello\n"));
        let mut writer = ObjectWriter::new(&ctx, hash).unwrap();
        writer
            .keep(named, Object::new(Kind::Blob, b"hello\n".to_vec()))
            .expect("kept");
        let error = writer
            .flush()
            .expect_err("a misnamed object fails the flush");
        assert_eq!(error.code, code::PROTOCOL, "{hash:?}");
        assert!(
            error.message.contains(&named.to_string()),
            "{}",
            error.message
        );
        assert!(
            error.message.contains(&abi::hex(actual.digest())),
            "{}",
            error.message
        );
    }
}

#[test]
fn an_object_forge_holds_is_named_by_the_flush_and_written_only_the_first_time() {
    for hash in [Hash::Sha1, Hash::Sha256] {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("forge"));
        let flushed = |bodies: &[&[u8]]| {
            let mut writer = ObjectWriter::new(&ctx, hash).unwrap();
            for body in bodies {
                let object = Object::new(Kind::Blob, body.to_vec());
                writer.keep(oid(hash, body), object).expect("kept");
            }
            let mut named = writer.flush().expect("flushed");
            named.sort();
            named
        };
        let written = || (host.borrow().puts.len(), host.borrow().work.sets);
        let sorted = |bodies: &[&[u8]]| {
            let mut ids: Vec<Oid> = bodies.iter().map(|body| oid(hash, body)).collect();
            ids.sort();
            ids
        };
        flushed(&[b"held\n"]);
        let first = written();
        assert_eq!(flushed(&[b"held\n"]), sorted(&[b"held\n"]));
        assert_eq!(written(), first, "{hash:?}: nothing new, nothing written");
        let both: [&[u8]; 2] = [b"held\n", b"new\n"];
        assert_eq!(flushed(&both), sorted(&both));
        assert_eq!(
            written(),
            (first.0 + 1, first.1 + 2),
            "{hash:?}: the new one"
        );
    }
}

#[test]
fn an_object_forge_holds_in_a_pack_is_not_stored_beside_it() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("forge"));
    let id = oid(Hash::Sha1, b"packed\n");
    let place = Place {
        pack: blob_id_of(&oid(Hash::Sha1, b"the pack\n")),
        offset: 12,
        end: 24,
        kind: ObjectKind::Blob,
        len: 7,
        base: None,
        depth: 0,
    };
    PLACES.put(&ctx, &id.as_bytes().to_vec(), &place);
    let mut writer = ObjectWriter::new(&ctx, Hash::Sha1).unwrap();
    writer
        .keep(id, Object::new(Kind::Blob, b"packed\n".to_vec()))
        .expect("kept");
    assert_eq!(writer.flush().expect("flushed"), vec![id]);
    assert!(host.borrow().puts.is_empty());
    assert!(!OBJECTS.has(&ctx, &id.as_bytes().to_vec()));
}

// The build before `LINKS` lets go of an object and leaves its row. The row then says nothing: a push
// that names the object, or a ref moved to it, is refused as one that names what forge does not hold.
#[test]
fn a_row_left_behind_does_not_stand_for_an_object_forge_let_go_of() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("forge"));
    let tag = Tag {
        object: oid(Hash::Sha1, b"named\n"),
        kind: Kind::Blob,
        name: b"v1".to_vec(),
        tagger: None,
        message: b"v1\n".to_vec(),
    };
    let body = tag.serialize();
    let id = gitcore::oid_of(Hash::Sha1, Kind::Tag, &body).expect("a tag's id");
    let mut writer = ObjectWriter::new(&ctx, Hash::Sha1).unwrap();
    writer.keep(id, Object::new(Kind::Tag, body)).expect("kept");
    writer.flush().expect("flushed");
    let store = ObjectStore::new(&ctx);
    assert!(store.has(&id).expect("looked up"));
    assert!(store.link(&id).expect("looked up").is_some());

    let key = id.as_bytes().to_vec();
    OBJECTS.remove(&ctx, &key);
    host.borrow_mut().blobs.remove(&blob_id_of(&id));
    assert!(LINKS.has(&ctx, &key));
    let store = ObjectStore::new(&ctx);
    assert!(!store.has(&id).expect("looked up"));
    assert!(store.link(&id).expect("looked up").is_none());
}

#[test]
fn whether_forge_holds_an_object_is_one_row_and_a_link_read_next_is_one_more() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("forge"));
    let named = oid(Hash::Sha1, b"named\n");
    let body = Tag {
        object: named,
        kind: Kind::Blob,
        name: b"v1".to_vec(),
        tagger: None,
        message: b"v1\n".to_vec(),
    }
    .serialize();
    let tag = gitcore::oid_of(Hash::Sha1, Kind::Tag, &body).expect("a tag's id");
    let mut writer = ObjectWriter::new(&ctx, Hash::Sha1).unwrap();
    writer
        .keep(named, Object::new(Kind::Blob, b"named\n".to_vec()))
        .expect("kept");
    writer
        .keep(tag, Object::new(Kind::Tag, body))
        .expect("kept");
    writer.flush().expect("flushed");
    let store = ObjectStore::new(&ctx);
    let rows = |gets| Work {
        gets,
        ..Work::default()
    };
    host.borrow_mut().work = Work::default();
    assert!(store.has(&named).expect("looked up"));
    assert_eq!(host.borrow().work, rows(1));
    assert!(store.has(&tag).expect("looked up"));
    assert_eq!(host.borrow().work, rows(2));
    assert!(store.link(&tag).expect("looked up").is_some());
    assert_eq!(host.borrow().work, rows(3));
}

#[test]
fn a_question_reads_for_three_quarters_of_a_default_run_at_cores_prices() {
    assert_eq!(PIECE, price::BLOB_FRAME_READ);
    let of_a_tree = (1, 190);
    let of_a_long_blob = (3, 2 * PIECE_BYTES + 7);
    for (pieces, bytes) in [(0, 0), of_a_tree, (1, PIECE_BYTES), of_a_long_blob] {
        let charged = price::decoded(pieces, bytes, PIECE_BYTES);
        assert_eq!(decoded(pieces, bytes), charged, "{pieces} of {bytes} bytes");
    }
    const {
        assert!(
            ROW > price::ROW_READ,
            "a call and its key come with the row"
        );
        assert!(
            UNHELD > price::INSTANCE,
            "the blobs program runs to answer for a blob nobody holds"
        );
        assert!(
            ROW_WRITTEN > price::ROW_WRITTEN,
            "a call and its key come with the row"
        );
    }
    assert_eq!(BUDGET, Limits::default().fuel / 4 * 3);
}
