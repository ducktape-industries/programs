//! The walk of what differs between two trees: it answers what `gitcore`'s whole list does, from any
//! path on, and reads only the folders on its way.
use gitcore::diff::{Change, tree_diff};
use gitcore::{Hash, Kind, MemoryObjects, Mode, Objects, Oid, Tree, TreeEntry, WriteObjects};
use program::{MockHost, Work};

use super::ChangedFiles;
use crate::Bounds;
use crate::objects::{ObjectStore, ObjectWriter};
use crate::reads::Reading;

const BOUNDS: Bounds = Bounds {
    max_objects: 1024,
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

fn blob(store: &mut MemoryObjects, content: &str) -> Oid {
    store.put(Kind::Blob, content.as_bytes()).unwrap()
}

fn tree(store: &mut MemoryObjects, entries: &[(&str, Mode, Oid)]) -> Oid {
    let entry = |(name, mode, id): &(&str, Mode, Oid)| TreeEntry {
        mode: *mode,
        name: name.as_bytes().to_vec(),
        id: *id,
    };
    let tree = Tree {
        entries: entries.iter().map(entry).collect(),
    };
    store.put(Kind::Tree, &tree.serialize()).unwrap()
}

fn holding(store: &MemoryObjects) -> MockHost {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("forge"));
    let mut writer = ObjectWriter::new(&ctx, Hash::Sha1);
    for id in store.ids() {
        let object = store.get(id).unwrap().unwrap();
        writer.keep(*id, object).unwrap();
    }
    writer.flush(None, false).unwrap();
    host
}

fn listed(
    host: &MockHost,
    (old, new): (Option<Oid>, Oid),
    from: &[u8],
    most: usize,
) -> Vec<Change> {
    let ctx = host.exec(MockHost::env("forge"));
    let r = Reading {
        store: ObjectStore::new(&ctx),
        hash: Hash::Sha1,
        bounds: &BOUNDS,
    };
    let files = ChangedFiles::between(r, old, new, from);
    files.take(most).collect::<Result<_, _>>().unwrap()
}

// Paths that stand in another order than the names in one folder do: `a.txt` before `a/x`, though the
// folder `a` before the file `a.txt`.
#[test]
fn the_files_come_in_the_order_of_their_paths_from_any_of_them_on() {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let (one, two) = (blob(&mut store, "one\n"), blob(&mut store, "two\n"));
    let file = Mode::Regular;
    let folder = Mode::Directory;
    let same = tree(&mut store, &[("deep", file, one)]);
    let mut side = |id: Oid, own: &str| {
        let low = tree(&mut store, &[("x", file, id), (own, file, one)]);
        tree(&mut store, &[("low", folder, low), ("low.md", file, id)])
    };
    let (before, after) = (side(one, "old"), side(two, "new"));
    let old = tree(
        &mut store,
        &[
            ("a", folder, before),
            ("a.txt", file, one),
            ("a0", file, one),
            ("exec", file, one),
            ("gone", folder, same),
            ("module", Mode::Gitlink, one),
            ("same", folder, same),
            ("turns", file, one),
            ("turns.txt", file, one),
        ],
    );
    let new = tree(
        &mut store,
        &[
            ("a", folder, after),
            ("a.txt", file, two),
            ("a0", file, two),
            ("exec", Mode::Executable, one),
            ("module", Mode::Gitlink, two),
            ("same", folder, same),
            ("turns", folder, same),
            ("turns.txt", file, two),
        ],
    );
    let host = holding(&store);
    for (old, new) in [(Some(old), new), (Some(new), old), (None, new)] {
        let every = tree_diff(&store, old.as_ref(), Some(&new)).unwrap();
        assert_eq!(listed(&host, (old, new), b"", usize::MAX), every);
        for at in 0..every.len() {
            let path = &every[at].path;
            let from_it = listed(&host, (old, new), path, usize::MAX);
            assert_eq!(from_it, every[at..], "from {path:?}");
            let past_it = listed(&host, (old, new), &[&path[..], b"\0"].concat(), usize::MAX);
            assert_eq!(past_it, every[at + 1..], "past {path:?}");
        }
    }
    assert!(listed(&host, (Some(old), old), b"", usize::MAX).is_empty());
}

#[test]
fn a_file_found_costs_the_folders_on_the_way_to_it_however_many_differ() {
    const FOLDERS: usize = 50;
    let mut store = MemoryObjects::new(Hash::Sha1);
    let mut side = |said: &str| {
        let names: Vec<String> = (0..FOLDERS).map(|n| format!("d{n:02}")).collect();
        let below: Vec<(&str, Mode, Oid)> = names
            .iter()
            .map(|name| {
                let changed = blob(&mut store, &format!("{said} {name}"));
                let folder = tree(&mut store, &[("file", Mode::Regular, changed)]);
                (name.as_str(), Mode::Directory, folder)
            })
            .collect();
        tree(&mut store, &below)
    };
    let between = (Some(side("before")), side("after"));
    let host = holding(&store);
    for (from, found) in [
        ("", "d00/file"),
        ("d07/file", "d07/file"),
        ("d07/file\0", "d08/file"),
    ] {
        host.borrow_mut().work = Work::default();
        let files = listed(&host, between, from.as_bytes(), 1);
        assert_eq!(files[0].path, found.as_bytes());
        let work = host.borrow().work;
        let reads = work.blob_gets + work.blob_reads;
        assert!(
            (1..=6).contains(&reads),
            "{reads} folders read from {from:?}"
        );
    }
}
