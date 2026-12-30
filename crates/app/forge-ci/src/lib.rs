//! ci: the checks of forge repositories. It hears what happens in the repositories it is turned on
//! for, starts their workflow files, hands each job to a runner and tells forge how each check
//! stands. The README lists the modules.
mod announced;
mod asks;
mod by_trait;
mod checks;
mod description;
mod enrolment;
mod events;
mod figures;
mod forge;
mod hearing;
mod jobs;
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
pub use description::describe;
pub use forge_ci_contract::*;
pub use program::ForgeCi;

sentence::sentences!();

fn own_account(ctx: &QueryCtx) -> Result<u64, Error> {
    identity_contract::account_of(ctx, &ctx.env().program)?
        .ok_or_else(|| not_found("forge-ci holds no account to report its checks as"))
}
