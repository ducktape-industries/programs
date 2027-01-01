//! The circle and what it opens, over whatever screen the reader is on. All that is open is one shape on
//! one ground: the agent's picture stands in its corner and its outline goes round that, and it takes the
//! presses on it from what is under it. From its top down it holds the name of whom it is with and what
//! opens it whole or puts it away, what was said, and the field. The name stands on no strip: the words
//! fade out right under it. The picture is drawn last and apart from the shape, so a hand that drags it
//! keeps hold of it while the shape turns to another side of it.
use crate::readers::Readers;
use conversation::document;
use conversation::frame::{Given, ToWrite, encode};
use messaging_trait::Block;
use quickchat_contract::QuickchatId;
use view::accounts::Names;
use view::design::{Afloat, Face, Ladder, Rim, space};
use view::motion::Timing;
use view::nobody::Nobody;
use view::prelude::*;
use view::{CursorStyle, Div, FontWeight, FrameAsked, FrameStopped, Rems, Stateful, relative};

use super::place::{
    DROP, DROP_FOOT, FACE, FIELD, LINE, Place, ROW, SMALL_FACE, SMALL_ZONE, Screen, Stands, ZONE,
    in_design, px_of,
};
use super::{Front, Grip, Unposted};
use crate::talk::{self, Talk};
use crate::{Quickchats, words};

const NOT_SENT: &str = "quickchat-circle-not-sent";
const OPEN: &str = "quickchat-circle-open";
const GROUND: &str = "quickchat-circle-ground";
const HOLDS: &str = "quickchat-circle-holds";
const TALK: &str = "quickchat-circle-talk";
/// The layer over the closed picture that the cross which hides it shows by, as a pointer comes there.
/// It lies over the picture's grip: the app tells nothing beneath a grip of the pointer on it, what
/// holds the grip included.
const POINTED_AT: &str = "quickchat-circle-pointed-at";
const OWN_AT_MOST: f32 = 0.84;
const COMES_FROM: f32 = 6.;
const GROWS: Timing = design::along(260, 0, [0.2, 0.0, 0.0, 1.0]);
/// What stands on the ground comes once that is under all of it: words drawn before would lie over those
/// of the screen beneath.
const COMES_AFTER: Timing = design::along(150, 180, [0.2, 0.0, 0.0, 1.0]);
const WORDS_FOOT: f32 = 20.;
const LIST_WIDE: f32 = 240.;
const HIDES: f32 = 20.;
/// So far past the picture's square that it stands on its edge.
const HIDES_STANDS_OUT: f32 = 2.;

/// What stands small by the closed circle: a talk, or the question that has none yet.
#[derive(Clone, PartialEq)]
struct Beside {
    opens: Front,
    agent: Option<u64>,
    rim: Option<Rim>,
    says: String,
}

struct Look<'a> {
    ladder: &'a Ladder,
    theme: &'a Theme,
    afloat: Afloat,
    stands: Stands,
}

impl Grip {
    fn handle(self, child: impl IntoElement, cx: &mut Context<Quickchats>) -> view::ResizeHandle {
        let id = match self {
            Self::Picture => "quickchat-circle",
            Self::Bar => "quickchat-circle-bar",
            Self::Name => "quickchat-circle-name-grip",
        };
        let dragged = cx.listener(
            move |view: &mut Quickchats, by: &(Pixels, Pixels), window, cx| {
                view.drag(self, *by, window, cx)
            },
        );
        let released = cx.listener(move |view: &mut Quickchats, _: &(), window, cx| {
            view.release(self, window, cx)
        });
        view::resize_handle(id, child)
            .cursor(CursorStyle::OpenHand)
            .on_drag(dragged)
            .on_release(released)
    }

    fn across(self, theme: &Theme, cx: &mut Context<Quickchats>) -> Div {
        let keyed = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, window, cx| {
            let key = event.keystroke.key.as_str();
            let is_an_arrow = matches!(key, "left" | "right" | "up" | "down");
            if is_an_arrow & !event.keystroke.modifiers.modified() {
                view.key_on_the_circle(key, window, cx);
            }
        });
        let handle = self
            .handle(div(), cx)
            .size_full()
            .role(Role::Group)
            .aria_label(say!(move_quickchat))
            .aria_description(say!(arrow_keys_move_quickchat))
            .focusable()
            .tab_stop(false)
            .on_key_down(keyed);
        let handle = design::focus_shown(handle, theme, |style| style);
        div().absolute().inset_0().overflow_hidden().child(handle)
    }
}

