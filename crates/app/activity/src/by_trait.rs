//! What other programs' screens ask by the `activity` trait: what an account sent.
use ::program::abi::open::Open;
use ::program::{AccountNumber, Error, QueryCtx};
use store::{PageRequest, PageRows};

use crate::Sent;
use crate::program::Activity;

impl activity_trait::Activity for Activity {
    fn sent(
        ctx: &QueryCtx,
        account: AccountNumber,
        page: PageRequest,
    ) -> Result<PageRows<Open<Sent>>, Error> {
        crate::rules::sent(ctx, account, &page).map(PageRows::from)
    }
}
