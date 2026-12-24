//! What follows from chat's state as a whole, brought up to it after each update that notified and
//! before the draw (`cx.observe_self` in `attach`): each pass asks and tells only what differs from
//! what stands, so whoever changes a value names none of them.
use crate::Chat;
use view::prelude::*;

impl Chat {
    pub(crate) fn settle(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.settle_inbox(cx);
        self.settle_newcomer(cx);
        self.settle_named(cx);
        self.settle_filter(cx);
        self.settle_search(cx);
        self.look_for_people(cx);
        self.settle_unsaved(cx);
        self.settle_rooms_named(cx);
        self.settle_huddles(cx);
        self.settle_title(cx);
        self.settle_opened(cx);
        self.list_reads(cx);
        self.take_entry(cx);
        self.settle_showing(cx);
        self.settle_spoken(cx);
        self.settle_filed(cx);
        self.settle_widgets(cx);
        self.settle_rules(cx);
        self.settle_policies(cx);
        self.settle_choices(cx);
        self.settle_member_counts(cx);
        self.frames_stand();
    }
}
