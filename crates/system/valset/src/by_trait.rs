//! What the other programs of the network ask valset by a trait: the words of the notices it reports, and
//! for whom it asks somebody's vote, since whoever agreed ahead to that one's requests is not asked for it.
use ::program::{AccountNumber, Error, QueryCtx};
use ahead_trait::Ahead;
use notifier_trait::{Change, Drawn};

use crate::Op;
use crate::program::Valset;

impl Ahead for Valset {
    fn in_person(_: AccountNumber, op: &Op) -> bool {
        match op {
            Op::Propose { .. } | Op::Ask { .. } | Op::AskFrom { .. } => true,
            Op::Vote(motion) | Op::VoteSince { motion, .. } => crate::entrusted::vouches(motion),
            _ => false,
        }
    }

    fn asked_for(ctx: &QueryCtx, key: &str) -> Result<Option<AccountNumber>, Error> {
        crate::asked::for_whom(ctx, key)
    }
}

impl notifier_trait::Notifier for Valset {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::notices::words(ctx, change)?.map(Drawn::from))
    }
}
