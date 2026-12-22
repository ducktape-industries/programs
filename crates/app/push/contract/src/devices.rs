use crate::Key;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, QueryCtx};
use store::Map;

pub const DEVICES: Map<(AccountNumber, Vec<u8>), Registration> = Map::new("devices/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Registration {
    pub generation: u64,
    pub sender: Key,
    pub order: u64,
    pub sealed: Vec<u8>,
}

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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Contact {
    pub recipient: Key,
    pub token: Vec<u8>,
    pub same_address: [u8; 32],
}

#[derive(BorshSerialize, BorshDeserialize)]
pub struct Enrollment {
    pub network: Vec<u8>,
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub generation: u64,
    pub sender: Key,
    pub contact: Contact,
}

impl Enrollment {
    pub fn seal(
        &self,
        program: &str,
        random: &delivery::Seeds,
    ) -> Result<Vec<u8>, delivery::Refused> {
        let recipient = delivery::node_recipient(&self.sender)?;
        let letter = abi::encode(&(program.to_owned(), abi::encode(self)));
        delivery::seal(recipient, random, &letter)
    }
}

#[derive(BorshSerialize, BorshDeserialize)]
pub struct Locator {
    network: Vec<u8>,
    pub account: AccountNumber,
    pub device: Vec<u8>,
    pub generation: u64,
    change: u64,
}

impl Locator {
    pub fn open(
        pending: delivery::Pending,
        sealed: &[u8],
        network: &[u8],
        account: AccountNumber,
        key: &[u8],
        generation: u64,
    ) -> Option<u64> {
        let bytes = pending.accept(sealed).ok()?;
        let letter: Self = abi::decode(&bytes).ok()?;
        let matches = letter.network == network
            && letter.account == account
            && letter.device == key
            && letter.generation == generation;
        matches.then_some(letter.change)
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

    pub fn locator(&self, network: &[u8], account: AccountNumber, change: u64) -> Vec<u8> {
        abi::encode(&Locator {
            network: network.to_vec(),
            account,
            device: self.key.clone(),
            generation: self.registration.generation,
            change,
        })
    }

    pub fn contact(
        &self,
        network: &[u8],
        account: AccountNumber,
        opened: &[u8],
    ) -> Option<Contact> {
        let letter: Enrollment = abi::decode(opened).ok()?;
        let matches = letter.network == network
            && letter.account == account
            && letter.key == self.key
            && letter.generation == self.registration.generation
            && letter.sender == self.registration.sender;
        matches.then_some(letter.contact)
    }
}
