//! What Account follows while it is open: the session.
use view::prelude::*;

use crate::Settings;

impl Settings {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => {
                view.session.account = None;
                view.clear_photo();
                *view.account = Loadable::Failed(refusal);
                cx.notify();
            }
        })
        .detach();
    }
}
