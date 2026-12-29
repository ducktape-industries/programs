//! The rows each part of this code's work is read from, followed one by one, so a quiet network starts
//! no run here: a follow names the work its rows decide, each link's its own, and work that ends
//! refused is handed again at each head until it ends well. A link's work ends so only while this
//! network's own next block brings it on, or another run is writing over the link; what waits on the
//! other end ends well, and crosspond moves one of the link's rows as an epoch opens.
use abi::role;
use abi::role::halo::FollowAsk;
use crosspond::placed;
use crosspond_contract::LinkId;
use program::awaiting::all;
use program::{Ctx, Error, invalid};

use crate::relay::Run;
use crate::{carried, hosted, relay};

pub(crate) const LINKS: u32 = 1;
pub(crate) const CARRIAGES: u32 = 2;
pub(crate) const NAMED: u32 = 3;
pub(crate) const PROGRAMS: u32 = 4;
pub(crate) const HALO: u32 = 5;
pub(crate) const FIRST_LINK: u32 = 16;

fn filling(ctx: &Ctx, role: &str) -> Result<String, Error> {
    let env = ctx.env();
    let bound = env.roles.bound(role).map_err(program::kernel::error_from)?;
    Ok(bound.clone())
}

fn of_the_network(ctx: &Ctx, node: &[u8]) -> Result<[FollowAsk; 5], Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let ask = |id, program: &str, prefixes| FollowAsk {
        id,
        program: program.to_owned(),
        prefixes,
    };
    let codes = vec![
        programs_contract::tables::PROGRAMS.prefix().into(),
        programs_contract::tables::ROLES.prefix().into(),
    ];
    let mut met = halo_contract::rows_of_running(&crosspond);
    met.push(halo_contract::tables::COORDINATORS.key());
    Ok([
        ask(LINKS, &crosspond, placed::rows_of_links()),
        ask(CARRIAGES, &crosspond, placed::rows_of_carriages(node)),
        ask(NAMED, &crosspond, placed::rows_of_halos()),
        ask(PROGRAMS, &filling(ctx, role::PROGRAMS)?, codes),
        ask(HALO, &filling(ctx, role::HALO)?, met),
    ])
}

pub(crate) async fn begin(ctx: &Ctx) -> Result<(), Error> {
    let node = hosted::placement(ctx).await?.node;
    for ask in of_the_network(ctx, &node)? {
        hosted::follow(ctx, &ask).await?;
    }
    Ok(())
}

pub(crate) async fn link(ctx: &Ctx, link: LinkId) -> Result<(), Error> {
    let numbered = u32::try_from(link).ok();
    let Some(id) = numbered.and_then(|link| link.checked_add(FIRST_LINK)) else {
        return Err(invalid(format!(
            "link {link} is past what a follow numbers"
        )));
    };
    let ask = FollowAsk {
        id,
        program: hosted::crosspond(ctx)?,
        prefixes: placed::rows_of_link(link),
    };
    hosted::follow(ctx, &ask).await
}

pub(crate) async fn moved(ctx: &Ctx, id: u32, height: u64) -> Result<(), Error> {
    match id {
        LINKS => relay::links(ctx).await,
        CARRIAGES => carried::carry(ctx).await,
        NAMED => {
            let both: [Run; 2] = [Box::pin(carried::speak(ctx)), Box::pin(relay::meet(ctx))];
            all(both).await.into_iter().collect()
        }
        PROGRAMS => {
            begin(ctx).await?;
            carried::speak(ctx).await
        }
        HALO => relay::meet(ctx).await,
        id => match id.checked_sub(FIRST_LINK) {
            Some(link) => relay::link(ctx, link.into(), height).await,
            None => Ok(()),
        },
    }
}
