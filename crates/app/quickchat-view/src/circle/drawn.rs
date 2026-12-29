//! The circle and what stands round it, over whatever screen the reader is on: nothing here has a
//! ground but what stands for itself, and each thing takes the presses on it from what is under it.
use conversations_contract::frame::{FIELD, FieldStands, Given, ToWrite, decode, encode};
use conversations_contract::{Block, document};
use quickchat_contract::QuickchatId;
use view::accounts::Names;
use view::design::{Afloat, Face, Ladder, Rim, space};
use view::nobody::Nobody;
use view::prelude::*;
use view::{CursorStyle, Div, FrameAsked, FrameStopped, Rems, Stateful, relative};

use super::Unposted;
use super::place::{BESIDE, DROP, DROP_FOOT, FACE, Held, PEEK_AT_MOST, Screen, Stands, px_of};
use crate::talk::{self, Talk};
use crate::{Quickchats, words};

const CIRCLE: &str = "quickchat-circle";
const NOT_SENT: &str = "quickchat-circle-not-sent";
const TALK: &str = "quickchat-circle-talk";
const GROUND: f32 = 52.;
const GROUND_ROUND_A_RIM: f32 = 61.;
const GLOW: (f32, f32) = (22., 3.);
const GLOWS: f32 = 0.45;
const OWN_AT_MOST: f32 = 0.84;
const OVER_AND_UNDER: f32 = 9.;
const COMES_FROM: f32 = 6.;
const WORDS_FOOT: f32 = 20.;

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

