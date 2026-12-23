//! Where agents are working in the open conversation: harness's Marks, one standing question for
//! the whole conversation, each mark beside the message it answers or at the end of its pane,
//! saying what its turn is doing.
use crate::{Conversation, Pane};
use harness_contract::{Mark, PageRequest, PageResponse};
use view::design::Ladder;
use view::prelude::*;
use working_view::{Doing, Shown, Spot};

/// The first marks of the conversation, and whether more follow them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Work {
    marks: Vec<Mark>,
    more: bool,
}

impl From<PageResponse<Mark>> for Work {
    fn from(page: PageResponse<Mark>) -> Self {
        Work {
            marks: page.items,
            more: page.next.is_some(),
        }
    }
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

    pub(crate) fn follow_working(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.working_ask(cx) else {
            return;
        };
        cx.stand(
            self,
            |chat| &mut crate::room::room_of(chat).working,
            question,
            Work::from,
            Self::follow_marks,
        );
    }

    fn follow_marks(&mut self, cx: &mut Context<Self>) {
        self.follow_turns(cx);
        self.follow_forming(cx);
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

pub(crate) fn works(chat: &Conversation) -> &[Mark] {
    let page = chat.room.as_ref().and_then(|room| room.working.ready());
    page.map_or(&[], |work| &work.marks)
}

pub(crate) fn at_work(chat: &Conversation, agent: u64) -> Option<bool> {
    let work = chat.room.as_ref()?.working.ready()?;
    let own = work.marks.iter().filter(|mark| mark.agent == agent);
    let under_way: Vec<bool> = own
        .map(|mark| Doing::of(&mark.state, None).under_way())
        .collect();
    match under_way.is_empty() {
        true => (!work.more).then_some(false),
        false => under_way.contains(&true).then_some(true),
    }
}

fn doings(chat: &Conversation) -> Vec<Doing> {
    let turn = |work: &Mark| (chat.room.as_ref())?.turns.of(work.conversation);
    (works(chat).iter())
        .map(|work| Doing::of(&work.state, turn(work)))
        .collect()
}

fn more(chat: &Conversation) -> bool {
    let page = chat.room.as_ref().and_then(|room| room.working.ready());
    page.is_some_and(|work| work.more)
}

fn shown(chat: &Conversation, work: &Mark, cx: &App) -> Shown {
    let name = crate::ui::answering::name(chat, &chat_contract::Principal::Account(work.agent));
    let none = working_view::Turns::default();
    let turns = chat.room.as_ref().map_or(&none, |room| &room.turns);
    Shown::of(work, turns, name, cx)
}

pub(crate) fn beside(chat: &Conversation, pane: Pane, seq: u64, cx: &App) -> Vec<Shown> {
    (standing_at(chat, pane, Spot::Beside(seq)))
        .map(|work| shown(chat, work, cx))
        .collect()
}

fn drawn(chat: &Conversation, pane: Pane) -> impl Fn(u64) -> bool {
    let messages = chat.messages(pane);
    move |seq| (messages.iter()).any(|message| message.seq == seq && !message.deleted)
}

fn standing_at(chat: &Conversation, pane: Pane, at: Spot) -> impl Iterator<Item = &Mark> {
    let drawn = drawn(chat, pane);
    (works(chat).iter())
        .filter(move |work| working_view::spot(work, pane.root(), &drawn) == Some(at))
}

pub(crate) fn ends(chat: &Conversation, pane: Pane) -> bool {
    more(chat) || standing_at(chat, pane, Spot::End).next().is_some()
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
    let marks: Vec<Shown> = (standing_at(chat, pane, Spot::End))
        .map(|work| shown(chat, work, cx))
        .collect();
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
        cx.notify();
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
            .w_full()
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
