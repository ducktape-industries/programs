//! Where agents are working in the open conversation: harness's Marks, one standing question for
//! the whole conversation, each mark beside the message it answers or at the end of its pane,
//! saying what its turn is doing, and felt as it writes by a reader who asked to feel it. A step an
//! agent takes draws the marks that say it, and nothing around them.
use crate::linked::Together;
use crate::message::ChatMessage;
use crate::{Control, Conversation, Pane};
use harness_contract::{ActivityState, Mark, PageRequest, PageResponse, PartialDelta};
use model_contract::Standstill;
use std::collections::{BTreeMap, BTreeSet};
use view::design::Ladder;
use view::prelude::*;
use working_view::{Doing, Given, GivenHere, Shown, Spot, Turns};

/// The first marks of the conversation, and whether more follow them.
#[derive(Clone, Debug, PartialEq)]
struct Work {
    marks: Vec<Mark>,
    more: bool,
}

/// Who is at work in the open conversation: its first marks, as many as the reader asked to see,
/// what each one's turn does and, where a row says the work first (`names_on`, the network it is
/// read on), what gave it. It moves at every step an agent takes, so a part that draws some of it
/// asks for just that (`Entity::tells`) and is drawn again when that alone moved.
#[derive(Default)]
pub(crate) struct Working {
    room: String,
    limit: u64,
    marks: Reread<Work>,
    turns: Turns,
    names_on: Option<String>,
    given: GivenHere,
}

/// One mark, what its turn is doing and what gave it, where that is read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AtWork {
    pub(crate) mark: Mark,
    pub(crate) doing: Doing,
    pub(crate) given: Option<Given>,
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

impl Working {
    fn follow(&mut self, room: &str, rows: u64, names_on: Option<&str>, cx: &mut Context<Self>) {
        if self.room != room {
            *self = Working {
                room: room.to_owned(),
                limit: rows,
                ..Working::default()
            };
            cx.notify();
        }
        if self.names_on.as_deref() != names_on {
            self.names_on = names_on.map(str::to_owned);
            self.follow_given(cx);
            cx.notify();
        }
        self.ask(cx);
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        let asked = harness_contract::ask::Marks {
            at: crate::place::address(&self.room),
            page: PageRequest::first(self.limit),
        };
        cx.stand(
            self,
            |work| &mut work.marks,
            asked,
            Work::from,
            |work, cx| {
                work.follow_turns(cx);
                work.follow_given(cx);
            },
        );
    }

    fn follow_turns(&mut self, cx: &mut Context<Self>) {
        let working: Vec<u64> = (self.marks().iter())
            .map(|mark| mark.conversation)
            .collect();
        let of: fn(&mut Self) -> &mut Turns = |work| &mut work.turns;
        working_view::follow(self, of, Self::shows, working, cx);
    }

    fn follow_given(&mut self, cx: &mut Context<Self>) {
        let (chain, marks) = match &self.names_on {
            Some(chain) => (chain.clone(), self.marks().to_vec()),
            None => Default::default(),
        };
        working_view::follow_given(self, |work| &mut work.given, &chain, &marks, cx);
    }

    fn rest(&mut self, cx: &mut Context<Self>) {
        if !self.room.is_empty() {
            *self = Working::default();
            cx.notify();
        }
    }

    pub(crate) fn marks(&self) -> &[Mark] {
        self.marks.ready().map_or(&[], |work| &work.marks)
    }

    fn more(&self) -> bool {
        self.marks.ready().is_some_and(|work| work.more)
    }

    fn doing(&self, mark: &Mark) -> Doing {
        self.turns.doing(mark.conversation, &mark.state)
    }

    fn shows(&self) -> Vec<(Doing, Option<Standstill>)> {
        let shown = self.marks().iter().map(|mark| {
            let still = self.turns.standstill(mark.conversation);
            (self.doing(mark), still.cloned())
        });
        shown.collect()
    }

