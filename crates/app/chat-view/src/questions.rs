//! The questions the open room stands on the node (`program.watch`): each answer lands where its
//! read would, the room reads one itself when the node can't answer it, and a block's change
//! reads again only what no answered question covers.
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chat::{PageRequest, PageResponse, ask};
use conversations::MsgRow;
use conversations::view::Written;
use view::prelude::*;

use crate::room::{marked, room_of};
use crate::{Chat, Room, queries};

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

pub(crate) fn relied_on(question: &Option<Question>) -> bool {
    question.as_ref().is_some_and(Question::relied_on)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RowsAsked {
    Tail { limit: usize, from: u64 },
    Span(u64, u64),
}

fn every() -> PageRequest {
    PageRequest::every()
}

fn stand<A>(
    cx: &mut Context<Chat>,
    ask: A,
    relied: bool,
    what: &'static str,
    land: impl Fn(&mut Chat, A::Reply, &mut Context<Chat>) + 'static,
    read: impl Fn(&mut Chat, &mut Context<Chat>) + 'static,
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

impl Chat {
    pub(crate) fn settle_questions(&mut self, cx: &mut Context<Self>) {
        self.stand_activity(cx);
        self.stand_rows(cx);
        let roots: Vec<u64> = (self.room.iter())
            .flat_map(|room| room.threads.keys().copied())
            .collect();
        for root in roots {
            self.stand_thread(root, cx);
        }
        self.stand_reactors(cx);
        self.stand_lists(cx);
    }

    pub(crate) fn stand_members(&mut self, relied: bool, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        if !crate::place::is_room(&room.id) {
            return;
        }
        let id = room.id.clone();
        let members = ask::Members {
            channel_id: id.clone(),
            page: every(),
        };
        let question = stand(
            cx,
            members,
            relied,
            "the members",
            move |chat, members, cx| chat.members_answered(&id, members, cx),
            Self::read_members,
        );
        room_of(self).members_question = Some(question);
    }

    fn members_answered(
        &mut self,
        id: &str,
        members: PageResponse<chat::MemberRow>,
        cx: &mut Context<Self>,
    ) {
        if members.next.is_some() {
            return self.read_members(cx);
        }
        let Some(room) = self.room.as_mut().filter(|room| room.id == id) else {
            return;
        };
        if room.members.ready() != Some(&members.items) {
            room.members = Loadable::Ready(members.items);
            cx.notify();
        }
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
        let asked_again = asked_before == Some(asked);
        let landing = id.clone();
        let question = match asked {
            RowsAsked::Tail { limit, .. } => {
                let roots = || conversations::ask::Roots {
                    at: crate::place::address(&id),
                    viewer: viewer.clone(),
                    page: PageRequest {
                        after: None,
                        limit: Some(limit as u64),
                    },
                };
                let standing = asked_again && held.is_some_and(|(held, _)| held.asks(roots()));
                if standing {
                    return;
                }
                stand(
                    cx,
                    roots(),
                    relied,
                    "the room",
                    move |chat, page, cx| chat.tail_answered(&landing, page, cx),
                    Self::reread_rows,
                )
            }
            RowsAsked::Span(first, last) => {
                let around = || conversations::ask::MessagesAroundAt {
                    at: crate::place::address(&id),
                    seq: first.midpoint(last),
                    viewer: viewer.clone(),
                    page: PageRequest {
                        after: None,
                        limit: Some(last - first + 1),
                    },
                };
                let standing = asked_again && held.is_some_and(|(held, _)| held.asks(around()));
                if standing {
                    return;
                }
                stand(
                    cx,
                    around(),
                    relied,
                    "the room",
                    move |chat, rows, cx| chat.span_answered(&landing, (first, last), rows, cx),
                    Self::reread_rows,
                )
            }
        };
        room_of(self).rows_question = Some((question, asked));
    }

    fn tail_answered(&mut self, id: &str, page: PageResponse<MsgRow>, cx: &mut Context<Self>) {
        self.catch_ups_asked += 1;
        let asked = self.catch_ups_asked;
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
        if let Some(oldest) = fresh.first() {
            *from = oldest.seq;
        }
        room.tail_landed(fresh, more, asked, cx);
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
        let replies_of = || conversations::ask::Thread {
            resource: crate::place::resource(&id),
            root_seq: root,
            viewer: viewer.clone(),
            page: every(),
        };
        let held = thread.question.as_ref();
        let standing = held.is_some_and(|held| held.asks(replies_of()));
        if standing {
            return;
        }
        let landing = id.clone();
        let question = stand(
            cx,
            replies_of(),
            relied,
            "the thread",
            move |chat, (_, replies), cx| chat.thread_answered(&landing, root, replies, cx),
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
        replies: PageResponse<MsgRow>,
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
        let marks = marked(&fresh);
        let moved =
            thread.replies.ready().map(|held| &**held) != Some(&fresh) || thread.next.is_some();
        if moved {
            thread.replies = Loadable::Ready(fresh.into());
            thread.has_more = false;
            thread.next = None;
            thread.earlier = false;
        }
        room.landed_some(moved, marks, cx);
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
        let chosen = || conversations::ask::Reactors {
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
        chosen: Vec<conversations::ReactedBy>,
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

    fn stand_lists(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else { return };
        if !self.listening_asked {
            return;
        }
        let relied = self.questions_answered;
        let listening = || conversations::ask::Listening {
            account: me,
            page: every(),
        };
        let held = self.listening_question.as_ref();
        if !held.is_some_and(|held| held.asks(listening())) {
            let question = stand(
                cx,
                listening(),
                relied,
                "the rooms listened to",
                move |chat, rooms, cx| chat.listening_answered(me, rooms, cx),
                Self::read_listening,
            );
            self.listening_question = Some(question);
        }
        let posted = || conversations::ask::PostedIn {
            account: me,
            page: every(),
        };
        let held = self.posted_question.as_ref();
        if !held.is_some_and(|held| held.asks(posted())) {
            let question = stand(
                cx,
                posted(),
                relied,
                "the rooms written in",
                move |chat, rooms, cx| chat.posted_answered(me, rooms, cx),
                Self::read_posted,
            );
            self.posted_question = Some(question);
        }
    }

    fn listening_answered(
        &mut self,
        me: u64,
        rooms: PageResponse<conversations::Resource>,
        cx: &mut Context<Self>,
    ) {
        let theirs = self.my_account() == Some(me);
        if !theirs {
            return;
        }
        if rooms.next.is_some() {
            return self.read_listening(cx);
        }
        let rooms: BTreeSet<String> = (rooms.items.iter())
            .filter_map(|room| chat::room_of(&room.key()))
            .collect();
        if rooms != self.listening {
            self.listening = rooms;
            cx.notify();
        }
    }

    fn posted_answered(
        &mut self,
        me: u64,
        rooms: PageResponse<conversations::Resource>,
        cx: &mut Context<Self>,
    ) {
        let theirs = self.my_account() == Some(me);
        if !theirs {
            return;
        }
        if rooms.next.is_some() {
            return self.read_posted(cx);
        }
        let rooms: BTreeSet<String> = (rooms.items.iter())
            .filter_map(|room| chat::room_of(&room.key()))
            .collect();
        if rooms != self.posted {
            self.posted = rooms;
            cx.notify();
        }
    }

    pub(crate) fn reread_lists(&mut self, lists: [(bool, bool); 2], cx: &mut Context<Self>) {
        let any_moved = lists.iter().any(|(moved, _)| *moved);
        let any_answered = lists.iter().any(|(_, answered)| *answered);
        let all_again = any_moved && !any_answered;
        if all_again {
            return self.load_listening(cx);
        }
        if !any_answered {
            return;
        }
        let [listening, posted] = lists.map(|(moved, answered)| moved && !answered);
        if listening {
            self.read_listening(cx);
        }
        if posted {
            self.read_posted(cx);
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
        let replies_in = |answered: bool| -> BTreeSet<u64> {
            (self.threads.values())
                .filter(|open| threads.contains(&open.root) == answered)
                .flat_map(|open| open.replies.ready().into_iter().flatten())
                .map(|row| row.seq)
                .collect()
        };
        let (covered, unanswered) = (replies_in(true), replies_in(false));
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
