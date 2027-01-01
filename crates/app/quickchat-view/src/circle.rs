//! The circle over every screen opens the talk going with its agent, beginning one if needed.
//! Which talks it holds, where it stands, its size and whether it is hidden are this device's.
//! It stays open only for this window.
mod drawn;
mod edges;
mod place;

use question_view::Asking;
use quickchat_contract::QuickchatId;
use view::design::Rim;
use view::methods::{Haptic, Method as _, OverAll, StoreChanges, WatchOverAll, refusal};
use view::prelude::*;

pub(crate) use place::{Extent, Place};
use place::{Held, Pulled, Screen, Stands, in_design};

use crate::going::Goes;
use crate::talk::{Reader, Talk};
use crate::{Quickchats, asking, words};

const HELD: &str = "circle/held";
const PLACE: &str = "circle/place";
const EXTENT: &str = "circle/extent";
pub(crate) const HIDDEN: &str = "circle/hidden";
pub(crate) const RENEWED: &str = "circle/renewed";

const A_KEY_MOVES_IT: f32 = 16.;

/// The talk the person turned to, and each the circle holds with its agent.
type Kept = (Option<QuickchatId>, Vec<(QuickchatId, Option<u64>)>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Grip {
    Picture,
    Bar,
    Name,
}

/// What the circle opens on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Front {
    /// Coming to a talk, or recovering words a previous build kept without one.
    Question,
    Talk(QuickchatId),
}

impl Front {
    pub(crate) fn talk(self) -> Option<QuickchatId> {
        match self {
            Front::Question => None,
            Front::Talk(quickchat) => Some(quickchat),
        }
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Circle {
    pub(crate) is_open: bool,
    /// The route heard last. The host may say it again to the view's next build, which is no press.
    routed: Option<String>,
    #[serde(skip)]
    was_routed: bool,
    #[serde(skip)]
    calls: Option<u32>,
    #[serde(skip)]
    is_read: bool,
    #[serde(skip)]
    reading: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) is_hidden: bool,
    #[serde(skip)]
    place: Option<Place>,
    #[serde(skip)]
    held: Option<(Grip, Held)>,
    #[serde(skip)]
    extent: Extent,
    #[serde(skip)]
    pulled: Option<Pulled>,
    /// What the person turned to in place of the talk going with whom they ask.
    #[serde(skip)]
    turned_to: Option<Front>,
    /// The talk New left, until the one that takes its place is in front.
    #[serde(skip)]
    pub(crate) left_by_new: Option<Goes>,
    /// What stands in it: that, else where the next words go; nothing until this is read.
    #[serde(skip)]
    front: Option<Front>,
    #[serde(skip)]
    talks: Vec<Entity<Talk>>,
    #[serde(skip)]
    kept: Kept,
    /// Whose conversation stands on the screen by now, in place of what is drawn here until it does.
    #[serde(skip)]
    shown: Option<QuickchatId>,
    /// The question just asked, until its conversation shows it.
    #[serde(skip)]
    asked: Option<String>,
    /// How tall the conversation stood last, so that it opens as tall again.
    #[serde(skip)]
    stood: Option<f32>,
    /// Whether the field in it takes the keys once it is known to be what stands there.
    #[serde(skip)]
    takes_the_keys: bool,
    /// Whether the reader has seen, where it was asked, how the question asked last ended.
    #[serde(skip)]
    is_question_seen: bool,
    /// How many times a person came to write in it.
    #[serde(skip)]
    opened: u64,
    /// The last of those, by which the conversation takes the keys once. There is none from when the
    /// agents are listed over it until a person comes back to write.
    #[serde(skip)]
    to_write: Option<u64>,
}

/// The question asked last while no conversation holds it: on its way, or kept from going until the
/// reader has seen that.
struct Unposted {
    rim: Rim,
    says: String,
}

impl Unposted {
    fn is_stopped(&self) -> bool {
        self.rim == Rim::Stopped
    }
}

impl Circle {
    /// Another reader's: nothing of the last one's stays, and only what is the window's own does.
    fn of_another_reader(&self, is_the_first: bool) -> Self {
        Circle {
            is_open: self.is_open & is_the_first,
            routed: self.routed.clone(),
            was_routed: self.was_routed,
            calls: self.calls,
            ..Circle::default()
        }
    }

