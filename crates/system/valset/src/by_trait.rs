//! What the other programs of the network ask valset by a trait: the words of the notices it reports.
use ::program::{Error, QueryCtx};
use notifier_trait::{Change, Drawn};

use crate::program::Valset;

impl notifier_trait::Notifier for Valset {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::notices::words(ctx, change)?.map(Drawn::from))
    }
}
