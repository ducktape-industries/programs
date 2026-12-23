//! `ObjectWriter::flush` over the mock host: an object is stored under the id the pack reader gave it, or the flush fails naming both ids, and one forge holds is not written again.

use gitcore::{Hash, Kind, Object, Oid, WriteObjects};
use program::{BlobId, MockHost, code};

use super::{ObjectWriter, blob_id_of};
use crate::ObjectKind;
use crate::state::{OBJECTS, PLACES, Place};

fn oid(hash: Hash, body: &[u8]) -> Oid {
    gitcore::oid_of(hash, Kind::Blob, body).expect("a blob's id")
}

#[test]
fn an_object_kept_under_its_own_id_is_stored_under_it() {
    for hash in [Hash::Sha1, Hash::Sha256] {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("forge"));
        let id = oid(hash, b"hello\n");
        let mut writer = ObjectWriter::new(&ctx, hash);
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
        let mut writer = ObjectWriter::new(&ctx, hash);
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
            let mut writer = ObjectWriter::new(&ctx, hash);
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
            (first.0 + 1, first.1 + 1),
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
    let mut writer = ObjectWriter::new(&ctx, Hash::Sha1);
    writer
        .keep(id, Object::new(Kind::Blob, b"packed\n".to_vec()))
        .expect("kept");
    assert_eq!(writer.flush().expect("flushed"), vec![id]);
    assert!(host.borrow().puts.is_empty());
    assert!(!OBJECTS.has(&ctx, &id.as_bytes().to_vec()));
}
