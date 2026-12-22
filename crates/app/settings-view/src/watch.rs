//! What Account follows while it is open: the session, and the live heads
//! of identity, valset and ownership. Every follower says what a refusal means to it;
//! none ends on one.
use view::prelude::*;

use crate::Settings;
use identity::Identity;
use ownership::{Ownership, Party};
use valset::Valset;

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
        let accounts = identity::ask::List {
            page: identity::PageRequest::every(),
        };
        let managed = identity::ask::Managed {
            by: 0,
            page: identity::PageRequest::every(),
        };
        let narrowed = identity::ask::Narrowed {
            page: identity::PageRequest::every(),
        };
        let agreements = identity::ask::RemovalAgreements { account: 0 };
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
        let policies = ownership::ask::Policies {
            owner: owner.clone(),
            page: ownership::PageRequest::every(),
        };
        let defaults = ownership::ask::Defaults {
            owner: owner.clone(),
            page: ownership::PageRequest::every(),
        };
        let open = ownership::ask::Open {
            owner: owner.clone(),
        };
        let only_me = ownership::ask::OnlyMe { owner };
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
