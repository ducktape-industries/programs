//! Which of the changes that wait need each other, so that no order lets each find the new code it
//! needs.
use std::collections::{BTreeMap, BTreeSet};

type Needs<K> = BTreeMap<K, BTreeSet<K>>;

pub fn sets_in_need<K: Ord + Clone>(needs: &Needs<K>) -> Vec<BTreeSet<K>> {
    let mut needed_by: BTreeMap<&K, Vec<&K>> = BTreeMap::new();
    for (one, its) in needs {
        for need in its {
            needed_by.entry(need).or_default().push(one);
        }
    }
    let mut placed = BTreeSet::new();
    let mut sets = Vec::new();
    for last in each_after_what_it_needs(needs).into_iter().rev() {
        let mut set = BTreeSet::new();
        let mut next = vec![last];
        while let Some(one) = next.pop() {
            if placed.insert(one) {
                set.insert(one.clone());
                next.extend(needed_by.get(one).into_iter().flatten());
            }
        }
        if !set.is_empty() {
            sets.push(set);
        }
    }
    sets
}

fn each_after_what_it_needs<K: Ord>(needs: &Needs<K>) -> Vec<&K> {
    let of = |one: &K| needs.get(one).into_iter().flatten();
    let mut met = BTreeSet::new();
    let mut done = Vec::new();
    for first in needs.keys() {
        if !met.insert(first) {
            continue;
        }
        let mut open = vec![(first, of(first))];
        while let Some((one, its)) = open.last_mut() {
            match its.find(|need| met.insert(*need)) {
                Some(need) => open.push((need, of(need))),
                None => {
                    done.push(*one);
                    open.pop();
                }
            }
        }
    }
    done
}

pub fn needing_each_other<K: Ord + Clone>(needs: &Needs<K>) -> Vec<BTreeSet<K>> {
    let mut sets = sets_in_need(needs);
    sets.retain(|set| set.len() > 1);
    sets.sort();
    sets
}

#[cfg(test)]
mod tests;
