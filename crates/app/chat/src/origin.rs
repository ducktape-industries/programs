//! What the identity role says about who is on the network: its profiles, a page at a time, as
//! chat's views read them.
use ::program::{Error, QueryCtx, invalid, unexpected_reply};
use identity_contract as role;
use store::{PageRequest, PageResponse};

use crate::Profile;

pub(crate) fn accounts(ctx: &QueryCtx, page: PageRequest) -> Result<PageResponse<Profile>, Error> {
    let after = page
        .after
        .as_deref()
        .map(|bytes| <[u8; 8]>::try_from(bytes).map(u64::from_be_bytes))
        .transpose()
        .map_err(|_| invalid("an account cursor is an account number: use the next account number returned by the listing"))?;
    let profiles = role::Query::Profiles {
        after,
        limit: page.limit() as u32,
    };
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let role::Reply::Profiles { profiles, next } =
        ctx.query::<role::Query, role::Reply>(identity, &profiles)?
    else {
        return Err(unexpected_reply(identity, "Profiles", &"another reply"));
    };
    Ok(PageResponse {
        height: ctx.env().height,
        items: profiles,
        next: next.map(|number| number.to_be_bytes().to_vec()),
    })
}
