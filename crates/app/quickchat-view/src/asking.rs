//! The question a new quickchat opens with: the field it is written in, the agent it goes to and what
//! is in its way. The circle draws it, and so does the page where a host keeps no place for a circle.
use quickchat_ask::Asking;
use view::design::{Face, Ladder, PickerList, space};
use view::prelude::*;
use view::wire::KeyClaim;
use view::wire::keyboard::{Key, Named};
use view::{Div, Stateful};

use crate::offered::Listed;
use crate::{Quickchats, words};

pub(crate) const DRAFT: &str = "quickchat-draft";
pub(crate) const AGENT: &str = "quickchat-agent";

const LINE: f64 = 20.;
const LINES_AT_MOST: f64 = 8.;
const WORDS_AT_LEAST: f64 = 104.;
const CHIP_UNDER_A_FINGER: f64 = 36.;
const CHIPS_FACE: f64 = 18.;
const CHIPS_CHEVRON: f64 = 12.;

/// The agents to pick from, open over the field from when that says where it stands.
#[derive(Default)]
pub(crate) struct Picking {
    over: Option<Bounds<Pixels>>,
    active: usize,
    scroll: UniformListScrollHandle,
}

impl Quickchats {
    fn toggle_the_agents(&mut self, cx: &mut Context<Self>) {
        self.offered.finder.reset("");
        self.picking = match self.picking {
            Some(_) => None,
            None => Some(Picking::default()),
        };
        cx.notify();
    }

    fn put_the_agents_away(&mut self, cx: &mut Context<Self>) {
        self.picking = None;
        cx.notify();
    }

    fn place_the_agents(
        &mut self,
        over: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unplaced = self.picking.as_mut().filter(|open| open.over.is_none());
        if let Some(open) = unplaced {
            open.over = Some(over);
            window.focus(design::picker_search(AGENT));
            cx.notify();
        }
    }

    fn walk_the_agents(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.picking {
            open.active = index;
            cx.notify();
        }
    }

    fn choose(&mut self, agent: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.picking = None;
        self.pick(agent, cx);
        if !window.touch() {
            window.focus(DRAFT);
        }
        cx.notify();
    }

