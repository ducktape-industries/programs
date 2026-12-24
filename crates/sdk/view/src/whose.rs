//! Whose words, writes and refusals a view holds: the network and the last account seated on it. A
//! session with no account is nobody else, so what is held waits for its account (README, Who is
//! reading).
use serde::{Deserialize, Serialize};

use crate::methods::Session;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Whose {
    chain_id: String,
    account: Option<u64>,
}

impl Whose {
    pub fn account(&self) -> Option<u64> {
        self.account
    }

    /// Takes the session told, and says whether somebody else is here than the one whose things the
    /// view holds: another account, or another network.
    pub fn changes(&mut self, session: &Session) -> bool {
        let another_network = !self.chain_id.is_empty() && self.chain_id != session.chain_id;
        let another_account = self.account.is_some() && session.account.is_some();
        let another_account = another_account && self.account != session.account;
        let somebody_else = another_network || another_account;
        self.account = match another_network {
            true => session.account,
            false => session.account.or(self.account),
        };
        self.chain_id.clone_from(&session.chain_id);
        somebody_else
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(chain_id: &str, account: Option<u64>) -> Session {
        Session {
            chain_id: chain_id.into(),
            account,
            ..Session::default()
        }
    }

    #[test]
    fn no_account_is_nobody_else_and_what_is_held_waits_for_its_account() {
        let mut whose = Whose::default();
        assert!(!whose.changes(&told("lab#1", None)));
        assert!(!whose.changes(&told("lab#1", Some(7))));
        assert!(!whose.changes(&told("lab#1", None)));
        assert_eq!(whose.account(), Some(7));
        assert!(!whose.changes(&told("lab#1", Some(7))));
    }

    #[test]
    fn another_account_is_somebody_else_whether_or_not_none_was_told_between() {
        for none_between in [false, true] {
            let mut whose = Whose::default();
            whose.changes(&told("lab#1", Some(7)));
            if none_between {
                whose.changes(&told("lab#1", None));
            }
            assert!(whose.changes(&told("lab#1", Some(8))));
            assert_eq!(whose.account(), Some(8));
        }
    }

    #[test]
    fn what_a_snapshot_brings_back_is_still_its_accounts() {
        let mut whose = Whose::default();
        whose.changes(&told("lab#1", Some(7)));
        let snapshot = serde_json::to_vec(&whose).unwrap();
        let mut brought: Whose = serde_json::from_slice(&snapshot).unwrap();
        assert!(!brought.changes(&told("lab#1", None)));
        assert!(brought.changes(&told("lab#1", Some(8))));
    }

    #[test]
    fn another_network_is_somebody_else_even_with_no_account_told_yet() {
        let mut whose = Whose::default();
        whose.changes(&told("lab#1", Some(7)));
        assert!(whose.changes(&told("lab#2", None)));
        assert_eq!(whose.account(), None);
        assert!(!whose.changes(&told("lab#2", Some(7))));
    }
}