    /// Why no AI account answers what is asked in one pane, each provider told once: in the first of the
    /// `open` threads that waits for it, else in the room.
    fn standstills(&self, pane: Option<u64>, open: &[u64]) -> Vec<Standstill> {
        let mut told: BTreeMap<&str, (Option<u64>, &Standstill)> = BTreeMap::new();
        for mark in self.marks() {
            let still = self.turns.standstill(mark.conversation);
            let still = still.filter(|_| self.doing(mark) == Doing::Unanswered);
            let Some(still) = still else {
                continue;
            };
            let thread = mark.place.root().filter(|root| open.contains(root));
            let (within, _) = told.entry(&still.provider).or_insert((thread, still));
            *within = within.or(thread);
        }
        let here = told.into_values().filter(|(within, _)| *within == pane);
        here.map(|(_, still)| still.clone()).collect()
    }

    fn those(&self, which: impl Fn(&Mark) -> bool) -> Vec<AtWork> {
        let those = self.marks().iter().filter(|mark| which(mark));
        let at_work = those.map(|mark| AtWork {
            mark: mark.clone(),
            doing: self.doing(mark),
            given: self.given.of(mark).cloned(),
        });
        at_work.collect()
    }

    pub(crate) fn at_work(&self, agent: u64) -> Option<bool> {
        let work = self.marks.ready()?;
        let own = work.marks.iter().filter(|mark| mark.agent == agent);
        let under_way: Vec<bool> = own.map(|mark| self.doing(mark).under_way()).collect();
        match under_way.is_empty() {
            true => (!work.more).then_some(false),
            false => under_way.contains(&true).then_some(true),
        }
    }
}

impl Conversation {
    pub(crate) fn hold_working(&mut self, cx: &mut Context<Self>) {
        let working = cx.new(|_| Working::default());
        cx.observe(&working, |chat, _, cx| chat.work_moved(cx))
            .detach();
        self.working = Some(working);
    }

    pub(crate) fn work(&self) -> &Entity<Working> {
        self.working.as_ref().expect("held since the view attached")
    }

    fn working_rows(&self, cx: &App) -> u64 {
        let line = self.layout.pixels(
            design::POINTER
                .body
                .line
                .unwrap_or(design::POINTER.body.size),
        );
        cx.measure(move |size| (f32::from(size.height) / line).ceil().max(1.) as u64)
    }

    pub(crate) fn follow_working(&mut self, cx: &mut Context<Self>) {
        let rows = self.working_rows(cx);
        let work = self.work().clone();
        let names_on = crate::ui::strip::stands(self).then_some(self.session.chain_id.as_str());
        match &self.room {
            Some(room) => work.update(cx, |work, cx| work.follow(&room.id, rows, names_on, cx)),
            None => work.update(cx, Working::rest),
        }
    }

