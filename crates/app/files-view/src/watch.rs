//! What Files follows while it is open: the session (who reads, on which chain), the links opened
//! into it, and every block that wrote to `files`, ownership or identity. Every follower says what
//! a refusal means to it; none ends on one.
use files_contract::tables::{CHAIN, GROUPS, WELCOMES};
use identity_contract::Contract as Identity;
use view::prelude::*;

use crate::Files;

impl Files {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.open_link(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        view::Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| view.return_to(place, cx),
        );
        let stat = files_contract::ask::Stat {
            path: String::new(),
            at: None,
        };
        let history = files_contract::ask::History {
            page: files_contract::PageRequest::every(),
        };
        let guarded = files_contract::ask::Guarded {
            path: String::new(),
        };
        let personal = files_contract::ask::PersonalOf { account: 0 };
        cx.follow_reads::<files_contract::Contract>(
            &[
                &stat, &history, &guarded, &personal, &CHAIN, &GROUPS, &WELCOMES,
            ],
            |view, change, cx| match change {
                Ok(_) => view.read_all(cx),
                Err(refusal) => cx.log_refused("files' live heads", &refusal),
            },
        )
        .detach();
        policy_view::item::follow(cx, |view, change, cx| match change {
            Ok(change) => view.ownership_moved(change, cx),
            Err(refusal) => cx.log_refused("ownership's live heads", &refusal),
        })
        .detach();
        let accounts = identity_contract::ask::List {
            page: identity_contract::PageRequest::every(),
        };
        cx.follow_reads::<Identity>(&[&accounts], |view, change, cx| match change {
            Ok(_) => {
                view.read_reader(cx);
                view.read_names(cx);
            }
            Err(refusal) => cx.log_refused("identity's live heads", &refusal),
        })
        .detach();
    }
}
