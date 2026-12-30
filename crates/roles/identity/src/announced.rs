//! What whoever fills the role announces at an account, for whoever subscribes to it.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Standing;

pub const USER_CREATED_KIND: &str = "user-created";

/// The event of a `user-created` activity: the account a person of this network made.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UserCreated {
    pub account: AccountNumber,
}

impl Standing {
    /// The kind of activity announced at an account as it comes to stand so.
    pub fn kind(self) -> &'static str {
        match self {
            Standing::Active => "resumed",
            Standing::Suspended => "suspended",
            Standing::Revoked => "revoked",
        }
    }
}

/// The event of such an activity: whose standing moved, and to what.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct StandingMoved {
    pub account: AccountNumber,
    pub now: Standing,
}

/// The kind of activity announced at a program account as another account comes to manage it.
pub const HANDED_OVER_KIND: &str = "handed-over";

/// The event of a `handed-over` activity: the account, and who manages it now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HandedOver {
    pub account: AccountNumber,
    pub manager: AccountNumber,
}

/// The kind of activity announced at an account each time one more key comes to act as it. The one
/// a person comes with is said by `user-created`.
pub const KEY_CAME_KIND: &str = "key-came";

/// The event of a `key-came` activity.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyCame {
    pub account: AccountNumber,
}

/// The kind of activity announced at an account each time a key is gone from it, as `departures`
/// counts them (`Known`).
pub const KEY_GONE_KIND: &str = "key-gone";

/// The event of a `key-gone` activity.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyGone {
    pub account: AccountNumber,
}
