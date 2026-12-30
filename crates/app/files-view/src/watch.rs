//! What Files follows while it is open: the session (who reads, on which chain) and the links
//! opened into it. Every follower says what a refusal means to it; none ends on one.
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
        let stands = self.where_it_stands(cx);
        self.visits = view::Visits::follow(
            cx,
            stands,
            |view| &mut view.visits,
            |view, place, cx| view.return_to(place, cx),
        );
    }
}
