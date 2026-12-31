//! What the other programs of the network ask forge by a trait: the words of the notices it reports,
//! its changes as things people talk at, how the commits it holds stand to each other, and which of its
//! answers are worth following.
use ::program::{Error, ExecCtx, Principal, QueryCtx};
use figures_trait::{Figures, Own};
use forge_trait::Lineage;
use notifier_trait::{Change, Drawn};
use resource_trait::{Access, Described, Resources, To, What};

use crate::program::Forge;

impl forge_trait::Forge for Forge {
    fn lineage(ctx: &QueryCtx, repos: &[String], live: &str, next: &str) -> Result<Lineage, Error> {
        crate::reads::lineage(ctx, &crate::state::load_bounds(ctx)?, repos, live, next)
    }
}

impl Figures for Forge {
    fn figures() -> Vec<Own> {
        crate::figures::own()
    }
}

impl notifier_trait::Notifier for Forge {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::told::words(ctx, change)?.map(Drawn::from))
    }
}

impl Resources for Forge {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        crate::conversation::access(ctx, kind, id)
    }

    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        to: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        crate::conversation::admits(ctx, kind, id, to, who)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        crate::conversation::describe(ctx, what)
    }

    fn changed_hands(ctx: &ExecCtx, key: &[u8]) -> Result<(), Error> {
        crate::listing::changed_hands(ctx, key)
    }
}
