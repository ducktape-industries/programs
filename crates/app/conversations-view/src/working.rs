//! Where agents are working in the open conversation: who the `agents` trait says is at work there, one
//! standing question, each mark beside the message it answers or at the end of its pane, saying what its
//! turn is doing, and one more for the sessions the embedder names (`at_the_end.rs`). A step an agent
//! takes draws the marks that say it, and nothing around them.
use crate::message::ChatMessage;
use crate::{Control, Conversation, Pane};
use abi::open::Open;
use agents_trait::{PageRequest, PageRows, Stood, Which, Work as Mark};
use std::collections::BTreeMap;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Rems, Stateful};
use working_view::{Doing, Given, GivenHere, Shown, Spot, Turns, Unanswered};

/// The first marks of the conversation, and whether more follow them.
#[derive(Clone, Debug, PartialEq)]
struct Work {
    marks: Vec<Mark>,
    more: bool,
}

/// Who is at work in the open conversation: its first marks, as many as the reader asked to see,
/// what each one's turn does and, where a row says the work first (`names_on`, the network it is
/// read on), what gave it. `related` are the sessions an embedder names, at work or not, and `latest`
/// the steps of the one whose steps are in view. It moves at every step an agent takes, so a part that
/// draws some of it asks for just that (`Entity::tells`) and is drawn again when that alone moved.
#[derive(Default)]
pub(crate) struct Working {
    room: String,
    limit: u64,
    marks: Reread<Work>,
    related: Reread<Work>,
    says_since_when: bool,
    pub(crate) turns: Turns,
    pub(crate) latest: Option<Entity<crate::at_the_end::Latest>>,
    names_on: Option<String>,
    given: GivenHere,
}

/// What is drawn of a conversation's turn: `at`, since when it does that, only where that is said.
#[derive(PartialEq)]
struct Moved {
    doing: Doing,
    writes: bool,
    unanswered: Option<Unanswered>,
    at: Option<u64>,
    last_active: Option<u64>,
}

/// One mark, what its turn is doing and what gave it, where that is read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AtWork {
    pub(crate) mark: Mark,
    pub(crate) doing: Doing,
    pub(crate) given: Option<Given>,
}

impl From<PageRows<Open<Mark>>> for Work {
    fn from(page: PageRows<Open<Mark>>) -> Self {
        Work {
            marks: page.items.iter().filter_map(Open::read).collect(),
            more: page.next.is_some(),
        }
    }
}

impl Working {
    fn follow(
        &mut self,
        room: &str,
        rows: u64,
        names_on: Option<&str>,
        related: Option<&[u64]>,
        cx: &mut Context<Self>,
    ) {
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
        self.says_since_when = related.is_some();
        self.ask(cx);
        let Some(related) = related.filter(|related| !related.is_empty()) else {
            if !self.related.is_idle() {
                self.related = Reread::default();
                self.follow_turns(cx);
                cx.notify();
            }
            return;
        };
        let asked = agents_trait::ask::At {
            which: Which::These(related.to_vec()),
            page: PageRequest::first(related.len() as u64),
        };
        cx.stand(
            self,
            |work| &mut work.related,
            asked,
            Work::from,
            Self::follow_turns,
        );
    }

    pub(crate) fn related(&self) -> &[Mark] {
        self.related.ready().map_or(&[], |work| &work.marks)
    }

    /// Whether the sessions the embedder names were asked for and nothing of them came yet.
    pub(crate) fn is_asking_of_related(&self) -> bool {
        let nothing_came = self.related.ready().is_none() && self.related.failed().is_none();
        nothing_came && !self.related.is_idle()
    }