    // The parts that draw a mark ask for it themselves, so the conversation is drawn again only
    // where the row its marks end a pane with comes or goes.
    fn work_moved(&mut self, cx: &mut Context<Self>) {
        if self.room.is_none() {
            return;
        }
        self.follow_forming(cx);
        self.follow_writing(cx);
        self.settle_story(cx);
        let is_laid = |pane: Pane| {
            let listing = self.listing(pane);
            listing.is_none_or(|listing| listing.activity == ends_the_rows(self, pane))
        };
        let are_laid = self.panes().into_iter().all(is_laid);
        if !are_laid {
            cx.notify();
        }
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
            true => (self.work().get().marks().iter())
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

fn more(chat: &Conversation) -> bool {
    chat.work().tells(Working::more)
}

fn shown(chat: &Conversation, at_work: &AtWork, cx: &App) -> Shown {
    let AtWork { mark, doing, .. } = at_work;
    Shown::saying(mark, doing.clone(), name(chat, mark), &chat.work_said, cx)
}

fn name(chat: &Conversation, mark: &Mark) -> String {
    let agent = chat_contract::Principal::Account(mark.agent);
    crate::ui::answering::name(chat, &agent)
}

fn stands_beside(mark: &Mark, seq: u64) -> bool {
    working_view::spot(mark, None, |root| root == seq) == Some(Spot::Beside(seq))
}

/// The agent and the conversation of each mark under a message's words.
pub(crate) fn who_is_beside(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
) -> Vec<(u64, u64)> {
    let takes_marks = pane == Pane::Timeline && !message.deleted;
    if !takes_marks {
        return Vec::new();
    }
    let seq = message.seq;
    chat.work().tells(move |work| {
        let beside = work.marks().iter().filter(|mark| stands_beside(mark, seq));
        beside.map(|mark| (mark.agent, mark.conversation)).collect()
    })
}

/// How the agents asked by a message or in its thread stand, in one word: at work where one is, else
/// waiting where no AI account answers.
pub(crate) fn stands_under(chat: &Conversation, message: &ChatMessage) -> Option<Together> {
    let seq = message.seq;
    chat.work().tells(move |work| {
        let marks = work.marks().iter().filter(|mark| stands_beside(mark, seq));
        let doings: Vec<Doing> = marks.map(|mark| work.doing(mark)).collect();
        match doings.iter().any(Doing::under_way) {
            true => Some(Together::at_work()),
            false => doings.contains(&Doing::Unanswered).then(Together::held),
        }
    })
}

/// One mark as a message's row draws it: the message it is under and the control the arrows are on.
pub(crate) struct Under<'a> {
    pub(crate) id: String,
    pub(crate) shown: &'a Shown,
    pub(crate) pane: Pane,
    pub(crate) seq: u64,
    pub(crate) on: Option<&'a Control>,
}

/// The marks under a message's words, drawn again without them at each step of theirs.
pub(crate) fn marks(
    chat: &Conversation,
    (pane, message): (Pane, &ChatMessage),
    on: Option<Control>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
    draws: fn(
        &Conversation,
        Under<'_>,
        &mut Context<Conversation>,
        (&Theme, &Ladder),
    ) -> AnyElement,
) -> Option<Memo> {
    if who_is_beside(chat, pane, message).is_empty() {
        return None;
    }
    let (seq, theme, ladder) = (message.seq, *theme, *ladder);
    let id = format!("chat-message-{}", message.id);
    let (names, chain) = (chat.names().clone(), chat.session.chain_id.clone());
    let deps = (id.clone(), pane, on.clone(), names, chain, ladder);
    Some(cx.memo(format!("{id}-marks"), deps, move |chat, _, cx| {
        let chat: &Conversation = chat;
        let beside = move |work: &Working| work.those(|mark| stands_beside(mark, seq));
        let faces: Vec<_> = (chat.work().tells(beside).iter())
            .map(|at_work| {
                let shown = shown(chat, at_work, cx);
                let under = Under {
                    id: format!("{id}-mark-{}", shown.key),
                    shown: &shown,
                    pane,
                    seq,
                    on: on.as_ref(),
                };
                draws(chat, under, cx, (&theme, &ladder))
            })
            .collect();
        working_view::under(format!("{id}-marks"), faces)
    }))
}

/// Why no AI account answers what is asked in the pane. A thread that stands in a pane of its own, or as a
/// topic beside the list, says it of its own work; one folded open under its message has the room's line
/// in sight.
pub(crate) fn standstills(chat: &Conversation, pane: Pane) -> Vec<Standstill> {
    if chat.inline_post().is_some() {
        return Vec::new();
    }
    let panes = chat.panes().into_iter();
    let beside = panes.filter(|pane| !chat.hangs(*pane));
    let open = beside.filter_map(Pane::root).chain(chat.topic_beside());
    let open: Vec<u64> = open.collect();
    let root = pane.root();
    chat.work().tells(move |work| work.standstills(root, &open))
}

fn drawn(chat: &Conversation, pane: Pane) -> impl Fn(u64) -> bool + use<> {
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
    let (root, drawn) = (pane.root(), drawn(chat, pane));
    let under_way = chat.work().tells(move |work| {
        let under_way = (work.marks().iter()).filter(|mark| work.doing(mark).under_way());
        let spotted = under_way.filter_map(|mark| {
            let spot = working_view::spot(mark, root, &drawn)?;
            Some((working_view::mark_key(mark), mark.agent, spot))
        });
        spotted.collect::<Vec<_>>()
    });
    let answers_the_reader = |spot: Spot| match spot {
        Spot::Beside(seq) => is_mine(seq),
        Spot::End => true,
    };
    (under_way.into_iter())
        .filter(|(_, _, spot)| answers_the_reader(*spot))
        .map(|(mark, agent, _)| {
            let agent = chat_contract::Principal::Account(agent);
            (mark, crate::ui::answering::name(chat, &agent))
        })
        .collect()
}

fn at_the_end(chat: &Conversation, pane: Pane) -> Vec<AtWork> {
    let (root, drawn) = (pane.root(), drawn(chat, pane));
    let ends = move |mark: &Mark| working_view::spot(mark, root, &drawn) == Some(Spot::End);
    let mut at_work = chat.work().tells(move |work| work.those(&ends));
    at_work.retain(|one| !chat.told_by_its_answer(pane, &one.mark));
    at_work
}

pub(crate) fn is_told_above(chat: &Conversation, pane: Pane) -> bool {
    // A card of one message is not where its room ends, so it says nothing there of the room's work.
    let says_none_at_its_end = chat.said_alone || chat.inline_post().is_some();
    says_none_at_its_end && pane == Pane::Timeline
}

/// Whether the agent stands at the pane's end as a face of its own, told as a story.
pub(crate) fn stands_at_the_end(chat: &Conversation, pane: Pane, agent: u64) -> bool {
    let tells_stories = chat.tells && !is_told_above(chat, pane);
    if !tells_stories {
        return false;
    }
    let mut at_the_end = at_the_end(chat, pane).into_iter();
    at_the_end.any(|one| one.mark.agent == agent && chat.now(pane, &one.mark).is_some())
}

pub(crate) fn ends(chat: &Conversation, pane: Pane) -> bool {
    let stand = more(chat) || !at_the_end(chat, pane).is_empty();
    stand && !is_told_above(chat, pane)
}

/// Whether a row of marks ends the pane's list: over the field they are said there instead.
pub(crate) fn ends_the_rows(chat: &Conversation, pane: Pane) -> bool {
    !crate::ui::strip::stands(chat) && ends(chat, pane)
}

/// Whether anything is under way in the pane, or may be past what was read.
pub(crate) fn is_under_way_in(chat: &Conversation, pane: Pane) -> bool {
    let root = pane.root();
    let is_here = move |mark: &Mark| working_view::spot(mark, root, |_| true).is_some();
    let any = move |work: &Working| work.more() || work.marks().iter().any(&is_here);
    chat.work().tells(any)
}

/// What is under way in the pane, each with who does it, and whether there is more.
pub(crate) fn under_way(chat: &Conversation, pane: Pane) -> (Vec<(String, AtWork)>, bool) {
    let root = pane.root();
    let is_here = move |mark: &Mark| working_view::spot(mark, root, |_| true).is_some();
    let stands_still = |one: &AtWork| {
        matches!(
            one.doing,
            Doing::Unanswered | Doing::Waiting | Doing::Held | Doing::Stopped
        )
    };
    let mut under_way = chat.work().tells(move |work| work.those(is_here));
    under_way.sort_by_key(stands_still);
    let named = under_way
        .into_iter()
        .map(|one| (name(chat, &one.mark), one));
    (named.collect(), more(chat))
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

/// What stands at a pane's end: the marks that are beside no message in it.
pub(crate) fn draw_end(
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Conversation>,
    frame: impl Fn(view::Stateful<view::Div>) -> view::Stateful<view::Div> + 'static,
) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let id = format!("chat-working-end-{pane:?}");
    let end = cx.part(id.clone(), move |chat, _, cx| {
        let end = div().id(id.clone());
        frame(end_of(chat, pane, end, cx, (&theme, &ladder)))
    });
    end.into_any_element()
}

fn end_of(
    chat: &Conversation,
    pane: Pane,
    end: view::Stateful<view::Div>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> view::Stateful<view::Div> {
    let (mut stories, mut marks) = (Vec::new(), Vec::new());
    for one in at_the_end(chat, pane) {
        let shown = shown(chat, &one, cx);
        let look = (theme, ladder);
        match crate::ui::story::at_work(chat, pane, (&one.mark, &shown), cx, look) {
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
    end.w_full()
        .flex()
        .flex_col()
        .items_end()
        .gap(design::space::XXS)
        .when(!marks.is_empty(), |end| end.py(design::space::SM))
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
}

pub(crate) fn show_more(
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let expand = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        let rows = chat.working_rows(cx);
        chat.work().clone().update(cx, |work, cx| {
            work.limit = work.limit.saturating_add(rows);
            work.ask(cx);
        });
    });
    let id = format!("working-more-{pane:?}");
    crate::ui::button(id, says!("Show more", "더 보기"), ladder, theme, expand)
}
