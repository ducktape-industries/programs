//! The limit a network sets on a new file in git: who sets it, the file it refuses in words that
//! name it, whatever would store it, and the files stored before it, which it leaves alone.
use crate::common;
use common::*;

const REPO: &str = "project";
const MAIN: &str = "refs/heads/main";
const FEATURE: &str = "refs/heads/feature";

fn held_by_the_owner() -> MemorySandbox {
    let mut sandbox = founded();
    sandbox.chain.seat::<Names>("programs");
    let owner = person(OWNER).account().unwrap();
    let named = Origin::Signed(OWNER.to_vec());
    sandbox.chain.submit(named, "programs", &owner).unwrap();
    create(&sandbox, REPO, HashKind::Sha1);
    sandbox
}

fn limit_to(sandbox: &MemorySandbox, bytes: Option<u64>) {
    act(sandbox, OWNER, &Op::SetFileLimit { bytes }).unwrap();
}

fn limit(sandbox: &MemorySandbox) -> Option<u64> {
    match abi::decode(&ask(sandbox, &Query::FileLimit).unwrap()).unwrap() {
        Reply::FileLimit { bytes, .. } => bytes,
        other => panic!("{other:?}"),
    }
}

fn in_folder(store: &mut MemoryObjects, folder: &str, name: &str, content: &[u8]) -> Oid {
    let file = blob(store, content);
    let inner = tree(store, &[(name, file)]);
    let outer = Tree {
        entries: vec![TreeEntry {
            mode: Mode::Directory,
            name: folder.as_bytes().to_vec(),
            id: inner,
        }],
    };
    let root = store.put(Kind::Tree, &outer.serialize()).unwrap();
    commit(store, root, &[], 1, "step")
}

fn pushed(
    sandbox: &MemorySandbox,
    repo: &str,
    refs: &[(Oid, Oid, &str)],
    store: &MemoryObjects,
) -> Result<Vec<String>, program::Error> {
    push(sandbox, OWNER, repo, refs, &pack_of(store, &all_ids(store)))
}

#[track_caller]
fn names(refusal: &program::Error, said: &[&str]) {
    assert_eq!(refusal.code, code::CAPACITY, "{refusal:?}");
    for part in said {
        assert!(refusal.message.contains(part), "{}", refusal.message);
    }
}

#[test]
fn only_the_holder_of_forges_name_sets_the_limit_and_lifts_it() {
    let sandbox = held_by_the_owner();
    assert_eq!(limit(&sandbox), None);
    let by_another = refused(&sandbox, STRANGER, &Op::SetFileLimit { bytes: Some(10) });
    assert_eq!(by_another.code, code::UNAUTHORIZED, "{by_another:?}");
    limit_to(&sandbox, Some(10));
    assert_eq!(limit(&sandbox), Some(10));
    limit_to(&sandbox, None);
    assert_eq!(limit(&sandbox), None);
}

#[test]
fn a_push_of_a_larger_file_is_refused_naming_its_path_its_size_and_the_limit() {
    let sandbox = held_by_the_owner();
    limit_to(&sandbox, Some(10));
    let zero = Hash::Sha1.zero();
    let mut large = MemoryObjects::new(Hash::Sha1);
    let tip = in_folder(&mut large, "assets", "video.bin", b"eleven byte");
    let refusal = pushed(&sandbox, REPO, &[(zero, tip, MAIN)], &large).unwrap_err();
    names(
        &refusal,
        &["assets/video.bin is 11 bytes", "at most 10 bytes"],
    );
    assert!(refs_of(&sandbox, REPO).is_empty());

    let mut fits = MemoryObjects::new(Hash::Sha1);
    let tip = in_folder(&mut fits, "assets", "video.bin", b"ten bytes!");
    pushed(&sandbox, REPO, &[(zero, tip, MAIN)], &fits).unwrap();
    assert_eq!(refs_of(&sandbox, REPO)[MAIN], tip.to_hex());
}

#[test]
fn a_part_that_brings_a_larger_file_before_its_commit_is_refused_naming_its_blob() {
    let sandbox = held_by_the_owner();
    limit_to(&sandbox, Some(10));
    let mut store = MemoryObjects::new(Hash::Sha1);
    let large = blob(&mut store, b"eleven byte");
    let refusal = with_pack(&sandbox, &pack_of(&store, &[large]), |pack| {
        let part = Op::Stage {
            repo: REPO.into(),
            pack: pack.unwrap(),
        };
        refused(&sandbox, OWNER, &part)
    });
    let blob = format!("git blob {large} is 11 bytes");
    names(&refusal, &[&blob, "at most 10 bytes"]);
    let refusal = with_pack(&sandbox, &pack_of(&store, &[large]), |pack| {
        let run = Op::Receive {
            repo: REPO.into(),
            pack: pack.map(|pack| PackFrom { pack, from: 0 }),
            shallow: Vec::new(),
            refs: Vec::new(),
        };
        refused(&sandbox, OWNER, &run)
    });
    names(&refusal, &[&blob, "at most 10 bytes"]);
}

#[test]
fn a_larger_file_stored_before_the_limit_reads_and_is_pushed_again() {
    let sandbox = held_by_the_owner();
    let zero = Hash::Sha1.zero();
    let mut store = MemoryObjects::new(Hash::Sha1);
    let first = file_commit(&mut store, &[], 1, &[("a", b"1"), ("old", b"eleven byte")]);
    pushed(&sandbox, REPO, &[(zero, first, MAIN)], &store).unwrap();
    limit_to(&sandbox, Some(10));

    let beside: &[(&str, &[u8])] = &[("a", b"2"), ("old", b"eleven byte")];
    let second = file_commit(&mut store, &[first], 2, beside);
    pushed(&sandbox, REPO, &[(first, second, MAIN)], &store).unwrap();
    create(&sandbox, "copy", HashKind::Sha1);
    pushed(&sandbox, "copy", &[(zero, second, MAIN)], &store).unwrap();

    let old = Query::Blob {
        repo: REPO.into(),
        oid: blob(&mut store, b"eleven byte").to_hex(),
        range: None,
    };
    match abi::decode(&ask(&sandbox, &old).unwrap()).unwrap() {
        Reply::Blob { blob, .. } => assert_eq!(blob.bytes, b"eleven byte"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_squash_that_makes_a_larger_file_is_refused_naming_it() {
    let sandbox = held_by_the_owner();
    limit_to(&sandbox, Some(13));
    let zero = Hash::Sha1.zero();
    let mut store = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut store, &[], 1, &[("log", b"1\n2\n3\n4\n5\n")]);
    let main = file_commit(&mut store, &[root], 2, &[("log", b"0\n1\n2\n3\n4\n5\n")]);
    let feature = file_commit(&mut store, &[root], 3, &[("log", b"1\n2\n3\n4\n5\n6\n")]);
    let refs = [(zero, main, MAIN), (zero, feature, FEATURE)];
    pushed(&sandbox, REPO, &refs, &store).unwrap();
    let squash = Op::SquashMerge {
        repo: REPO.into(),
        into: MAIN.as_bytes().to_vec(),
        from: forge::Revision::Ref(FEATURE.as_bytes().to_vec()),
        expected_into: main.to_hex(),
        expected_from: feature.to_hex(),
        message: Some("both ends".into()),
        change: None,
    };
    let refusal = refused(&sandbox, OWNER, &squash);
    names(&refusal, &["log is 14 bytes", "at most 13 bytes"]);
    limit_to(&sandbox, Some(14));
    act(&sandbox, OWNER, &squash).unwrap();
}
