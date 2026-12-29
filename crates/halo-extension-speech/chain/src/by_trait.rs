//! What the other programs of the network ask speech by a trait: the words of the notices it reports.
use ::program::{Error, QueryCtx};
use notifier_trait::{Change, Drawn};

use crate::program::Speech;

impl notifier_trait::Notifier for Speech {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::told::words(ctx, change)?.map(Drawn::from))
    }
}
