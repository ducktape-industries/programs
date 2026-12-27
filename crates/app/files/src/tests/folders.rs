//! A folder read and changed on its bytes is the folder its two maps would be, whatever is put in it,
//! changed or taken out: one blob that is theirs to the byte while it is narrow, and pages no larger
//! than a page and none scant once it is wide, with nothing else held on its lines.
use super::*;
use crate::folder::{Changes, Folder, Nodes, Only};
use crate::objects::{Access, At, Tree, put_on};
use crate::page::{FULL, INDEX, TREE};

const LINES: &[u8] = b"n";

fn read<'c>(ctx: &'c QueryCtx, id: &BlobId) -> Folder<'c> {
    Folder::read(ctx, id, At::Head).unwrap()
}

fn node(n: usize) -> Node {
    let blob = BlobId::Sha256([n as u8; 32]);
    match n % 3 {
        0 => Node::File {
            file: blob,
            size: n as u64,
            exec: n.is_multiple_of(2),
        },
        1 => Node::Symlink {
            target: "x".repeat(n),
        },
        _ => Node::Dir {
            tree: blob,
            entries: n as u64,
        },
    }
}

fn access(n: usize) -> Access {
    Access {
        creator: n.is_multiple_of(2).then_some(n as u64),
        write: None,
    }
}

/// A run of numbers that repeats itself each time it is asked, so a failing change is found again.
struct Turns(u64);

impl Turns {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) as usize % most
    }
}

fn put_in(tree: &mut Tree, changes: &mut Changes, name: String, held: Option<(Node, Access)>) {
    let (now, made) = held.unzip();
    match now.clone() {
        Some(node) => tree.entries.insert(name.clone(), node),
        None => tree.entries.remove(&name),
    };
    match made.clone() {
        Some(access) => tree.access.insert(name.clone(), access),
        None => tree.access.remove(&name),
    };
    changes.entries.insert(name.clone(), now);
    changes.access.insert(name, made);
}

fn listed(nodes: Nodes) -> Vec<(String, Node)> {
    nodes
        .map(|entry| entry.map(|(name, node)| (name.to_owned(), node)).unwrap())
        .collect()
}

fn reads_as_its_maps(folder: &Folder, tree: &Tree, names: impl Iterator<Item = String>) {
    assert_eq!(folder.count(), tree.entries.len() as u64);
    let every: Vec<(String, Node)> = tree.entries.clone().into_iter().collect();
    assert_eq!(listed(folder.nodes()), every);
    let is_a_folder = |(_, node): &(String, Node)| matches!(node, Node::Dir { .. });
    let (folders, others): (Vec<_>, Vec<_>) = every.iter().cloned().partition(is_a_folder);
    assert_eq!(listed(folder.nodes().only(Only::Folders)), folders);
    assert_eq!(listed(folder.nodes().only(Only::NoFolders)), others);
    for name in names {
        let held = tree.entries.get(&name);
        assert_eq!(folder.node(&name).unwrap().as_ref(), held, "{name}");
        let made = tree.access.get(&name);
        assert_eq!(folder.access(&name).unwrap().as_ref(), made, "{name}");
        let from = every.partition_point(|(held, _)| *held < name);
        let after = from + usize::from(held.is_some());
        let next = |nodes: Nodes| listed_first(nodes, 3);
        assert_eq!(next(folder.nodes_from(&name)), first(&every[from..], 3));
        assert_eq!(next(folder.nodes_after(&name)), first(&every[after..], 3));
    }
}

fn first(entries: &[(String, Node)], most: usize) -> Vec<(String, Node)> {
    entries.iter().take(most).cloned().collect()
}

fn listed_first(nodes: Nodes, most: usize) -> Vec<(String, Node)> {
    nodes
        .take(most)
        .map(|entry| entry.map(|(name, node)| (name.to_owned(), node)).unwrap())
        .collect()
}

fn blob(host: &MockHost, id: &BlobId) -> (String, Vec<u8>) {
    let state = host.borrow();
    let blob = &state.blobs[id];
    (blob.kind.clone(), blob.body.clone())
}

fn every_line(host: &MockHost) -> BTreeMap<Vec<u8>, BlobId> {
    let state = host.borrow();
    let lines = state.lines.iter();
    lines.map(|((_, line), id)| (line.clone(), *id)).collect()
}

fn no_page_is_over_full_or_scant(host: &MockHost, id: &BlobId) {
    for page in pages_of(host, LINES, id).values() {
        let (_, bytes) = blob(host, page);
        let holds = FULL / 4..=FULL;
        assert!(holds.contains(&bytes.len()), "{} bytes", bytes.len());
    }
}

#[test]
fn a_narrow_folder_changed_on_its_bytes_is_the_blob_its_maps_would_be() {
    let host = host();
    let ctx = host.exec(ada());
    let mut turns = Turns(7);
    let mut tree = Tree::default();
    let mut folder = Folder::empty(&ctx);
    for _ in 0..300 {
        let mut changes = Changes::default();
        for _ in 0..turns.below(6) {
            let name = turns.below(60).to_string();
            let stays = turns.below(3) > 0;
            let held = stays.then(|| (node(turns.below(200)), access(turns.below(200))));
            put_in(&mut tree, &mut changes, name, held);
        }
        let (id, count) = folder.write(&ctx, LINES, changes).unwrap();
        assert_eq!(blob(&host, &id), (TREE.to_owned(), abi::encode(&tree)));
        assert_eq!(count, tree.entries.len() as u64);
        folder = read(&ctx, &id);
    }
    assert!(tree.entries.len() > 20);
    reads_as_its_maps(&folder, &tree, (0..61).map(|n| n.to_string()));
}

