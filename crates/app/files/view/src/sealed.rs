//! Sealed folders on this device: what protects a path, and what is read, written, sealed, committed
//! and closed below a seal is files-sealed's, over this view's host.
#[cfg(test)]
pub(crate) use files_sealed::NAME;
pub(crate) use files_sealed::{
    Named, Protection, Ready, Source, beside, close, commit, crypt, index, inside, seal, sealed_by,
    segments, state,
};
pub(crate) use mls_view::{enroll, ready};
use view::prelude::Host;

pub(crate) type Held = files_sealed::Held<Host>;
pub(crate) type Writing<'a> = files_sealed::Opened<'a, Host>;
