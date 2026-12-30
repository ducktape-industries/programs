//! What other programs of the network ask email by a trait: the words of the notices it reports.
use ::program::{Error, QueryCtx};
use notifier_trait::{Change, Drawn, Notifier};

use crate::notices;
use crate::program::Email;

impl Notifier for Email {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        notices::drawn(ctx, change)
    }
}
