//! What the connected node says of itself: how much it let go of, how far each storage has the files by its word, and the
//! room it has. Another node may have let go of more or less, so nothing one said outlives it.
use abi::open::Later;
use abi::stowed::Stowage;
use blobs_contract::{Contract as Blobs, Query as Asked, Reply};
use node_wire::storage::Ask;
use node_wire::tells;
use view::methods::{ChainStatus, Query, Tells};
use view::prelude::*;

use crate::reads::unexpected;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Here {
    pub(crate) node: Vec<u8>,
    pub(crate) stowage: Stowage,
    /// How much its disk has free, none where it was not asked or an app beside no node can't be.
    pub(crate) free: Option<u64>,
}

async fn stowage(host: &Host) -> Result<Stowage, Error> {
    match host.ask::<Query<Blobs>>(Asked::Stowage).await? {
        Reply::Stowage(stowage) => stowage.read().ok_or_else(unexpected),
        _ => Err(unexpected()),
    }
}

async fn free(host: &Host, needs_room: bool) -> Result<Option<u64>, Error> {
    if !needs_room {
        return Ok(None);
    }
    let ask = Ask {
        namespace_after: None,
        namespace_limit: 0,
        without_workspace: Later(true),
    };
    let page = host.ask::<Tells<tells::Storage>>(ask).await.ok();
    Ok(page
        .and_then(|page| page.disk)
        .map(|disk| disk.available_bytes))
}

pub(crate) async fn read(host: Host, needs_room: bool) -> Result<Here, Error> {
    let (status, stowage, free) = futures::try_join!(
        host.ask::<ChainStatus>(()),
        stowage(&host),
        free(&host, needs_room),
    )?;
    Ok(Here {
        node: status.identity,
        stowage,
        free,
    })
}
