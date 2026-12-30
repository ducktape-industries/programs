//! What Explorer follows: the chain's heads while something draws it, since a block moves only what is
//! on screen, and while it is open the session, the links opened into it and the rows its lists last
//! drew. Every follower says what a refusal means to it; none ends on one.
use view::prelude::*;

use crate::Explorer;

impl Explorer {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
        self.watch_heads(true, cx);
        cx.observe_drawn(|view, is_drawn, cx| {
            view.watch_heads(is_drawn, cx);
            if is_drawn {
                view.read_head(cx);
            }
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.open_route(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        let (sight, suggestions) = (self.sight.clone(), self.suggestions_in_sight.clone());
        cx.heed(&sight, |view, sight, cx| view.want(sight, cx))
            .detach();
        cx.heed(&suggestions, |view, shown, cx| {
            view.read_more_suggestions(shown, cx);
        })
        .detach();
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
    }

    fn watch_heads(&mut self, is_drawn: bool, cx: &mut Context<Self>) {
        self.heads = is_drawn.then(|| {
            cx.follow::<ChainHeads>((), |view, head, cx| match head {
                Ok(head) => view.at_head(head, cx),
                Err(refusal) => cx.log_refused("the chain's heads", &refusal),
            })
        });
    }
}
