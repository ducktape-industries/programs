//! The account of a conversation, in a header of its own. An answer names in it the one that gave the
//! answer. An ask names in it the one that still holds the conversation as it was last sent, and goes
//! there while that one has room. It is for who answers the ask, and never goes on to a provider.
pub const ACCOUNT: &str = "x-harness-account";

pub fn account(headers: &[(String, String)]) -> Option<&str> {
    let named = |(name, _): &&(String, String)| name.eq_ignore_ascii_case(ACCOUNT);
    let (_, account) = headers.iter().find(named)?;
    Some(account)
        .filter(|account| !account.is_empty())
        .map(String::as_str)
}
