//! A folder read and changed on its bytes is the folder its two maps would be: whatever is put in it,
//! changed or taken out, its blob is theirs to the byte, and each name reads as theirs does.
use super::*;
use crate::folder::Folder;
use crate::objects::{Access, Tree};

const READ: BlobId = BlobId::Sha256([0; 32]);

fn read(bytes: Vec<u8>) -> Folder {
    Folder::read(&READ, bytes).unwrap()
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

#[test]
fn a_folder_changed_on_its_bytes_is_the_folder_its_maps_would_be() {
    let mut turns = Turns(7);
    let mut tree = Tree::default();
    let mut folder = Folder::default();
    assert_eq!(folder.bytes(), abi::encode(&tree));
    for _ in 0..300 {
        let mut entries = BTreeMap::new();
        let mut accesses = BTreeMap::new();
        for _ in 0..turns.below(6) {
            let name = format!("{}", turns.below(60));
            let now = (turns.below(3) > 0).then(|| node(turns.below(200)));
            let made = (turns.below(3) > 0).then(|| access(turns.below(200)));
            match now.clone() {
                Some(node) => tree.entries.insert(name.clone(), node),
                None => tree.entries.remove(&name),
            };
            match made.clone() {
                Some(access) => tree.access.insert(name.clone(), access),
                None => tree.access.remove(&name),
            };
            entries.insert(name.clone(), now);
            accesses.insert(name, made);
        }
        let (bytes, count) = folder.with(&entries, &accesses).unwrap();
        assert_eq!(bytes, abi::encode(&tree));
        assert_eq!(count, tree.entries.len() as u64);
        folder = read(bytes);
    }
    assert!(tree.entries.len() > 20);
    let nodes: Vec<(String, Node)> = folder
        .nodes()
        .map(|entry| entry.map(|(name, node)| (name.to_owned(), node)).unwrap())
        .collect();
    assert_eq!(nodes, tree.entries.clone().into_iter().collect::<Vec<_>>());
    for n in 0..61 {
        let name = n.to_string();
        assert_eq!(
            folder.node(&name).unwrap(),
            tree.entries.get(&name).cloned()
        );
        assert_eq!(
            folder.access(&name).unwrap(),
            tree.access.get(&name).cloned()
        );
        let names = |found: crate::folder::Nodes| -> Vec<String> {
            found.map(|entry| entry.unwrap().0.to_owned()).collect()
        };
        let from = tree.entries.range(name.clone()..).map(|(name, _)| name);
        assert_eq!(
            names(folder.nodes_from(&name)),
            from.clone().cloned().collect::<Vec<_>>()
        );
        let after = from.filter(|held| **held != name).cloned();
        assert_eq!(names(folder.nodes_after(&name)), after.collect::<Vec<_>>());
    }
}

#[test]
fn a_folder_whose_bytes_end_early_is_refused_and_never_read_as_a_shorter_one() {
    let held = Tree {
        entries: (0..5).map(|n| (n.to_string(), node(n))).collect(),
        access: BTreeMap::new(),
    };
    let whole = abi::encode(&held);
    let entries_end = whole.len() - 4;
    for cut in 0..entries_end {
        let bytes = whole[..cut].to_vec();
        assert!(Folder::read(&READ, bytes).is_err(), "cut at {cut}");
    }
    assert!(read(whole[..entries_end].to_vec()).access("0").is_err());
}
