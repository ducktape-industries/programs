//! The agent to write to, in the circle or on the history page. The conversation takes the first
//! question too. Only a question a previous view left without a conversation is still written here.
use question_view::Asking;
use view::design::{Face, Ladder, PickerList, space};
use view::prelude::*;
use view::wire::KeyClaim;
use view::wire::keyboard::{Key, Named};
use view::{Div, Rems, Stateful};

use crate::offered::Listed;
use crate::{Quickchats, words};

pub(crate) const DRAFT: &str = "quickchat-draft";
pub(crate) const AGENT: &str = "quickchat-agent";
const ASKING: &str = "quickchat-asking";

const LINE: f64 = 20.;
const LINES_AT_MOST: f64 = 8.;
const WORDS_AT_LEAST: f64 = 104.;
const CHIP_UNDER_A_FINGER: f64 = 36.;
const CHIPS_FACE: f64 = 18.;
const CHIPS_CHEVRON: f64 = 12.;
const FACE_LISTED: f32 = 20.;
const FACE_LISTED_UNDER_A_FINGER: f32 = 28.;

/// The agents to pick from, open from when what they open by says where it stands.
pub(crate) struct Picking {
    over: Option<Bounds<Pixels>>,
    active: usize,
    scroll: UniformListScrollHandle,
}

