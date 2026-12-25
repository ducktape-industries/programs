//! Where agents are working in the open conversation: harness's Marks, one standing question for
//! the whole conversation, each mark beside the message it answers or at the end of its pane,
//! saying what its turn is doing, and felt as it writes by a reader who asked to feel it.
use crate::{Conversation, Pane};
use harness_contract::{ActivityState, Mark, PageRequest, PageResponse, PartialDelta};
use std::collections::{BTreeMap, BTreeSet};
use view::design::Ladder;
use view::prelude::*;
use working_view::{Doing, Shown, Spot};

/// The first marks of the conversation, and whether more follow them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Work {
    marks: Vec<Mark>,
    more: bool,
}

/// The answers being written here, each followed only while its reader feels it grow.
#[derive(Default)]
pub(crate) struct Murmurs {
    is_felt: bool,
    written: BTreeMap<u64, Written>,
}

struct Written {
    to: Option<(u64, u64)>,
    _heard: view::Standing,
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

    pub(crate) fn follow_murmurs(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostFelt>(Haptic::Murmur, |chat, felt, cx| {
            chat.murmurs.is_felt = felt.unwrap_or(false);
            chat.follow_writing(cx);
        })
        .detach();
    }

    pub(crate) fn follow_writing(&mut self, cx: &mut Context<Self>) {
        let writing: BTreeSet<u64> = match self.murmurs.is_felt && self.reads.visible {
            true => (works(self).iter())
                .filter(|work| work.state == ActivityState::Answering)
                .map(|work| work.conversation)
                .collect(),
            false => BTreeSet::new(),
        };
        let written = &mut self.murmurs.written;
        written.retain(|conversation, _| writing.contains(conversation));
        for conversation in writing {
            self.murmurs.written.entry(conversation).or_insert_with(|| {
                let asked = harness_contract::ask::PartialSince {
                    thread: conversation,
                    after: None,
                    page: PageRequest::first(1),
                };
                let heard = cx.watch(asked, move |chat, partial, cx| {
                    chat.answer_grew(conversation, partial, cx);
                });
                Written {
                    to: None,
                    _heard: heard,
                }
            });
        }
    }

    fn answer_grew(
        &mut self,
        conversation: u64,
        partial: Result<Option<PartialDelta>, Error>,
        cx: &mut Context<Self>,
    ) {
        let partial = match partial {
            Ok(partial) => partial,
            Err(refusal) => return cx.log_refused("an answer being written", &refusal),
        };
        let Some(written) = self.murmurs.written.get_mut(&conversation) else {
            return;
        };
        let to = partial.map(|partial| (partial.reply, partial.head.next_seq));
        let grew = written.to.is_some() && to > written.to;
        written.to = to;
        if grew {
            cx.haptic(Haptic::Murmur);
        }
    }

    pub(crate) fn work_link(&self, agent: u64, conversation: u64) -> Option<String> {
        working_view::work_link(&self.session.chain_id, agent, conversation)
    }

    pub(crate) fn open_work(&mut self, agent: u64, conversation: u64, cx: &mut Context<Self>) {
        let Some(link) = self.work_link(agent, conversation) else {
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

pub(crate) fn more(chat: &Conversation) -> bool {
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

pub(crate) fn answering_the_reader(chat: &Conversation, pane: Pane) -> BTreeMap<String, String> {
    let me = chat.me();
    let messages = chat.messages(pane);
    let is_mine = |seq| {
        let mut messages = messages.iter();
        messages.any(|message| message.seq == seq && Some(&message.from) == me.as_ref())
    };
    let drawn = drawn(chat, pane);
    let answers_the_reader = |work: &&Mark| match working_view::spot(work, pane.root(), &drawn) {
        Some(Spot::Beside(seq)) => is_mine(seq),
        Some(Spot::End) => true,
        None => false,
    };
    (works(chat).iter())
        .filter(|work| Doing::of(&work.state, None).under_way())
        .filter(answers_the_reader)
        .map(|work| {
            let agent = chat_contract::Principal::Account(work.agent);
            let name = crate::ui::answering::name(chat, &agent);
            (working_view::mark_key(work), name)
        })
        .collect()
}

fn standing_at(chat: &Conversation, pane: Pane, at: Spot) -> impl Iterator<Item = &Mark> {
    let drawn = drawn(chat, pane);
    (works(chat).iter())
        .filter(move |work| working_view::spot(work, pane.root(), &drawn) == Some(at))
        .filter(move |work| !chat.told_by_its_answer(pane, work))
}

pub(crate) fn is_told_above(chat: &Conversation, pane: Pane) -> bool {
    chat.said_alone && pane == Pane::Timeline
}

/// Whether the agent stands at the pane's end as a face of its own, told as a story.
pub(crate) fn stands_at_the_end(chat: &Conversation, pane: Pane, agent: u64) -> bool {
    let mut at_the_end = standing_at(chat, pane, Spot::End);
    let has_a_face = at_the_end.any(|work| work.agent == agent && chat.now(pane, work).is_some());
    has_a_face && !is_told_above(chat, pane)
}

pub(crate) fn ends(chat: &Conversation, pane: Pane) -> bool {
    let stand = more(chat) || standing_at(chat, pane, Spot::End).next().is_some();
    stand && !is_told_above(chat, pane)
}

pub(crate) fn under_way(chat: &Conversation, pane: Pane, cx: &App) -> Vec<Shown> {
    let in_the_pane = |work: &&Mark| working_view::spot(work, pane.root(), |_| true).is_some();
    let stands_still =
        |shown: &Shown| matches!(shown.doing, Doing::Waiting | Doing::Held | Doing::Stopped);
    let mut under_way: Vec<Shown> = (works(chat).iter())
        .filter(in_the_pane)
        .map(|work| shown(chat, work, cx))
        .collect();
    under_way.sort_by_key(stands_still);
    under_way
}

pub(crate) fn pressable(
    chat: &Conversation,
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
    let link = chat.work_link(agent, conversation);
    working_view::mark(id, shown, theme, ladder)
        .role(Role::Button)
        .focusable()
        .when_some(link, |mark, link| mark.resource(link))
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
    let (mut stories, mut marks) = (Vec::new(), Vec::new());
    for work in standing_at(chat, pane, Spot::End) {
        let shown = shown(chat, work, cx);
        let look = (theme, ladder);
        match crate::ui::story::at_work(chat, pane, (work, &shown), cx, look) {
            Some(story) => stories.push(story),
            None => marks.push(shown),
        }
    }
    let more = more(chat);
    let faces: Vec<_> = (marks.iter())
        .map(|shown| {
            let id = format!("chat-working-{}", shown.key);
            pressable(chat, id, shown, cx, theme, ladder)
        })
        .collect();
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
    .children(stories)
    .child(
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(design::space::XS)
            .children(faces),
    )
    .children(more.then(|| show_more(pane, cx, theme, ladder)))
    .into_any_element()
}

pub(crate) fn show_more(
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let expand = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        let rows_per_page = chat.working_rows(cx);
        let Some(room) = &mut chat.room else { return };
        let limit = room.working_limit.unwrap_or(rows_per_page);
        room.working_limit = Some(limit.saturating_add(rows_per_page));
        cx.notify();
    });
    let id = format!("working-more-{pane:?}");
    crate::ui::button(id, "Show more", ladder, theme, expand)
}