    fn talk(&self, id: QuickchatId) -> Option<&Entity<Talk>> {
        self.talks.iter().find(|talk| talk.get().id == id)
    }

    pub(crate) fn talk_in_front(&self) -> Option<QuickchatId> {
        self.front.and_then(Front::talk)
    }

    fn front_talk(&self) -> Option<&Entity<Talk>> {
        self.talk_in_front().and_then(|front| self.talk(front))
    }

    /// Whoever writes in it next writes at once, in the talk or in the field.
    pub(crate) fn takes_up_the_keys(&mut self) {
        self.hands_the_keys_to_the_talk();
        self.takes_the_keys = true;
    }

    pub(crate) fn hands_the_keys_to_the_talk(&mut self) {
        self.opened += 1;
        self.to_write = Some(self.opened);
    }

    pub(crate) fn keeps_the_keys_from_the_talk(&mut self) {
        self.to_write = None;
    }
}

impl Quickchats {
    pub(crate) fn follow_the_circle(&mut self, cx: &mut Context<Self>) {
        cx.hear(cx.host().hosted(), |view, hosted, cx| {
            match hosted.is_some_and(|hosted| hosted.has(WatchOverAll::KIND)) {
                true => Self::follow_where_it_stands(cx),
                false => view.circle_stands(OverAll::Nowhere, cx),
            }
        })
        .detach();
        cx.follow::<StoreChanges>((), |view, key, cx| match key {
            Ok(key) if key == HIDDEN => view.read_whether_hidden(cx),
            Ok(key) if key == RENEWED => view.follow_a_renewal(cx),
            Ok(_) => {}
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("what another window keeps", &refused),
        })
        .detach();
    }

    fn follow_where_it_stands(cx: &mut Context<Self>) {
        cx.follow::<WatchOverAll>((), |view, stands, cx| {
            let stands = stands.unwrap_or_else(|refused| {
                cx.log_refused("where the circle stands", &refused);
                OverAll::Nowhere
            });
            view.circle_stands(stands, cx);
        })
        .detach();
    }

    /// Whether this is the view that stays over every screen.
    pub(crate) fn is_the_circle(&self) -> bool {
        matches!(self.over_all, Some(OverAll::Here { .. }))
    }

    pub(crate) fn has_a_circle(&self) -> bool {
        self.over_all == Some(OverAll::Elsewhere)
    }

    pub(crate) fn keeps_a_history(&self) -> bool {
        matches!(self.over_all, Some(OverAll::Nowhere | OverAll::Elsewhere))
    }

    fn circle_stands(&mut self, stands: OverAll, cx: &mut Context<Self>) {
        let was_the_circle = self.is_the_circle();
        let is_the_first = self.over_all.replace(stands).is_none();
        let is_another = is_the_first | (was_the_circle != self.is_the_circle());
        if is_another {
            self.read_the_circle(cx);
            self.read_history(cx);
        }
        if let OverAll::Here { calls } = stands {
            let before = self.circle.calls.replace(calls);
            if before.is_some_and(|before| before != calls) {
                self.unfold(cx);
            }
        }
        if let Some(route) = self.unopened_route.take() {
            self.routed(route, cx);
        }
        cx.notify();
    }

    pub(crate) fn seat_the_circle(&mut self, is_the_first: bool, cx: &mut Context<Self>) {
        self.circle = self.circle.of_another_reader(is_the_first);
        self.read_the_circle(cx);
    }

    fn read_the_circle(&mut self, cx: &mut Context<Self>) {
        if self.chain.is_none() {
            return;
        }
        if !self.is_the_circle() {
            return self.read_whether_hidden(cx);
        }
        let store = cx.store();
        let kept = store.get::<Kept>(HELD);
        let place = store.get::<Place>(PLACE);
        let extent = store.get::<Extent>(EXTENT);
        let hidden = store.get::<bool>(HIDDEN);
        let read = async move { (kept.await, place.await, extent.await, hidden.await) };
        self.circle.reading = Some(cx.hear(read, |view, (kept, place, extent, hidden), cx| {
            let kept = known(kept, cx).unwrap_or_default();
            view.circle.place = known(place, cx);
            view.circle.extent = known(extent, cx).unwrap_or_default();
            view.circle.is_hidden = known(hidden, cx).unwrap_or_default();
            if view.circle.is_hidden & view.circle.is_open {
                view.show_the_circle(cx);
            }
            view.circle.is_read = true;
            view.circle.kept = kept.clone();
            view.take_up_the_talks(kept, cx);
        }));
    }

