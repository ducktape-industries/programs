//! The open mail shown to an agent: its reader says whom once, and from then on a press opens their direct
//! conversation with that agent beside the mail. The view that draws the conversation asks for the next text
//! pressed for ([`NEXT_TEXT`]), is answered with the mail's words, and puts them among the files of what is
//! written there: nothing goes before it is sent.
use agents_trait::{AskableAgent, PageRequest, Whom, ask::Askable};
use borsh::{BorshDeserialize, BorshSerialize};
use conversations_contract::frame;
use email_contract::{ThreadId, Way};
use rooms_trait::Address;
use view::methods::{FrameAnswer, FrameAnswering};
use view::prelude::*;
use view::{FrameAsked, Seat};

use crate::Email;
use crate::told::{self, Told, Whole};

/// The list of whom to show a mail to.
pub(crate) const PICKER: &str = "email-show-to";
/// How many agents that list holds at once: a typed name finds any other.
const LISTED: u64 = 50;

/// What the view of a conversation asks its embedder for: a [`NextText`], answered with a [`HandedText`] once
/// there is one, or with nothing where none is to come (conversations' README, "Inside conversations").
pub(crate) const NEXT_TEXT: &str = "conversations.next_text";

/// The text for what is written `at` a place, once the one of the id `after` ended there.
#[derive(BorshSerialize, BorshDeserialize)]
pub(crate) struct NextText {
    pub(crate) at: Address,
    pub(crate) after: Option<String>,
}

/// Each press has an `id` of its own. `of` is the link of the mail, and `name` what the text is called as a
/// file.
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct HandedText {
    pub(crate) id: String,
    pub(crate) of: String,
    pub(crate) name: String,
    pub(crate) text: String,
}

#[derive(Default)]
pub(crate) struct Show {
    /// Whichever program keeps the conversations of two.
    rooms: Seat,
    first: Reread<Vec<AskableAgent>>,
    /// The agent a mail was shown to last, where it answers this reader still.
    last: Reread<(u64, Option<AskableAgent>)>,
    found: Reread<(String, Vec<AskableAgent>)>,
    pub(crate) picking: Option<Picking>,
    beside: Option<Beside>,
    /// The threads pressed for, until that conversation has them.
    on_their_way: Vec<OnItsWay>,
    asked: Option<Asked>,
}

/// The open ask of the view that draws the conversation with the agent `about`, until there is a mail to
/// answer it with.
struct Asked {
    ask: u64,
    about: u64,
}

/// The conversation that stands beside the mail.
struct Beside {
    agent: AskableAgent,
    /// The mail it was opened over last: where one page stands alone it covers no other.
    over: ThreadId,
}

struct OnItsWay {
    thread: ThreadId,
    text: Loadable<HandedText>,
}

/// The list of agents while it is open, and what is typed over it.
#[derive(Default)]
pub(crate) struct Picking {
    pub(crate) over: Option<Bounds<Pixels>>,
    pub(crate) active: usize,
    pub(crate) search: TextField,
    pub(crate) scroll: UniformListScrollHandle,
    /// The name entered: the first agent it finds is picked once that is known.
    entered: Option<String>,
}

impl Picking {
    fn typed(&self) -> String {
        self.search.text().trim().to_owned()
    }
}

impl Show {
    fn typed(&self) -> String {
        let typed = self.picking.as_ref().map(Picking::typed);
        typed.unwrap_or_default()
    }

    /// The agents the open list holds: those the name typed finds, or the first of all.
    pub(crate) fn listed(&self) -> &[AskableAgent] {
        let listed = match self.typed().is_empty() {
            true => self.first.ready(),
            false => self.found.ready().map(|(_, found)| found),
        };
        listed.map_or(&[], Vec::as_slice)
    }

    /// Whether what is listed is of the name typed, and not of the one before it.
    pub(crate) fn is_answered(&self) -> bool {
        let typed = self.typed();
        match typed.is_empty() {
            true => self.first.ready().is_some(),
            false => self.found.ready().is_some_and(|(of, _)| *of == typed),
        }
    }

