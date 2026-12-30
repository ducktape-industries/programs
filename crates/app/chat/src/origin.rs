//! What the identity role says about who is on the network: its profiles, a page at a time, as
//! chat's views read them.
use ::program::{Error, QueryCtx};
use identity_role::{Known, Which, ask};
use store::{PageRequest, PageResponse};

use crate::Profile;

pub(crate) fn accounts(ctx: &QueryCtx, page: PageRequest) -> Result<PageResponse<Profile>, Error> {
    let which = Which::Every;
    let listed = ctx.ask_role(ask::Find { which, page })?.accounts;
    let known = listed.items.into_iter().filter_map(|known| known.read());
    Ok(PageResponse {
        height: ctx.env().height,
        items: known.filter_map(profile).collect(),
        next: listed.next,
    })
}

fn profile(known: Known) -> Option<Profile> {
    let kind = known.kind()?;
    Some(Profile {
        number: known.number,
        name: known.name,
        kind,
    })
}
