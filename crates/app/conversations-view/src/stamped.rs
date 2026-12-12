//! A value whose stamp moves each time it is reached mutably, so whoever kept
//! something derived from it knows it is unchanged by comparing stamps.
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);

pub(crate) fn fresh_stamp() -> u64 {
    NEXT_STAMP.fetch_add(1, Ordering::Relaxed)
}

pub(crate) struct Stamped<T> {
    stamp: u64,
    value: T,
}

impl<T> Stamped<T> {
    pub(crate) fn stamp(&self) -> u64 {
        self.stamp
    }

    pub(crate) fn into_inner(self) -> T {
        self.value
    }
}

impl<T> From<T> for Stamped<T> {
    fn from(value: T) -> Self {
        Self {
            stamp: fresh_stamp(),
            value,
        }
    }
}

impl<T: Default> Default for Stamped<T> {
    fn default() -> Self {
        T::default().into()
    }
}

impl<T: Clone> Clone for Stamped<T> {
    fn clone(&self) -> Self {
        Self {
            stamp: self.stamp,
            value: self.value.clone(),
        }
    }
}

impl<T> Deref for Stamped<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Stamped<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.stamp = fresh_stamp();
        &mut self.value
    }
}

impl<T: PartialEq> PartialEq for Stamped<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Stamped<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.value.fmt(f)
    }
}

impl<T: Serialize> Serialize for Stamped<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value.serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Stamped<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Self::from)
    }
}

impl<'a, T> IntoIterator for &'a Stamped<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        (&self.value).into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::Stamped;

    #[test]
    fn a_mutable_reach_moves_the_stamp_and_a_read_or_a_clone_keeps_it() {
        let mut rows: Stamped<Vec<u32>> = vec![1, 2].into();
        let first = rows.stamp();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows.clone().stamp(), first, "a clone holds the same rows");
        rows.push(3);
        assert_ne!(rows.stamp(), first, "a push reached them mutably");
        let other: Stamped<Vec<u32>> = vec![1, 2, 3].into();
        assert_ne!(
            other.stamp(),
            rows.stamp(),
            "every value starts on its own stamp"
        );
    }
}
