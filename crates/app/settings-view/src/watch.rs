//! What Account follows while it is open: the session, and the live heads
//! of identity, valset and ownership. Every follower says what a refusal means to it;
//! none ends on one.
use view::prelude::*;

use crate::Settings;
use identity_contract::Contract as Identity;
use ownership_contract::{Contract as Ownership, Party};
use valset_contract::Contract as Valset;

impl Settings {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => {
                *view.account = Loadable::Failed(refusal);
                cx.notify();
            }
        })
        .detach();
        let accounts = identity_contract::ask::List {
            page: identity_contract::PageRequest::every(),
        };
        let managed = identity_contract::ask::Managed {
            by: 0,
            page: identity_contract::PageRequest::every(),
        };
        let narrowed = identity_contract::ask::Narrowed {
            page: identity_contract::PageRequest::every(),
        };
        let agreements = identity_contract::ask::RemovalAgreements { account: 0 };
        cx.follow_reads::<Identity>(
            &[&accounts, &managed, &narrowed, &agreements],
            |view, head, cx| match head {
                Ok(_) => view.refresh_account(cx),
                Err(refusal) => cx.log_refused("identity's live heads", &refusal),
            },
        )
        .detach();
        cx.follow::<Changes<Valset>>((), |view, head, cx| match head {
            Ok(_) => view.refresh_account(cx),
            Err(refusal) => cx.log_refused("valset's live heads", &refusal),
        })
        .detach();
        let owner = Party::Vote;
        let policies = ownership_contract::ask::Policies {
            owner: owner.clone(),
            page: ownership_contract::PageRequest::every(),
        };
        let defaults = ownership_contract::ask::Defaults {
            owner: owner.clone(),
            page: ownership_contract::PageRequest::every(),
        };
        let open = ownership_contract::ask::Open {
            owner: owner.clone(),
        };
        let only_me = ownership_contract::ask::OnlyMe { owner };
        cx.follow_reads::<Ownership>(
            &[&policies, &defaults, &open, &only_me],
            |view, head, cx| match head {
                Ok(change) => view.ownership_moved(change, cx),
                Err(refusal) => cx.log_refused("ownership's live heads", &refusal),
            },
        )
        .detach();
    }
}
