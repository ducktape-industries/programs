//! Chat's derived state kept in step with its inputs: each pass runs when an
//! event moves an input it reads, and never because a frame is drawn.
use crate::Chat;
use view::prelude::*;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Moved(u16);

impl Moved {
    pub(crate) const NONE: Moved = Moved(0);
    pub(crate) const TOUCH: Moved = Moved(1);
    pub(crate) const PLACE: Moved = Moved(1 << 1);
    pub(crate) const CHANNELS: Moved = Moved(1 << 2);
    pub(crate) const NAMES: Moved = Moved(1 << 3);
    pub(crate) const SESSION: Moved = Moved(1 << 4);
    pub(crate) const READS: Moved = Moved(1 << 5);
    pub(crate) const ALL: Moved = Moved(u16::MAX);

    fn meets(self, inputs: Moved) -> bool {
        self.0 & inputs.0 != 0
    }
}

impl std::ops::BitOr for Moved {
    type Output = Moved;
    fn bitor(self, other: Moved) -> Moved {
        Moved(self.0 | other.0)
    }
}

impl Chat {
    pub(crate) fn settle(&mut self, moved: Moved, cx: &mut Context<Self>) {
        self.unsettled = self.unsettled | moved;
        if self.settling {
            return;
        }
        self.settling = true;
        while self.unsettled != Moved::NONE {
            let moved = std::mem::take(&mut self.unsettled);
            self.run_passes(moved, cx);
        }
        self.settling = false;
    }

    fn run_passes(&mut self, moved: Moved, cx: &mut Context<Self>) {
        use Moved as M;
        let at = |inputs: Moved| moved.meets(inputs);
        if at(M::PLACE | M::CHANNELS | M::SESSION) {
            self.settle_named(cx);
        }
        if at(M::PLACE | M::CHANNELS) {
            self.settle_huddles(cx);
        }
        if at(M::PLACE | M::CHANNELS | M::NAMES | M::SESSION) {
            self.settle_title(cx);
        }
        if at(M::PLACE) {
            self.settle_opened(cx);
        }
        if at(M::CHANNELS) {
            self.list_reads(cx);
        }
        if at(M::PLACE | M::CHANNELS | M::TOUCH | M::SESSION | M::READS) {
            self.take_entry(cx);
            self.settle_showing(cx);
        }
        if at(M::CHANNELS | M::SESSION) {
            self.settle_spoken(cx);
        }
        if at(M::PLACE | M::CHANNELS | M::SESSION | M::READS) {
            self.settle_filed(cx);
        }
        if at(M::PLACE | M::CHANNELS) {
            self.settle_widgets(cx);
            self.settle_rules(cx);
        }
        if at(M::PLACE | M::CHANNELS | M::SESSION) {
            self.settle_policies(cx);
        }
        if at(M::CHANNELS | M::NAMES) {
            self.settle_inbox(cx);
        }
        if at(M::PLACE | M::NAMES | M::SESSION) {
            self.settle_choices(cx);
        }
        if at(M::PLACE | M::CHANNELS) {
            self.settle_member_counts(cx);
        }
    }
}
