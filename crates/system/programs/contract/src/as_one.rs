//! Which of the changes that wait need each other, so that no order lets each find the new code it
//! needs.
use std::collections::{BTreeMap, BTreeSet};

/// What each of `needs` rests on, through as many others as lie between.
pub fn all_needed<K: Ord + Clone>(needs: &BTreeMap<K, BTreeSet<K>>) -> BTreeMap<K, BTreeSet<K>> {
    let of = |one: &K| needs.get(one).into_iter().flatten().cloned();
    let every = |one: &K| {
        let mut every = BTreeSet::new();
        let mut next: Vec<K> = of(one).collect();
        while let Some(need) = next.pop() {
            if every.insert(need.clone()) {
                next.extend(of(&need));
            }
        }
        (one.clone(), every)
    };
    needs.keys().map(every).collect()
}

/// The sets of those that each need all the others of their set. One that needs a set without the
/// set needing it is in none.
pub fn needing_each_other<K: Ord + Clone>(needs: &BTreeMap<K, BTreeSet<K>>) -> Vec<BTreeSet<K>> {
    let every = all_needed(needs);
    let mut sets = BTreeSet::new();
    for (one, its) in &every {
        let needs_it = |other: &&K| every.get(*other).is_some_and(|its| its.contains(one));
        let set: BTreeSet<K> = its.iter().filter(needs_it).cloned().collect();
        if set.len() > 1 {
            sets.insert(set);
        }
    }
    sets.into_iter().collect()
}

#[cfg(test)]
mod tests {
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
}