    pub(crate) fn unfound(&self) -> Option<&Error> {
        match self.typed().is_empty() {
            true => self.first.failed(),
            false => self.found.failed(),
        }
    }
}

fn answers(ask: u64, body: Vec<u8>, cx: &mut Context<Email>) {
    let answered = cx.host().ask::<FrameAnswer>(FrameAnswering { ask, body });
    cx.land(answered, |_, _, _| {}).detach();
}

impl Email {
    /// Reads whom a mail may be shown to while one is open, and whom the name typed finds.
    pub(crate) fn look_for_agents(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account().filter(|_| self.route.thread().is_some()) else {
            return;
        };
        let asked = |of: Whom| Askable {
            account,
            of,
            page: PageRequest::first(LISTED),
        };
        cx.follow_seat(
            self,
            rooms_trait::NAME,
            |view| &mut view.show.rooms,
            |_, _| {},
        );
        cx.stand(
            self,
            |view| &mut view.show.first,
            asked(Whom::Anyone),
            |page| page.items,
            |_, _| {},
        );
        if let Some(last) = self.shown_last() {
            let read = move |page: agents_trait::PageRows<AskableAgent>| {
                (last, page.items.into_iter().next())
            };
            let of = asked(Whom::These(vec![last]));
            cx.stand(self, |view| &mut view.show.last, of, read, |_, _| {});
        }
        let typed = self.show.typed();
        if typed.is_empty() {
            return;
        }
        let of = typed.clone();
        let read = move |page: agents_trait::PageRows<AskableAgent>| (of.clone(), page.items);
        let named = asked(Whom::Named(typed.clone()));
        cx.stand(self, |view| &mut view.show.found, named, read, |_, _| {});
        self.enters_what_was_typed(&typed, cx);
    }

    fn enters_what_was_typed(&mut self, typed: &str, cx: &mut Context<Self>) {
        let is_answered = self.show.is_answered();
        let entered = self.show.picking.as_mut().and_then(|open| {
            let is_another = open.entered.as_deref() != Some(typed);
            open.entered.take_if(|_| is_answered | is_another)
        });
        if entered.as_deref() == Some(typed) {
            self.enters_agent(cx);
        }
    }

    pub(crate) fn look_for_agents_again(&mut self, cx: &mut Context<Self>) {
        (self.show.first, self.show.found) = (Reread::default(), Reread::default());
        cx.notify();
    }

    /// Whom a press shows the open mail to: whoever's conversation stands beside it, else the agent one
    /// was shown to last.
    pub(crate) fn shows_to(&self) -> Option<&AskableAgent> {
        let last = self.show.last.ready();
        let last = last.filter(|(of, _)| Some(*of) == self.shown_last());
        let last = last.and_then(|(_, agent)| agent.as_ref());
        let beside = self.show.beside.as_ref().map(|open| &open.agent);
        beside.or(last)
    }

    /// Whether an agent here answers this reader, a program keeps the conversation with it, and the mail
    /// that is open opened as far as it will by itself.
    pub(crate) fn may_show(&self) -> bool {
        let is_told = |last: u64| {
            let told = self.show.last.ready();
            told.is_some_and(|(of, _)| *of == last) | self.show.last.failed().is_some()
        };
        let answers = self.show.first.ready().is_some_and(|all| !all.is_empty());
        let is_known = self.shown_last().is_none_or(is_told);
        let talk = self.talk.as_ref();
        let has_opened = talk.is_some_and(|talk| !self.may_open_yet(&talk.get()));
        self.show.rooms.program().is_some() & answers & is_known & has_opened
    }

    /// The agent whose conversation is drawn beside the open mail.
    pub(crate) fn beside(&self) -> Option<&AskableAgent> {
        let is_at_a_mail = self.route.thread().is_some();
        let open = self.show.beside.as_ref().filter(|_| is_at_a_mail);
        open.map(|open| &open.agent)
    }

    /// Whether that conversation is in sight, where one page stands alone or not.
    pub(crate) fn sees_beside(&self, alone: bool) -> bool {
        let over = self.show.beside.as_ref().map(|open| open.over);
        let is_over_this = over == self.route.thread();
        self.beside().is_some() & (!alone | is_over_this)
    }

