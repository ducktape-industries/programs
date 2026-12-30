//! The circle that stands over every screen where the host keeps a place for one (`host.over_all`):
//! an agent's face, the talk it opens, and the talks it still holds. What it holds, where it was left,
//! how large a person made what it opens and whether it is hidden are this device's; that a talk is open
//! lasts as long as the window does.
mod drawn;
mod edges;
mod place;

use quickchat_ask::Asking;
use quickchat_contract::QuickchatId;
use view::design::Rim;
use view::methods::{Haptic, Method as _, OverAll, StoreChanges, WatchOverAll, refusal};
use view::prelude::*;

pub(crate) use place::{Extent, Place};
use place::{Held, Pulled, Screen, Stands, in_design};

use crate::asking::Opener;
use crate::talk::{Reader, Talk};
use crate::{Quickchats, asking, words};

const HELD: &str = "circle/held";
const PLACE: &str = "circle/place";
const EXTENT: &str = "circle/extent";
pub(crate) const HIDDEN: &str = "circle/hidden";

const A_KEY_MOVES_IT: f32 = 16.;

/// The talk in the circle, and each it holds: its number, its agent and the last message seen of it.
type Kept = (Option<QuickchatId>, Vec<(QuickchatId, Option<u64>, u64)>);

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
    held: Option<Held>,
    #[serde(skip)]
    extent: Extent,
    #[serde(skip)]
    pulled: Option<Pulled>,
    #[serde(skip)]
    pub(crate) front: Option<QuickchatId>,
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

    fn front_talk(&self) -> Option<&Entity<Talk>> {
        self.front.and_then(|front| self.talk(front))
    }

    pub(crate) fn hands_the_keys_to_the_talk(&mut self) {
        self.opened += 1;
        self.to_write = Some(self.opened);
    }

    pub(crate) fn keeps_the_keys_from_the_talk(&mut self) {
        self.to_write = None;
    }

    fn turns_to(&mut self, front: Option<QuickchatId>) {
        if self.front != front {
            self.front = front;
            self.shown = None;
            self.asked = None;
            self.stood = None;
            self.pulled = None;
        }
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

    fn take_up_the_talks(&mut self, (front, talks): Kept, cx: &mut Context<Self>) {
        for (id, agent, seen) in talks {
            self.hold(Talk::of(id, agent, seen), cx);
        }
        if self.circle.front.is_none() {
            self.circle
                .turns_to(front.filter(|front| self.circle.talk(*front).is_some()));
        }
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

    /// The open talk is seen as it goes on; any other stays by the circle only while its agent is at
    /// work or it has something for the reader.
    fn look_at_the_talks(&mut self, cx: &mut Context<Self>) {
        let front = self.circle.front_talk().cloned();
        if front.as_ref().is_some_and(|front| front.get().is_gone()) {
            self.circle.turns_to(None);
        }
        if let Some(front) = front.filter(|_| self.circle.is_open) {
            front.update(cx, |talk, cx| talk.see(cx));
        }
        let front = self.circle.front;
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
        let kept: Kept = (self.circle.front, talks.collect());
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
            self.hold(Talk::of(quickchat, None, 0), cx);
            self.bring_forward(Some(quickchat), cx);
        }
        cx.notify();
    }

    /// Whose picture the circle is: the agent's of the talk in front, else of whom a question goes to.
    fn agent_in_front(&self) -> Option<u64> {
        match self.circle.front {
            Some(_) => (self.circle.front_talk()).and_then(|talk| talk.tells(Talk::agent)),
            None => self.asks_whom(),
        }
    }

    /// Opens on this talk, or on a question yet to be asked.
    pub(crate) fn bring_forward(&mut self, quickchat: Option<QuickchatId>, cx: &mut Context<Self>) {
        self.circle.turns_to(quickchat);
        self.unfold(cx);
    }

    fn unfold(&mut self, cx: &mut Context<Self>) {
        self.circle.is_open = true;
        self.picking = None;
        self.circle.hands_the_keys_to_the_talk();
        self.circle.takes_the_keys = true;
        if self.circle.is_hidden {
            self.show_the_circle(cx);
        }
        self.look_at_the_talks(cx);
    }

    pub(crate) fn fold(&mut self, cx: &mut Context<Self>) {
        self.circle.is_open = false;
        self.circle.shown = None;
        self.let_the_edge_go(cx);
        self.picking = None;
        self.look_at_the_talks(cx);
    }

    /// A press on the closed circle opens it, and one on the picture in the open one lists the agents to
    /// ask in place of that one, and what can be done with a talk. Where there is neither it folds.
    fn press_the_circle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.circle.is_open {
            false => self.unfold(cx),
            true if self.lists_the_agents() => self.toggle_the_agents(Opener::Picture, window, cx),
            true => self.fold(cx),
        }
    }

    /// Whether a press on the picture or on the name in the open circle opens the list.
    fn lists_the_agents(&self) -> bool {
        self.circle.is_open & (self.circle.front.is_some() | self.lets_another_be_asked())
    }

    /// While a question has no conversation yet, whom it went to is settled.
    pub(crate) fn lets_another_be_asked(&self) -> bool {
        let is_settled = self.asking().sending() | self.agent_asked().is_some();
        self.offered.is_a_choice() & !is_settled
    }

    /// Puts away what is open. A talk goes to the history, but while its agent is at work, or asks the
    /// reader for something, it stays in the folded circle.
    fn close(&mut self, cx: &mut Context<Self>) {
        let front = self.circle.front_talk();
        match front.is_some_and(|talk| talk.tells(Talk::stays_by)) {
            true => self.fold(cx),
            false => self.let_go(cx),
        }
    }

    /// Lets the talk in it go: it is found in the history from here on.
    fn let_go(&mut self, cx: &mut Context<Self>) {
        let front = self.circle.front;
        self.circle.turns_to(None);
        self.circle
            .talks
            .retain(|talk| Some(talk.get().id) != front);
        self.fold(cx);
    }

    /// Opens the talk in it as a quickchat of its own, in a pane, where it is from then on.
    fn open_whole(&mut self, cx: &mut Context<Self>) {
        let link = self.circle.front.and_then(|front| self.link_to(front));
        if let Some(link) = link {
            cx.host().open_link_beside(&link);
            self.let_go(cx);
        }
    }

    pub(crate) fn asked_in_the_circle(
        &mut self,
        (quickchat, agent): (QuickchatId, u64),
        question: &str,
        cx: &mut Context<Self>,
    ) {
        self.hold(Talk::asked(quickchat, agent), cx);
        if self.circle.front.is_none() {
            self.circle.turns_to(Some(quickchat));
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

    /// Whether the field a question is written in stands in the open circle.
    fn is_asked_in_the_circle(&self) -> bool {
        self.circle.front.is_none() & self.has_whom_to_ask() & !self.asking().sending()
    }

    fn place(&self, touch: bool) -> Place {
        let place = self.circle.place;
        place.unwrap_or_else(|| Place::at_rest(touch))
    }

    /// How large a person made what is open here. A question to ask is one field, which has no other height.
    fn extent(&self) -> Extent {
        let is_a_talk = self.circle.front.is_some() | self.asking().sending();
        let extent = self.circle.extent;
        Extent {
            tall: extent.tall.filter(|_| is_a_talk),
            ..extent
        }
    }

    fn stands(&self, screen: &Screen) -> Stands {
        let place = self.place(screen.touch);
        place.stands_in(self.extent(), screen)
    }

    fn put(&mut self, at: (f32, f32), screen: &Screen, cx: &mut Context<Self>) {
        let place = Place::dropped(at, screen);
        self.circle.place = Some(place);
        cx.store().set(PLACE, &place);
        cx.notify();
    }

    fn drag(&mut self, by: (Pixels, Pixels), window: &Window, cx: &mut Context<Self>) {
        let screen = screen(window);
        let held = self.circle.held;
        let mut held = held.unwrap_or_else(|| Held::from(self.stands(&screen).centre(&screen)));
        let was_near = held.is_near_the_drop(&screen);
        let rem = window.rem_size();
        held.goes((in_design(by.0, rem), in_design(by.1, rem)));
        if held.is_near_the_drop(&screen) & !was_near {
            cx.haptic(Haptic::Catch);
        }
        if held.is_lifted {
            self.picking = None;
        }
        self.circle.held = Some(held);
        cx.notify();
    }

    fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.circle.held.take();
        let Some(held) = held.filter(|held| held.is_lifted) else {
            return self.press_the_circle(window, cx);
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
        if (self.circle.front == Some(quickchat)) & (self.circle.shown != Some(quickchat)) {
            self.circle.shown = Some(quickchat);
            self.circle.asked = None;
            cx.notify();
        }
    }

    fn frame_stands(&mut self, quickchat: QuickchatId, height: f32, cx: &mut Context<Self>) {
        if self.circle.front == Some(quickchat) {
            self.circle.stood = Some(height);
            self.frame_is_there(quickchat, cx);
        }
    }

    pub(crate) fn settle_the_circle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.circle.is_open & self.circle.is_read;
        self.circle.is_question_seen |= is_open & self.circle.front.is_none();
        let takes_the_keys = is_open && std::mem::take(&mut self.circle.takes_the_keys);
        if takes_the_keys & self.is_asked_in_the_circle() {
            window.focus(asking::DRAFT);
        }
        let showing = self.circle.front.filter(|_| is_open);
        cx.set_showing(showing.map(|id| id.to_string()).unwrap_or_default());
    }
}

fn screen(window: &Window) -> Screen {
    Screen::of(window.viewport_size(), window.rem_size(), window.touch())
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
