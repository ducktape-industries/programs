//! The way to an account on the screen of whichever program fills the role.
use abi::AccountNumber;

/// What is done as the reader without their yes.
pub const APPROVALS: &str = "approvals";
/// What the reader brings a person or a device in with.
pub const INVITES: &str = "invites";

pub fn account(number: AccountNumber) -> Vec<String> {
    vec![number.to_string()]
}

/// The account a way leads to, none for a way to something else.
pub fn account_at(path: &[&str]) -> Option<AccountNumber> {
    match path {
        [number] => number.parse().ok(),
        _ => None,
    }
}