impl Quickchats {
    pub(crate) fn over_every_screen(
        &self,
        window: &Window,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ladder = &window.ladder();
        let root = div()
            .id("quickchat-over")
            .relative()
            .size_full()
            .text_color(theme.foreground)
            .text_type(ladder.body)
            .child(self.results.told(cx));
        let asks_nothing_here = self.nobody() == Some(Nobody::ReadsOnly);
        if !self.circle.is_read | self.circle.is_hidden | asks_nothing_here {
            return root.into_any_element();
        }
        let (rem, letters) = (cx.rem_size(), *ladder);
        let (left, extent) = (self.circle.place, self.extent());
        let held = self
            .circle
            .held
            .map(|(_, held)| held)
            .filter(|held| held.is_lifted);
        let (stands, is_near) = cx.measure(move |size| {
            let screen = Screen::of(size, rem, &letters);
            match held {
                Some(held) => (
                    held.stands_in(extent, &screen),
                    held.is_near_the_drop(&screen),
                ),
                None => (Place::of(left, &screen).stands_in(extent, &screen), false),
            }
        });
        let look = Look {
            ladder,
            theme,
            afloat: Afloat::over(theme),
            stands,
        };
        let (shape, others) = match self.circle.is_open {
            true => {
                let beside = ladder.touch.then(|| folds_at_a_press(cx));
                (Some(self.opened(&look, cx)), Vec::from_iter(beside))
            }
            false => self.folded(&look, cx),
        };
        let drop = held.map(|_| drop_target(is_near, &look));
        let picture = self.picture(shape.is_none(), &look, cx);
        root.children(others)
            .children(shape)
            .children(drop)
            .child(picture)
            .into_any_element()
    }

    fn open_label(&self, agent: Option<u64>) -> String {
        match agent.and_then(|agent| self.agent_named(agent)) {
            Some(name) => words::opens_on(&name),
            None => say!(open_quickchat).to_owned(),
        }
    }

