//! A view as the client of sealed conversations: its ops to conversations sent and seen to land, and
//! what the network holds of one message (`held`).
use conversations_contract::{Contract, Op, PROGRAM, Resource, ask};
use error::Error;
use view::methods::{Submit, refusal};
use view::{Ended, Host};

use crate::Sent;

/// Sends an op and says what became of it: `no_block` where no block took it in time, `no_answer` where nothing came back.
pub async fn submit(host: &Host, op: Op, no_block: &str, no_answer: &str) -> Sent {
    let host = host.unfelt();
    let answer = host.ask::<Submit<Contract>>(op).await;
    match host.ended(PROGRAM, answer).await {
        Ended::Applied(_) => Sent::Taken,
        Ended::Refused(refused) => Sent::Refused(refused),
        Ended::Unsent(error) => Sent::Unknown(error),
        Ended::Lost => Sent::Unknown(Error::new("wrong_state", no_block)),
        Ended::Unknown => Sent::Unknown(Error::new(refusal::NODE_FAILED, no_answer)),
    }
}

pub async fn landed<T>(
    host: &Host,
    op: Op,
    shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
) -> Result<Option<T>, Error> {
    host.unfelt().landed::<Contract, T>(op, shown).await
}

/// A sealed conversation's message as the network holds it, none where it holds none, and the public
/// keys of who is in the conversation now, by account: one who joined since could not open that message,
/// and one who left could.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AsHeld {
    pub bytes: Option<Vec<u8>>,
    pub keys: Vec<(u64, Vec<u8>)>,
}

pub async fn held(host: Host, resource: Resource, seq: u64) -> Result<AsHeld, Error> {
    let group = ask::Group {
        resource: resource.clone(),
    };
    let Some(group) = host.query(group).await? else {
        return Ok(AsHeld::default());
    };
    let posted = ask::MlsSealed {
        resource,
        after: seq.saturating_sub(1),
        limit: 1,
    };
    let mut posted = host.query(posted).await?.into_iter();
    let mut keys: Vec<_> = (group.leaves.into_iter().flatten())
        .map(|leaf| (leaf.account, leaf.mls_signature_key.to_vec()))
        .collect();
    keys.sort();
    Ok(AsHeld {
        bytes: posted.find(|row| row.seq == seq).map(|row| row.message),
        keys,
    })
}