    fn read_whether_hidden(&mut self, cx: &mut Context<Self>) {
        let hidden = cx.store().get::<bool>(HIDDEN);
        cx.land(hidden, |view, hidden, cx| {
            view.circle.is_hidden = known(hidden, cx).unwrap_or_default();
            view.circle.is_open &= !view.circle.is_hidden;
            cx.notify();
        })
        .detach();
    }

    fn follow_a_renewal(&mut self, cx: &mut Context<Self>) {
        let renewal = cx.store().get::<(QuickchatId, QuickchatId)>(RENEWED);
        cx.land(renewal, |view, renewal, cx| {
            if let Some(renewal) = known(renewal, cx) {
                view.history.follows(renewal);
                cx.notify();
            }
        })
        .detach();
    }

    fn take_up_the_talks(&mut self, (turned_to, talks): Kept, cx: &mut Context<Self>) {
        for (id, agent) in talks {
            self.hold(Talk::of(id, agent), cx);
        }
        let kept = turned_to.map(Front::Talk);
        self.circle.turned_to = self.circle.turned_to.or(kept);
        self.settle_the_front(cx);
        self.look_at_the_talks(cx);
    }

    /// Talks are followed for whoever reads here; one held already stays as it is.
    fn hold(&mut self, talk: Talk, cx: &mut Context<Self>) {
        if self.circle.talk(talk.id).is_some() {
            return;
        }
        let talk = cx.new(|_| talk);
        cx.observe(&talk, |view, _, cx| view.look_at_the_talks(cx))
            .detach();
        self.circle.talks.push(talk);
        self.follow_the_talks(cx);
    }

    pub(crate) fn follow_the_talks(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = self.reader() else {
            return;
        };
        for talk in self.circle.talks.clone() {
            talk.update(cx, |talk, cx| talk.follow(&reader, cx));
        }
    }

    fn reader(&self) -> Option<Reader> {
        Some(Reader {
            chain: self.chain.clone()?,
            runs_as: self.runs_as.clone(),
            account: self.account?,
        })
    }

    /// A talk that is not in front stays by the circle only while its agent is at work or it has
    /// something for the reader.
    fn look_at_the_talks(&mut self, cx: &mut Context<Self>) {
        let turned_to = self.circle.turned_to.and_then(Front::talk);
        let turned_to = turned_to.and_then(|talk| self.circle.talk(talk));
        if turned_to.is_some_and(|talk| talk.get().is_gone()) {
            self.circle.turned_to = None;
        }
        let front = self.circle.talk_in_front();
        self.circle.talks.retain(|talk| {
            let talk = talk.get();
            let stays = (Some(talk.id) == front) | talk.stays_by();
            stays & !talk.is_gone()
        });
        self.keep_the_talks(cx);
        cx.notify();
    }

    fn keep_the_talks(&mut self, cx: &mut Context<Self>) {
        let talks = self.circle.talks.iter().map(|talk| talk.get().kept());
        let turned_to = self.circle.turned_to.and_then(Front::talk);
        let kept: Kept = (turned_to, talks.collect());
        if self.circle.is_read & (self.circle.kept != kept) {
            cx.store().set(HELD, &kept);
            self.circle.kept = kept;
        }
    }

    pub(crate) fn routed(&mut self, route: String, cx: &mut Context<Self>) {
        match self.over_all {
            None => self.unopened_route = Some(route),
            Some(OverAll::Here { .. }) => self.route_to_the_circle(route, cx),
            Some(OverAll::Nowhere | OverAll::Elsewhere) => {
                let quickchat = words::route_of(&route);
                self.visits.routed();
                self.open(quickchat, cx);
                if quickchat.is_none() {
                    self.visits.leads_nowhere(&route, cx);
                }
            }
        }
    }

    fn route_to_the_circle(&mut self, route: String, cx: &mut Context<Self>) {
        let is_the_first = !std::mem::replace(&mut self.circle.was_routed, true);
        let is_said_again = is_the_first & (self.circle.routed.as_ref() == Some(&route));
        let quickchat = words::route_of(&route).filter(|_| !is_said_again);
        self.circle.routed = Some(route);
        if let Some(quickchat) = quickchat {
            self.bring_forward(Front::Talk(quickchat), cx);
        }
        cx.notify();
    }

