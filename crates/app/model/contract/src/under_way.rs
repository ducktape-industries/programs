//! A call one account answers now, for whoever watches the accounts work.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Registered;

/// `asker` is the account the call was asked for, an agent most often; null where its program named none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CallUnderWay {
    pub call: u64,
    pub account: Registered,
    pub asker: Option<u64>,
}
