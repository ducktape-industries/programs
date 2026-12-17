//! An object Forge reads from an entry of a pack it holds: every read answers what the pack
//! resolves to, and `Entries` answers each entry's own bytes, `Bounds.diff_bytes` at a time.
mod common;
use common::*;
use forge::tables::{PLACES, Place};
use forge::{BlobView, ObjectEntry, ObjectKind, PACK_KIND, StoredEntry};
use gitcore::Limits;
use gitcore::pack::{self, Indexed};

const DELTAS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../lib/gitcore/tests/fixtures/ofs.pack"
));

fn packed(diff_bytes: u64) -> (MemorySandbox, Vec<Indexed>) {
    let sandbox = MemorySandbox::default();
    let narrow = Bounds {
        diff_bytes,
        blob_bytes: diff_bytes.min(bounds().blob_bytes),
        ..bounds()
    };
    sandbox.chain.init(forge::PROGRAM, &narrow).unwrap();
    create(&sandbox, "project", HashKind::Sha1);
    let pack = held_blob(&sandbox, PACK_KIND, DELTAS);
    let indexed = pack::index(DELTAS, Hash::Sha1, &Limits::generous(), |_| Ok(None)).unwrap();
    let ctx = sandbox.exec(1);
    for entry in &indexed {
        let place = Place {
            pack,
            offset: entry.offset as u64,
            end: entry.end as u64,
            kind: ObjectKind::from(entry.object.kind),
            len: entry.object.body.len() as u64,
            base: entry.base.as_ref().map(forge::blob_id_of),
            depth: entry.depth as u64,
        };
        PLACES.put(&ctx, &entry.id.as_bytes().to_vec(), &place);
    }
    (sandbox, indexed)
}

fn blob_view(sandbox: &MemorySandbox, id: &Oid, range: Option<forge::ByteRange>) -> BlobView {
    let query = Query::Blob {
        repo: "project".into(),
        oid: id.to_hex(),
        range,
    };
    match abi::decode(&ask(sandbox, &query).unwrap()).unwrap() {
        Reply::Blob { blob, .. } => blob,
        other => panic!("{other:?}"),
    }
}

