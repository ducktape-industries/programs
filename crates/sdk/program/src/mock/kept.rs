//! What a host keeps, each of it a map whose copies share what they hold alike: a checkpoint, and the
//! blobs every host of a [`MockChain`](crate::MockChain) holds, cost nothing to take, and a write
//! copies the few entries beside it, however much there is.

use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use abi::{Blob, BlobId};
use imbl::OrdMap;
use imbl::ordmap::DiffItem;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept<K: Ord, V>(OrdMap<K, V>);

pub type Rows = Kept<Vec<u8>, Vec<u8>>;

pub(crate) type Blobs = Kept<BlobId, Rc<Blob>>;

impl<K: Ord, V> Kept<K, V> {
    pub(crate) fn is(&self, other: &Kept<K, V>) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl<K: Ord + Clone, V: Clone> Kept<K, V> {
    pub fn insert(&mut self, key: K, value: impl Into<V>) -> Option<V> {
        self.0.insert(key, value.into())
    }

    pub fn retain(&mut self, mut stays: impl FnMut(&K, &V) -> bool) {
        let gone = |(key, value): (&K, &V)| (!stays(key, value)).then(|| key.clone());
        let gone: Vec<K> = self.0.iter().filter_map(gone).collect();
        for key in &gone {
            self.0.remove(key);
        }
    }
}

impl<K: Ord, V: PartialEq> Kept<K, V> {
    /// Each key `after` holds otherwise, with what it holds there: a walk of what the two hold apart.
    pub fn changed<'k>(
        &'k self,
        after: &'k Kept<K, V>,
    ) -> impl Iterator<Item = (&'k K, Option<&'k V>)> {
        self.0.diff(&after.0).map(|apart| match apart {
            DiffItem::Add(key, value) => (key, Some(value)),
            DiffItem::Update {
                new: (key, value), ..
            } => (key, Some(value)),
            DiffItem::Remove(key, _) => (key, None),
        })
    }
}

impl<K: Ord + Clone, V: Clone + PartialEq> Kept<K, V> {
    /// Adds what `other` holds, and holds as `other` does what both hold.
    pub(crate) fn take_in(&mut self, other: &Kept<K, V>) {
        if self.0.is_empty() {
            *self = other.clone();
            return;
        }
        let before = self.clone();
        for (key, theirs) in before.changed(other) {
            if let Some(value) = theirs {
                self.0.insert(key.clone(), value.clone());
            }
        }
    }
}

impl<K: Ord, V> Default for Kept<K, V> {
    fn default() -> Kept<K, V> {
        Kept(OrdMap::new())
    }
}

impl<K: Ord, V> Deref for Kept<K, V> {
    type Target = OrdMap<K, V>;

    fn deref(&self) -> &OrdMap<K, V> {
        &self.0
    }
}

impl<K: Ord, V> DerefMut for Kept<K, V> {
    fn deref_mut(&mut self) -> &mut OrdMap<K, V> {
        &mut self.0
    }
}

impl<K: Ord + Clone, V: Clone> FromIterator<(K, V)> for Kept<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Kept<K, V> {
        Kept(entries.into_iter().collect())
    }
}

impl<'k, K: Ord, V> IntoIterator for &'k Kept<K, V> {
    type Item = (&'k K, &'k V);
    type IntoIter = <&'k OrdMap<K, V> as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        (&self.0).into_iter()
    }
}
