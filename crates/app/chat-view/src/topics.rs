//! Where a desktop's messages have their whole width (`full_width.rs`), a room stands as the list of its
//! topics and, beside it, the open one's thread: chat lays the two where both fit, and conversations-view
//! draws each and says which topic to open where the reader chose none (`Given::topics`). A thread the
//! reader closes gives the room its whole width back, until they open one or leave the room.
use conversations_contract::frame::{ThreadOpen, Topics};
use view::design::SidePane;
use view::prelude::*;

use crate::Chat;
use crate::state::Layout;

pub(crate) const LIST_W: f32 = 360.;
const LIST_BOUNDS: (f32, f32) = (300., 480.);
/// What the list keeps for the thread beside it: a line of some sixty letters.
const THREAD_KEEPS_W: f32 = 480.;
/// What the list and the thread keep of a window a third pane docks in.
pub(crate) const BOTH_KEEP_W: f32 = LIST_BOUNDS.0 + THREAD_KEEPS_W;

impl Layout {
    /// The list of topics, where a third pane takes `beside` of the window.
    pub(crate) fn topics_pane(&self, beside: f32) -> SidePane {
        let (least, most) = LIST_BOUNDS;
        SidePane::before(least, THREAD_KEEPS_W + beside)
            .at_most(most)
            .wants(self.topics)
    }
}

impl Chat {
    pub(crate) fn lists_topics(&self, cx: &App) -> bool {
        let Some(room) = self.room.as_ref().filter(|_| self.drops_rooms(cx)) else {
            return false;
        };
        let is_one_talk = chat_contract::is_direct(&room.id) || self.leads_nowhere();
        let is_whole = room.stands_whole || is_one_talk || self.threads_below(cx);
        let list = self.layout.topics_pane(0.);
        !is_whole && cx.measure(move |view| list.docks(view.width))
    }

    pub(crate) fn topics(&self, cx: &App) -> Option<Topics> {
        let open = self.thread_beside(cx);
        self.lists_topics(cx).then_some(Topics { open })
    }

    /// The reader shuts the thread: one that stands beside the room's topics gives the room its whole width.
    pub(crate) fn shut_thread(&mut self, cx: &mut Context<Self>) {
        let stood_beside_topics = self.lists_topics(cx);
        self.close_thread_beside(cx);
        if stood_beside_topics {
            self.stand_whole();
        }
    }

    pub(crate) fn stand_whole(&mut self) {
        if let Some(room) = &mut self.room {
            room.stands_whole = true;
        }
    }

    /// The topic the list opens by itself: the window's history has the room with it, never without.
    pub(crate) fn topic_offered(&mut self, open: ThreadOpen, cx: &mut Context<Self>) {
        let id = crate::frame::place_of(&open.at);
        let beside = self.thread_beside(cx);
        let is_wanted = self.room_id() == id && self.lists_topics(cx);
        if !is_wanted || beside == Some(open.root) {
            return;
        }
        if beside.is_none() {
            self.visits.replaces();
        }
        self.open_thread_beside(id, open.root, open.seq, open.root_row, cx);
    }
}