    /// Whose picture the circle is: the agent's of the talk in front, else of whom a question goes to.
    pub(crate) fn agent_in_front(&self) -> Option<u64> {
        match self.circle.talk_in_front() {
            Some(_) => (self.circle.front_talk()).and_then(|talk| talk.tells(Talk::agent)),
            None => self.asks_whom(),
        }
    }

    /// Where the next words go to whom is asked: a field that says so where nobody can be. Nothing until
    /// that is read.
    fn goes_on(&self) -> Option<Front> {
        let offered = &self.offered;
        let is_nobody = self.account.is_none() | offered.is_nobody() | offered.failed().is_some();
        match self.asks_whom() {
            Some(agent) => self.going.with(agent),
            None => is_nobody.then_some(Front::Question),
        }
    }

    pub(crate) fn holds_a_question(&self) -> bool {
        let is_out = self.asking().sending() | self.agent_asked().is_some();
        is_out | !self.draft.is_blank()
    }

    fn settle_the_front(&mut self, cx: &mut Context<Self>) {
        let goes_on = self.goes_on();
        let field = self.holds_a_question().then_some(Front::Question);
        let turned_to = match self.circle.turned_to {
            Some(Front::Talk(id)) => Some(Front::Talk(id)),
            _ => field,
        };
        self.circle.turned_to = turned_to.filter(|_| turned_to != goes_on);
        self.turns(self.circle.turned_to.or(goes_on), cx);
    }

    /// Back from what the person turned to.
    pub(crate) fn turns_back(&mut self, cx: &mut Context<Self>) {
        self.circle.turned_to = None;
        self.turns(self.goes_on(), cx);
    }

    /// Back from this talk, where the person had turned to it.
    pub(crate) fn turns_back_from(&mut self, quickchat: QuickchatId, cx: &mut Context<Self>) {
        if self.circle.turned_to == Some(Front::Talk(quickchat)) {
            self.turns_back(cx);
        }
    }

    /// What stands in it from here on, which no hand holds an edge of yet. The field that comes in place
    /// of a talk renewed here takes the keys, as the talk had them.
    fn turns(&mut self, front: Option<Front>, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.circle.front, front);
        if before == front {
            return;
        }
        self.let_the_edge_go(cx);
        self.circle.shown = None;
        self.circle.asked = None;
        self.circle.stood = None;
        self.told = None;
        let left = before.and_then(Front::talk);
        self.circle.takes_the_keys |= left.is_some_and(|left| self.going.is_renewing(left));
        if let Some(talk) = front.and_then(Front::talk) {
            let goes_on = self.going.talk(talk);
            self.keep_a_renewal(goes_on, cx);
            let agent = goes_on.map(|shown| shown.agent);
            self.hold(Talk::of(talk, agent), cx);
        }
        self.look_at_the_talks(cx);
    }

    /// The talk that took the place of the one New left is kept for the history, which is another view.
    fn keep_a_renewal(&mut self, goes_on: Option<Goes>, cx: &mut Context<Self>) {
        let Some(goes_on) = goes_on else {
            return;
        };
        let takes_its_place =
            |left: &mut Goes| (left.agent == goes_on.agent) & (left.id != goes_on.id);
        if let Some(left) = self.circle.left_by_new.take_if(takes_its_place) {
            cx.store().set(RENEWED, &(left.id, goes_on.id));
        }
    }

    /// Opens on what the person turns to.
    pub(crate) fn bring_forward(&mut self, front: Front, cx: &mut Context<Self>) {
        self.circle.turned_to = Some(front);
        self.settle_the_front(cx);
        self.unfold(cx);
    }

    fn unfold(&mut self, cx: &mut Context<Self>) {
        self.circle.is_open = true;
        self.picking = None;
        self.circle.takes_up_the_keys();
        if self.circle.is_hidden {
            self.show_the_circle(cx);
        }
        self.look_at_the_talks(cx);
    }

    /// An empty field the person turned to is not kept for them.
    pub(crate) fn fold(&mut self, cx: &mut Context<Self>) {
        self.circle.is_open = false;
        self.circle.shown = None;
        if (self.circle.turned_to == Some(Front::Question)) & !self.holds_a_question() {
            self.turns_back(cx);
        }
        self.let_the_edge_go(cx);
        self.picking = None;
        self.look_at_the_talks(cx);
    }