impl Look<'_> {
    fn slab(&self, id: impl Into<ElementId>) -> Stateful<Div> {
        let slab = div().id(id).px(space::LG).py(px_of(OVER_AND_UNDER));
        self.afloat.slab(slab)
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
        let (rem, touch) = (cx.rem_size(), ladder.touch);
        let place = self.place(touch);
        let look = Look {
            ladder,
            theme,
            afloat: Afloat::over(theme),
            stands: cx.measure(move |size| place.stands_in(&Screen::of(size, rem, touch))),
        };
        if let Some(held) = self.circle.held.filter(|held| held.is_lifted) {
            let dragged = self.dragged(held, &look, cx);
            return root.children(dragged).into_any_element();
        }
        let about = match self.circle.is_open {
            true => self.opened_talk(&look, cx),
            false => self.folded(&look, cx),
        };
        let circle = self.the_circle(&look, cx);
        root.children(about).child(circle).into_any_element()
    }

    fn dragged(&self, held: Held, look: &Look, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let (rem, touch) = (cx.rem_size(), look.ladder.touch);
        let (at, is_near) = cx.measure(move |size| {
            let screen = Screen::of(size, rem, touch);
            (held.at(&screen), held.is_near_the_drop(&screen))
        });
        let (circle, side) = self.round(look, cx);
        let circle = circle
            .absolute()
            .left(px_of(at.0 - side / 2.))
            .top(px_of(at.1 - side / 2.));
        [drop_target(is_near, look), circle.into_any_element()]
    }

    fn the_circle(&self, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        let (circle, side) = self.round(look, cx);
        look.stands.round(circle, side).into_any_element()
    }

    /// The circle, and the side of the ground it stands on.
    fn round(&self, look: &Look, cx: &mut Context<Self>) -> (Div, f32) {
        let front = self.circle.front_talk();
        let front = front.map(|talk| talk.tells(|talk| (talk.agent(), talk.rim())));
        let (agent, rim) = match self.circle.front {
            Some(_) => front.unwrap_or_default(),
            None => (self.asks_whom(), self.unposted().map(|asked| asked.rim)),
        };
        let face = self.face(agent, rim, FACE, look);
        let side = match rim {
            Some(_) => GROUND_ROUND_A_RIM,
            None => GROUND,
        };
        let mut lift = look.afloat.lift();
        if matches!(rim, Some(Rim::Thinks | Rim::Runs)) {
            lift.push(glow(look.theme));
        }
        let ground = div()
            .size(px_of(side))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(look.afloat.theme.background)
            .shadow(lift)
            .child(face);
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
            (true, _) => say!(fold_quickchat).to_owned(),
            (false, Some(agent)) => words::opens_on(&self.agent_named(agent)),
            (false, None) => say!(open_quickchat).to_owned(),
        };
        let handle = view::resize_handle(CIRCLE, ground)
            .cursor(CursorStyle::OpenHand)
            .on_drag(dragged)
            .on_release(released)
            .role(Role::Button)
            .aria_label(name)
            .aria_expanded(self.circle.is_open)
            .focusable()
            .tab_stop(true)
            .on_click(pressed)
            .consumes_keys(["delete", "backspace"])
            .on_key_down(keyed);
        let handle = design::focus_shown(handle.rounded_full(), look.theme, |style| style);
        (div().occlude().rounded_full().child(handle), side)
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

    /// What is beside the closed circle: why the question in it did not go or the first line of an
    /// answer that came, and what else goes on, a question first.
    fn folded(&self, look: &Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
        let line = line.map(|(id, line, tone)| self.line_beside(id, line, tone, look, cx));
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
        let others = others.map(|(nth, other)| {
            let other = self.stands_beside(other, look, cx);
            look.stands.other(other, nth).into_any_element()
        });
        others.chain(line).collect()
    }

    fn line_beside(
        &self,
        id: &'static str,
        line: String,
        tone: Hsla,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.unfold(cx));
        let line = look
            .slab(id)
            .occlude()
            .min_w_0()
            .max_w(px_of(PEEK_AT_MOST))
            .role(Role::Button)
            .aria_label(line.clone())
            .focusable()
            .on_click(open)
            .motion(design::arrives_from(0.))
            .child(div().truncate().text_color(tone).child(line));
        let place = div().flex().items_center();
        let place = match look.stands.at_left {
            true => place.justify_start(),
            false => place.justify_end(),
        };
        look.stands.beside(place.child(line)).into_any_element()
    }

    fn stands_beside(&self, other: Beside, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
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
            .rounded_full()
            .bg(theme.background)
            .shadow(look.afloat.lift())
            .child(self.face(agent, rim, BESIDE, look));
        let heard = match (says.is_empty(), agent) {
            (false, _) => says.clone(),
            (true, Some(agent)) => words::opens_on(&self.agent_named(agent)),
            (true, None) => say!(open_quickchat).to_owned(),
        };
        let tone = match opens.is_none() & (rim == Some(Rim::Stopped)) {
            true => theme.danger,
            false => theme.foreground,
        };
        let named = (!says.is_empty()).then(|| {
            let slab = look.slab(format!("quickchat-circle-title-{id}"));
            let words = div().truncate().text_color(tone).child(says);
            slab.max_w(px_of(look.stands.title_at_most())).child(words)
        });
        let other = div()
            .id(format!("quickchat-circle-other-{id}"))
            .occlude()
            .role(Role::Button)
            .aria_label(heard)
            .focusable()
            .on_click(open)
            .h(px_of(BESIDE))
            .flex()
            .items_center()
            .gap(space::LG)
            .child(face)
            .children(named);
        let other = match look.stands.at_left {
            true => other,
            false => other.flex_row_reverse(),
        };
        design::focus_shown(other, look.theme, |style| style)
    }

    fn opened_talk(&self, look: &Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(front) = self.circle.front else {
            let sent = self.asking().sending().then(|| self.words_asked());
            return vec![match sent {
                Some(question) => self.stands_in(Some(question), self.asks_whom(), look),
                None => self.asks(look, cx),
            }];
        };
        let agent = self.circle.front_talk();
        let agent = agent.and_then(|talk| talk.tells(Talk::agent));
        let is_shown = self.circle.shown == Some(front);
        let stands_in = (!is_shown).then(|| self.stands_in(self.circle.asked.clone(), agent, look));
        let frame = self.frame(front, agent, look, cx);
        let tools = self.tools(look, cx);
        (frame.into_iter())
            .chain(stands_in)
            .chain([tools])
            .collect()
    }

    fn column(&self, id: &'static str, look: &Look) -> Stateful<Div> {
        let column = div().id(id).occlude().flex().flex_col().gap(space::SM);
        look.stands.talk(column)
    }

    /// Where a question is written, and what is in its way.
    fn asks(&self, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        let theme = &look.afloat.theme;
        let says = look.slab("quickchat-circle-says");
        let says = self.says_what_is_in_the_way(says, look.ladder, theme, cx);
        let field = self.has_whom_to_ask().then(|| {
            let field = self.asking_field(look.ladder, theme, cx);
            look.afloat.slab(field)
        });
        let folds = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "escape" {
                view.fold(cx);
            }
        });
        self.column("quickchat-circle-asks", look)
            .role(Role::Group)
            .aria_label(say!(quickchat))
            .motion(design::arrives_from(COMES_FROM))
            .consumes_keys(["escape"])
            .on_key_down(folds)
            .children(says)
            .children(field)
            .into_any_element()
    }

    /// The talk until its conversation is there: what was asked, and the field as it will stand.
    fn stands_in(&self, asked: Option<String>, agent: Option<u64>, look: &Look) -> AnyElement {
        let asked = asked.map(|asked| {
            let own = Afloat::in_the_other_ink(look.theme);
            let slab = div().px(space::LG).py(px_of(OVER_AND_UNDER)).self_end();
            let slab = own.slab(slab.max_w(relative(OWN_AT_MOST)));
            slab.whitespace_normal().child(asked)
        });
        let hint = agent.and_then(|agent| self.answers(agent));
        let hint = hint.map(|name| words::ask(&name)).unwrap_or_default();
        let field = div()
            .w_full()
            .min_h(px_of(look.stands.field_height()))
            .px(space::LG)
            .flex()
            .items_center()
            .child(div().text_color(look.afloat.theme.muted).child(hint));
        self.column("quickchat-circle-coming", look)
            .children(asked)
            .child(look.afloat.slab(field))
            .into_any_element()
    }

    fn frame(
        &self,
        id: u64,
        agent: Option<u64>,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let link = self.talk_link(id)?;
        let stands = look.stands;
        let was_opened = (self.circle.opened > 0) & !look.ladder.touch;
        let given = Given {
            floats: Some(stands.room_left()),
            writes_to: agent.map(|agent| self.answers(agent).unwrap_or_default()),
            write: was_opened.then(|| ToWrite {
                press: self.circle.opened,
                at: self.talk_at(id),
            }),
            ..Given::default()
        };
        let told = cx.listener(move |view: &mut Quickchats, asked: &FrameAsked, _, cx| {
            let field = Some(&asked.body).filter(|_| asked.kind == FIELD);
            if let Some(field) = field.and_then(|body| decode::<FieldStands>(body)) {
                view.field_stands(id, field.height, cx);
            }
        });
        let stopped = cx.listener(move |view: &mut Quickchats, _: &FrameStopped, _, cx| {
            view.frame_is_there(id, cx)
        });
        let there = cx.listener(
            move |view: &mut Quickchats, frame: &Bounds<Pixels>, _, cx| {
                if view::frame_is_open(frame) {
                    view.frame_is_there(id, cx);
                }
            },
        );
        let folds = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "escape" {
                view.fold(cx);
            }
        });
        let (rem, touch) = (cx.rem_size(), look.ladder.touch);
        let talk = view::embed(format!("quickchat-circle-talk-{id}"), link)
            .body()
            .given(encode(&given))
            .on_ask(told)
            .on_stopped(stopped)
            .w_full()
            .fits();
        let talk = view::fitted(talk, move |size, style| {
            style.max_h(px_of(stands.tallest(&Screen::of(size, rem, touch))))
        });
        let room = view::sensor("quickchat-circle-room", div().size_full()).on_bounds(there);
        let frame = div()
            .id(TALK)
            .occlude()
            .role(Role::Group)
            .aria_label(say!(quickchat))
            .consumes_keys(["escape"])
            .on_key_down(folds)
            .child(div().absolute().inset_0().child(room))
            .child(talk);
        Some(stands.frame(frame).into_any_element())
    }

    fn tools(&self, look: &Look, cx: &mut Context<Self>) -> AnyElement {
        let Look { ladder, afloat, .. } = look;
        let theme = &afloat.theme;
        let new = cx
            .listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.bring_forward(None, cx));
        let whole = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.open_whole(cx));
        let close = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.let_go(cx));
        let glyph = |name: &'static str| design::icon(name, ladder.icon);
        let side = px_of(look.stands.tool());
        let stopped = self.unposted().filter(Unposted::is_stopped);
        let (mark, leads_to) = match stopped {
            Some(asked) => (glyph("circle-alert").text_color(theme.danger), asked.says),
            None => (glyph("plus"), say!(ask_something_else).to_owned()),
        };
        let new = design::icon_button("quickchat-circle-new", mark, leads_to, ladder, theme, new);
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
            glyph("x").text_color(theme.foreground),
            say!(close_it),
            ladder,
            theme,
            close,
        );
        let tools = div()
            .id("quickchat-circle-tools")
            .occlude()
            .role(Role::Group)
            .aria_label(say!(what_to_do_with_this_quickchat))
            .motion(design::fades_in())
            .flex()
            .child(new.told_on_hover().size(side))
            .child(parting(look))
            .child(whole.told_on_hover().size(side))
            .child(parting(look))
            .child(close.told_on_hover().size(side));
        let field = self
            .circle
            .field
            .map_or(look.stands.field_height(), f32::from);
        let tools = look.stands.tools(afloat.slab(tools), field);
        tools.into_any_element()
    }
}

fn first_line(answer: &[Block], names: &Names) -> String {
    let said = document::read(answer, names, document::Mentions::NameOnly);
    let mut lines = (said.chunks(1)).map(document::on_one_line);
    lines.find(|line| !line.is_empty()).unwrap_or_default()
}

fn parting(look: &Look) -> Div {
    let line = div().flex_none().bg(look.afloat.theme.border);
    match look.stands.is_narrow {
        true => line.w(px(1.)),
        false => line.h(px(1.)),
    }
}

fn glow(theme: &Theme) -> view::BoxShadow {
    let (blur, spread) = GLOW;
    view::BoxShadow {
        color: theme.highlight.opacity(GLOWS),
        offset: Default::default(),
        blur_radius: px(blur),
        spread_radius: px(spread),
        inset: false,
    }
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
