//! Where agents are working in the open room: harness's Working, its first page read once and
//! then only the conversations each harness block moved (`WorkingOf`), each mark beside the
//! message it answers or at the end of its pane.
use std::collections::BTreeSet;

use crate::message::ChatMessage;
use crate::room::room_of;
use crate::{Chat, Pane};
use harness::{PageRequest, PageResponse, Working};
use view::design::Ladder;
use view::methods::Change;
use view::prelude::*;
use working_view::{Shown, Spot};

#[derive(Default)]
pub(crate) struct Following {
    asked: Option<u64>,
    moved: BTreeSet<u64>,
    reading: Option<view::Task<()>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Work(pub(crate) PageResponse<Working>);

impl PartialEq for Work {
    fn eq(&self, other: &Self) -> bool {
        same_page(&self.0, &other.0, PartialEq::eq)
    }
}

pub(crate) fn same_page<T>(
    one: &PageResponse<T>,
    two: &PageResponse<T>,
    same: impl Fn(&T, &T) -> bool,
) -> bool {
    let PageResponse {
        height: _,
        items,
        next,
    } = one;
    *next == two.next
        && items.len() == two.items.len()
        && items
            .iter()
            .zip(&two.items)
            .all(|(one, two)| same(one, two))
}

impl Chat {
    fn working_rows(&self) -> u64 {
        let line = self.layout.pixels(
            design::POINTER
                .body
                .line
                .unwrap_or(design::POINTER.body.size),
        );
        (self.layout.viewport.1 / line).ceil().max(1.) as u64
    }

    fn working_limit(&self) -> Option<u64> {
        let room = self.room.as_ref()?;
        Some(room.working_limit.unwrap_or_else(|| self.working_rows()))
    }

    fn working_ask(&self) -> Option<harness::ask::Working> {
        let room = self.room.as_ref()?;
        Some(harness::ask::Working {
            at: crate::place::address(&room.id),
            page: PageRequest::first(self.working_limit()?),
        })
    }

    pub(crate) fn settle_working(&mut self, cx: &mut Context<Self>) {
        let Some(limit) = self.working_limit() else {
            return;
        };
        let following = &mut room_of(self).working;
        if following.asked != Some(limit) {
            following.asked = Some(limit);
            self.read_working(cx);
        }
    }

    pub(crate) fn read_working(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.working_ask() else {
            return;
        };
        cx.reread(
            self,
            |chat| &mut room_of(chat).works,
            move |_, cx| {
                let read = cx.host().query(question);
                async move { read.await.map(Work) }
            },
            |chat, cx| chat.read_working(cx),
        );
    }

    pub(crate) fn working_heard(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let Some(change) = change else {
            return self.read_working(cx);
        };
        let written = harness::working_written(&change.keys, &crate::place::address(&room.id));
        if written.bound {
            return self.read_working(cx);
        }
        let held: BTreeSet<u64> = (room.works.ready().into_iter())
            .flat_map(|work| work.0.items.iter().map(|row| row.conversation))
            .collect();
        let moved = &mut room.working.moved;
        moved.extend(written.placed);
        moved.extend(written.own.intersection(&held));
        self.read_working_of(cx);
    }

    fn read_working_of(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let following = &mut room.working;
        let nothing_to_read_now = following.reading.is_some() || following.moved.is_empty();
        if nothing_to_read_now {
            return;
        }
        let asked: Vec<u64> = std::mem::take(&mut following.moved).into_iter().collect();
        if room.works.ready().is_none() {
            return self.read_working(cx);
        }
        let id = room.id.clone();
        let read = cx.host().query(harness::ask::WorkingOf {
            at: crate::place::address(&id),
            conversations: asked.clone(),
        });
        let landing = cx.land(read, move |chat, read, cx| {
            chat.working_landed(&id, asked, read, cx);
        });
        room_of(self).working.reading = Some(landing);
    }

    fn working_landed(
        &mut self,
        id: &str,
        asked: Vec<u64>,
        read: Result<Vec<Working>, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(room) = self.room.as_mut().filter(|room| room.id == id) else {
            return;
        };
        room.working.reading = None;
        let rows = match read {
            Ok(rows) => rows,
            Err(refusal) => {
                room.working.moved.extend(asked);
                return cx.log_refused("where agents work", &refusal);
            }
        };
        let Some(work) = room.works.ready_mut() else {
            return;
        };
        let page = &mut work.0;
        let more = page.next.is_some();
        let last = page.items.last().map(|row| row.conversation);
        let (mut moved, mut lost) = (false, false);
        for conversation in asked {
            let fresh = rows.iter().find(|row| row.conversation == conversation);
            let at = (page.items.iter()).position(|row| row.conversation == conversation);
            let reaches = !more || last.is_some_and(|last| conversation < last);
            match (at, fresh) {
                (Some(at), Some(fresh)) if page.items[at] == *fresh => {}
                (Some(at), Some(fresh)) => {
                    page.items[at] = fresh.clone();
                    moved = true;
                }
                (Some(at), None) => {
                    page.items.remove(at);
                    (moved, lost) = (true, true);
                }
                (None, Some(fresh)) if reaches => {
                    let at = (page.items).partition_point(|row| row.conversation < conversation);
                    page.items.insert(at, fresh.clone());
                    moved = true;
                }
                (None, _) => {}
            }
        }
        if moved {
            cx.notify();
        }
        let lost_while_the_list_goes_on = lost && more;
        if lost_while_the_list_goes_on {
            self.read_working(cx);
        }
        self.read_working_of(cx);
    }