#[test]
fn a_wide_folder_is_kept_in_pages_and_is_one_blob_again_once_it_is_narrow() {
    let host = host();
    let ctx = host.exec(ada());
    let mut turns = Turns(11);
    let mut tree = Tree::default();
    let mut folder = Folder::empty(&ctx);
    let mut levels = 0;
    for turn in 0..160 {
        let grows = turn < 80;
        let one_in = if grows { 5 } else { 2 };
        let mut changes = Changes::default();
        for _ in 0..turns.below(900) {
            let name = format!("{:096}", turns.below(24_000));
            let stays = turns.below(one_in) > 0;
            let held = (stays && grows).then(|| (node(turns.below(60)), access(turns.below(200))));
            put_in(&mut tree, &mut changes, name, held);
        }
        if turn >= 140 {
            for name in tree.entries.keys().step_by(2).cloned().collect::<Vec<_>>() {
                put_in(&mut tree, &mut changes, name, None);
            }
        }
        let (id, count) = folder.write(&ctx, LINES, changes).unwrap();
        assert_eq!(count, tree.entries.len() as u64);
        let mut lines = pages_of(&host, LINES, &id);
        no_page_is_over_full_or_scant(&host, &id);
        levels = levels.max(levels_of(&host, &id));
        lines.insert(crate::lines::own(LINES), id);
        assert_eq!(every_line(&host), lines, "turn {turn}");
        folder = read(&ctx, &id);
        if turn % 10 == 9 {
            let sought = (0..20).map(|_| format!("{:096}", turns.below(24_001)));
            reads_as_its_maps(&folder, &tree, sought.collect::<Vec<_>>().into_iter());
        }
        let is_narrow = tree.entries.len() < 10;
        if is_narrow {
            assert_eq!(blob(&host, &id), (TREE.to_owned(), abi::encode(&tree)));
        }
    }
    assert_eq!(levels, 2, "an index of indexes was met");
    assert!(tree.entries.is_empty());
}

#[test]
fn a_folder_held_whole_by_an_earlier_build_reads_as_it_is_and_is_paged_as_it_is_next_written() {
    let host = host();
    let ctx = host.exec(ada());
    let mut tree = Tree::default();
    for n in 0..5_000 {
        let name = format!("{n:05}");
        tree.entries.insert(name.clone(), node(n % 60));
        tree.access.insert(name, access(n));
    }
    let own = crate::lines::own(LINES);
    let whole = put_on(&ctx, TREE, abi::encode(&tree), own.clone()).unwrap();
    let sought = |by: usize| (0..5_001).step_by(by).map(|n| format!("{n:05}"));
    let folder = read(&ctx, &whole);
    reads_as_its_maps(&folder, &tree, sought(501));
    let mut changes = Changes::default();
    put_in(&mut tree, &mut changes, "00000".into(), None);
    let (id, _) = folder.write(&ctx, LINES, changes).unwrap();
    assert_eq!(blob(&host, &id).0, INDEX);
    assert!(!host.borrow().blobs.contains_key(&whole));
    no_page_is_over_full_or_scant(&host, &id);
    reads_as_its_maps(&read(&ctx, &id), &tree, sought(501));
}

#[test]
fn a_row_larger_than_a_page_stands_in_a_page_of_its_own() {
    let host = host();
    let ctx = host.exec(ada());
    let long = |n: usize| Node::Symlink {
        target: "x".repeat(n),
    };
    let mut tree = Tree::default();
    let mut folder = Folder::empty(&ctx);
    let sizes = [3 * FULL, 5, 2 * FULL, 7, 7, FULL];
    for (n, size) in sizes.into_iter().enumerate() {
        let mut changes = Changes::default();
        let held = Some((long(size), access(n)));
        put_in(&mut tree, &mut changes, n.to_string(), held);
        let (id, _) = folder.write(&ctx, LINES, changes).unwrap();
        folder = read(&ctx, &id);
        reads_as_its_maps(&folder, &tree, (0..7).map(|n| n.to_string()));
    }
}

#[test]
fn a_page_whose_bytes_end_early_is_refused_and_never_read_as_a_shorter_one() {
    let host = host();
    let ctx = host.exec(ada());
    let held = Tree {
        entries: (0..5).map(|n| (n.to_string(), node(n))).collect(),
        access: BTreeMap::new(),
    };
    let refused_when_cut = |kind: &str, whole: &[u8], below: usize| {
        for cut in 0..below {
            let id = put_on(&ctx, kind, whole[..cut].to_vec(), b"cut".to_vec()).unwrap();
            assert!(Folder::read(&ctx, &id, At::Head).is_err(), "cut at {cut}");
        }
    };
    let whole = abi::encode(&held);
    let entries_end = whole.len() - 4;
    refused_when_cut(TREE, &whole, entries_end);
    let no_access = whole[..entries_end].to_vec();
    let id = put_on(&ctx, TREE, no_access, b"cut".to_vec()).unwrap();
    assert!(read(&ctx, &id).access("0").is_err());

    let page = put_on(&ctx, TREE, whole, b"page".to_vec()).unwrap();
    let count = crate::page::Count {
        entries: 5,
        folders: 1,
    };
    let pages = BTreeMap::from([("0", crate::page::Held { id: page, count })]);
    let index = abi::encode(&(1_u8, pages));
    refused_when_cut(INDEX, &index, index.len());
    let id = put_on(&ctx, INDEX, index, b"index".to_vec()).unwrap();
    assert_eq!(read(&ctx, &id).node("3").unwrap(), Some(node(3)));
}