    fn press_the_circle(&mut self, cx: &mut Context<Self>) {
        match self.circle.is_open {
            false => self.unfold(cx),
            true => self.fold(cx),
        }
    }

    /// Whether a press on the name in the open circle lists the agents to turn to in place of that one.
    /// While a question has no conversation yet, whom it went to is settled.
    fn lists_the_agents(&self) -> bool {
        let is_settled = self.asking().sending() | self.agent_asked().is_some();
        self.offered.is_a_choice() & !is_settled
    }

    /// Puts away what is open. The talk going on waits in the folded circle, and one the person turned to
    /// is found where it was, but stays by the circle while its agent is at work or asks the reader for
    /// something.
    fn close(&mut self, cx: &mut Context<Self>) {
        self.turns_back(cx);
        self.fold(cx);
    }

    /// Opens the talk in it as a quickchat of its own, in a pane. One the person turned to is there alone
    /// from then on.
    fn open_whole(&mut self, cx: &mut Context<Self>) {
        let whole = self.circle.talk_in_front();
        let link = whole.and_then(|whole| self.link_to(whole));
        let Some(link) = link else {
            return;
        };
        cx.host().open_link_beside(&link);
        self.turns_back(cx);
        let front = self.circle.talk_in_front();
        self.circle.talks.retain(|talk| {
            let talk = Some(talk.get().id);
            (talk != whole) | (talk == front)
        });
        self.fold(cx);
    }

    pub(crate) fn asked_in_the_circle(
        &mut self,
        (quickchat, agent): (QuickchatId, u64),
        question: &str,
        cx: &mut Context<Self>,
    ) {
        self.hold(Talk::asked(quickchat, agent), cx);
        if self.circle.front == Some(Front::Question) {
            self.circle.turned_to = Some(Front::Talk(quickchat));
            self.settle_the_front(cx);
            self.circle.asked = Some(question.to_owned());
            self.circle.hands_the_keys_to_the_talk();
        }
        self.look_at_the_talks(cx);
    }

    pub(crate) fn a_question_ended(&mut self) {
        self.circle.is_question_seen = false;
    }

    fn unposted(&self) -> Option<Unposted> {
        let stopped = |says| Unposted {
            rim: Rim::Stopped,
            says,
        };
        let unseen = |says| (!self.circle.is_question_seen).then(|| stopped(says));
        match self.asking() {
            Asking::Idle => None,
            Asking::Sending { .. } => Some(Unposted {
                rim: Rim::Thinks,
                says: words::title_of(&self.words_asked()).unwrap_or_default(),
            }),
            Asking::InDoubt { .. } => unseen(say!(sent_but_no_answer_came).to_owned()),
            Asking::Refused(why) => unseen(words::not_sent(why)),
        }
    }

    fn hide_the_circle(&mut self, cx: &mut Context<Self>) {
        self.circle.is_hidden = true;
        cx.store().set(HIDDEN, &true);
        self.fold(cx);
    }

    pub(crate) fn show_the_circle(&mut self, cx: &mut Context<Self>) {
        self.circle.is_hidden = false;
        cx.store().remove(HIDDEN);
        cx.notify();
    }

    /// How large a person made what is open here. A question to ask is one field, which has no other height.
    fn extent(&self) -> Extent {
        let extent = self.circle.extent;
        Extent {
            tall: extent.tall.filter(|_| self.holds_a_talk()),
            ..extent
        }
    }

    /// Whether words stand in what is open here, and no question yet to be sent.
    fn holds_a_talk(&self) -> bool {
        (self.circle.front != Some(Front::Question)) | self.asking().sending()
    }

    fn stands(&self, screen: &Screen) -> Stands {
        let place = Place::of(self.circle.place, screen);
        place.stands_in(self.extent(), screen)
    }

    fn put(&mut self, at: (f32, f32), screen: &Screen, cx: &mut Context<Self>) {
        let place = Place::dropped(at, screen);
        self.circle.place = Some(place);
        cx.store().set(PLACE, &place);
        cx.notify();
    }

