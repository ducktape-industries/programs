//! Every table secrets keeps: each owner's secrets, owned rows keyed by (owner, name), and the
//! offers an owner made of a secret, kept both ways so either side lists them in pages.
use store::{Kind, Map, Owned, Set};

use crate::{AccountNumber, SecretRow};

pub struct SecretOwned;

impl Kind for SecretOwned {
    const KIND: &'static str = "secrets.secret";
}

pub type Name = (AccountNumber, String);

pub const SECRETS: Map<Name, Owned<SecretRow, SecretOwned>> = Map::new("s/");
pub const OFFERS_OF_SECRET: Set<(AccountNumber, String, AccountNumber)> = Set::new("o/");
pub const OFFERS_TO_ACCOUNT: Set<(AccountNumber, AccountNumber, String)> = Set::new("t/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    SECRETS.table(),
    OFFERS_OF_SECRET.table(),
    OFFERS_TO_ACCOUNT.table(),
];