fn entries(sandbox: &MemorySandbox, oids: &[String], first_entry_from: u64) -> Vec<ObjectEntry> {
    let query = Query::Entries {
        repo: "project".into(),
        oids: oids.to_vec(),
        first_entry_from,
    };
    match abi::decode(&ask(sandbox, &query).unwrap()).unwrap() {
        Reply::Entries { entries, .. } => entries,
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_packed_blob_reads_whole_and_by_range_as_its_pack_resolves_it() {
    let (sandbox, indexed) = packed(bounds().diff_bytes);
    let blobs: Vec<&Indexed> = indexed
        .iter()
        .filter(|entry| entry.object.kind == Kind::Blob)
        .collect();
    assert!(blobs.iter().any(|entry| entry.base.is_some()));
    for entry in blobs {
        let body = &entry.object.body;
        let whole = blob_view(&sandbox, &entry.id, None);
        assert_eq!(&whole.bytes, body, "{}", entry.id);
        let offset = body.len().min(1);
        let end = body.len().min(4);
        let range = forge::ByteRange {
            offset: offset as u64,
            len: 3,
        };
        let part = blob_view(&sandbox, &entry.id, Some(range));
        assert_eq!(part.bytes, body[offset..end], "{}", entry.id);
    }
}

#[test]
fn each_packed_commit_lists_its_packed_root_tree() {
    let (sandbox, indexed) = packed(bounds().diff_bytes);
    let commits: Vec<&Indexed> = indexed
        .iter()
        .filter(|entry| entry.object.kind == Kind::Commit)
        .collect();
    assert!(!commits.is_empty());
    for commit in commits {
        let tree_id = Commit::parse(&commit.object.body, Hash::Sha1).unwrap().tree;
        let tree = indexed.iter().find(|entry| entry.id == tree_id).unwrap();
        let entries = Tree::parse(&tree.object.body, Hash::Sha1).unwrap().entries;
        let query = Query::Tree {
            repo: "project".into(),
            at: commit.id.to_hex(),
            path: Vec::new(),
            page: PageRequest {
                after: None,
                limit: Some(128),
            },
        };
        let listed = match abi::decode(&ask(&sandbox, &query).unwrap()).unwrap() {
            Reply::Tree { tree, page, .. } => (tree, page.items.len()),
            other => panic!("{other:?}"),
        };
        assert_eq!(listed, (tree_id.to_hex(), entries.len().min(128)));
    }
}

#[test]
fn entries_answer_each_entry_in_order_a_diff_bytes_page_at_a_time() {
    let (sandbox, indexed) = packed(7);
    let oids: Vec<String> = indexed.iter().map(|entry| entry.id.to_hex()).collect();
    let mut got: Vec<(String, Vec<u8>)> = Vec::new();
    let mut from = 0;
    let mut asked = 0;
    while asked < oids.len() {
        let page = entries(&sandbox, &oids[asked..], from);
        assert!(!page.is_empty());
        for entry in page {
            let StoredEntry::Packed {
                entry_len,
                from: answered_from,
                bytes,
                ..
            } = entry.stored
            else {
                panic!("{} is packed", entry.oid);
            };
            assert!(bytes.len() <= 7);
            let starts_new = answered_from == 0;
            if starts_new {
                got.push((entry.oid.clone(), Vec::new()));
            }
            let (oid, so_far) = got.last_mut().unwrap();
            assert_eq!(*oid, entry.oid);
            so_far.extend_from_slice(&bytes);
            let complete = so_far.len() as u64 == entry_len;
            from = match complete {
                true => 0,
                false => so_far.len() as u64,
            };
            if complete {
                asked += 1;
            }
        }
    }
    let expected: Vec<(String, Vec<u8>)> = indexed
        .iter()
        .map(|entry| (entry.id.to_hex(), DELTAS[entry.offset..entry.end].to_vec()))
        .collect();
    assert_eq!(got, expected);
}

#[test]
fn an_entry_names_its_kind_size_and_base_and_resolves_against_it() {
    let (sandbox, indexed) = packed(bounds().diff_bytes);
    for entry in &indexed {
        let answered = entries(&sandbox, &[entry.id.to_hex()], 0);
        let [ObjectEntry { stored, .. }] = answered.as_slice() else {
            panic!("one entry");
        };
        let StoredEntry::Packed {
            kind,
            len,
            base,
            bytes,
            ..
        } = stored
        else {
            panic!("packed");
        };
        assert_eq!(*kind, ObjectKind::from(entry.object.kind));
        assert_eq!(*len, entry.object.body.len() as u64);
        assert_eq!(*base, entry.base.map(|base| base.to_hex()));
        let resolved = match pack::stored(bytes, Hash::Sha1, usize::MAX).unwrap() {
            pack::Stored::Whole(_, body) => body,
            pack::Stored::Delta(delta) => {
                let base = indexed
                    .iter()
                    .find(|other| Some(other.id) == entry.base)
                    .unwrap();
                pack::apply_delta(&base.object.body, &delta, usize::MAX).unwrap()
            }
        };
        assert_eq!(resolved, entry.object.body);
    }
}

#[test]
fn an_object_with_no_place_is_loose_and_one_not_held_is_refused() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let head = file_commit(&mut store, &[], 1, &[("a", b"loose\n")]);
    let sandbox = founded();
    create(&sandbox, "project", HashKind::Sha1);
    let refs = [(Hash::Sha1.zero(), head, "refs/heads/main")];
    push(
        &sandbox,
        OWNER,
        "project",
        &refs,
        &pack_of(&store, &all_ids(&store)),
    )
    .unwrap();
    let answered = entries(&sandbox, &[head.to_hex()], 0);
    assert_eq!(answered[0].stored, StoredEntry::Loose);
    let unknown = blob(&mut store, b"never pushed\n").to_hex();
    let query = Query::Entries {
        repo: "project".into(),
        oids: vec![unknown],
        first_entry_from: 0,
    };
    let refused = ask(&sandbox, &query).unwrap_err();
    assert_eq!(refused.code, program::code::NOT_FOUND);
}

#[test]
fn a_packed_read_spends_its_bases_bytes_from_the_query_budget() {
    let (_, indexed) = packed(bounds().diff_bytes);
    let delta = indexed
        .iter()
        .filter(|entry| entry.object.kind == Kind::Blob)
        .find(|entry| entry.base.is_some())
        .unwrap();
    let (sandbox, _) = packed(delta.object.body.len() as u64);
    let query = Query::Blob {
        repo: "project".into(),
        oid: delta.id.to_hex(),
        range: None,
    };
    let refused = ask(&sandbox, &query).unwrap_err();
    assert_eq!(refused.code, code::CAPACITY);
    let whole = Bounds {
        diff_bytes: bounds().diff_bytes,
        ..bounds()
    };
    assert!(whole.diff_bytes > delta.object.body.len() as u64);
    let (roomy, _) = packed(whole.diff_bytes);
    assert_eq!(blob_view(&roomy, &delta.id, None).bytes, delta.object.body);
}
