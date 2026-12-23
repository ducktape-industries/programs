//! ci: the checks of forge repositories. It hears what happens in the repositories it is turned on
//! for, starts their workflow files, hands each job to a runner and tells forge how each check
//! stands. The README lists the modules.
mod checks;
mod description;
mod enrolment;
mod events;
mod forge;
mod keeps;
mod lines;
mod offers;
mod program;
mod queries;
mod red;
mod runs;
mod state;
mod workflow;

use ::program::{Error, QueryCtx, not_found};
pub use ci_contract::*;
pub use description::describe;
pub use program::Ci;

fn own_account(ctx: &QueryCtx) -> Result<u64, Error> {
    identity_contract::account_of(ctx, &ctx.env().program)?
        .ok_or_else(|| not_found("ci holds no account to report its checks as"))
}
