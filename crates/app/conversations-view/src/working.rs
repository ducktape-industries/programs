//! Where agents are working in the open conversation: harness's Marks, one standing question for
//! the whole conversation, each mark beside the message it answers or at the end of its pane,
//! saying what its turn is doing.
use crate::{Conversation, Pane};
use harness_contract::{Mark, PageRequest, PageResponse};
use view::design::Ladder;
use view::prelude::*;
use working_view::{Doing, Shown, Spot};

#[derive(Clone, Debug)]
pub(crate) struct Work(pub(crate) PageResponse<Mark>);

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
    fn working_rows(&self, cx: &App) -> u64 {
        let line = self.layout.pixels(
            design::POINTER
                .body
                .line
                .unwrap_or(design::POINTER.body.size),
        );
        cx.measure(move |size| (f32::from(size.height) / line).ceil().max(1.) as u64)
    }

    fn working_ask(&mut self, cx: &App) -> Option<harness_contract::ask::Marks> {
        let held = self.room.as_ref()?.working_limit;
        let limit = held.unwrap_or_else(|| self.working_rows(cx));
        let room = self.room.as_mut()?;
        room.working_limit = Some(limit);
        Some(harness_contract::ask::Marks {
            at: crate::place::address(&room.id),
            page: PageRequest::first(limit),
        })
    }

    pub(crate) fn stand_working(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.working_ask(cx) else {
            return;
        };
        cx.live_then(
            self,
            |chat| &mut crate::room::room_of(chat).working,
            question,
            |page| Some(Work(page)),
            |chat, cx| chat.read_working(cx),
            |chat, cx| chat.follow_turns(cx),
        );
    }

    pub(crate) fn read_working(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.working_ask(cx) else {
            return;
        };
        cx.reread_then(
            self,
            |chat| &mut *crate::room::room_of(chat).working,
            move |_, cx| {
                let read = cx.host().query(question);
                async move { read.await.map(Work) }
            },
            |chat, cx| chat.read_working(cx),
            |chat, cx| chat.follow_turns(cx),
        );
    }

    fn follow_turns(&mut self, cx: &mut Context<Self>) {
        let working: Vec<u64> = (works(self).iter()).map(|work| work.conversation).collect();
        working_view::follow(
            self,
            |chat| &mut crate::room::room_of(chat).turns,
            doings,
            working,
            cx,
        );
    }

    pub(crate) fn open_work(&mut self, agent: u64, conversation: u64, cx: &mut Context<Self>) {
        let Some(link) = working_view::work_link(&self.session.chain_id, agent, conversation)
        else {
            return cx.host().log("no link to open: the session names no chain");
        };
        self.open_in_pane(link, cx);
    }
}

fn works(chat: &Conversation) -> &[Mark] {
    let page = chat.room.as_ref().and_then(|room| room.working.ready());
    page.map_or(&[], |work| &work.0.items)
}

fn doings(chat: &Conversation) -> Vec<Doing> {
    let turn = |work: &Mark| (chat.room.as_ref())?.turns.of(work.conversation);
    (works(chat).iter())
        .map(|work| Doing::of(&work.state, turn(work)))
        .collect()
}

fn more(chat: &Conversation) -> bool {
    let page = chat.room.as_ref().and_then(|room| room.working.ready());
    page.is_some_and(|work| work.0.next.is_some())
}

fn shown(chat: &Conversation, work: &Mark) -> Shown {
    let name = crate::ui::answering::name(chat, &chat_contract::Principal::Account(work.agent));
    let turn = (chat.room.as_ref()).and_then(|room| room.turns.of(work.conversation));
    Shown::of(work, turn, name)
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

pub(crate) fn pressable(
    id: String,
    shown: &Shown,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Stateful<view::Div> {
    let (agent, conversation) = (shown.agent, shown.conversation);
    let opens = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.open_work(agent, conversation, cx);
    });
    working_view::mark(id, shown, theme, ladder)
        .role(Role::Button)
        .focusable()
        .on_click(opens)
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
            let id = format!("chat-working-{}", shown.key);
            pressable(id, shown, cx, theme, ladder)
        })
        .collect();
    let expand = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        let rows_per_page = chat.working_rows(cx);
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