    /// Whether the work is done in this conversation or held for it, not only linked to it.
    pub(crate) fn belongs_here(&self, work: &Mark) -> bool {
        let is_this = |stood: &Stood| crate::place::of_address(&stood.at) == self.room;
        work.at.is_some() || work.held_for.as_ref().is_some_and(is_this)
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        let asked = agents_trait::ask::At {
            which: Which::At(crate::place::address(&self.room)),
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
        let working: Vec<u64> = self
            .marks()
            .iter()
            .chain(self.related())
            .map(|mark| mark.conversation)
            .collect();
        let of: fn(&mut Self) -> &mut Turns = |work| &mut work.turns;
        working_view::follow(self, of, Self::shows, working, cx);
    }

    pub(crate) fn hears(&mut self, heard: BTreeMap<u64, Doing>, cx: &mut Context<Self>) {
        let shown = self.shows();
        self.turns.hears(heard);
        if self.shows() != shown {
            cx.notify();
        }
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

    pub(crate) fn more(&self) -> bool {
        self.marks.ready().is_some_and(|work| work.more)
    }

    fn doing(&self, mark: &Mark) -> Doing {
        self.turns.doing(mark)
    }

    /// Each conversation writing a post here, and its agent.
    pub(crate) fn writers(&self) -> BTreeMap<u64, u64> {
        let writing = self.marks().iter().filter(|mark| self.turns.writes(mark));
        writing
            .map(|mark| (mark.conversation, mark.agent))
            .collect()
    }

    fn shows(&self) -> Vec<Moved> {
        let shown = self.marks().iter().chain(self.related()).map(|mark| {
            let still = self.turns.unanswered(mark.conversation);
            Moved {
                doing: match self.says_since_when {
                    true => self.turns.in_session(mark),
                    false => self.doing(mark),
                },
                writes: self.turns.writes(mark),
                unanswered: still.cloned(),
                at: self.turns.since(mark).filter(|_| self.says_since_when),
                last_active: self.turns.moved(mark).filter(|_| self.says_since_when),
            }
        });
        shown.collect()
    }

    /// Why no AI account answers what is asked in one pane, each provider told once: in the first of the
    /// `open` threads that waits for it, else in the room.
    fn standstills(&self, pane: Option<u64>, open: &[u64]) -> Vec<Unanswered> {
        let mut told: BTreeMap<&str, (Option<u64>, &Unanswered)> = BTreeMap::new();
        for mark in self.marks() {
            let still = self.turns.unanswered(mark.conversation);
            let still = still.filter(|_| self.doing(mark) == Doing::Unanswered);
            let Some(still) = still else {
                continue;
            };
            let thread = mark.thread().filter(|root| open.contains(root));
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
        let related = self
            .task_end(Pane::Timeline)
            .filter(|end| !end.finished)
            .map(|end| end.conversations.as_slice());
        match &self.room {
            Some(room) => work.update(cx, |work, cx| {
                work.follow(&room.id, rows, names_on, related, cx)
            }),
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
        match self.at_the_end.is_some() {
            true => {
                self.follow_latest(cx);
                self.follow_holds_here(cx);
            }
            false => self.settle_story(cx),
        }
        for pane in self.panes() {
            self.keep_the_line_of_work(pane);
        }
        let is_laid = |pane: Pane| {
            let listing = self.listing(pane);
            listing.map_or_else(
                || !self.task_foot(pane),
                |listing| listing.activity == ends_the_rows(self, pane),
            )
        };
        let are_laid = self.panes().into_iter().all(is_laid);
        if !are_laid {
            cx.notify();
        }
    }

    pub(crate) fn keep_the_line_of_work(&self, pane: Pane) {
        let is_read = self.reads.visible && self.listing(pane).is_some();
        if is_read && says_in_a_line(self, pane) {
            self.drawn(pane).borrow_mut().had_a_line_of_work = true;
        }
    }

    pub(crate) fn let_the_lines_of_work_go(&self) {
        for pane in self.panes() {
            self.drawn(pane).borrow_mut().had_a_line_of_work = false;
        }
    }

    pub(crate) fn follow_murmurs(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostFelt>(Haptic::Murmur, |chat, felt, _| {
            chat.feels_writing = felt.unwrap_or(false);
        })
        .detach();
    }

    pub(crate) fn work_link(&self, agent: u64, conversation: u64) -> Option<String> {
        working_view::work_link(
            &self.session.chain_id,
            self.agents.program()?,
            agent,
            conversation,
        )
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
    let agent = conversations_contract::Principal::Account(mark.agent);
    crate::ui::answering::name(chat, &agent)
}

/// What a conversation at work here does.
pub(crate) fn doing(chat: &Conversation, conversation: u64) -> Option<Doing> {
    chat.work().tells(move |work| {
        let mut marks = work.marks().iter();
        let mark = marks.find(|mark| mark.conversation == conversation)?;
        Some(work.doing(mark))
    })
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

/// Why no AI account answers what is asked in the pane. A thread that stands in a pane of its own says it
/// of its own work; one folded open under its message has the room's line in sight.
pub(crate) fn standstills(chat: &Conversation, pane: Pane) -> Vec<Unanswered> {
    if chat.inline_post().is_some() {
        return Vec::new();
    }
    let panes = chat.panes().into_iter();
    let beside = panes.filter(|pane| !chat.hangs(*pane));
    let open: Vec<u64> = beside.filter_map(Pane::root).collect();
    let root = pane.root();
    chat.work().tells(move |work| work.standstills(root, &open))
}

pub(crate) fn drawn(chat: &Conversation, pane: Pane) -> impl Fn(u64) -> bool + use<> {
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
            let agent = conversations_contract::Principal::Account(agent);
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
    if chat.in_flow(pane) {
        return chat.agent_at_foot(pane, Some(agent));
    }
    let tells_stories = chat.tells && !is_told_above(chat, pane);
    if !tells_stories {
        return false;
    }
    let mut at_the_end = at_the_end(chat, pane).into_iter();
    at_the_end.any(|one| one.mark.agent == agent && chat.now(pane, &one.mark).is_some())
}

pub(crate) fn ends(chat: &Conversation, pane: Pane) -> bool {
    if chat.in_flow(pane) {
        return chat.task_foot(pane);
    }
    let stand = more(chat) || !at_the_end(chat, pane).is_empty();
    stand && !is_told_above(chat, pane)
}

/// Whether a row of marks ends the pane's list, or keeps the room of those that did: over the field
/// they are said there instead.
pub(crate) fn ends_the_rows(chat: &Conversation, pane: Pane) -> bool {
    if chat.in_flow(pane) {
        return chat.task_foot(pane);
    }
    !crate::ui::strip::stands(chat) && (ends(chat, pane) || keeps_their_line(chat, pane))
}

/// Whether the room of the line that said who is at work in the pane stays.
pub(crate) fn keeps_their_line(chat: &Conversation, pane: Pane) -> bool {
    chat.drawn(pane).borrow().had_a_line_of_work
}

/// Whether a line of its own says who is at work in the pane: over the field, or as marks at the
/// pane's end. A story there is none, since the answer it tells of takes its place.
fn says_in_a_line(chat: &Conversation, pane: Pane) -> bool {
    if chat.in_flow(pane) {
        return false;
    }
    if crate::ui::strip::stands(chat) {
        return is_under_way_in(chat, pane);
    }
    let is_a_mark = |one: &AtWork| chat.now(pane, &one.mark).is_none();
    let any = || more(chat) || at_the_end(chat, pane).iter().any(is_a_mark);
    !is_told_above(chat, pane) && any()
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
) -> Stateful<Div> {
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

/// What stands at a pane's end: the marks that are beside no message in it, where its words begin,
/// under the stories of those told as one. `edge` is how far in the pane's rows are set.
pub(crate) fn draw_end(
    pane: Pane,
    edge: Rems,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Conversation>,
) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let id = format!("chat-working-end-{pane:?}");
    let end = cx.part(id.clone(), move |chat, _, cx| {
        let end = div().id(id.clone());
        end_of(chat, (pane, edge), end, cx, (&theme, &ladder))
    });
    end.into_any_element()
}

fn end_of(
    chat: &Conversation,
    (pane, edge): (Pane, Rems),
    end: Stateful<Div>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Stateful<Div> {
    if let Some(task) = chat.task_end(pane) {
        return end
            .w_full()
            .px(edge)
            .child(crate::ui::at_the_end::draw(chat, task, cx, theme, ladder));
    }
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
    let is_over = stories.is_empty() && marks.is_empty() && !more;
    let keeps_its_room = is_over && keeps_their_line(chat, pane);
    let faces: Vec<_> = (marks.iter())
        .map(|shown| {
            let id = format!("chat-working-{}", shown.key);
            pressable(chat, id, shown, cx, theme, ladder)
        })
        .collect();
    let words = crate::ui::columns::Columns::of(chat, pane, ladder).words();
    let line = div()
        .w_full()
        .pl(words)
        .pr(edge)
        .flex()
        .flex_wrap()
        .gap(design::space::XS)
        .when(keeps_its_room, |line| {
            line.h(working_view::height_of_a_mark(ladder))
        })
        .children(faces);
    end.w_full()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .when(!marks.is_empty() || keeps_its_room, |end| {
            end.py(design::space::SM)
        })
        .children((stories.into_iter()).map(|story| div().w_full().px(edge).child(story)))
        .child(line)
        .children(more.then(|| {
            let more = show_more(pane, cx, theme, ladder);
            div().w_full().flex().pl(words).pr(edge).child(more)
        }))
}

pub(crate) fn show_more(
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let expand = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.more_work(cx));
    let id = format!("working-more-{pane:?}");
    crate::ui::button(id, say!(show_more), ladder, theme, expand)
}

impl Conversation {
    pub(crate) fn more_work(&self, cx: &mut Context<Self>) {
        let rows = self.working_rows(cx);
        self.work().clone().update(cx, |work, cx| {
            work.limit = work.limit.saturating_add(rows);
            work.ask(cx);
        });
    }
}
