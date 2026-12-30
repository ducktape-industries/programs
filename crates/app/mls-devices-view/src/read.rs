//! What the page reads: the account's devices, this one first, and what this one's pass goes by.
use mls_client::{KeptBy, Listed, devices, kept_by};
use view::prelude::*;

/// Which key of which account this device signs with, on which network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Seat {
    pub(crate) chain: String,
    pub(crate) signer: Vec<u8>,
    pub(crate) account: u64,
}

impl Seat {
    pub(crate) fn of(session: &Session) -> Option<Seat> {
        let signer = design::unhex(&session.signer).filter(|signer| !signer.is_empty())?;
        Some(Seat {
            chain: session.chain_id.clone(),
            signer,
            account: session.account?,
        })
    }
}

pub(crate) async fn account(host: Host, of: Seat) -> Result<(KeptBy, Vec<Listed>), Error> {
    let by = kept_by(&host, of.account, &of.signer).await?;
    let mut listed = devices(&host, of.account, by.group()).await?;
    listed.sort_by_key(|device| device.signer != of.signer);
    Ok((by, listed))
}
