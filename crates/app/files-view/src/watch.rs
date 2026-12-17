//! What Files follows while it is open: the session (who reads, on which chain), the links opened
//! into it, and every block that wrote to `files`, ownership or identity. Every follower says what
//! a refusal means to it; none ends on one.
use identity::Identity;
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
        cx.follow::<view::methods::StoreChanges>((), |view, key, cx| match key {
            Ok(key) if key == files_sealed::contents::CHANGED => view.read_page(cx),
            Ok(_) => {}
            Err(refusal) => cx.log_refused("the personal folder key", &refusal),
        })
        .detach();
        cx.follow::<Changes<files::Files>>((), |view, change, cx| match change {
            Ok(_) => view.read_all(cx),
            Err(refusal) => cx.log_refused("files' live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<ownership::Ownership>>((), |view, change, cx| match change {
            Ok(change) => view.ownership_moved(change, cx),
            Err(refusal) => cx.log_refused("ownership's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<Identity>>((), |view, change, cx| match change {
            Ok(_) => {
                view.read_reader(cx);
                view.read_names(cx);
            }
            Err(refusal) => cx.log_refused("identity's live heads", &refusal),
        })
        .detach();
    }
}
