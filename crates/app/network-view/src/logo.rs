//! Whether this network has a logo, none where no program keeps one.
use profile_trait::{LOGO, NAME, ask};
use view::prelude::*;

pub async fn read(host: Host) -> Result<Option<bool>, Error> {
    if host.seated(NAME).await?.is_none() {
        return Ok(None);
    }
    let names = vec![LOGO.to_owned()];
    let entries = host.query(ask::Entries { names }).await?;
    Ok(Some(entries.into_iter().flatten().next().is_some()))
}
