//! What an op did to one of a task's own waits, as the step that records it tells it: announced at the
//! task's own address, in words any reader shows and with the account they are about.
use ::program::AccountNumber;

use crate::{Happened, PROGRAM};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dealt {
    /// Kept still until this account speaks.
    Held(AccountNumber),
    /// Taken off this account's list, unanswered.
    Cleared(AccountNumber),
}

const HELD: &str = "held";
const CLEARED: &str = "cleared";

impl Dealt {
    pub fn happened(self, address: String) -> Happened {
        let (kind, account, text) = match self {
            Dealt::Held(account) => (
                HELD,
                account,
                format!("keeps it still until account {account} speaks"),
            ),
            Dealt::Cleared(account) => (
                CLEARED,
                account,
                format!("took it off the list of account {account}, unanswered"),
            ),
        };
        Happened::Announced {
            address,
            kind: kind.to_owned(),
            text,
            settles: false,
            asks: false,
            event: abi::encode(&account),
        }
    }

    pub fn of(happened: &Happened) -> Option<Self> {
        let Happened::Announced {
            address,
            kind,
            event,
            ..
        } = happened
        else {
            return None;
        };
        let (program, _) = ducklink::parts(address)?;
        let account = (program == PROGRAM)
            .then(|| abi::decode(event).ok())
            .flatten()?;
        match kind.as_str() {
            HELD => Some(Dealt::Held(account)),
            CLEARED => Some(Dealt::Cleared(account)),
            _ => None,
        }
    }
}

#[test]
fn what_was_done_to_a_wait_is_read_back_from_its_own_step_alone() {
    let own = "@ducktape-industries/task/1638";
    for dealt in [Dealt::Held(15), Dealt::Cleared(15)] {
        assert_eq!(Dealt::of(&dealt.happened(own.into())), Some(dealt));
        let elsewhere = dealt.happened("@ducktape-industries/forge/programs/change/1".into());
        assert_eq!(Dealt::of(&elsewhere), None);
    }
}