    /// The agent's picture, which a press opens the circle by and a hand drags it by, with a ground of its
    /// own where it `stands_alone`. Until it is read whom a talk that a link opened is with, it is the
    /// picture of whom a question goes to, who mostly is the same.
    fn picture(&self, stands_alone: bool, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        let agent = self.agent_in_front();
        let worn = agent.or_else(|| self.asks_whom());
        let rim = match self.circle.talk_in_front() {
            Some(_) => (self.circle.front_talk()).and_then(|talk| talk.tells(Talk::rim)),
            None => self.unposted().map(|asked| asked.rim),
        };
        let is_read_here = |rim: &Rim| self.circle.is_open & matches!(rim, Rim::Finished(_));
        let rim = rim.filter(|rim| !is_read_here(rim));
        let zone = div()
            .size(px_of(ZONE))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .child(self.face(worn, rim, FACE, look));
        let zone = match stands_alone {
            true => look.afloat.slab(zone),
            false => zone,
        };
        let keyed = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, window, cx| {
            if !event.keystroke.modifiers.modified() {
                view.key_on_the_circle(&event.keystroke.key, window, cx);
            }
        });
        let pressed = cx.listener(|view: &mut Quickchats, press: &ClickEvent, _, cx| {
            if matches!(press, ClickEvent::Keyboard(_)) {
                view.press_the_circle(cx);
            }
        });
        let name = match self.circle.is_open {
            true => say!(fold_quickchat).to_owned(),
            false => self.open_label(agent),
        };
        let handle = Grip::Picture
            .handle(zone, cx)
            .role(Role::Button)
            .aria_label(name)
            .aria_expanded(self.circle.is_open)
            .focusable()
            .tab_stop(true)
            .on_click(pressed)
            .consumes_keys(["delete", "backspace"])
            .on_key_down(keyed);
        let handle = design::focus_shown(handle.rounded_full(), look.theme, |style| style);
        let hides = !self.circle.is_open & self.circle.held.is_none() & !look.ladder.touch;
        let picture = div()
            .occlude()
            .rounded_full()
            .child(handle)
            .children(hides.then(|| hides_it(look, cx)));
        look.stands.picture(picture).into_any_element()
    }

    fn face(&self, agent: Option<u64>, rim: Option<Rim>, side: f32, look: &Look) -> AnyElement {
        let theme = &look.afloat.theme;
        let Some(agent) = agent else {
            let mark = design::icon("message-circle", px_of(side * 0.42));
            return mark.text_color(theme.foreground).into_any_element();
        };
        let worn = self.accounts.faces().stirring(agent, talk::stirs(rim));
        let face = design::stirring(worn, Face::of(side), theme);
        let id = format!("quickchat-face-{agent}");
        design::rimmed(id, face, Face::of(side), rim, theme).into_any_element()
    }

    /// The closed circle drawn out to a line that says why the question in it did not go, or how an answer
    /// that came begins, and what else goes on, a question first.
    fn folded(&self, look: &Look, cx: &mut Context<Self>) -> (Option<AnyElement>, Vec<AnyElement>) {
        let theme = &look.afloat.theme;
        let (question, front) = (self.unposted(), self.circle.front_talk());
        let answer = front.and_then(|talk| talk.tells(Talk::unread_answer));
        let answer = answer.map(|answer| first_line(&answer, self.accounts.names()));
        let answer = answer.filter(|line| !line.is_empty());
        let answer = answer.map(|line| ("quickchat-circle-answer", line, theme.foreground));
        let (line, aside) = match self.circle.talk_in_front() {
            Some(_) => (answer, question),
            None => {
                let stopped = question.filter(Unposted::is_stopped);
                let line = stopped.map(|asked| (NOT_SENT, asked.says, theme.danger));
                (line, None)
            }
        };
        let line = line.map(|(id, line, tone)| line_beside(id, line, tone, look, cx));
        let question = aside.map(|asked| Beside {
            opens: Front::Question,
            agent: self.asks_whom(),
            rim: Some(asked.rim),
            says: asked.says,
        });
        let talks = self.circle.talks.iter().map(|talk| {
            let (id, agent, rim, shown) =
                talk.tells(|talk| (talk.id, talk.agent(), talk.rim(), talk.shown()));
            Beside {
                opens: Front::Talk(id),
                agent,
                rim,
                says: shown.map_or_else(String::new, |shown| self.title_of(&shown)),
            }
        });
        let talks = talks.filter(|talk| Some(talk.opens) != self.circle.front);
        let others = question.into_iter().chain(talks).enumerate();
        let others = others.map(|(nth, other)| self.stands_beside(other, nth, look, cx));
        (line, others.collect())
    }

    fn stands_beside(
        &self,
        other: Beside,
        nth: usize,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Beside {
            opens,
            agent,
            rim,
            says,
        } = other;
        let open = cx.listener(move |view: &mut Quickchats, _: &ClickEvent, _, cx| {
            view.bring_forward(opens, cx)
        });
        let id = opens
            .talk()
            .map_or_else(|| "question".to_owned(), |id| id.to_string());
        let theme = &look.afloat.theme;
        let face = div()
            .flex_none()
            .size(px_of(SMALL_ZONE - 2. * LINE))
            .flex()
            .items_center()
            .justify_center()
            .child(self.face(agent, rim, SMALL_FACE, look));
        let heard = match says.is_empty() {
            false => says.clone(),
            true => self.open_label(agent),
        };
        let tone = match (opens == Front::Question) & (rim == Some(Rim::Stopped)) {
            true => theme.danger,
            false => theme.foreground,
        };
        let is_named = !says.is_empty();
        let named = is_named.then(|| div().min_w_0().truncate().text_color(tone).child(says));
        let other = div()
            .id(format!("quickchat-circle-other-{id}"))
            .occlude()
            .role(Role::Button)
            .aria_label(heard)
            .focusable()
            .on_click(open)
            .flex()
            .items_center()
            .gap(space::XS)
            .child(face)
            .children(named);
        let other = match (look.stands.at_left, is_named) {
            (true, true) => other.pr(space::BLOCK),
            (true, false) => other,
            (false, true) => other.flex_row_reverse().pl(space::BLOCK),
            (false, false) => other.flex_row_reverse(),
        };
        let other = look.stands.other(look.afloat.slab(other), nth);
        let other = other.when(!is_named, |other| other.rounded_full());
        design::focus_shown(other, look.theme, |style| style).into_any_element()
    }

    /// All that is open, in the shape the picture stands in the corner of. Its ground grows out of the
    /// closed circle, and what stands on it fades in as one: `HOLDS` stays while a question becomes its
    /// talk, so nothing comes in twice. In a shape a person made taller than that, the words stand by the
    /// field. What is clear over the name is clear under it too, but over a talk, whose words fade out
    /// there.
    fn opened(&self, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        let under_the_name = match self.holds_a_talk() {
            true => 0.,
            false => look.stands.over_the_name(),
        };
        let head = self.head(look, cx).pb(px_of(under_the_name));
        let holds = match (self.circle.front, self.asking().sending()) {
            _ if self.readers_shown().is_some() => self.readers(look, cx),
            (Some(Front::Talk(talk)), _) => self.talks(talk, look, cx),
            (Some(Front::Question), true) => self.coming(Some(self.words_asked()), look).into(),
            (Some(Front::Question), false) => self.asks(look, cx),
            (None, _) => self.coming(None, look).into(),
        };
        let theme = &look.afloat.theme;
        let refused = self.refused_line(look.ladder, theme, cx);
        let warns = self.seal_warns();
        let warns = warns.filter(|_| self.readers_shown().is_none());
        let warns = warns.map(|says| {
            let line = self.seal_line(says, look.ladder, theme, cx);
            line.px(space::BLOCK).pb(space::SM)
        });
        let folds = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "escape" {
                view.fold(cx);
            }
        });
        let ground = look.afloat.slab(div().id(GROUND));
        let tall = under_the_name + self.circle.stood.unwrap_or(FIELD);
        let is_as_tall = look.stands.is_as_tall;
        let holds = div()
            .id(HOLDS)
            .relative()
            .min_h_0()
            .when(is_as_tall, |holds| holds.flex_1())
            .flex()
            .flex_col()
            .motion(design::fades_from(0., COMES_AFTER))
            .child(head)
            .children(refused)
            .children(warns)
            .children(is_as_tall.then(|| div().flex_1()))
            .children(holds);
        let edges = self.edges(&look.stands, look.ladder.touch, &look.afloat.theme, cx);
        let shape = div()
            .id(OPEN)
            .occlude()
            .flex()
            .flex_col()
            .p(px_of(LINE))
            .text_color(look.afloat.theme.foreground)
            .role(Role::Group)
            .aria_label(say!(quickchat))
            .consumes_keys(["escape"])
            .on_key_down(folds)
            .child(look.stands.grown(ground, tall, GROWS))
            .child(holds)
            .children(edges);
        look.stands.opened(shape).into_any_element()
    }

    /// Whom it is with, whose press opens the list, what ends the talk, what opens it in a pane, and what
    /// puts it away.
    fn head(&self, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
        let Look { ladder, afloat, .. } = look;
        let theme = &afloat.theme;
        let side = ladder.control;
        let glyph = |name: &'static str| design::icon(name, ladder.icon);
        let agent = self.agent_in_front();
        let name = match agent {
            Some(agent) => self.agent_named(agent),
            None => Some(say!(quickchat).to_owned()),
        };
        let whom = div()
            .id("quickchat-circle-whom")
            .h(side)
            .min_w_0()
            .flex()
            .items_center()
            .gap(space::XS)
            .font_weight(FontWeight::MEDIUM)
            .child(div().min_w_0().truncate().children(name.clone()));
        let name = name.unwrap_or_else(|| say!(quickchat).to_owned());
        let whom = match self.lists_the_agents() {
            true => self.lists_at_a_press(whom, &name, ladder, theme, cx),
            false => whom.role(Role::Label).aria_label(name),
        };
        let agents = self.agents(agent, ladder, theme, cx);
        let corner = look.stands.list_corner();
        let agents = agents.map(|agents| agents.out_from(corner, px_of(LIST_WIDE)));
        let whom = design::picker_with(whom, agents)
            .min_w_0()
            .child(Grip::Name.across(theme, cx))
            .children(self.anchor(cx));
        let lock = self.is_locked().then(|| {
            let toggled = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                view.toggle_the_readers(cx)
            });
            let shows = self.readers_shown().is_some();
            let mark = glyph("lock").text_color(theme.muted);
            let says = crate::readers::words::WHO_CAN_READ.said();
            let id = "quickchat-circle-lock";
            let lock = design::icon_button(id, mark, says, ladder, theme, toggled);
            let lock = lock.told_on_hover().size(side).flex_none();
            let lock = lock.opened(shows);
            lock.when(shows, |lock| lock.bg(theme.hover))
        });
        let talk = self.circle.talk_in_front();
        let unposted = talk.and_then(|_| self.unposted());
        let stopped = unposted.filter(Unposted::is_stopped).map(|asked| {
            let back = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                view.bring_forward(Front::Question, cx)
            });
            let mark = glyph("circle-alert").text_color(theme.danger);
            let id = "quickchat-circle-stopped";
            let stopped = design::icon_button(id, mark, asked.says, ladder, theme, back);
            stopped.told_on_hover().size(side).flex_none()
        });
        let renew = talk.and_then(|talk| self.renews(talk, ladder, theme, cx));
        let whole = talk.map(|_| {
            let whole =
                cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.open_whole(cx));
            let (id, mark) = ("quickchat-circle-whole", glyph("maximize-2"));
            let whole = design::icon_button(id, mark, say!(open_full_size), ladder, theme, whole);
            whole.told_on_hover().size(side).flex_none()
        });
        let close = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.close(cx));
        let id = "quickchat-circle-close";
        let close = design::icon_button(id, glyph("x"), say!(close_it), ladder, theme, close);
        let round_a_mark = Rems((side.0 - ladder.icon.0) / 2.);
        let ends = (space::BLOCK, Rems(space::BLOCK.0 - round_a_mark.0));
        let buttons = div()
            .occlude()
            .flex_none()
            .flex()
            .items_center()
            .children(stopped)
            .children(renew)
            .children(whole)
            .child(close.told_on_hover().size(side).flex_none());
        let head = div()
            .id("quickchat-circle-head")
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .child(Grip::Bar.across(theme, cx))
            .child(whom)
            .children(lock.map(|lock| div().occlude().flex_none().child(lock)))
            .child(div().flex_1())
            .child(buttons);
        look.stands.at_the_head(head, ends)
    }

    /// Where a question is written, with what is in its way over it, or in its place where there is nobody
    /// to ask.
    fn asks(&self, look: &Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Look { ladder, afloat, .. } = look;
        let theme = &afloat.theme;
        let says = div().id("quickchat-circle-says");
        let says = self.says_what_is_in_the_way(says, ladder, theme, cx);
        let is_opening = self.has_whom_to_ask() & !self.holds_a_question() & says.is_none();
        let stopped = self.opening_stopped().filter(|_| is_opening);
        if is_opening & stopped.is_none() {
            return self.coming(None, look).into();
        }
        let around = Rems((px_of(ROW).0 - ladder.control.0) / 2.);
        let (over, row, ends) = match (stopped, self.has_whom_to_ask()) {
            (Some(why), _) => {
                let row = self.stopped_opening(why, ladder, theme, cx);
                (None, row, (space::BLOCK, space::BLOCK))
            }
            (None, true) if self.holds_a_question() => {
                let row = self.asked_in_a_row(around, ladder, theme, cx);
                let over = says.map(|says| says.px(space::BLOCK).pb(space::MD));
                (over, row, (space::BLOCK, around))
            }
            (None, _) => {
                let row = says.unwrap_or_else(|| div().id("quickchat-circle-says"));
                (None, row, (space::BLOCK, space::BLOCK))
            }
        };
        let row = look.stands.at_the_foot(row, ends);
        let row = row.border_t_1().border_color(theme.border);
        let holds = over.into_iter().chain([row]);
        holds.map(IntoElement::into_any_element).collect()
    }

    /// The talk in front, in its conversation's own frame. Until that is there it is laid out unseen, and
    /// what was asked and the room its field takes stand in its place.
    fn talks(&self, front: QuickchatId, look: &Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.circle.shown == Some(front) {
            let frame = self.frame(front, self.agent_in_front(), look, cx);
            let frame = frame.map(IntoElement::into_any_element);
            return frame.into_iter().collect();
        }
        let coming = self.coming(self.circle.asked.clone(), look);
        let unseen = self.unseen(front, look, cx);
        coming.into_iter().chain(unseen).collect()
    }

    /// The talk's conversation, laid out with nothing of it drawn.
    fn unseen(
        &self,
        front: QuickchatId,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let frame = self.frame(front, self.agent_in_front(), look, cx)?;
        let frame = frame.absolute().left_0().right_0().bottom_0();
        Some(frame.invisible().into_any_element())
    }

    /// Who can read what is said here and what the agent noted, in place of the words and over the field.
    /// The conversation goes on unseen, so it is there at once when the reader is back.
    fn readers(&self, look: &Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Look { ladder, afloat, .. } = look;
        let theme = &afloat.theme;
        let Some(talk) = self.readers_shown() else {
            return Vec::new();
        };
        let readers = Readers {
            id: "quickchat-circle",
            talk,
            names: self.accounts.names(),
            ladder,
            theme,
        };
        let readers = readers.alone(self.clears_the_notes(ladder, theme, cx));
        let readers = div()
            .id("quickchat-circle-who-reads")
            .max_h(px_of(look.stands.words_at_most()))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(readers)
            .into_any_element();
        let back =
            cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.toggle_the_readers(cx));
        let agent = self
            .agent_in_front()
            .and_then(|agent| self.agent_named(agent));
        let hint = agent
            .as_ref()
            .filter(|name| !look.ladder.touch & !name.is_empty())
            .map(|name| {
                div()
                    .min_w_0()
                    .truncate()
                    .child(words::ask(name))
                    .into_any_element()
            });
        let field = self
            .field_to_come(look, hint)
            .id("quickchat-circle-back-to-words")
            .cursor_text()
            .role(Role::Button)
            .aria_label(words::ask(&agent.unwrap_or_default()))
            .focusable()
            .tab_stop(true)
            .on_click(back);
        let field = design::focus_shown(field, look.theme, |style| style).into_any_element();
        let front = self.circle.talk_in_front();
        let unseen = front.and_then(|front| self.unseen(front, look, cx));
        // under the field, or a press on it would go to the conversation
        unseen.into_iter().chain([readers, field]).collect()
    }

    /// What stands in the shape until the conversation does: what was asked, and the field that will stand
    /// there.
    fn coming(&self, asked: Option<String>, look: &Look) -> [AnyElement; 2] {
        let asked = asked.map(|asked| {
            div()
                .max_w(relative(OWN_AT_MOST))
                .px(space::LG)
                .py(space::SM)
                .bg(look.afloat.theme.surface_raised)
                .whitespace_normal()
                .child(asked)
        });
        let stood = self.circle.stood.unwrap_or_default() - FIELD;
        let at_most = look.stands.words_at_most();
        let words = div()
            .id("quickchat-circle-coming")
            .min_h(px_of(stood.clamp(0., at_most)))
            .max_h(px_of(at_most))
            .overflow_hidden()
            .px(space::BLOCK)
            .pt(space::BLOCK)
            .pb(space::LG)
            .flex()
            .flex_col()
            .items_end()
            .children(asked);
        let waiting = div()
            .id("quickchat-waiting")
            .child(say!(reading))
            .into_any_element();
        [
            words.into_any_element(),
            self.field_to_come(look, Some(waiting)).into_any_element(),
        ]
    }

    fn field_to_come(&self, look: &Look, hint: Option<AnyElement>) -> Div {
        let field = div()
            .flex_none()
            .flex()
            .items_center()
            .border_t_1()
            .border_color(look.afloat.theme.border)
            .text_color(look.afloat.theme.muted)
            .children(hint);
        look.stands.at_the_foot(field, (space::BLOCK, space::BLOCK))
    }

    /// The talk's conversation. It is there once its frame is as tall as the field every conversation
    /// has: until then the app draws in it that the view is on its way.
    fn frame(
        &self,
        id: u64,
        agent: Option<u64>,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let link = self.talk_link(id)?;
        let stands = look.stands;
        let press = self.circle.to_write.filter(|_| !look.ladder.touch);
        let given = Given {
            floats_on: Some(stands.ground()),
            writes_to: agent.map(|agent| self.answers(agent).unwrap_or_default()),
            write: press.map(|press| ToWrite {
                press,
                at: self.talk_at(id),
            }),
            ..Given::default()
        };
        let given = self.given_sealed(given);
        let asked = cx.listener(|view: &mut Quickchats, asked: &FrameAsked, _, cx| {
            view.frame_asked(asked, cx)
        });
        let stopped = cx.listener(move |view: &mut Quickchats, _: &FrameStopped, _, cx| {
            view.frame_is_there(id, cx)
        });
        let there = cx.listener(
            move |view: &mut Quickchats, frame: &Bounds<Pixels>, window, cx| {
                let height = in_design(frame.size.height, window.rem_size());
                if height.round() >= FIELD {
                    view.frame_stands(id, height, cx);
                }
            },
        );
        let talk = view::embed(format!("quickchat-circle-talk-{id}"), link)
            .body()
            .given(encode(&given))
            .on_ask(asked)
            .on_stopped(stopped)
            .w_full()
            .min_h_0()
            .max_h(px_of(stands.frame_at_most()))
            .fits();
        let room = view::sensor("quickchat-circle-room", div().size_full());
        let frame = div()
            .id(TALK)
            .relative()
            .min_h_0()
            .flex()
            .flex_col()
            .child(room.absolute().inset_0().on_bounds(there))
            .child(talk);
        Some(frame)
    }
}

