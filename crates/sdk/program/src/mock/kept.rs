//! What a host keeps, shared until someone writes it: a checkpoint, and the blobs every host of a
//! [`MockChain`](crate::MockChain) holds alike, cost nothing to take, however much there is.

use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use abi::{Blob, BlobId};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept<T>(Rc<T>);

pub(crate) type Blobs = Kept<BTreeMap<BlobId, Kept<Blob>>>;

impl<T> Kept<T> {
    pub(crate) fn is(&self, other: &Kept<T>) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Blobs {
    pub fn insert(&mut self, id: BlobId, blob: impl Into<Kept<Blob>>) -> Option<Kept<Blob>> {
        (**self).insert(id, blob.into())
    }
}

impl<T> Deref for Kept<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Kept<T> {
    fn deref_mut(&mut self) -> &mut T {
        Rc::make_mut(&mut self.0)
    }
}

impl<T> From<T> for Kept<T> {
    fn from(kept: T) -> Kept<T> {
        Kept(Rc::new(kept))
    }
}

impl<'k, T> IntoIterator for &'k Kept<T>
where
    &'k T: IntoIterator,
{
    type Item = <&'k T as IntoIterator>::Item;
    type IntoIter = <&'k T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        (**self).into_iter()
    }
}
