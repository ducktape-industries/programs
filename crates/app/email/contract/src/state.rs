//! The addresses that are open, each a row that ownership knows by its key: who decides about an address
//! is ownership's to say.
use store::{Kind, Map, Owned};

use crate::MailboxId;

/// What ownership calls an address.
pub struct Address;

impl Kind for Address {
    const KIND: &'static str = "email.address";
}

/// Each open address and its mailbox. Whoever decides about one writes its row, and ownership judges that write.
/// An address that appeared under an ending has no owner on record: the ending's decides.
pub const ADDRESSES: Map<String, Owned<MailboxId, Address>> = Map::new("a/");

/// The key ownership knows an address by.
pub fn address_key(address: &str) -> Vec<u8> {
    ADDRESSES.key(&address.to_owned())
}
