//! What the open room keeps standing: its rows and each open thread's, read again over the rows held
//! as the question was stood, so a block brings only what moved, and who chose its reactions.
use std::rc::Rc;

use conversations_contract::{MsgRow, RowNow, Rows};
use view::prelude::*;

use crate::queries::{self, Held, Page};
use crate::room::room_of;
use crate::{Conversation, Pane, Room, Thread};

/// Rows followed: what of the room the question covers, and the read that keeps it.
pub(crate) struct Followed<Covers> {
    covers: Covers,
    _read: view::Task<()>,
}

/// Every row from `from` on, over a list whose last row was `newest`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Tail {
    pub(crate) from: u64,
    pub(crate) newest: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Covers {
    Tail(Tail),
    Span(u64, u64),
    /// Rows a first read refused, watched for the answer that can be shown.
    Refused,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ThreadCovers {
    Tail(Tail),
    Span(u64, u64),
    Refused,
}

impl Tail {
    fn over(rows: &[MsgRow], has_older: bool, stands: Option<Tail>, spare: usize) -> Option<Tail> {
        let oldest = rows.first().map(|row| row.seq);
        let from = oldest.filter(|_| has_older).unwrap_or(0);
        let holds = stands.is_some_and(|stands| {
            let since = (rows.iter().rev()).take_while(|row| row.seq > stands.newest);
            stands.from <= from && since.count() <= spare
        });
        (!holds).then_some(Tail {
            from,
            newest: rows.last().map_or(0, |row| row.seq),
        })
    }
}

impl Conversation {
    pub(crate) fn settle_questions(&mut self, cx: &mut Context<Self>) {
        self.follow_working(cx);
        self.follow_writing(cx);
        self.follow_rows(cx);
        let roots: Vec<u64> = (self.room.iter())
            .flat_map(|room| room.threads.roots())
            .collect();
        for root in roots {
            self.follow_thread(root, cx);
        }
        self.follow_reactors(cx);
        self.follow_voices(cx);
        self.follow_statuses(cx);
    }

    pub(crate) fn unfollow_room(&mut self) {
        let Some(room) = &mut self.room else { return };
        room.followed = None;
        room.afar_followed = None;
        room.head_followed = None;
        room.reactors_followed = None;
        room.voices_followed = None;
        room.access.rest();
        room.switches.rest();
        room.seal_followed = None;
        room.restarts_followed = None;
        room.saved = Reread::default();
        room.busy = Reread::default();
        for mut thread in room.threads.values_mut() {
            thread.followed = None;
            thread.busy = Reread::default();
        }
    }

    fn follow_rows(&mut self, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let Some(room) = &mut self.room else { return };
        if std::mem::take(&mut room.readable) {
            return self.retry_read(Pane::Timeline, cx);
        }
        let spare = *room.spare.get_or_insert_with(|| crate::room::screenful(cx));
        let Some(covers) = room.unfollowed(spare) else {
            return;
        };
        let id = room.id.clone();
        let read = match (covers, room.target) {
            (Covers::Tail(Tail { from, .. }), _) => {
                let held = room.messages.ready().map_or(0, |rows| rows.len());
                queries::timeline(&id, viewer, (from, None), held + spare)
            }
            (Covers::Span(first, last), _) => queries::span(&id, viewer, (first, last)),
            (Covers::Refused, 0) => queries::timeline(&id, viewer, (0, None), spare),
            (Covers::Refused, target) => queries::around(&id, target, viewer, 2 * spare),
        };
        let held = Rc::new(Held::from(room.rows_held()));
        let read = follow(cx, (read, held), "the room", move |chat, page, cx| {
            if chat.room_id() == id {
                chat.rows_answered(covers, page, cx);
            }
        });
        room_of(self).followed = Some(Followed {
            covers,
            _read: read,
        });
    }

    fn rows_answered(&mut self, covers: Covers, page: Page<MsgRow>, cx: &mut Context<Self>) {
        let screenful = crate::room::screenful(cx);
        let Some(room) = &mut self.room else { return };
        match covers {
            Covers::Tail(tail) if !room.landed => {
                room.tail_landed(tail, page, screenful, cx);
            }
            Covers::Span(first, last) if room.landed => {
                room.span_landed((first, last), page.rows, cx);
            }
            Covers::Refused if page.shows(room.target) => {
                room.readable = true;
                cx.notify();
            }
            Covers::Tail(_) | Covers::Span(..) | Covers::Refused => {}
        }
    }

    fn follow_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let Some(room) = &mut self.room else { return };
        let spare = *room.spare.get_or_insert_with(|| crate::room::screenful(cx));
        let id = room.id.clone();
        let Some(asked_for) = room.threads.entity(root).cloned() else {
            return;
        };
        if asked_for.get().readable {
            asked_for.as_mut().readable = false;
            return self.retry_read(Pane::Thread(root), cx);
        }
        let lacks_newer = asked_for.get().has_newer && asked_for.get().replies.ready().is_some();
        if lacks_newer & self.laid_out_whole(Pane::Thread(root)) {
            return self.load_newer_replies(root, cx);
        }
        let thread = asked_for.get();
        let Some(covers) = thread.unfollowed(spare) else {
            return;
        };
        let (range, limit) = match (covers, thread.target) {
            (ThreadCovers::Tail(Tail { from, .. }), _) => {
                let held = thread.replies.ready().map_or(0, |rows| rows.len());
                ((from, None), held + spare)
            }
            (ThreadCovers::Span(first, last), _) => {
                let held = thread.replies.ready().map_or(0, |rows| rows.len());
                ((first, Some(last.saturating_add(1))), held + spare)
            }
            (ThreadCovers::Refused, 0) => ((0, None), spare),
            (ThreadCovers::Refused, target) => ((target, Some(target + 1)), 1),
        };
        let read = queries::replies((&id, root), viewer, range, limit);
        let held = Rc::new(Held::from(thread.rows_held()));
        drop(thread);
        let read = follow(cx, (read, held), "the thread", move |chat, page, cx| {
            if chat.room_id() == id {
                chat.thread_answered(root, covers, page, cx);
            }
        });
        asked_for.update(cx, |thread, _| {
            thread.followed = Some(Followed {
                covers,
                _read: read,
            });
        });
    }

    fn thread_answered(
        &mut self,
        root: u64,
        covers: ThreadCovers,
        page: Page<MsgRow>,
        cx: &mut Context<Self>,
    ) {
        let Some(room) = &mut self.room else { return };
        let Some(thread) = room.threads.entity(root).cloned() else {
            return;
        };
        let moved = thread.update(cx, |thread, _| match covers {
            ThreadCovers::Refused => {
                thread.readable = page.shows(thread.target);
                None
            }
            ThreadCovers::Tail(tail) => Some(thread.tail_landed(tail, page)),
            ThreadCovers::Span(first, last) => Some(thread.span_landed((first, last), page)),
        });
        match moved {
            None => cx.notify(),
            Some(moved) => room.rows_moved(moved, cx),
        }
    }

    fn follow_reactors(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let seqs = room.seqs_where(|row| !row.reactions.is_empty());
        if seqs.is_empty() {
            room.reactors_followed = None;
            room.reactors.clear();
            return;
        }
        let id = room.id.clone();
        let asked = || conversations_contract::ask::SomeReactors {
            resource: crate::place::resource(&id),
            seqs: seqs.clone(),
            each: queries::REACTORS_NAMED,
        };
        let stands = (room.reactors_followed.as_ref()).is_some_and(|held| held.asks(asked()));
        if stands {
            return;
        }
        let watched = id.clone();
        let standing = cx.watch(asked(), move |chat, chosen, cx| {
            let chosen = match chosen {
                Ok(chosen) => queries::some_reactors(chosen),
                Err(refusal) => return cx.log_refused("who reacted", &refusal),
            };
            let Some(room) = chat.room.as_mut().filter(|room| room.id == watched) else {
                return;
            };
            if room.reactors != chosen {
                room.reactors = chosen;
                cx.notify();
            }
        });
        room.reactors_followed = Some(standing);
    }
}

