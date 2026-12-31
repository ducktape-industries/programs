//! A view as the client of sealed conversations: its ops to conversations sent and seen to land, and
//! what the network holds of one message (`held`).
use conversations_contract::{Contract, Op, PROGRAM, Resource, ask};
use error::Error;
use mls_view::fault;
use view::methods::{BulkStep, Bulked, Submit, refusal};
use view::{Ended, Host, bulk};

use crate::{Sent, Unlanded};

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

/// Sends ops kept all or none and waits until what they do shows: none where no block took them in time.
/// Where nothing says what became of them, what shows is looked at once, and `no_answer` is said if it is
/// not there.
pub async fn landed<T>(
    host: &Host,
    ops: Vec<Op>,
    no_answer: &str,
    mut shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
) -> Result<Option<T>, Unlanded> {
    let host = host.unfelt();
    let step = |op| {
        Ok::<_, Error>(BulkStep {
            target: PROGRAM.to_owned(),
            body: borsh::to_vec(op).map_err(fault)?,
            fills: Vec::new(),
        })
    };
    let steps = ops.iter().map(step).collect::<Result<_, _>>();
    let answer = bulk::send(&host, steps.map_err(Unlanded::Refused)?).await;
    let until = match &answer {
        Ok(Bulked::Applied { until, .. }) => *until,
        _ => 0,
    };
    let shows = match host.ended(PROGRAM, answer.map(Bulked::submitted)).await {
        Ended::Applied(_) => host.landed_by(PROGRAM, until, shown).await,
        Ended::Refused(refusal) | Ended::Unsent(refusal) => return Err(Unlanded::Refused(refusal)),
        Ended::Lost => return Ok(None),
        Ended::Unknown => shown().await,
    };
    match shows {
        Ok(Some(there)) => Ok(Some(there)),
        _ => Err(Unlanded::Unanswered(Error::new(
            refusal::NODE_FAILED,
            no_answer,
        ))),
    }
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