    fn choose_the_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.picking.as_ref().map_or(0, |open| open.active);
        let agent = match self.offered.listed() {
            Listed::Agents(agents) => agents.get(active).map(|agent| agent.agent),
            Listed::Reading | Listed::Refused(_) => None,
        };
        if let Some(agent) = agent.filter(|_| self.offered.is_answered()) {
            self.choose(agent, window, cx);
        }
    }

    fn agents(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Option<PickerList> {
        let open = self.picking.as_ref()?;
        let over = open.over?;
        let walked = cx.processor(|view: &mut Quickchats, index: usize, _, cx| {
            view.walk_the_agents(index, cx);
        });
        let entered = cx.listener(|view: &mut Quickchats, _: &(), window, cx| {
            view.choose_the_active(window, cx)
        });
        let closed =
            cx.listener(|view: &mut Quickchats, _: &(), _, cx| view.put_the_agents_away(cx));
        let again = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
            view.offered.find_again();
            cx.notify();
        });
        let (search, scroll) = (&self.offered.finder, &open.scroll);
        let label = say!(agent_new_quickchats_open_with);
        let list = design::picker_list(AGENT, label, over, search, scroll, ladder, theme)
            .placeholder(say!(find_agent))
            .active(open.active)
            .on_move(walked)
            .on_dismiss(move |window, app| closed(&(), window, app));
        let list = match self.offered.goes_on() {
            true => list.sought(self.offered.is_answered(), move |window, app| {
                entered(&(), window, app)
            }),
            false => list,
        };
        let agents = match self.offered.listed() {
            Listed::Reading => return Some(list),
            Listed::Refused(refused) => return Some(list.refused(Some(refused), again)),
            Listed::Agents(agents) => agents,
        };
        let chosen = self.chosen();
        let list = agents.into_iter().fold(list, |list, agent| {
            let number = agent.agent;
            let pick = cx.listener(move |view: &mut Quickchats, _: &(), window, cx| {
                view.choose(number, window, cx)
            });
            let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
            let choice =
                design::picker_choice(format!("{AGENT}-{number}"), agent.name.clone(), pressed);
            list.choice(choice.picked(chosen == Some(number)))
        });
        Some(list)
    }

    /// Whom the question goes to, which a press changes where there is another to pick.
    fn chip(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let agent = self.chosen()?;
        let name = self.agent_named(agent);
        let face = Face::of(CHIPS_FACE as f32);
        let face = design::face(self.accounts.faces().of(agent), face, theme);
        let chip = div()
            .id(AGENT)
            .h(match ladder.touch {
                true => design::rem(CHIP_UNDER_A_FINGER),
                false => ladder.control,
            })
            .px(design::rem(6.))
            .flex()
            .items_center()
            .gap(space::XS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_type(ladder.body)
            .child(face.flex_none())
            .child(div().truncate().child(name.clone()));
        if !self.offered.is_a_choice() {
            let chip = chip.role(Role::Label).aria_label(name).min_w_0();
            return Some(chip.into_any_element());
        }
        let toggled =
            cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.toggle_the_agents(cx));
        let keyed = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, _, cx| {
            let is_plain = !event.keystroke.modifiers.modified();
            if is_plain & (event.keystroke.key == "down") {
                view.toggle_the_agents(cx);
            }
        });
        let chevron = design::icon("chevron-down", design::rem(CHIPS_CHEVRON));
        let chip = design::pressed(chip, ladder)
            .role(Role::ComboBox)
            .aria_label(words::chooses(&name))
            .aria_expanded(self.picking.is_some())
            .focusable()
            .on_click(toggled)
            .on_key_down(keyed)
            .child(chevron.flex_none().text_color(theme.muted));
        let chip = design::focus_shown(chip, theme, |style| style);
        let agents = self.agents(ladder, theme, cx);
        let chip = design::picker_with(chip, agents).min_w_0();
        Some(chip.into_any_element())
    }

    /// What is told where the field stands, for the agents to open over it.
    fn anchor(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.picking.as_ref()?;
        let placed = cx.listener(|view: &mut Quickchats, over: &Bounds<Pixels>, window, cx| {
            view.place_the_agents(*over, window, cx)
        });
        open.over.is_none().then(|| {
            sensor("quickchat-agent-anchor", div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(placed)
                .into_any_element()
        })
    }

    /// Whom it goes to, the words, and Send, on no ground of their own. The words keep a width of their
    /// own, which a long name gives way to, and scroll once they are as tall as the field grows.
    pub(crate) fn asking_field(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let sending = self.asking().sending();
        let in_doubt = matches!(self.asking(), Asking::InDoubt { .. });
        let chosen = self.chosen();
        let label = match chosen {
            Some(agent) => words::ask(&self.agent_named(agent)),
            None => say!(ask).to_owned(),
        };
        let text = Textarea::new(DRAFT, &self.draft, label)
            .caret_only()
            .placeholder(say!(ask_anything))
            .disabled(sending);
        let entered = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, _, cx| {
            if (event.keystroke.key == "enter") & !event.is_held {
                view.send(cx);
            }
        });
        let text = match ladder.touch {
            true => text,
            false => text.claim(enter()).on_key(entered),
        };
        let control = f64::from(ladder.control.0) * design::ROOT;
        let text = text
            .w_full()
            .whitespace_normal()
            .min_h(ladder.control)
            .max_h(design::rem(LINE * LINES_AT_MOST + control - LINE))
            .py(design::rem((control - LINE) / 2.))
            .text_type(ladder.body)
            .line_height(design::rem(LINE))
            .text_color(theme.foreground);
        let send = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.send(cx));
        let takes_a_press = chosen.is_some() | in_doubt;
        let has_something = in_doubt | !self.draft.is_blank();
        let arrow = design::icon(design::SENDS, ladder.icon);
        let send = design::icon_button("quickchat-send", arrow, say!(send), ladder, theme, send)
            .filled(design::Woken::sends(takes_a_press & has_something))
            .enabled(takes_a_press)
            .busy(sending)
            .told_on_hover()
            .size(ladder.control)
            .flex_none();
        let words = div()
            .flex_1()
            .min_w(design::rem(WORDS_AT_LEAST))
            .pl(space::XS)
            .child(text);
        div()
            .id("quickchat-asking")
            .relative()
            .w_full()
            .flex()
            .items_center()
            .gap(space::SM)
            .p(match ladder.touch {
                true => design::rem(5.),
                false => space::XS,
            })
            .children(self.chip(ladder, theme, cx))
            .child(words)
            .child(send)
            .children(self.anchor(cx))
    }

    /// The field on a page, where a host keeps no place for a circle.
    pub(crate) fn asks_on_the_page(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let says = div()
            .id("quickchat-asking-says")
            .text_type(ladder.secondary)
            .text_color(theme.muted);
        let says = self.says_what_is_in_the_way(says, ladder, theme, cx);
        let field = self.has_whom_to_ask().then(|| {
            let field = self.asking_field(ladder, theme, cx);
            field
                .border_1()
                .border_color(theme.faint)
                .bg(theme.background)
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .children(field)
            .children(says)
    }

    pub(crate) fn has_whom_to_ask(&self) -> bool {
        self.account.is_some() & !self.offered.is_nobody()
    }

    /// What is in the way of asking, in `line`, with the way past it where there is one.
    pub(crate) fn says_what_is_in_the_way(
        &self,
        line: Stateful<Div>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let line = line.flex().flex_wrap().items_center().gap(space::SM);
        let nobody = self.nobody();
        let failed = self.offered.failed().filter(|_| nobody.is_none());
        let alarm = match self.asking() {
            Asking::InDoubt { .. } => Some(say!(sent_but_no_answer_came).to_owned()),
            Asking::Refused(why) => Some(why.clone()),
            Asking::Idle | Asking::Sending { .. } => failed.map(design::sentence),
        };
        if let Some(why) = alarm {
            let line = line.text_color(theme.danger);
            return Some(design::alerted(line).child(why));
        }
        if let Some(nobody) = nobody {
            let account = nobody.to_account("quickchat", ladder, theme, cx);
            let before = nobody.before(say!(ask_agent));
            return Some(line.child(before).children(account));
        }
        self.offered.is_nobody().then(|| {
            let open =
                cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.show_agents(cx));
            let agents = design::button(
                "quickchat-agents-open",
                say!(open_agents),
                ladder,
                theme,
                open,
            );
            let agents = agents.small().leads_to(self.agents_link());
            line.child(say!(no_agent_answers_you_here)).child(agents)
        })
    }
}

fn enter() -> KeyClaim {
    KeyClaim {
        key: Key::Named(Named::Enter),
        modifiers: Default::default(),
        command: false,
    }
}
