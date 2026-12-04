//! Where agents are working in the open conversation: harness's Working, one standing question for
//! the whole conversation, each mark beside the message it answers or at the end of its pane.
use crate::message::ChatMessage;
use crate::{Conversation, Pane};
use harness::{PageRequest, PageResponse, Working};
use view::design::Ladder;
use view::prelude::*;
use working_view::{Shown, Spot};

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

impl Conversation {
    fn working_rows(&self) -> u64 {
        let line = self.layout.pixels(
            design::POINTER
                .body
                .line
                .unwrap_or(design::POINTER.body.size),
        );
        (self.layout.viewport.1 / line).ceil().max(1.) as u64
    }

    fn working_ask(&self) -> Option<harness::ask::Working> {
        let room = self.room.as_ref()?;
        let limit = room.working_limit.unwrap_or_else(|| self.working_rows());
        Some(harness::ask::Working {
            at: crate::place::address(&room.id),
            page: PageRequest::first(limit),
        })
    }

    pub(crate) fn stand_working(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.working_ask() else {
            return;
        };
        cx.live(
            self,
            |chat| &mut crate::room::room_of(chat).working,
            question,
            |page| Some(Work(page)),
            |chat, cx| chat.read_working(cx),
        );
    }

    pub(crate) fn read_working(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.working_ask() else {
            return;
        };
        cx.reread(
            self,
            |chat| &mut *crate::room::room_of(chat).working,
            move |_, cx| {
                let read = cx.host().query(question);
                async move { read.await.map(Work) }
            },
            |chat, cx| chat.read_working(cx),
        );
    }

    pub(crate) fn toggle_draft(&mut self, conversation: u64, cx: &mut Context<Self>) {
        let open = self.draft_open == Some(conversation);
        self.draft_open = (!open).then_some(conversation);
        cx.notify();
    }
}

fn works(chat: &Conversation) -> &[Working] {
    let page = chat.room.as_ref().and_then(|room| room.working.ready());
    page.map_or(&[], |work| &work.0.items)
}

fn more(chat: &Conversation) -> bool {
    let page = chat.room.as_ref().and_then(|room| room.working.ready());
    page.is_some_and(|work| work.0.next.is_some())
}

fn shown(chat: &Conversation, work: &Working) -> Shown {
    let name = crate::ui::answering::name(chat, &chat::Principal::Account(work.agent));
    Shown::of(work, name, chat.draft_open)
}

pub(crate) fn beside(chat: &Conversation, pane: Pane, seq: u64) -> Vec<Shown> {
    standing_at(chat, pane, Spot::Beside(seq))
}

fn at_end(chat: &Conversation, pane: Pane) -> Vec<Shown> {
    standing_at(chat, pane, Spot::End)
}

fn drawn(chat: &Conversation, pane: Pane) -> impl Fn(u64) -> bool {
    let messages = chat.messages(pane);
    move |seq| (messages.iter()).any(|message| message.seq == seq && !message.deleted)
}

fn standing_at(chat: &Conversation, pane: Pane, at: Spot) -> Vec<Shown> {
    let drawn = drawn(chat, pane);
    works(chat)
        .iter()
        .filter(|work| working_view::spot(work, pane.root(), &drawn) == Some(at))
        .map(|work| shown(chat, work))
        .collect()
}

pub(crate) fn ends(chat: &Conversation, pane: Pane) -> bool {
    more(chat) || !at_end(chat, pane).is_empty()
}

fn draft_of(
    chat: &Conversation,
    key: String,
    shown: &Shown,
    cx: &mut Context<Conversation>,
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
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
    cx: &mut Context<Conversation>,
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
    cx: &mut Context<Conversation>,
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
    chat: &Conversation,
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Conversation>,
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
        chat.stand_working(cx);
        chat.read_working(cx);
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