    fn drag(&mut self, grip: Grip, by: (Pixels, Pixels), window: &Window, cx: &mut Context<Self>) {
        let screen = screen(window);
        let mut held = match self.circle.held {
            Some((taken, _)) if taken != grip => return,
            Some((_, held)) => held,
            None => Held::from(self.stands(&screen).centre(&screen)),
        };
        let was_near = held.is_near_the_drop(&screen);
        let rem = window.rem_size();
        held.goes((in_design(by.0, rem), in_design(by.1, rem)));
        if held.is_near_the_drop(&screen) & !was_near {
            cx.haptic(Haptic::Catch);
        }
        if held.is_lifted {
            self.picking = None;
        }
        self.circle.held = Some((grip, held));
        cx.notify();
    }

    fn release(&mut self, grip: Grip, window: &mut Window, cx: &mut Context<Self>) {
        if self.circle.held.is_some_and(|(taken, _)| taken != grip) {
            return;
        }
        let held = self.circle.held.take();
        let Some((_, held)) = held.filter(|(_, held)| held.is_lifted) else {
            return match grip {
                Grip::Picture => self.press_the_circle(cx),
                Grip::Name if self.lists_the_agents() => self.toggle_the_agents(window, cx),
                Grip::Bar if self.picking.is_some() => self.put_the_agents_away(cx),
                Grip::Name | Grip::Bar => (),
            };
        };
        let screen = screen(window);
        match held.is_near_the_drop(&screen) {
            true => self.hide_the_circle(cx),
            false => self.put(held.at(&screen), &screen, cx),
        }
    }

    fn key_on_the_circle(&mut self, key: &str, window: &Window, cx: &mut Context<Self>) {
        let step = match key {
            "delete" | "backspace" => return self.hide_the_circle(cx),
            "escape" => return self.fold(cx),
            "left" => (-A_KEY_MOVES_IT, 0.),
            "right" => (A_KEY_MOVES_IT, 0.),
            "up" => (0., -A_KEY_MOVES_IT),
            "down" => (0., A_KEY_MOVES_IT),
            _ => return,
        };
        let screen = screen(window);
        let (x, y) = self.stands(&screen).centre(&screen);
        self.put((x + step.0, y + step.1), &screen, cx);
    }

    fn frame_is_there(&mut self, quickchat: QuickchatId, cx: &mut Context<Self>) {
        let is_new = self.circle.shown != Some(quickchat);
        if (self.circle.talk_in_front() == Some(quickchat)) & is_new {
            self.circle.shown = Some(quickchat);
            self.circle.asked = None;
            cx.notify();
        }
    }

    fn frame_stands(&mut self, quickchat: QuickchatId, height: f32, cx: &mut Context<Self>) {
        if self.circle.talk_in_front() == Some(quickchat) {
            self.circle.stood = Some(height);
            self.frame_is_there(quickchat, cx);
        }
    }

    pub(crate) fn settle_the_circle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_going(self.agent_in_front().or_else(|| self.asks_whom()), cx);
        self.settle_the_front(cx);
        self.follow_the_seal(cx);
        let is_open = self.circle.is_open & self.circle.is_read;
        self.circle.held = self
            .circle
            .held
            .filter(|(grip, _)| !self.circle.is_hidden && (is_open || *grip == Grip::Picture));
        let is_asking = is_open & (self.circle.front == Some(Front::Question));
        if let Some(agent) = self.chosen().filter(|_| is_asking) {
            self.prepare_to_write(agent, cx);
        }
        self.circle.is_question_seen |= is_asking;
        let is_known = is_open & self.circle.front.is_some();
        let takes_the_keys = is_known && std::mem::take(&mut self.circle.takes_the_keys);
        if takes_the_keys & self.holds_a_question() & !self.holds_a_talk() & self.has_whom_to_ask()
        {
            window.focus(asking::DRAFT);
        }
        let showing = self.circle.talk_in_front().filter(|_| is_open);
        cx.set_showing(showing.map(|id| id.to_string()).unwrap_or_default());
    }
}

fn screen(window: &Window) -> Screen {
    Screen::of(window.viewport_size(), window.rem_size(), &window.ladder())
}

fn known<T>(read: Result<Option<T>, Error>, cx: &mut Context<Quickchats>) -> Option<T> {
    match read {
        Ok(kept) => kept,
        Err(refused) => {
            cx.log_refused("what the circle keeps", &refused);
            None
        }
    }
}
