//! The room two accounts talk in alone, by its id: one there is for each two, so whoever knows them both
//! names it without asking, open or not.
use abi::AccountNumber;
use crosspond_trait::LinkId;
use identity_role::{Kind, Known};

/// The room of two accounts of this network.
pub fn between(one: AccountNumber, other: AccountNumber) -> String {
    format!("dm-{}-{}", one.min(other), one.max(other))
}

/// The two accounts of this network a direct room is between.
pub fn peers(room: &str) -> Option<(AccountNumber, AccountNumber)> {
    let (one, other) = room.strip_prefix("dm-")?.split_once('-')?;
    Some((one.parse().ok()?, other.parse().ok()?))
}

/// The other one of the two, where `account` is among them.
pub fn peer_of(room: &str, account: AccountNumber) -> Option<AccountNumber> {
    let (one, other) = peers(room)?;
    match account {
        account if account == one => Some(other),
        account if account == other => Some(one),
        _ => None,
    }
}

/// The room of `account` here and `theirs`, an account of the network at the other end of `link`.
pub fn across(account: AccountNumber, theirs: AccountNumber, link: LinkId) -> String {
    format!("dm-{account}-{theirs}@{link}")
}

/// Whom a direct room with another network is between: the account here, the link, and theirs there.
pub fn peers_across(room: &str) -> Option<(AccountNumber, LinkId, AccountNumber)> {
    let (account, there) = room.strip_prefix("dm-")?.split_once('-')?;
    let (theirs, link) = there.split_once('@')?;
    let account = account.parse().ok()?;
    let theirs = theirs.parse().ok()?;
    let link = link.parse().ok()?;
    let is_canonical = across(account, theirs, link) == room;
    is_canonical.then_some((account, link, theirs))
}

/// Whether `mine` is offered a room alone with `other`: somebody else, a person or an agent, and
/// one whose account still stands.
pub fn offers(mine: AccountNumber, other: &Known) -> bool {
    other.number != mine && !other.revoked() && other.is_somebody()
}

/// The room `mine` and `other` talk in alone, wherever they are.
pub fn with(mine: AccountNumber, other: &Known) -> String {
    match other.kind() {
        Some(Kind::Foreign { link, account }) => across(mine, account, link),
        Some(Kind::User | Kind::Program { .. } | Kind::System(_)) | None => {
            between(mine, other.number)
        }
    }
}

pub fn is_direct(room: &str) -> bool {
    peers(room).is_some() || peers_across(room).is_some()
}