fn line_beside(
    id: &'static str,
    line: String,
    tone: Hsla,
    look: &Look,
    cx: &mut Context<Quickchats>,
) -> AnyElement {
    let open = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.unfold(cx));
    let shape = div()
        .id(id)
        .occlude()
        .role(Role::Button)
        .aria_label(line.clone())
        .focusable()
        .on_click(open)
        .flex()
        .items_center()
        .child(div().min_w_0().truncate().text_color(tone).child(line));
    let shape = look.stands.beside_the_picture(shape, space::BLOCK);
    let shape = look.stands.line(look.afloat.slab(shape));
    design::focus_shown(shape, look.theme, |style| style).into_any_element()
}

/// Under a finger, which has no Escape, a press beside what is open folds it. What is under that takes no
/// press meanwhile.
fn folds_at_a_press(cx: &mut Context<Quickchats>) -> AnyElement {
    let folds = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.fold(cx));
    div()
        .id("quickchat-circle-beside")
        .absolute()
        .inset_0()
        .occlude()
        .role(Role::Button)
        .aria_label(say!(fold_quickchat))
        .focusable()
        .on_click(folds)
        .into_any_element()
}

/// The cross on the closed circle that hides it, there while a pointer is on it.
fn hides_it(look: &Look, cx: &mut Context<Quickchats>) -> Stateful<Div> {
    let hide = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.hide_the_circle(cx));
    let (ladder, theme) = (look.ladder, &look.afloat.theme);
    let mark = design::icon("x", px_of(12.));
    let label = say!(hide_the_circle);
    let hides = design::icon_button("quickchat-circle-hide", mark, label, ladder, theme, hide);
    let hides = look.afloat.slab(hides.told_on_hover().size(px_of(HIDES)));
    let hides = hides.p_0().min_w_0().min_h_0().rounded_full();
    let stands_out = px_of(-HIDES_STANDS_OUT);
    let place = div()
        .id("quickchat-circle-hides")
        .absolute()
        .top(stands_out)
        .occlude()
        .invisible()
        .group_hover(POINTED_AT, |style| style.visible())
        .hover(|style| style.visible())
        .child(hides);
    let place = match look.stands.at_left {
        true => place.left(stands_out),
        false => place.right(stands_out),
    };
    let over = div().id(POINTED_AT).group(POINTED_AT);
    over.absolute().inset_0().child(place)
}