    /// The reader's direct conversation with the agent beside the mail, which is there to be written in
    /// whether or not anything was ever said in it.
    pub(crate) fn beside_link(&self) -> Option<String> {
        let reader = self.reader.as_ref()?;
        self.show.rooms.mint(&reader.chain, &[&self.room_beside()?])
    }

    fn room_beside(&self) -> Option<String> {
        let (reader, agent) = (self.account()?, self.beside()?);
        Some(rooms_trait::direct::between(reader, agent.agent))
    }

    pub(crate) fn frame_asked(&mut self, asked: &FrameAsked, cx: &mut Context<Self>) {
        let Some(ask) = asked.ask else {
            return;
        };
        let next = match asked.kind == NEXT_TEXT {
            true => frame::decode::<NextText>(&asked.body),
            false => None,
        };
        let after = next.and_then(|next| self.is_beside(&next.at).then_some(next.after));
        let (Some(after), Some(agent)) = (after, self.beside()) else {
            return answers(ask, Vec::new(), cx);
        };
        let about = agent.agent;
        self.ends_the_ask(cx);
        let has_ended = |text: &HandedText| Some(&text.id) == after.as_ref();
        let on_their_way = &mut self.show.on_their_way;
        on_their_way.retain(|one| !one.text.ready().is_some_and(has_ended));
        self.show.asked = Some(Asked { ask, about });
        self.hands_the_next(cx);
    }

    /// Whether `at` is the conversation beside the mail, and none its reader went on to from there.
    fn is_beside(&self, at: &Address) -> bool {
        let keeper = self.show.rooms.program();
        let room = keeper.zip(self.room_beside());
        room.is_some_and(|(keeper, room)| *at == Address::of(rooms_trait::room(keeper, &room)))
    }

    /// Answers the open ask with the mail that is next. It stays on its way until another ask names it, for
    /// a view that started over asks for it again.
    fn hands_the_next(&mut self, cx: &mut Context<Self>) {
        let next = self.show.on_their_way.first();
        let Some(text) = next.and_then(|next| next.text.ready()) else {
            return;
        };
        if let Some(asked) = self.show.asked.take() {
            answers(asked.ask, frame::encode(text), cx);
        }
    }

    pub(crate) fn ends_the_ask(&mut self, cx: &mut Context<Self>) {
        if let Some(asked) = self.show.asked.take() {
            answers(asked.ask, Vec::new(), cx);
        }
    }

    /// A view that left the screen stays until what it asked is answered, so the ask of a conversation that
    /// is drawn no more ends.
    pub(crate) fn lets_the_view_that_left_go(&mut self, alone: bool, cx: &mut Context<Self>) {
        let Some(about) = self.show.asked.as_ref().map(|asked| asked.about) else {
            return;
        };
        let is_drawn = self.sees_beside(alone) & self.beside_link().is_some();
        if !is_drawn || self.beside().is_none_or(|agent| agent.agent != about) {
            self.ends_the_ask(cx);
        }
    }

    /// A press that shows the open mail: to the agent it names, or to whoever is picked from the list it
    /// opens.
    pub(crate) fn shows(&mut self, cx: &mut Context<Self>) {
        match (self.shows_to().cloned(), self.route.thread()) {
            (Some(agent), Some(over)) => {
                self.show.beside = Some(Beside { agent, over });
                self.hands_the_mail(cx);
            }
            _ => self.toggles_agents(cx),
        }
        cx.notify();
    }

    pub(crate) fn toggles_agents(&mut self, cx: &mut Context<Self>) {
        self.show.picking = match self.show.picking {
            Some(_) => None,
            None => Some(Picking::default()),
        };
        cx.notify();
    }

    pub(crate) fn places_agents(
        &mut self,
        over: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unplaced = self.show.picking.as_mut();
        if let Some(open) = unplaced.filter(|open| open.over.is_none()) {
            open.over = Some(over);
            window.focus(design::picker_search(PICKER));
            cx.notify();
        }
    }

