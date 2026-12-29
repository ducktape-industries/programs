//! What an upgrade does with the rows earlier builds kept: a page a run, in the walks `moves` names.
use moves::Move;

use crate::mailboxes::tell_ownership_page;

pub(crate) const MOVES: &[Move] = &[Move::new(
    "addresses told to ownership",
    tell_ownership_page,
)];
