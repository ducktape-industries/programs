//! Which changes land together, including a vote where each names all the rest.
use std::cell::Cell;

use super::*;

fn sets(needs: &[(&'static str, &[&'static str])]) -> Vec<Vec<&'static str>> {
    let needs = needs.iter();
    let needs = needs.map(|(one, needs)| (*one, needs.iter().copied().collect()));
    let sets = needing_each_other(&needs.collect());
    sets.into_iter()
        .map(|set| set.into_iter().collect())
        .collect()
}

#[test]
fn those_that_need_each_other_are_one_set_and_what_only_needs_them_is_in_none() {
    let found = sets(&[
        ("chat", &["identity"]),
        ("files", &["pages"]),
        ("forge", &["forge-ci"]),
        ("forge-ci", &["compute", "forge"]),
        ("identity", &[]),
        ("pages", &["tree"]),
        ("reader", &["forge"]),
        ("tree", &["files"]),
    ]);
    assert_eq!(
        found,
        [vec!["files", "pages", "tree"], vec!["forge", "forge-ci"]]
    );
}

#[test]
fn a_need_nobody_brings_and_one_alone_make_no_set() {
    assert!(sets(&[("forge", &["forge-ci"]), ("chat", &["chat"])]).is_empty());
}

#[test]
fn two_rings_that_share_one_are_one_set_and_a_path_between_two_joins_none() {
    let found = sets(&[
        ("chat", &["files", "forge"]),
        ("files", &["chat"]),
        ("forge", &["chat"]),
        ("halo", &["identity"]),
        ("identity", &["halo", "chat"]),
    ]);
    assert_eq!(
        found,
        [vec!["chat", "files", "forge"], vec!["halo", "identity"]]
    );
}

#[test]
fn everyone_is_in_one_set_and_whoever_nobody_needs_back_alone() {
    let needs = BTreeMap::from([
        ("chat", BTreeSet::from(["files", "identity"])),
        ("files", BTreeSet::from(["chat"])),
    ]);
    let mut found = sets_in_need(&needs);
    found.sort();
    let expected = [vec!["chat", "files"], vec!["identity"]];
    let expected = expected.map(|set| set.into_iter().collect::<BTreeSet<_>>());
    assert_eq!(found, expected);
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Name(usize);

thread_local!(static COPIES: Cell<usize> = const { Cell::new(0) });

impl Clone for Name {
    fn clone(&self) -> Self {
        COPIES.set(COPIES.get() + 1);
        Name(self.0)
    }
}

#[test]
fn a_hundred_that_need_each_other_copy_each_name_only_into_its_set() {
    let names = || (0..100).map(Name);
    let needs = names().map(|one| (one, names().collect())).collect();
    COPIES.set(0);
    let sets = needing_each_other(&needs);
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].len(), 100);
    assert_eq!(COPIES.get(), 100);
}
