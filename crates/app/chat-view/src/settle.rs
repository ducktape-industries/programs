//! What follows from chat's state as a whole, brought up to it after each update that notified and
//! before the draw (`cx.observe_self` in `attach`): each pass asks and tells only what differs from
//! what stands, so whoever changes a value names none of them.
use crate::Chat;
use view::prelude::*;
use view::sentence;

impl Chat {
    pub(crate) fn settle(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.settle_spoken(cx);
        self.settle_newcomer(cx);
        self.settle_named(cx);
        self.settle_filter(cx);
        self.settle_search(cx);
        self.look_for_people(cx);
        self.settle_unsaved(cx);
        self.follow_room_name(cx);
        self.settle_rooms_board(cx);
        self.settle_list(cx);
        self.settle_huddles(cx);
        self.settle_title(cx);
        self.settle_opened(cx);
        self.follow_open(cx);
        self.take_entry(cx);
        self.settle_showing(cx);
        self.settle_channels_spoken(cx);
        self.settle_offered(cx);
        self.settle_widgets(cx);
        self.settle_rules(cx);
        self.settle_policies(cx);
        self.settle_choices(cx);
        self.settle_member_counts(cx);
        self.settle_seats_asked();
        self.settle_seats(cx);
        self.settle_next_post();
        self.frames_stand(cx);
    }
    fn settle_spoken(&mut self, cx: &mut Context<Self>) {
        let spoken = sentence::spoken();
        if std::mem::replace(&mut self.said_in, spoken) == spoken {
            return;
        }
        self.widgets.files.clear();
        self.settle_rooms_named(cx);
        self.deliveries_moved(cx);
    }
}
