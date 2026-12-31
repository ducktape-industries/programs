//! A view as the client of sealed conversations: its ops to conversations sent and seen to land.
use conversations_contract::{Contract, Op, PROGRAM};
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
