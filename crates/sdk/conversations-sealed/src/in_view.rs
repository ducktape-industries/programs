//! A view as the client of sealed conversations: its ops to conversations sent and seen to land, and
//! how this device's last pass into its account ended.
use conversations_contract::{Contract, Op, PROGRAM};
use error::Error;
use view::methods::{Submit, refusal};
use view::{Ended, Host, design};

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

/// How this device's last pass into its account ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Entering {
    #[default]
    Unread,
    Within,
    /// Another device of the account has to let it in, or its person's press.
    Waiting,
    /// This app keeps no member of a sealed group.
    Unsupported,
    Refused(String),
}

impl Entering {
    /// What [`keep_account`](crate::keep_account) answered.
    pub fn of(kept: &Result<bool, Error>) -> Entering {
        match kept {
            Ok(true) => Entering::Within,
            Ok(false) => Entering::Waiting,
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => Entering::Unsupported,
            Err(refused) => Entering::Refused(design::sentence(refused)),
        }
    }

    pub fn enrolled(&self) -> bool {
        matches!(self, Entering::Within | Entering::Waiting)
    }
}
