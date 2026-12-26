//! Sealed folders on this device: what is read, written, sealed, committed and closed is
//! files-sealed's, over this view's host; here, which seal a path is under and what opens it.
mod access;

pub(crate) use access::{Personal, Protection, Ready};
#[cfg(test)]
pub(crate) use files_sealed::NAME;
pub(crate) use files_sealed::{
    Named, Over, Source, beside, close, commit, crypt, index, inside, over, seal, sealed_by, state,
    waiting,
};
pub(crate) use mls_view::{enroll, enrolled, offer_key_packages, ready};
use view::prelude::Host;

pub(crate) type Held = files_sealed::Held<Host>;
pub(crate) type Slot = files_sealed::Slot<Host>;
pub(crate) type Writing<'a> = files_sealed::Opened<'a, Host>;
