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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Covers {
    /// Every row from `from` on, over a window whose last row was `newest`.
    Tail {
        from: u64,
        newest: u64,
    },
    Span(u64, u64),
    /// Rows a first read refused, watched for the answer that can be shown.
    Refused,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ThreadCovers {
    Pages(usize),
    Refused,
}

impl Conversation {
    pub(crate) fn settle_questions(&mut self, cx: &mut Context<Self>) {
        self.follow_working(cx);
        self.follow_writing(cx);
        self.follow_rows(cx);
        let roots: Vec<u64> = (self.room.iter())
            .flat_map(|room| room.threads.keys().copied())
            .collect();
        for root in roots {
            self.follow_thread(root, cx);
        }
        self.follow_reactors(cx);
    }

    pub(crate) fn unfollow_room(&mut self) {
        let Some(room) = &mut self.room else { return };
        room.followed = None;
        room.afar_followed = None;
        room.head_followed = None;
        room.reactors_followed = None;
        room.access.rest();
        room.switches.rest();
        room.seal_followed = None;
        room.restarts_followed = None;
        room.saved = Reread::default();
        room.busy = Reread::default();
        for thread in room.threads.values_mut() {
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
            (Covers::Tail { from, .. }, _) => {
                let held = room.messages.ready().map_or(0, |rows| rows.len());
                queries::timeline(&id, viewer, (from, None), held + spare)
            }
            (Covers::Span(first, last), _) => queries::span(&id, viewer, (first, last)),
            (Covers::Refused, 0) => queries::timeline(&id, viewer, (0, None), spare),
            (Covers::Refused, target) => queries::around(&id, target, viewer, 2 * spare),
        };
        let held = Rc::new(Held::from(room.rows_held()));
        let read = follow(cx, (read, held, 1), "the room", move |chat, page, cx| {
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
            Covers::Tail { .. } if !room.landed => {
                room.tail_landed(page.rows, page.next.is_some(), screenful, cx);
            }
            Covers::Span(first, last) if room.landed => {
                room.span_landed((first, last), page.rows, cx);
            }
            Covers::Refused if page.shows(room.target) => {
                room.readable = true;
                cx.notify();
            }
            Covers::Tail { .. } | Covers::Span(..) | Covers::Refused => {}
        }
    }

    fn follow_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let Some(room) = &mut self.room else { return };
        let id = room.id.clone();
        let Some(thread) = room.threads.get_mut(&root) else {
            return;
        };
        if std::mem::take(&mut thread.readable) {
            return self.retry_read(Pane::Thread(root), cx);
        }
        let Some(covers) = thread.unfollowed() else {
            return;
        };
        let pages = match covers {
            ThreadCovers::Pages(pages) => pages,
            ThreadCovers::Refused => 1,
        };
        let read = queries::thread_page(&id, root, viewer, None);
        let held = Rc::new(Held::from(thread.rows_held()));
        let read = follow(
            cx,
            (read, held, pages),
            "the thread",
            move |chat, page, cx| {
                if chat.room_id() == id {
                    chat.thread_answered(root, covers, page, cx);
                }
            },
        );
        if let Some(thread) = room_of(self).threads.get_mut(&root) {
            thread.followed = Some(Followed {
                covers,
                _read: read,
            });
        }
    }

    fn thread_answered(
        &mut self,
        root: u64,
        covers: ThreadCovers,
        page: Page<MsgRow>,
        cx: &mut Context<Self>,
    ) {
        let Some(room) = &mut self.room else { return };
        let Some(thread) = room.threads.get_mut(&root) else {
            return;
        };
        if covers == ThreadCovers::Refused {
            thread.readable = page.shows(thread.target);
            cx.notify();
            return;
        }
        let more = page.next.is_some();
        let replies_moved = thread.replies.ready().map(|held| &**held) != Some(&page.rows);
        let moved = replies_moved || thread.has_more != more;
        if moved {
            thread.replies = Loadable::Ready(page.rows.into());
            thread.has_more = more;
        }
        thread.next = page.next;
        let root_moved = thread.answered(page.root);
        room.rows_moved(moved || root_moved, cx);
    }

    fn follow_reactors(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let seqs = room.reacted_seqs();
        if seqs.is_empty() {
            room.reactors_followed = None;
            room.reactors.clear();
            return;
        }
        let id = room.id.clone();
        let asked = || conversations_contract::ask::Reactors {
            resource: crate::place::resource(&id),
            seqs: seqs.clone(),
        };
        let stands = (room.reactors_followed.as_ref()).is_some_and(|held| held.asks(asked()));
        if stands {
            return;
        }
        let watched = id.clone();
        let standing = cx.watch(asked(), move |chat, chosen, cx| {
            let chosen = match chosen {
                Ok(chosen) => queries::reactors_of(chosen),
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
    (read, held, pages): (Rows, Rc<Held>, usize),
    what: &'static str,
    land: impl Fn(&mut Conversation, Page<MsgRow>, &mut Context<Conversation>) + 'static,
) -> view::Task<()> {
    let rows = held.clone();
    cx.keep(
        move |_, reading| queries::read(reading.host(), read.clone(), held.clone(), pages),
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
        let from = first.filter(|_| self.has_older).unwrap_or(0);
        let holds = match stands {
            Some(Covers::Tail { from: held, newest }) => {
                let since = rows.iter().rev().take_while(|row| row.seq > newest);
                held <= from && since.count() <= spare
            }
            _ => false,
        };
        (!holds).then_some(Covers::Tail {
            from,
            newest: last.unwrap_or(0),
        })
    }
}

impl Thread {
    fn unfollowed(&self) -> Option<ThreadCovers> {
        let stands = self.followed.as_ref().map(|followed| followed.covers);
        let covers = match (self.replies.ready(), self.replies.failed()) {
            (Some(_), _) => ThreadCovers::Pages(self.pages.max(1)),
            (None, Some(_)) => ThreadCovers::Refused,
            (None, None) => return None,
        };
        (stands != Some(covers)).then_some(covers)
    }
}
