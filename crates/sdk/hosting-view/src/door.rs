//! Where a halo answers this app, and which halo it is, as the host tells it.
use view::methods::{ChainDoor, HaloAt, HaloDoor};
use view::prelude::*;

/// One halo's door; `Untold` by a host that has no way to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Door {
    Untold,
    Nowhere,
    At(HaloDoor),
}

impl Door {
    pub fn halo(&self) -> Option<&[u8]> {
        match self {
            Door::At(door) => door.halo.as_deref(),
            Door::Untold | Door::Nowhere => None,
        }
    }
}

pub async fn door(host: Host, at: HaloAt) -> Result<Door, Error> {
    let hosted = host.hosted().await;
    if !hosted.is_some_and(|hosted| hosted.has(ChainDoor::KIND)) {
        return Ok(Door::Untold);
    }
    let told = host.ask::<ChainDoor>(at).await?;
    Ok(told.map_or(Door::Nowhere, Door::At))
}
