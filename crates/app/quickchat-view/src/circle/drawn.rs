//! The circle and what it opens, over whatever screen the reader is on. All that is open is one shape on
//! one ground: the agent's picture stands in its corner and its outline goes round that, and it takes the
//! presses on it from what is under it. The picture is drawn last and apart from the shape, so a hand that
//! drags it keeps hold of it while the shape turns to another side of it.
use conversations_contract::frame::{
    FIELD as FIELD_STANDS, FieldStands, Given, ToWrite, decode, encode,
};
use conversations_contract::{Block, document};
use quickchat_contract::QuickchatId;
use view::accounts::Names;
use view::design::{Afloat, Face, Ladder, Rim, space};
use view::nobody::Nobody;
use view::prelude::*;
use view::{CursorStyle, Div, FrameAsked, FrameStopped, Rems, Stateful, relative};

use super::Unposted;
use super::place::{
    DROP, DROP_FOOT, FACE, FIELD, LINE, ROW, SMALL_FACE, SMALL_ZONE, Screen, Stands, ZONE,
    in_design, px_of,
};
use crate::talk::{self, Talk};
use crate::{Quickchats, words};

const CIRCLE: &str = "quickchat-circle";
const NOT_SENT: &str = "quickchat-circle-not-sent";
const OPEN: &str = "quickchat-circle-open";
const TALK: &str = "quickchat-circle-talk";
const OWN_AT_MOST: f32 = 0.84;
const COMES_FROM: f32 = 6.;
const WORDS_FOOT: f32 = 20.;
const LIST_WIDE: f32 = 240.;
const LISTS_MARK: f32 = 16.;
const LISTS_MARK_STANDS_IN: f32 = 5.;