impl Quickchats {
    pub(crate) fn toggle_the_agents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking.is_some() {
            return self.go_back_to_the_words(window, cx);
        }
        self.offered.finder.reset("");
        self.picking = Some(Picking {
            over: None,
            active: 0,
            scroll: UniformListScrollHandle::default(),
        });
        self.circle.keeps_the_keys_from_the_talk();
        cx.notify();
    }

    /// Puts the agents away with nobody picked. Under a finger the keys stay off the words, since they
    /// would bring its keyboard up.
    fn go_back_to_the_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.put_the_agents_away(cx);
        if window.touch() {
            return;
        }
        match self.circle.talk_in_front() {
            Some(_) => self.circle.hands_the_keys_to_the_talk(),
            None if self.is_the_circle() & !self.holds_a_question() => {
                self.circle.hands_the_keys_to_the_talk()
            }
            None if self.holds_a_question() => window.focus(DRAFT),
            None => window.focus("quickchat-begin"),
        }
    }

    pub(crate) fn put_the_agents_away(&mut self, cx: &mut Context<Self>) {
        self.picking = None;
        cx.notify();
    }

    fn place_the_agents(
        &mut self,
        over: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.picking.as_mut() else {
            return;
        };
        let stood = open.over.replace(over);
        if stood.is_none() {
            window.focus(design::picker_search(AGENT));
        }
        if stood != Some(over) {
            cx.notify();
        }
    }

    fn walk_the_agents(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.picking {
            open.active = index;
            cx.notify();
        }
    }

    /// Turns to an agent, and in the circle to the talk going with it. Under a finger the keys stay off
    /// the words, as when nobody is picked.
    fn choose(&mut self, agent: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.put_the_agents_away(cx);
        self.to_ask = None;
        self.pick(agent, cx);
        let is_the_circle = self.is_the_circle();
        if is_the_circle {
            self.turns_back(cx);
        }
        if window.touch() {
            return;
        }
        match is_the_circle {
            true => self.circle.takes_up_the_keys(),
            false if self.holds_a_question() => window.focus(DRAFT),
            false => window.focus("quickchat-begin"),
        }
    }

    fn choose_the_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.picking.as_ref().map_or(0, |open| open.active);
        let agents = match self.offered.listed() {
            Listed::Agents(agents) => agents,
            Listed::Reading | Listed::Refused(_) => Vec::new(),
        };
        let agent = agents.get(active).map(|agent| agent.agent);
        if let Some(agent) = agent.filter(|_| self.offered.is_answered()) {
            self.choose(agent, window, cx);
        }
    }

    /// The agents the reader may ask, `picked` checked among them, while they are listed.
    pub(crate) fn agents(
        &self,
        picked: Option<u64>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<PickerList> {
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
        let left = cx.listener(|view: &mut Quickchats, _: &(), window, cx| {
            view.go_back_to_the_words(window, cx)
        });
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
            .on_dismiss(move |window, app| closed(&(), window, app))
            .on_escape(move |window, app| left(&(), window, app));
        let list = match self.offered.goes_on() {
            true => list.sought(self.offered.is_answered(), move |window, app| {
                entered(&(), window, app)
            }),
            false => list,
        };
        let side = match ladder.touch {
            true => FACE_LISTED_UNDER_A_FINGER,
            false => FACE_LISTED,
        };
        let theme = *theme;
        let agents = match self.offered.listed() {
            Listed::Reading => return Some(list),
            Listed::Refused(refused) => return Some(list.refused(Some(refused), again)),
            Listed::Agents(agents) => agents,
        };
        let list = agents.into_iter().fold(list, |list, agent| {
            let number = agent.agent;
            let pressed = chosen(number, cx);
            let choice =
                design::picker_choice(format!("{AGENT}-{number}"), agent.name.clone(), pressed);
            let wearer = self.accounts.faces().of(number);
            let face = move || {
                let face = design::face(wearer.clone(), Face::of(side), &theme);
                face.flex_none().into_any_element()
            };
            list.choice(choice.face(face).picked(picked == Some(number)))
        });
        Some(list)
    }

    /// Whom the question goes to, which a press changes where there is another to pick.
    fn chip(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chosen = self.chosen_agent()?;
        let (agent, name) = (chosen.agent, chosen.name.clone());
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
        let chip = self.lists_at_a_press(chip, &name, ladder, theme, cx);
        let agents = self.agents(Some(agent), ladder, theme, cx);
        let chip = design::picker_with(chip, agents).min_w_0();
        Some(chip.into_any_element())
    }

    /// What `named` says, an agent's `name`, as what lists the others at a press.
    pub(crate) fn lists_at_a_press(
        &self,
        named: Stateful<Div>,
        name: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let toggled = cx.listener(|view: &mut Quickchats, _: &ClickEvent, window, cx| {
            view.toggle_the_agents(window, cx)
        });
        let keyed = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, window, cx| {
            let is_plain = !event.keystroke.modifiers.modified();
            if is_plain & (event.keystroke.key == "down") {
                view.toggle_the_agents(window, cx);
            }
        });
        let chevron = design::icon("chevron-down", design::rem(CHIPS_CHEVRON));
        let named = design::pressed(named, ladder)
            .role(Role::ComboBox)
            .aria_label(words::chooses(name))
            .aria_expanded(self.picking.is_some())
            .focusable()
            .on_click(toggled)
            .on_key_down(keyed)
            .child(chevron.flex_none().text_color(theme.muted));
        design::focus_shown(named, theme, |style| style)
    }

    /// What is told where the agents open, as long as they are open: under a finger the keyboard that
    /// comes for their search moves it.
    pub(crate) fn anchor(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let placed = cx.listener(|view: &mut Quickchats, over: &Bounds<Pixels>, window, cx| {
            view.place_the_agents(*over, window, cx)
        });
        self.picking.is_some().then(|| {
            sensor("quickchat-agent-anchor", div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(placed)
                .into_any_element()
        })
    }

    /// The words, which keep a width of their own and scroll once they are as tall as the field grows, and
    /// Send, on no ground of their own.
    fn words_and_send(
        &self,
        hint: Option<&'static str>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> (Div, AnyElement) {
        let sending = self.asking().sending();
        let in_doubt = matches!(self.asking(), Asking::InDoubt { .. });
        let chosen = self.chosen_agent();
        let label = match chosen {
            Some(agent) => words::ask(&agent.name),
            None => say!(ask).to_owned(),
        };
        let hint = hint.map_or_else(|| label.clone(), str::to_owned);
        let text = Textarea::new(DRAFT, &self.draft, label)
            .caret_only()
            .placeholder(hint)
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
            .child(text);
        (words, send.into_any_element())
    }

    /// The words and Send, clear by this much over and under them.
    pub(crate) fn asked_in_a_row(
        &self,
        around: Rems,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (words, send) = self.words_and_send(None, ladder, theme, cx);
        div()
            .id(ASKING)
            .py(around)
            .flex()
            .items_end()
            .gap(space::HAIR)
            .child(words)
            .child(send)
    }

    fn beside_the_agent(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row = div()
            .id(ASKING)
            .relative()
            .w_full()
            .flex()
            .items_center()
            .gap(space::SM)
            .children(self.anchor(cx))
            .children(self.chip(ladder, theme, cx));
        if self.holds_a_question() {
            let (words, send) = self.words_and_send(Some(say!(ask_anything)), ladder, theme, cx);
            return row
                .p(match ladder.touch {
                    true => design::rem(5.),
                    false => space::XS,
                })
                .border_1()
                .border_color(theme.faint)
                .bg(theme.background)
                .child(words.pl(space::XS))
                .child(send);
        }
        let open =
            cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.open_from_history(cx));
        let opens = design::button("quickchat-begin", say!(open_quickchat), ladder, theme, open)
            .enabled(self.chosen().is_some())
            .busy(self.to_ask.is_some() & self.opening_stopped().is_none());
        row.child(div().flex_1())
            .child(div().flex_none().child(opens))
    }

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
        let refusal = self.opening_stopped().map(|why| {
            design::alerted(div().id("quickchat-not-open"))
                .text_color(theme.danger)
                .child(why)
        });
        let row = self
            .has_whom_to_ask()
            .then(|| self.beside_the_agent(ladder, theme, cx));
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .children(row)
            .children(refusal)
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

fn chosen(agent: u64, cx: &mut Context<Quickchats>) -> impl Fn(&mut Window, &mut App) + use<> {
    let chosen = cx
        .listener(move |view: &mut Quickchats, _: &(), window, cx| view.choose(agent, window, cx));
    move |window: &mut Window, app: &mut App| chosen(&(), window, app)
}

fn enter() -> KeyClaim {
    KeyClaim {
        key: Key::Named(Named::Enter),
        modifiers: Default::default(),
        command: false,
    }
}
