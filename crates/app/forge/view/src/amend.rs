//! What an edit of a change sends: what its writer changed of the change they opened, and nothing
//! else. forge puts it into what stands by then.
use forge_contract::{Op, Principal, Rewrite};

use crate::state::{ChangeForm, Said};

impl ChangeForm {
    /// None where the form says what it was opened with.
    pub(crate) fn amended(&self, n: u64) -> Option<Op> {
        let began = self.began.clone().unwrap_or_default();
        let says = self.says();
        if says == began {
            return None;
        }
        let (add, remove) = (says.asked_beside(&began), began.asked_beside(&says));
        let body = (began.body != says.body).then_some(Rewrite {
            over: began.body,
            text: says.body,
        });
        Some(Op::ChangeAmend {
            repo: self.repo.clone(),
            n,
            title: (began.title != says.title).then_some(says.title),
            body,
            add,
            remove,
        })
    }
}

impl Said {
    fn asked_beside(&self, other: &Self) -> Vec<Principal> {
        let asked = self.reviewers.iter();
        asked
            .filter(|who| !other.reviewers.contains(who))
            .cloned()
            .collect()
    }
}