/// What stands small by the closed circle: a talk, or the question that has none yet.
#[derive(Clone, PartialEq)]
struct Beside {
    opens: Option<QuickchatId>,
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
        let (rem, touch) = (cx.rem_size(), ladder.touch);
        let place = self.place(touch);
        let held = self.circle.held.filter(|held| held.is_lifted);
        let (stands, is_near) = cx.measure(move |size| {
            let screen = Screen::of(size, rem, touch);
            match held {
                Some(held) => (held.stands_in(&screen), held.is_near_the_drop(&screen)),
                None => (place.stands_in(&screen), false),
            }
        });
        let look = Look {
            ladder,
            theme,
            afloat: Afloat::over(theme),
            stands,
        };
        let (shape, others) = match self.circle.is_open {
            true => (Some(self.opened(&look, cx)), Vec::new()),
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

    /// The agent's picture, which a press opens the circle by and a hand drags it by, with a ground of its
    /// own where it `stands_alone`.
    fn picture(&self, stands_alone: bool, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        let theme = &look.afloat.theme;
        let agent = self.agent_in_front();
        let rim = match self.circle.front {
            Some(_) => (self.circle.front_talk()).and_then(|talk| talk.tells(Talk::rim)),
            None => self.unposted().map(|asked| asked.rim),
        };
        let lists = self.lists_the_agents();
        let marks_the_list = lists & !matches!(rim, Some(Rim::AsksAPerson | Rim::Finished(_)));
        let zone = div()
            .relative()
            .size(px_of(ZONE))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .child(self.face(agent, rim, FACE, look))
            .children(marks_the_list.then(|| lists_mark(look)));
        let zone = match stands_alone {
            true => look.afloat.slab(zone),
            false => zone,
        };
        let dragged = cx.listener(|view: &mut Quickchats, by: &(Pixels, Pixels), window, cx| {
            view.drag(*by, window, cx)
        });
        let released =
            cx.listener(|view: &mut Quickchats, _: &(), window, cx| view.release(window, cx));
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
        let name = match (self.circle.is_open, agent) {
            (true, Some(agent)) if lists => words::chooses(&self.agent_named(agent)),
            (true, _) => say!(fold_quickchat).to_owned(),
            (false, Some(agent)) => words::opens_on(&self.agent_named(agent)),
            (false, None) => say!(open_quickchat).to_owned(),
        };
        let is_expanded = match lists {
            true => self.picking.is_some(),
            false => self.circle.is_open,
        };
        let handle = view::resize_handle(CIRCLE, zone)
            .cursor(CursorStyle::OpenHand)
            .on_drag(dragged)
            .on_release(released)
            .role(Role::Button)
            .aria_label(name)
            .aria_expanded(is_expanded)
            .focusable()
            .tab_stop(true)
            .on_click(pressed)
            .consumes_keys(["delete", "backspace"])
            .on_key_down(keyed);
        let handle = design::focus_shown(handle.rounded_full(), look.theme, |style| style);
        let agents = self.agents(agent, look.ladder, theme, cx).map(|agents| {
            let agents = agents.out_from(look.stands.list_corner(), px_of(LIST_WIDE));
            match self.circle.front {
                Some(_) => agents.placeholder(say!(new_question_to)),
                None => agents,
            }
        });
        let picture = div()
            .occlude()
            .rounded_full()
            .children(self.anchor(cx))
            .child(design::picker_with(handle, agents));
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
        let answer = front.and_then(|talk| talk.tells(Talk::unseen_answer));
        let answer = answer.map(|answer| first_line(&answer, self.accounts.names()));
        let answer = answer.filter(|line| !line.is_empty());
        let answer = answer.map(|line| ("quickchat-circle-answer", line, theme.foreground));
        let (line, aside) = match self.circle.front {
            Some(_) => (answer, question),
            None => {
                let stopped = question.filter(Unposted::is_stopped);
                let line = stopped.map(|asked| (NOT_SENT, asked.says, theme.danger));
                (line, None)
            }
        };
        let line = line.map(|(id, line, tone)| line_beside(id, line, tone, look, cx));
        let question = aside.map(|asked| Beside {
            opens: None,
            agent: self.asks_whom(),
            rim: Some(asked.rim),
            says: asked.says,
        });
        let talks = self.circle.talks.iter().map(|talk| {
            talk.tells(|talk| Beside {
                opens: Some(talk.id),
                agent: talk.agent(),
                rim: talk.rim(),
                says: talk.title(),
            })
        });
        let talks = talks.filter(|talk| talk.opens != self.circle.front);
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
        let id = opens.map_or_else(|| "question".to_owned(), |id| id.to_string());
        let theme = &look.afloat.theme;
        let face = div()
            .flex_none()
            .size(px_of(SMALL_ZONE - 2. * LINE))
            .flex()
            .items_center()
            .justify_center()
            .child(self.face(agent, rim, SMALL_FACE, look));
        let heard = match (says.is_empty(), agent) {
            (false, _) => says.clone(),
            (true, Some(agent)) => words::opens_on(&self.agent_named(agent)),
            (true, None) => say!(open_quickchat).to_owned(),
        };
        let tone = match opens.is_none() & (rim == Some(Rim::Stopped)) {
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

    /// All that is open, in the shape the picture stands in the corner of.
    fn opened(&self, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        match (self.circle.front, self.asking().sending()) {
            (Some(front), _) => self.talks(front, look, cx),
            (None, true) => {
                let asked = Some(self.words_asked());
                self.shape(self.coming(asked, None, look).into(), false, look, cx)
            }
            (None, false) => self.asks(look, cx),
        }
    }

    /// The shape, with what it holds from its top down. The two corners at the picture's side are round
    /// where it `is_one_row`, else the one the picture stands in.
    fn shape(
        &self,
        holds: Vec<AnyElement>,
        is_one_row: bool,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let folds = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "escape" {
                view.fold(cx);
            }
        });
        let shape = div()
            .id(OPEN)
            .occlude()
            .flex()
            .flex_col()
            .role(Role::Group)
            .aria_label(say!(quickchat))
            .consumes_keys(["escape"])
            .on_key_down(folds)
            .children(holds);
        let shape = look.afloat.slab(shape);
        look.stands.opened(shape, is_one_row).into_any_element()
    }

    /// Where a question is written, and what is in its way: beside it, or in its place where there is
    /// nobody to ask.
    fn asks(&self, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        let Look {
            ladder,
            afloat,
            stands,
            ..
        } = look;
        let theme = &afloat.theme;
        let says = div().id("quickchat-circle-says");
        let says = self.says_what_is_in_the_way(says, ladder, theme, cx);
        if !self.has_whom_to_ask() {
            let row = says.unwrap_or_else(|| div().id("quickchat-circle-says"));
            let row = stands.beside_the_picture(row.min_h(px_of(ROW)), space::BLOCK);
            return self.shape(vec![row.into_any_element()], true, look, cx);
        }
        let row = self.asked_beside_a_picture(px_of(ROW), ladder, theme, cx);
        let around = Rems((px_of(ROW).0 - ladder.control.0) / 2.);
        let far = if stands.at_left { around } else { space::BLOCK };
        let row = stands.beside_the_picture(row, far).into_any_element();
        let Some(says) = says else {
            return self.shape(vec![row], true, look, cx);
        };
        let says = says.px(space::BLOCK).py(space::MD);
        let says = parted_from_the_row(says, look).into_any_element();
        let holds = match stands.at_top {
            true => vec![row, says],
            false => vec![says, row],
        };
        self.shape(holds, false, look, cx)
    }

    /// The talk in front, in its conversation's own frame. Until that is there it is laid out unseen, and
    /// what was asked and the room its field takes stand in its place.
    fn talks(&self, front: QuickchatId, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        let agent = self.agent_in_front();
        let frame = self.frame(front, agent, look, cx);
        let strip = self.strip(look, cx);
        let hangs = look.stands.at_top;
        let holds = match self.circle.shown == Some(front) {
            true => {
                let frame = frame.map(IntoElement::into_any_element);
                let strip = match hangs {
                    true => {
                        let field = self.circle.field.map_or(FIELD, f32::from);
                        strip.absolute().top(px_of(field)).left_0().right_0()
                    }
                    false => strip,
                };
                let strip = Some(strip.into_any_element());
                let holds = match hangs {
                    true => [frame, strip],
                    false => [strip, frame],
                };
                holds.into_iter().flatten().collect()
            }
            false => {
                let frame = frame.map(|frame| {
                    let frame = frame.absolute().left_0().right_0().invisible();
                    let frame = if hangs {
                        frame.top_0()
                    } else {
                        frame.bottom_0()
                    };
                    frame.into_any_element()
                });
                let coming = self.coming(self.circle.asked.clone(), Some(strip), look);
                coming.into_iter().chain(frame).collect()
            }
        };
        self.shape(holds, false, look, cx)
    }

    /// What stands in the shape until the conversation does, from the top down: the strip, what was asked,
    /// and where the field will stand.
    fn coming(
        &self,
        asked: Option<String>,
        strip: Option<Stateful<Div>>,
        look: &Look,
    ) -> [AnyElement; 3] {
        let stands = &look.stands;
        let asked = asked.map(|asked| {
            div()
                .max_w(relative(OWN_AT_MOST))
                .px(space::LG)
                .py(space::SM)
                .bg(look.afloat.theme.surface_raised)
                .whitespace_normal()
                .child(asked)
        });
        let ground = stands.ground();
        let beside_the_words = f32::from(ground.field) + f32::from(ground.between);
        let stood = self.circle.stood.unwrap_or_default() - beside_the_words;
        let at_most = stands.words_at_most();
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
            .children(asked)
            .into_any_element();
        let strip = strip.map(IntoElement::into_any_element);
        let strip = strip.unwrap_or_else(|| {
            let room = div().flex_none().h(px_of(stands.strip()));
            room.into_any_element()
        });
        let field = div()
            .flex_none()
            .h(px_of(FIELD))
            .border_color(look.afloat.theme.border);
        match stands.at_top {
            true => [field.border_b_1().into_any_element(), strip, words],
            false => [strip, words, field.border_t_1().into_any_element()],
        }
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
        let was_opened = (self.circle.opened > 0) & !look.ladder.touch;
        let given = Given {
            floats_on: Some(stands.ground()),
            writes_to: agent.map(|agent| self.answers(agent).unwrap_or_default()),
            write: was_opened.then(|| ToWrite {
                press: self.circle.opened,
                at: self.talk_at(id),
            }),
            ..Given::default()
        };
        let told = cx.listener(move |view: &mut Quickchats, asked: &FrameAsked, _, cx| {
            let field = Some(&asked.body).filter(|_| asked.kind == FIELD_STANDS);
            if let Some(field) = field.and_then(|body| decode::<FieldStands>(body)) {
                view.field_stands(id, field.height, cx);
            }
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
            .on_ask(told)
            .on_stopped(stopped)
            .w_full()
            .max_h(px_of(stands.frame_at_most()))
            .fits();
        let room = view::sensor("quickchat-circle-room", div().size_full());
        let frame = div()
            .id(TALK)
            .relative()
            .child(room.absolute().inset_0().on_bounds(there))
            .child(talk);
        Some(frame)
    }

    /// What can be done with the talk, over its words: another question at one end, and at the other what
    /// a window has there, whose marks end where the words do.
    fn strip(&self, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
        let Look { ladder, afloat, .. } = look;
        let theme = &afloat.theme;
        let new = cx
            .listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.bring_forward(None, cx));
        let fold = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.fold(cx));
        let whole = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.open_whole(cx));
        let close = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.let_go(cx));
        let glyph = |name: &'static str| design::icon(name, ladder.icon);
        let stopped = self.unposted().filter(Unposted::is_stopped);
        let (mark, leads_to) = match stopped {
            Some(asked) => (glyph("circle-alert").text_color(theme.danger), asked.says),
            None => (glyph("square-pen"), say!(ask_something_else).to_owned()),
        };
        let new = design::icon_button("quickchat-circle-new", mark, leads_to, ladder, theme, new);
        let fold = design::icon_button(
            "quickchat-circle-fold",
            glyph("minus"),
            say!(fold_quickchat),
            ladder,
            theme,
            fold,
        );
        let whole = design::icon_button(
            "quickchat-circle-whole",
            glyph("maximize-2"),
            say!(open_it_whole),
            ladder,
            theme,
            whole,
        );
        let close = design::icon_button(
            "quickchat-circle-close",
            glyph("x"),
            say!(close_it),
            ladder,
            theme,
            close,
        );
        let side = ladder.control;
        let round_a_mark = Rems((side.0 - ladder.icon.0) / 2.);
        div()
            .id("quickchat-circle-tools")
            .role(Role::Group)
            .aria_label(say!(what_to_do_with_this_quickchat))
            .flex_none()
            .h(px_of(look.stands.strip()))
            .px(Rems(space::BLOCK.0 - round_a_mark.0))
            .flex()
            .items_center()
            .child(new.told_on_hover().size(side))
            .child(div().flex_1())
            .child(fold.told_on_hover().size(side))
            .child(whole.told_on_hover().size(side))
            .child(close.told_on_hover().size(side))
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

/// With the line that parts it from the row the picture stands in.
fn parted_from_the_row(says: Stateful<Div>, look: &Look) -> Stateful<Div> {
    let says = says.border_color(look.afloat.theme.border);
    match look.stands.at_top {
        true => says.border_t_1(),
        false => says.border_b_1(),
    }
}

/// Says of the picture that a press lists others, at the side the words are on: at the other it would
/// break the outline that goes round the picture.
fn lists_mark(look: &Look) -> Div {
    let theme = &look.afloat.theme;
    let stands_in = px_of(LISTS_MARK_STANDS_IN);
    let mark = div()
        .absolute()
        .bottom(stands_in)
        .size(px_of(LISTS_MARK))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .text_color(theme.foreground)
        .child(design::icon("chevrons-up-down", px_of(10.)));
    match look.stands.at_left {
        true => mark.right(stands_in),
        false => mark.left(stands_in),
    }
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
        .text_type(look.ladder.caption)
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