fn follow(
    cx: &mut Context<Conversation>,
    (read, held): (Rows, Rc<Held>),
    what: &'static str,
    land: impl Fn(&mut Conversation, Page<MsgRow>, &mut Context<Conversation>) + 'static,
) -> view::Task<()> {
    let rows = held.clone();
    cx.keep(
        move |_, reading| queries::read(reading.host(), read.clone(), held.clone()),
        move |chat, page: Result<Page<RowNow>, Error>, cx| match page
            .and_then(|page| rows.put(page))
        {
            Ok(page) => land(chat, page, cx),
            Err(refusal) => cx.log_refused(what, &refusal),
        },
    )
}

impl Page<MsgRow> {
    fn shows(&self, target: u64) -> bool {
        target == 0 || self.rows.iter().any(|row| row.seq == target)
    }
}

impl Room {
    fn unfollowed(&self, spare: usize) -> Option<Covers> {
        let stands = self.followed.as_ref().map(|followed| followed.covers);
        let Some(rows) = self.messages.ready() else {
            let refused = self.messages.failed().is_some() && stands != Some(Covers::Refused);
            return refused.then_some(Covers::Refused);
        };
        let (first, last) = (
            rows.first().map(|row| row.seq),
            rows.last().map(|row| row.seq),
        );
        if self.landed {
            let span = Covers::Span(first?, last?);
            return (stands != Some(span)).then_some(span);
        }
        let stands = match stands {
            Some(Covers::Tail(tail)) => Some(tail),
            _ => None,
        };
        Tail::over(rows, self.has_older, stands, spare).map(Covers::Tail)
    }
}

impl Thread {
    fn unfollowed(&self, spare: usize) -> Option<ThreadCovers> {
        let stands = self.followed.as_ref().map(|followed| followed.covers);
        let Some(rows) = self.replies.ready() else {
            let refused = self.replies.failed().is_some() && stands != Some(ThreadCovers::Refused);
            return refused.then_some(ThreadCovers::Refused);
        };
        if self.has_newer {
            let span = ThreadCovers::Span(rows.first()?.seq, rows.last()?.seq);
            return (stands != Some(span)).then_some(span);
        }
        let stands = match stands {
            Some(ThreadCovers::Tail(tail)) => Some(tail),
            Some(ThreadCovers::Span(..) | ThreadCovers::Refused) | None => None,
        };
        Tail::over(rows, self.has_older, stands, spare).map(ThreadCovers::Tail)
    }
}