    pub(crate) fn toggle_draft(&mut self, conversation: u64, cx: &mut Context<Self>) {
        let open = self.draft_open == Some(conversation);
        self.draft_open = (!open).then_some(conversation);
        cx.notify();
    }
}

fn works(chat: &Chat) -> &[Working] {
    let page = chat.room.as_ref().and_then(|room| room.works.ready());
    page.map_or(&[], |work| &work.0.items)
}

fn more(chat: &Chat) -> bool {
    let page = chat.room.as_ref().and_then(|room| room.works.ready());
    page.is_some_and(|work| work.0.next.is_some())
}

fn shown(chat: &Chat, work: &Working) -> Shown {
    let name = crate::ui::answering::name(chat, &chat::Principal::Account(work.agent));
    Shown::of(work, name, chat.draft_open)
}

pub(crate) fn beside(chat: &Chat, pane: Pane, seq: u64) -> Vec<Shown> {
    standing_at(chat, pane, Spot::Beside(seq))
}

fn at_end(chat: &Chat, pane: Pane) -> Vec<Shown> {
    standing_at(chat, pane, Spot::End)
}

fn drawn(chat: &Chat, pane: Pane) -> impl Fn(u64) -> bool {
    let messages = chat.messages(pane);
    move |seq| (messages.iter()).any(|message| message.seq == seq && !message.deleted)
}

fn standing_at(chat: &Chat, pane: Pane, at: Spot) -> Vec<Shown> {
    let drawn = drawn(chat, pane);
    works(chat)
        .iter()
        .filter(|work| working_view::spot(work, pane.root(), &drawn) == Some(at))
        .map(|work| shown(chat, work))
        .collect()
}

pub(crate) fn ends(chat: &Chat, pane: Pane) -> bool {
    more(chat) || !at_end(chat, pane).is_empty()
}

fn draft_of(
    chat: &Chat,
    key: String,
    shown: &Shown,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let text = shown.draft.as_deref()?;
    let author = chat::Principal::Account(shown.agent);
    let blocks = conversations::parse_message(text);
    let body = crate::ui::message::drawn(chat, &key, &blocks, Some(&author), cx, theme);
    Some(working_view::draft(key, shown, body, theme, ladder).into_any_element())
}

pub(crate) fn draft_under(
    chat: &Chat,
    pane: Pane,
    message: &ChatMessage,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let marks = beside(chat, pane, message.seq);
    let open = marks.iter().find(|shown| shown.draft.is_some())?;
    let key = format!("chat-message-{}-draft-{}", message.id, open.conversation);
    draft_of(chat, key, open, cx, theme, ladder)
}

pub(crate) fn pressable(
    id: String,
    shown: &Shown,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Stateful<view::Div> {
    let conversation = shown.conversation;
    let toggle = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.toggle_draft(conversation, cx);
    });
    working_view::mark(id, shown, theme, ladder)
        .role(Role::Button)
        .focusable()
        .on_click(toggle)
        .consumes_click()
}

pub(crate) fn draw_end(
    chat: &Chat,
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Chat>,
    frame: impl Fn(view::Stateful<view::Div>) -> view::Stateful<view::Div>,
) -> AnyElement {
    let marks = at_end(chat, pane);
    let more = more(chat);
    let faces: Vec<_> = (marks.iter())
        .map(|shown| {
            let id = format!("chat-working-{}", shown.conversation);
            pressable(id, shown, cx, theme, ladder)
        })
        .collect();
    let drafts: Vec<_> = (marks.iter())
        .filter_map(|shown| {
            let key = format!("chat-working-{}-draft", shown.conversation);
            draft_of(chat, key, shown, cx, theme, ladder)
        })
        .collect();
    let rows_per_page = chat.working_rows();
    let expand = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        let Some(room) = &mut chat.room else { return };
        let limit = room.working_limit.unwrap_or(rows_per_page);
        room.working_limit = Some(limit.saturating_add(rows_per_page));
        chat.settle_working(cx);
    });
    frame(
        div()
            .id(format!("chat-working-end-{pane:?}"))
            .w_full()
            .flex()
            .flex_col()
            .items_end()
            .gap(design::space::XXS)
            .when(!marks.is_empty(), |end| end.py(design::space::SM)),
    )
    .child(
        div()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(design::space::XS)
            .children(faces),
    )
    .children(drafts)
    .when(more, |end| {
        end.child(crate::ui::button(
            format!("working-more-{pane:?}"),
            "Show more",
            ladder,
            theme,
            expand,
        ))
    })
    .into_any_element()
}
