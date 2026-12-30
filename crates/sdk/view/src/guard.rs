//! How this device checks that its person is there (`host.guard`), kept for a view that says who approves here.
use crate::methods::{GuardHere, WatchGuard};
use crate::{Context, View};

impl<V: View> Context<'_, V> {
    /// Keeps `here` as the app tells it. An app from before the check is asked nothing and `here` stays as it
    /// was, so that nobody reads that their app is too old for what the view does without.
    pub fn follow_guard(&mut self, here: fn(&mut V) -> &mut GuardHere) {
        let hosted = self.host().hosted();
        self.hear(hosted, move |_, hosted, cx| {
            if !hosted.is_some_and(|app| app.checks_its_person()) {
                return;
            }
            cx.follow::<WatchGuard>((), move |view, now, cx| match now {
                Ok(now) => {
                    *here(view) = now;
                    cx.notify();
                }
                Err(refused) => cx.log_refused("how this device checks its person", &refused),
            })
            .detach();
        })
        .detach();
    }
}
