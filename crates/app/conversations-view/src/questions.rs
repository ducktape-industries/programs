//! The questions the open room stands on the node (`program.watch`): each answer lands where its
//! read would, the room reads one itself when the node can't answer it, and a block's change
//! reads again only what no answered question covers.
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chat_contract::{PageRequest, PageResponse};
use conversations_contract::reread::RowsHeld;
use conversations_contract::view::Written;
use conversations_contract::{MsgRow, Rows};
use view::prelude::*;

use crate::room::{marked, room_of};
use crate::{Conversation, Room, Thread, queries};

pub(crate) struct Question {
    standing: Standing,
    relied: Rc<Cell<bool>>,
}

impl Question {
    pub(crate) fn relied_on(&self) -> bool {
        self.standing.stands() && self.relied.get()
    }

    fn asks<A: program::Ask>(&self, ask: A) -> bool {
        self.standing.asks(ask)
    }
}

pub(crate) struct PageQuestion {
    question: Question,
    read: Rows,
}

impl PageQuestion {
    pub(crate) fn relied_on(&self) -> bool {
        self.question.relied_on()
    }
}

pub(crate) fn relied_on(question: &Option<Question>) -> bool {
    question.as_ref().is_some_and(Question::relied_on)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RowsAsked {
    Tail { limit: usize, from: u64 },
    Span(u64, u64),
}

fn stand<A>(
    cx: &mut Context<Conversation>,
    ask: A,
    relied: bool,
    what: &'static str,
    land: impl Fn(&mut Conversation, A::Reply, &mut Context<Conversation>) + 'static,
    read: impl Fn(&mut Conversation, &mut Context<Conversation>) + 'static,
) -> Question
where
    A: program::Ask + 'static,
    A::Reply: 'static,
{
    let relied = Rc::new(Cell::new(relied));
    let relying = relied.clone();
    let standing = cx.watch(ask, move |chat, pushed, cx| match pushed {
        Pushed::Answer(reply) => {
            relying.set(true);
            chat.questions_answered = true;
            land(chat, reply, cx);
        }
        Pushed::Refused(refusal) => cx.log_refused(what, &refusal),
        Pushed::Moved | Pushed::Ended(_) if relying.get() => read(chat, cx),
        Pushed::Moved | Pushed::Ended(_) => {}
    });
    Question { standing, relied }
}

type Page = (Option<MsgRow>, PageResponse<MsgRow>);

fn stand_page(
    cx: &mut Context<Conversation>,
    (read, held): (Rows, RowsHeld),
    relied: bool,
    what: &'static str,
    land: impl Fn(&mut Conversation, Page, &mut Context<Conversation>) + 'static,
    reread: impl Fn(&mut Conversation, &mut Context<Conversation>) + 'static,
) -> PageQuestion {
    let asked = conversations_contract::ask::Reread {
        read: read.clone(),
        held: held.named(),
    };
    let question = stand(
        cx,
        asked,
        relied,
        what,
        move |chat, now, cx| match queries::put_together(now, &held) {
            Ok(page) => land(chat, page, cx),
            Err(refusal) => cx.log_refused(what, &refusal),
        },
        reread,
    );
    PageQuestion { question, read }
}

impl Conversation {
    pub(crate) fn settle_questions(&mut self, cx: &mut Context<Self>) {
        self.stand_working(cx);
        self.stand_rows(cx);
        let roots: Vec<u64> = (self.room.iter())
            .flat_map(|room| room.threads.keys().copied())
            .collect();
        for root in roots {
            self.stand_thread(root, cx);
        }
        self.stand_reactors(cx);
    }

    fn stand_rows(&mut self, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let screenful = self.screenful();
        let relied = self.questions_answered;
        let Some(room) = &self.room else { return };
        let Some(rows) = room.messages.ready() else {
            return;
        };
        let id = room.id.clone();
        let held = room.rows_question.as_ref();
        let asked_before = held.map(|(_, asked)| *asked);
        let asked = match (room.landed, asked_before) {
            (false, Some(tail @ RowsAsked::Tail { .. })) => tail,
            (false, _) => RowsAsked::Tail {
                limit: rows.len().max(screenful),
                from: rows.first().map_or(0, |row| row.seq),
            },
            (true, _) => match (rows.first(), rows.last()) {
                (Some(first), Some(last)) => RowsAsked::Span(first.seq, last.seq),
                _ => return,
            },
        };
        let at = crate::place::address(&id);
        let read = match asked {
            RowsAsked::Tail { limit, .. } => Rows::Roots {
                at,
                viewer,
                page: PageRequest::first(limit as u64),
            },
            RowsAsked::Span(first, last) => Rows::Around {
                at,
                seq: first.midpoint(last),
                viewer,
                page: PageRequest::first(last - first + 1),
            },
        };
        let standing = held.is_some_and(|(held, _)| held.read == read);
        if standing {
            return;
        }
        let over = (read, room.rows_held());
        let question = match asked {
            RowsAsked::Tail { .. } => stand_page(
                cx,
                over,
                relied,
                "the room",
                move |chat, (_, page), cx| chat.tail_answered(&id, page, cx),
                Self::reread_rows,
            ),
            RowsAsked::Span(first, last) => stand_page(
                cx,
                over,
                relied,
                "the room",
                move |chat, (_, page), cx| chat.span_answered(&id, (first, last), page.items, cx),
                Self::reread_rows,
            ),
        };
        room_of(self).rows_question = Some((question, asked));
    }

    fn tail_answered(&mut self, id: &str, page: PageResponse<MsgRow>, cx: &mut Context<Self>) {
        self.catch_ups_asked += 1;
        let asked = self.catch_ups_asked;
        let screenful = self.screenful();
        let Some(room) = (self.room.as_mut()).filter(|room| room.id == id && !room.landed) else {
            return;
        };
        let Some((_, RowsAsked::Tail { limit, from })) = &mut room.rows_question else {
            return;
        };
        let whole = page.items.len() >= *limit;
        let more = page.next.is_some();
        let short = more && !whole;
        if short {
            return self.reread_rows(cx);
        }
        let fresh = queries::sorted(page.items);
        let oldest = fresh.first().map(|row| row.seq);
        if let Some(oldest) = oldest {
            *from = oldest;
        }
        room.tail_landed(fresh, more, asked, screenful, cx);
        self.hear_rows_above(oldest.unwrap_or(0), cx);
    }

    fn span_answered(
        &mut self,
        id: &str,
        (first, last): (u64, u64),
        rows: Vec<MsgRow>,
        cx: &mut Context<Self>,
    ) {
        let Some(room) = (self.room.as_mut()).filter(|room| room.id == id && room.landed) else {
            return;
        };
        let held =
            (room.messages.ready()).and_then(|rows| Some((rows.first()?.seq, rows.last()?.seq)));
        let moved_since = held != Some((first, last));
        if moved_since {
            return;
        }
        let in_span = rows
            .into_iter()
            .filter(|row| (first..=last).contains(&row.seq));
        let rows = queries::sorted(in_span.collect());
        let moved = room.messages.ready().map(|held| &**held) != Some(&rows);
        if moved {
            room.messages = Loadable::Ready(rows.into());
        }
        room.landed_rows(moved, cx);
    }

    fn stand_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let relied = self.questions_answered;
        let Some(room) = &self.room else { return };
        let Some(thread) = room.threads.get(&root) else {
            return;
        };
        let read = thread.replies.ready().is_some();
        let paging = thread.paging.is_some();
        let settled = read && !paging;
        if !settled {
            return;
        }
        let id = room.id.clone();
        let read = Rows::Thread {
            resource: crate::place::resource(&id),
            root_seq: root,
            viewer,
            page: PageRequest::every(),
        };
        let held = thread.question.as_ref();
        let standing = held.is_some_and(|held| held.read == read);
        if standing {
            return;
        }
        let question = stand_page(
            cx,
            (read, thread.rows_held()),
            relied,
            "the thread",
            move |chat, page, cx| chat.thread_answered(&id, root, page, cx),
            move |chat, cx| chat.reread_thread(root, false, cx),
        );
        if let Some(thread) = room_of(self).threads.get_mut(&root) {
            thread.question = Some(question);
        }
    }

    fn thread_answered(
        &mut self,
        id: &str,
        root: u64,
        (root_row, replies): Page,
        cx: &mut Context<Self>,
    ) {
        if replies.next.is_some() {
            return self.reread_thread(root, true, cx);
        }
        let Some(room) = self.room.as_mut().filter(|room| room.id == id) else {
            return;
        };
        let Some(thread) = room.threads.get_mut(&root) else {
            return;
        };
        let fresh = queries::sorted(replies.items);
        let marks = marked(root_row.iter().chain(&fresh));
        let moved =
            thread.replies.ready().map(|held| &**held) != Some(&fresh) || thread.next.is_some();
        if moved {
            thread.replies = Loadable::Ready(fresh.into());
            thread.has_more = false;
            thread.next = None;
        }
        let root_moved = thread.answered(root_row);
        room.landed_some(moved || root_moved, marks, cx);
    }

    fn stand_reactors(&mut self, cx: &mut Context<Self>) {
        let relied = self.questions_answered;
        let Some(room) = &mut self.room else { return };
        let seqs = room.reacted_seqs();
        if seqs.is_empty() {
            room.reactors_question = None;
            return;
        }
        let id = room.id.clone();
        let chosen = || conversations_contract::ask::Reactors {
            resource: crate::place::resource(&id),
            seqs: seqs.clone(),
        };
        let held = room.reactors_question.as_ref();
        let standing = held.is_some_and(|held| held.asks(chosen()));
        if standing {
            return;
        }
        let landing = id.clone();
        let question = stand(
            cx,
            chosen(),
            relied,
            "who reacted",
            move |chat, chosen, cx| chat.reactors_answered(&landing, chosen, cx),
            |chat, cx| room_of(chat).read_all_reactors(cx),
        );
        room_of(self).reactors_question = Some(question);
    }

    fn reactors_answered(
        &mut self,
        id: &str,
        chosen: Vec<conversations_contract::ReactedBy>,
        cx: &mut Context<Self>,
    ) {
        let Some(room) = self.room.as_mut().filter(|room| room.id == id) else {
            return;
        };
        room.reading_reactors = None;
        let reactors = queries::reactors_of(chosen);
        if reactors != room.reactors {
            room.reactors = reactors;
            cx.notify();
        }
    }
}

impl Room {
    pub(crate) fn rows_relied_on(&self) -> bool {
        let Some((question, asked)) = &self.rows_question else {
            return false;
        };
        let tail = matches!(asked, RowsAsked::Tail { .. });
        let fits = tail != self.landed;
        fits && question.relied_on()
    }

    pub(crate) fn uncovered(
        &self,
        mut written: Written,
        rows: bool,
        threads: &BTreeSet<u64>,
    ) -> Written {
        let from = match &self.rows_question {
            Some((_, RowsAsked::Tail { from, .. })) => *from,
            _ => 0,
        };
        let rows_in = |answered: bool| -> BTreeSet<u64> {
            (self.threads.values())
                .filter(|open| threads.contains(&open.root) == answered)
                .flat_map(Thread::rows)
                .filter(|row| row.thread.is_some() || !self.lists(row.seq))
                .map(|row| row.seq)
                .collect()
        };
        let (covered, unanswered) = (rows_in(true), rows_in(false));
        written.seqs.retain(
            |seq| match (covered.contains(seq), unanswered.contains(seq)) {
                (true, _) => false,
                (false, true) => true,
                (false, false) => !rows || *seq < from,
            },
        );
        written.roots &= !rows;
        written
    }
}
