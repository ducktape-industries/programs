use crate::cards::Card;
use crate::{Holder, Registration};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, QueryCtx};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Device {
    pub key: Vec<u8>,
    pub registration: Registration,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Retired {
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub sealed: [u8; 32],
}

impl From<&Card> for Device {
    fn from(card: &Card) -> Device {
        Device {
            key: card.key.clone(),
            registration: card.registration.clone(),
        }
    }
}

impl Device {
    pub fn retired(&self, ctx: &QueryCtx, account: AccountNumber) -> Retired {
        Retired {
            account,
            key: self.key.clone(),
            sealed: ctx.sha256(self.registration.sealed.as_slice()),
        }
    }

    pub fn holder(&self, network: &[u8], account: AccountNumber) -> Holder {
        Holder {
            network: network.to_vec(),
            account,
            key: self.key.clone(),
            generation: self.registration.generation,
        }
    }
}