fn first_line(answer: &[Block], names: &Names) -> String {
    let said = document::read(answer, names, document::Mentions::NameOnly);
    let mut lines = (said.chunks(1)).map(document::on_one_line);
    lines.find(|line| !line.is_empty()).unwrap_or_default()
}

fn drop_target(is_near: bool, look: &Look) -> AnyElement {
    let Look { theme, afloat, .. } = look;
    let cross = div()
        .size(px_of(DROP))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .child(design::icon("x", px_of(22.)));
    let cross = match is_near {
        true => cross
            .bg(theme.foreground)
            .border_color(theme.foreground)
            .text_color(theme.background),
        false => cross
            .bg(afloat.theme.background)
            .border_dashed()
            .border_color(theme.muted)
            .text_color(theme.muted),
    };
    let words = div()
        .absolute()
        .bottom(px_of(WORDS_FOOT))
        .px(space::SM)
        .py(px_of(3.))
        .bg(afloat.theme.background)
        .border_1()
        .border_color(theme.border)
        .text_type(look.ladder.secondary)
        .child(say!(drop_here_to_hide_it));
    div()
        .id("quickchat-circle-drop")
        .absolute()
        .left(Rems(0.))
        .right(Rems(0.))
        .bottom(Rems(0.))
        .h(px_of(DROP + DROP_FOOT))
        .flex()
        .justify_center()
        .items_start()
        .motion(design::arrives_from(COMES_FROM))
        .child(cross)
        .child(words)
        .into_any_element()
}
