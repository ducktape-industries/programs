//! The huddles a room shows: the call live in the open room and in each of its open threads, and
//! the rooms of the list holding one, followed while those places are shown (call-view). Where no program
//! keeps calls, nothing of it shows.
use std::rc::Rc;

use call_view::{Address, Calls, On, Shows};
use view::prelude::*;

use crate::place::in_thread;
use crate::{Chat, words};

#[derive(Default)]
pub(crate) struct Huddles {
    calls: Calls,
    places: Option<(Shown, Rc<[Address]>)>,
}

/// What is shown that may hold a huddle: the open room, its open threads' roots and the list's rooms.
#[derive(Clone, PartialEq)]
struct Shown {
    room: Option<String>,
    threads: Vec<u64>,
    channels: Rc<Vec<String>>,
}

impl Shown {
    fn places(&self) -> Rc<[Address]> {
        let open = self.room.iter();
        let roots = std::iter::once(None).chain(self.threads.iter().copied().map(Some));
        let open = open.flat_map(|room| roots.clone().map(move |root| in_thread(room, root)));
        let listed = self.channels.iter().map(|room| in_thread(room, None));
        open.chain(listed).collect()
    }
}

impl Shows for Chat {
    fn calls(&mut self) -> &mut Calls {
        &mut self.huddles.calls
    }

    fn reader(&self) -> Option<u64> {
        self.my_account()
    }

    fn chain(&self) -> &str {
        &self.session.chain_id
    }
}

/// The control that opens a place's huddle: start one, join the one live, or go back to the one
/// the reader is in.
pub(crate) fn label(live: Option<On>) -> String {
    match live {
        Some(live) if live.has_reader => words::RETURN_TO_HUDDLE.to_owned(),
        Some(live) => words::join_huddle(live.joined.len()),
        None => words::HUDDLE.to_owned(),
    }
}

/// The line under a room's name while a huddle is live in it.
pub(crate) fn line(live: &On) -> String {
    match live.has_reader {
        true => words::in_this_huddle(live.joined.len()),
        false => words::huddle_live(live.joined.len()),
    }
}

impl Chat {
    /// The huddle live in the open room, or in its thread under `root`.
    pub(crate) fn huddle(&self, root: Option<u64>) -> Option<On<'_>> {
        let room = self.room.as_ref()?;
        self.huddles.calls.on(&in_thread(&room.id, root))
    }

    pub(crate) fn holds_huddle(&self, room: &str) -> bool {
        self.huddles.calls.on(&in_thread(room, None)).is_some()
    }

    /// Whether the open room, or its thread under `root`, offers a huddle: one starts only where the
    /// reader may post, one live there already is still offered, and nobody joins without an account.
    pub(crate) fn offers_huddle(&self, root: Option<u64>) -> bool {
        let is_open = self.huddle(root).is_some() | self.may_post();
        self.huddles.calls.are_kept() & self.holds_account() & is_open
    }

    pub(crate) fn settle_huddles(&mut self, cx: &mut Context<Self>) {
        let shown = Shown {
            room: self.room.as_ref().map(|room| room.id.clone()),
            threads: self.room.iter().filter_map(|room| room.thread).collect(),
            channels: self.laid.channels(),
        };
        let held = self.huddles.places.take();
        let (shown, places) = held
            .filter(|(before, _)| *before == shown)
            .unwrap_or_else(|| {
                let places = shown.places();
                (shown, places)
            });
        self.huddles.places = Some((shown, places.clone()));
        call_view::settle(self, places, cx);
    }

    pub(crate) fn opens_huddles_room(&self) -> bool {
        let stands = |room: &crate::state::Room| self.info(&room.id).is_some();
        self.huddles.calls.is_opening() && !self.room.as_ref().is_some_and(stands)
    }

    /// The huddle of the open room, or of its thread under `root`, in a window of its own, whose view
    /// joins the call live there or starts one.
    pub(crate) fn open_huddle(&mut self, root: Option<u64>, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            return;
        };
        let at = in_thread(&room.id, root);
        let first = self.dm_to_open(&room.id);
        self.notice.clear();
        let host = cx.host().clone();
        let first = async move { crate::posting::open_dm(&host, first).await };
        call_view::open_after(self, at, first, |chat, said| chat.notice = said, cx);
    }
}
