//! Chat's derived state kept in step with its inputs: each pass runs when an
//! event moves an input it reads, and never because a frame is drawn.
use crate::Chat;
use std::future::Future;
use view::prelude::*;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Moved(u16);

impl Moved {
    pub(crate) const NONE: Moved = Moved(0);
    pub(crate) const VIEWPORT: Moved = Moved(1);
    pub(crate) const PLACE: Moved = Moved(1 << 1);
    pub(crate) const ROWS: Moved = Moved(1 << 2);
    pub(crate) const CHANNELS: Moved = Moved(1 << 3);
    pub(crate) const NAMES: Moved = Moved(1 << 4);
    pub(crate) const SESSION: Moved = Moved(1 << 5);
    pub(crate) const DRAFTS: Moved = Moved(1 << 6);
    pub(crate) const BUSY: Moved = Moved(1 << 7);
    pub(crate) const READS: Moved = Moved(1 << 8);
    pub(crate) const HOST: Moved = Moved(1 << 9);
    pub(crate) const FILES: Moved = Moved(1 << 10);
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
        if at(M::PLACE | M::DRAFTS) {
            self.seat_drafts(cx);
        }
        if at(M::ROWS | M::PLACE | M::DRAFTS) {
            self.settle_quotes(cx);
        }
        if at(M::ROWS | M::PLACE | M::VIEWPORT | M::NAMES | M::SESSION | M::HOST) {
            self.settle_previews(cx);
        }
        if at(M::PLACE | M::CHANNELS) {
            self.settle_huddles(cx);
        }
        if at(M::ROWS | M::PLACE | M::NAMES | M::SESSION) {
            self.settle_post_facts(cx);
        }
        if at(M::PLACE | M::CHANNELS | M::NAMES | M::SESSION) {
            self.settle_title(cx);
        }
        if at(M::PLACE) {
            self.settle_opened(cx);
        }
        if at(M::PLACE | M::ROWS | M::CHANNELS | M::VIEWPORT | M::SESSION | M::READS) {
            self.settle_reads(self.layout.touch, cx);
            self.settle_showing(cx);
        }
        if at(M::CHANNELS | M::SESSION) {
            self.settle_dm_heads(cx);
        }
        if at(M::PLACE | M::ROWS | M::FILES) {
            self.settle_files(cx);
        }
        if at(M::PLACE | M::ROWS) {
            self.settle_proposals(cx);
        }
        if at(M::PLACE) {
            self.settle_opening();
        }
        if at(M::PLACE | M::CHANNELS) {
            self.settle_widgets(cx);
            self.settle_rules(cx);
        }
        if at(M::PLACE | M::CHANNELS | M::BUSY | M::SESSION) {
            self.settle_policies(cx);
        }
        if at(M::PLACE | M::SESSION) {
            self.settle_busy(cx);
            self.settle_switches(cx);
        }
        if at(M::PLACE | M::ROWS) {
            self.settle_flat_replies(cx);
        }
        if at(M::PLACE | M::ROWS | M::SESSION | M::VIEWPORT) {
            self.settle_working(cx);
        }
        if at(M::CHANNELS | M::NAMES) {
            self.settle_inbox(cx);
        }
        if at(M::PLACE | M::DRAFTS | M::CHANNELS | M::SESSION) {
            self.settle_typing(cx);
        }
        if at(M::CHANNELS | M::SESSION) {
            self.load_seated(false, cx);
        }
        if at(M::SESSION) && !self.listening_asked {
            self.load_listening(cx);
        }
    }
}

pub(crate) trait Settles {
    fn land_moving<T: 'static>(
        &mut self,
        moved: Moved,
        work: impl Future<Output = Result<T, Error>> + 'static,
        land: impl FnOnce(&mut Chat, Result<T, Error>, &mut Context<Chat>) + 'static,
    ) -> Task<()>;
}

impl Settles for Context<'_, Chat> {
    fn land_moving<T: 'static>(
        &mut self,
        moved: Moved,
        work: impl Future<Output = Result<T, Error>> + 'static,
        land: impl FnOnce(&mut Chat, Result<T, Error>, &mut Context<Chat>) + 'static,
    ) -> Task<()> {
        self.land(work, move |chat, result, cx| {
            land(chat, result, cx);
            chat.settle(moved, cx);
        })
    }
}