    pub(crate) fn moves_in_agents(&mut self, to: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.show.picking {
            open.active = to;
        }
        cx.notify();
    }

    pub(crate) fn closes_agents(&mut self, cx: &mut Context<Self>) {
        self.show.picking = None;
        cx.notify();
    }

    pub(crate) fn enters_agent(&mut self, cx: &mut Context<Self>) {
        let is_answered = self.show.is_answered();
        let Some(open) = &mut self.show.picking else {
            return;
        };
        if !is_answered {
            open.entered = Some(open.typed());
            return cx.notify();
        }
        let active = open.active;
        let listed = self.show.listed();
        let at = active.min(listed.len().saturating_sub(1));
        if let Some(agent) = listed.get(at).cloned() {
            self.picks_agent(agent, cx);
        }
    }

    /// Whoever is picked with no conversation open is shown the mail. Over an open one another agent's
    /// takes its place, and that agent sees nothing before a press shows it something.
    pub(crate) fn picks_agent(&mut self, agent: AskableAgent, cx: &mut Context<Self>) {
        self.show.picking = None;
        let Some(over) = self.route.thread() else {
            return cx.notify();
        };
        let picked = agent.agent;
        self.keep_shown_last(picked, cx);
        let before = self.show.beside.replace(Beside { agent, over });
        match before.map(|before| before.agent.agent) {
            None => self.hands_the_mail(cx),
            Some(before) if before != picked => self.show.on_their_way.clear(),
            Some(_) => {}
        }
        cx.notify();
    }

    pub(crate) fn puts_agent_away(&mut self, cx: &mut Context<Self>) {
        (self.show.beside, self.show.picking) = (None, None);
        self.show.on_their_way.clear();
        cx.notify();
    }

    /// Has the open mail written out for the conversation beside it, unless it is on its way there.
    fn hands_the_mail(&mut self, cx: &mut Context<Self>) {
        let Some(whole) = self.open_mail_whole() else {
            return;
        };
        let thread = whole.thread;
        let mailbox = self.at().map(|at| at.id);
        let Some(of) = self.link_to(mailbox, Some(thread)) else {
            return;
        };
        let is_going = self
            .show
            .on_their_way
            .iter()
            .any(|one| one.thread == thread);
        if is_going {
            return;
        }
        let host = cx.host();
        let told = async move {
            let id = host.fresh_id("mail").await?;
            let name = whole.name();
            let text = told::text(&host, whole).await;
            Ok(HandedText { id, of, name, text })
        };
        let telling = cx.land(told, move |view, told, cx| view.is_told(thread, told, cx));
        self.show.on_their_way.push(OnItsWay {
            thread,
            text: Loadable::Loading(telling),
        });
    }

    fn is_told(
        &mut self,
        thread: ThreadId,
        told: Result<HandedText, Error>,
        cx: &mut Context<Self>,
    ) {
        let on_their_way = &mut self.show.on_their_way;
        match told {
            Err(refusal) => {
                on_their_way.retain(|one| one.thread != thread);
                self.refused = Some(design::sentence(&refusal));
            }
            Ok(text) => {
                let mut on_their_way = on_their_way.iter_mut();
                if let Some(one) = on_their_way.find(|one| one.thread == thread) {
                    one.text = Loadable::Ready(text);
                }
            }
        }
        self.hands_the_next(cx);
        cx.notify();
    }

    fn open_mail_whole(&self) -> Option<Whole> {
        let talk = self.talk.as_ref()?.get();
        let held = talk.thread()?;
        let mails = held.mails.iter().rev().map(|mail| {
            let envelope = talk.envelope(mail.id).cloned();
            let by = match &mail.way {
                Way::In => None,
                Way::Out { by, .. } => Some(self.named(*by)),
            };
            Told {
                mail: mail.clone(),
                envelope,
                by,
                opened: talk.opened(mail.id).cloned(),
            }
        });
        Some(Whole {
            thread: talk.thread,
            address: self.at()?.address.clone(),
            opens: talk.opens(),
            mails: mails.collect(),
        })
    }
}
