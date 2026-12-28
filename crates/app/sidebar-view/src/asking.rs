//! What Tidy asks before it asks an agent: how Desk is to be tidied, in one line that may stay
//! empty, what the person said before, and who tidies; Undo of the last tidy is there while it
//! stands. It is a sheet under a finger and, under a pointer, a popover under Desk's head.
use view::design::{self, Ladder, Press, space};
use view::prelude::*;
use view::wire::{
    KeyClaim, TextChange,
    keyboard::{Key, Named},
};
use view::{Div, Edges, Point, Stateful, particle};

use crate::menu::Over;
use crate::offered::Listed;
use crate::render::pressable;
use crate::tidy::sentence;
use crate::{DESK, Sidebar, words};

const HOW: Words = Words::new("How should it be tidied?", "어떻게 정리할까요?");
const WHO_TIDIES: Words = Words::new("Who tidies?", "누가 정리할까요?");
const FIND_AN_AGENT: Words = Words::new("Find an agent", "에이전트 찾기");
const ASK: &str = "desk-tidy-ask";
const LINE: &str = "desk-tidy-line";
const SAID: &str = "desk-tidy-said";
const WHO: &str = "desk-tidy-who";
const GO: &str = "desk-tidy-go";
const UNDO: &str = "desk-tidy-undo-kept";
const TIDIERS: &str = "desk-tidiers";
const FINDER: &str = "desk-tidier-named";

/// The line being written, the choice under it the arrows are on, and whether who tidies is asked,
/// with the name typed for them.
#[derive(Default)]
pub(crate) struct Ask {
    line: TextField,
    on: Option<usize>,
    picking: Option<Then>,
    finder: TextField,
}

impl Ask {
    pub(crate) fn picks_who(&self) -> bool {
        self.picking.is_some()
    }

    pub(crate) fn named(&self) -> Option<String> {
        self.picking.as_ref()?;
        Some(self.finder.text().trim().to_owned())
    }
}

/// What follows once who tidies is picked.
enum Then {
    /// The tidy that waited for it, with what was said.
    Tidy(Option<String>),
    /// The line again, as it was written.
    Write,
}

fn claimed(key: Named) -> KeyClaim {
    KeyClaim {
        key: Key::Named(key),
        modifiers: Default::default(),
        command: false,
    }
}

fn stepped(on: Option<usize>, down: bool, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    match (on, down) {
        (None, true) => Some(0),
        (None, false) => None,
        (Some(at), true) => Some((at + 1).min(last)),
        (Some(at), false) => at.checked_sub(1),
    }
}

fn choice(
    id: String,
    lead: impl IntoElement,
    words: String,
    lit: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    let (height, inset) = match ladder.touch {
        true => (ladder.sheet_row, space::BLOCK),
        false => (ladder.control, space::LG),
    };
    let row = div()
        .id(SharedString::from(id))
        .aria_label(words.clone())
        .w_full()
        .min_h(height)
        .flex()
        .flex_none()
        .items_center()
        .gap(space::MD)
        .px(inset)
        .when(!ladder.touch, |row| {
            row.hover(move |style| style.bg(theme.surface_raised))
        })
        .when(lit, |row| row.bg(theme.surface_raised))
        .child(lead)
        .child(
            design::one_line(div().flex_1().min_w_0(), ladder)
                .text_type(ladder.body)
                .text_color(theme.foreground)
                .child(words),
        );
    design::pressed_row(row, ladder)
}

impl Sidebar {
    pub(crate) fn ask_how(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_preview(cx);
        self.over = Over::Asking(Ask::default());
        let first = match self.asks_for_a_tidy() {
            true => LINE,
            false => UNDO,
        };
        self.focus_the_ask(first, window);
        cx.notify();
    }

    pub(crate) fn step_out_of_the_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picks_who = self.over.asking().is_some_and(Ask::picks_who);
        match picks_who {
            true => self.write_on(window, cx),
            false => self.end_the_ask(window, cx),
        }
    }

    pub(crate) fn settle_ask(&mut self) {
        let nothing_to_offer = self.tidying().is_some() | !self.tidies();
        if self.desk_is_the_readers() & nothing_to_offer {
            self.over.close_ask();
        }
    }

    fn focus_the_ask(&self, id: &'static str, window: &mut Window) {
        if !self.phone.held {
            window.focus(id);
        }
    }

    fn write_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ask) = self.over.asking_mut() {
            (ask.on, ask.picking) = (None, None);
        }
        self.focus_the_ask(LINE, window);
        cx.notify();
    }

    fn end_the_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.over.close_ask();
        self.focus_list(DESK, window);
        cx.notify();
    }

    fn stand_on(&mut self, at: Option<usize>, cx: &mut Context<Self>) {
        if let Some(ask) = self.over.asking_mut().filter(|ask| ask.on != at) {
            ask.on = at;
            cx.notify();
        }
    }

    fn step_to_what_was_said(&mut self, down: bool, cx: &mut Context<Self>) {
        let on = self.over.asking().and_then(|ask| ask.on);
        self.stand_on(stepped(on, down, self.said_before().len()), cx);
    }

    fn tidy_as_written(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = self.over.asking() else {
            return;
        };
        let (on, written) = (ask.on, ask.line.text());
        match on {
            Some(at) => self.tidy_as_before(at, window, cx),
            None => self.tidy_so(sentence(&written), window, cx),
        }
    }

    fn tidy_as_before(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(said) = self.said_before().into_iter().nth(at) {
            self.tidy_so(Some(said), window, cx);
        }
    }

    fn tidy_so(&mut self, said: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        match self.tidier() {
            Some(agent) => {
                self.end_the_ask(window, cx);
                self.start_tidying(agent, said, cx);
            }
            None => self.ask_who(Then::Tidy(said), window, cx),
        }
    }

    fn ask_who(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ask) = self.over.asking_mut() {
            (ask.on, ask.picking) = (None, Some(then));
            ask.finder = TextField::default();
        }
        let first = match self.finds_tidiers() {
            true => FINDER,
            false => TIDIERS,
        };
        self.focus_the_ask(first, window);
        cx.notify();
    }

    /// The agent of those listed that Enter picks: the one the arrows are on, else the one who
    /// tidies now, else the first.
    fn tidier_lit(&self, ask: &Ask) -> usize {
        let agents = self.tidiers();
        let picked = (agents.iter()).position(|agent| Some(agent.agent) == self.tidier());
        let last = agents.len().saturating_sub(1);
        ask.on.or(picked).unwrap_or(0).min(last)
    }

    fn step_among_tidiers(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(ask) = self.over.asking() else {
            return;
        };
        let (at, count) = (self.tidier_lit(ask), self.tidiers().len());
        self.stand_on(stepped(Some(at), down, count).or(Some(at)), cx);
    }

    fn pick_the_lit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shows_none_lit = self.phone.held | self.tidiers().is_empty();
        let lit = self.over.asking().map(|ask| self.tidier_lit(ask));
        if let Some(at) = lit.filter(|_| !shows_none_lit) {
            self.who_picked(at, window, cx);
        }
    }

    fn who_picked(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let agent = self.tidiers().get(at).map(|picked| picked.agent);
        let then = self.over.asking_mut().and_then(|ask| ask.picking.take());
        if let Some(agent) = agent {
            self.keep_tidier(agent, cx);
        }
        match (agent, then) {
            (Some(agent), Some(Then::Tidy(said))) => {
                self.end_the_ask(window, cx);
                self.start_tidying(agent, said, cx);
            }
            _ => self.write_on(window, cx),
        }
    }

    pub(crate) fn ask_popover(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ask = self.over.asking()?;
        let beside = space::SM.to_pixels(cx.rem_size());
        let head = self.desk_drawn.head;
        let frame = div()
            .id(ASK)
            .w((head.size.width - beside * 2.).max(Pixels::ZERO))
            .flex()
            .flex_col()
            .border_1()
            .border_color(theme.border_strong)
            .bg(theme.background)
            .text_color(theme.foreground)
            .shadow_lg()
            .occlude();
        let section = |row: Stateful<Div>| {
            div()
                .flex()
                .flex_col()
                .py(space::XXS)
                .border_t_1()
                .border_color(theme.border)
                .child(row)
        };
        let undo = self.undo_kept(ladder, theme, cx);
        let frame = match (ask.picks_who(), self.asks_for_a_tidy()) {
            (true, _) => {
                let tallest = self.page(ladder, cx);
                let finder = self.finder(ask, cx).map(|finder| {
                    (finder.w_full().min_h(ladder.control).px(space::LG))
                        .bg(theme.background)
                        .text_color(theme.foreground)
                        .text_type(ladder.body)
                });
                let who = self.who(ask, ladder, theme, cx);
                let who = who.max_h(tallest).overflow_y_scroll();
                match finder {
                    Some(finder) => frame.child(finder).child(section(who)),
                    None => frame.child(who.py(space::XXS)),
                }
            }
            (false, false) => frame.children(undo),
            (false, true) => {
                let line = (self.line(ask, cx))
                    .w_full()
                    .min_h(ladder.control)
                    .px(space::LG)
                    .bg(theme.background)
                    .text_color(theme.foreground)
                    .text_type(ladder.body);
                let said = self.said(ask, ladder, theme, cx).map(section);
                let foot = self.popover_foot(ladder, theme, cx);
                (frame.child(line).children(said))
                    .children(undo.map(section))
                    .child(foot)
            }
        };
        let under_the_head = anchored()
            .position(Point {
                x: head.origin.x + beside,
                y: head.bottom(),
            })
            .snap_to_window_with_margin(Edges::all(space::SM))
            .child(frame);
        Some(under_the_head.into_any_element())
    }

    pub(crate) fn ask_sheet(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ask = self.over.asking()?;
        let out = cx.listener(|view, _: &(), window, cx| view.step_out_of_the_ask(window, cx));
        let body = div().flex().flex_col();
        let boxed = |field: Input| {
            div()
                .px(space::BLOCK)
                .pt(space::XXS)
                .pb(space::SM)
                .child(design::field(field, ladder, theme))
        };
        if ask.picks_who() {
            let head = design::sheet_title("desk-tidiers-head", WHO_TIDIES, ladder, theme);
            let finder = self.finder(ask, cx).map(boxed);
            let who = self.who(ask, ladder, theme, cx);
            let sheet = design::sheet("desk-tidiers-sheet", WHO_TIDIES, ladder, theme)
                .on_dismiss(out)
                .child(body.child(head).children(finder).child(who));
            return Some(sheet.into_any_element());
        }
        let undo = self.undo_kept(ladder, theme, cx);
        if !self.asks_for_a_tidy() {
            let sheet = design::sheet(ASK, words::TIDY_DESK, ladder, theme)
                .on_dismiss(out)
                .child(body.pb(space::BLOCK).children(undo));
            return Some(sheet.into_any_element());
        }
        let line = boxed(self.line(ask, cx));
        let edge = || {
            div()
                .mx(space::BLOCK)
                .border_t_1()
                .border_color(theme.border)
        };
        let ended = |row: Stateful<Div>| div().flex().flex_col().child(row).child(edge());
        let said = self.said(ask, ladder, theme, cx).map(ended);
        let undo = undo.map(ended);
        let picks =
            cx.listener(|view, _: &ClickEvent, window, cx| view.ask_who(Then::Write, window, cx));
        let face = design::lead(self.tidier_face(ladder, theme));
        let who = choice(
            WHO.to_owned(),
            face,
            self.tidier_says(),
            false,
            ladder,
            theme,
        )
        .role(Role::Button)
        .focusable()
        .on_click(picks)
        .child(design::chevron(ladder, theme));
        let go = div()
            .flex()
            .flex_col()
            .px(space::BLOCK)
            .pt(space::SM)
            .pb(space::BLOCK)
            .child(self.go(ladder, theme, cx));
        let body = body
            .child(line)
            .children(said)
            .children(undo)
            .child(who)
            .child(go);
        let sheet = design::sheet(ASK, words::TIDY_DESK, ladder, theme)
            .on_dismiss(out)
            .child(body);
        Some(sheet.into_any_element())
    }

    fn line(&self, ask: &Ask, cx: &mut Context<Self>) -> Input {
        let go = cx.listener(|view, _: &(), window, cx| view.tidy_as_written(window, cx));
        let typed = cx.listener(|view, _: &TextChange, _, cx| view.stand_on(None, cx));
        let keys = cx.listener(|view, event: &KeyDownEvent, window, cx| {
            match event.keystroke.key.as_str() {
                "up" => view.step_to_what_was_said(false, cx),
                "down" => view.step_to_what_was_said(true, cx),
                "escape" => view.step_out_of_the_ask(window, cx),
                _ => {}
            }
        });
        let line = Input::new(LINE, &ask.line, HOW);
        let line = match ask.on {
            Some(_) => line.walks(SAID),
            None => line,
        };
        line.placeholder(HOW)
            .input_action(TextInputAction::Go)
            .claims([Named::ArrowUp, Named::ArrowDown, Named::Escape].map(claimed))
            .on_key(keys)
            .on_change(typed)
            .on_submit(go)
    }

    fn finder(&self, ask: &Ask, cx: &mut Context<Self>) -> Option<Input> {
        if !self.finds_tidiers() {
            return None;
        }
        let pick = cx.listener(|view, _: &(), window, cx| view.pick_the_lit(window, cx));
        let typed = cx.listener(|view, _: &TextChange, _, cx| {
            view.stand_on(None, cx);
            cx.notify();
        });
        let keys = cx.listener(|view, event: &KeyDownEvent, window, cx| {
            match event.keystroke.key.as_str() {
                "up" => view.step_among_tidiers(false, cx),
                "down" => view.step_among_tidiers(true, cx),
                "escape" => view.step_out_of_the_ask(window, cx),
                _ => {}
            }
        });
        let finder = Input::new(FINDER, &ask.finder, FIND_AN_AGENT)
            .walks(TIDIERS)
            .placeholder(FIND_AN_AGENT)
            .input_action(TextInputAction::Search)
            .claims([Named::ArrowUp, Named::ArrowDown, Named::Escape].map(claimed))
            .on_key(keys)
            .on_change(typed)
            .on_submit(pick);
        Some(finder)
    }

    fn said(
        &self,
        ask: &Ask,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let said = self.said_before();
        if said.is_empty() {
            return None;
        }
        let list = design::composite(
            SAID,
            Role::ListBox,
            says!("What you said before", "이전 요청"),
        )
        .active(ask.on.unwrap_or(0), said.len())
        .on_move(cx.processor(|view, at: usize, _, cx| view.stand_on(Some(at), cx)))
        .on_press(cx.listener(|view, press: &Press, window, cx| {
            view.tidy_as_before(press.index, window, cx)
        }));
        let items = list.items();
        let rows = said.into_iter().enumerate().map(|(at, said)| {
            let clock = design::icon("clock", ladder.icon_sheet).text_color(theme.muted);
            let is_on = ask.on == Some(at);
            let row = choice(
                format!("{SAID}-{at}"),
                design::lead(clock),
                said,
                is_on,
                ladder,
                theme,
            )
            .aria_selected(is_on);
            items.item(at, row, Role::ListBoxOption)
        });
        let rows: Vec<_> = rows.collect();
        Some(list.build().flex().flex_col().children(rows))
    }

    fn undo_kept(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let (tidied, undo) = self.tidied().zip(self.undoable())?;
        let agent = self.agent_name(tidied.agent);
        let undoes = says!(
            format!("Undo {agent}'s tidy"),
            format!("{} 정리한 내용 실행 취소", particle::subject(&agent))
        );
        let says = match undo.took_off() {
            Some(removed) => format!("{undoes} · {removed}"),
            None => undoes,
        };
        let press = cx.listener(|view, _: &ClickEvent, window, cx| {
            view.end_the_ask(window, cx);
            view.undo_tidy(cx);
        });
        let back = design::icon("undo-2", ladder.icon_sheet).text_color(theme.muted);
        let row = choice(
            UNDO.to_owned(),
            design::lead(back),
            says,
            false,
            ladder,
            theme,
        )
        .role(Role::Button)
        .focusable()
        .on_click(press);
        Some(row)
    }

    fn who(
        &self,
        ask: &Ask,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let agents = self.tidiers();
        let nobody = agents
            .is_empty()
            .then(|| self.nobody_to_ask(ladder, theme, cx));
        let (on, picked) = (self.tidier_lit(ask), self.tidier());
        let size = match ladder.touch {
            true => ladder.avatar,
            false => ladder.avatar_inline,
        };
        let list = design::composite(TIDIERS, Role::ListBox, WHO_TIDIES)
            .active(on, agents.len())
            .on_move(cx.processor(|view, at: usize, _, cx| view.stand_on(Some(at), cx)))
            .on_press(cx.listener(|view, press: &Press, window, cx| {
                view.who_picked(press.index, window, cx)
            }));
        let items = list.items();
        let rows = agents.iter().enumerate().map(|(at, agent)| {
            let face = design::face(self.accounts.faces().of(agent.agent), size, theme);
            let is_on = !ladder.touch & (at == on);
            let is_picked = picked == Some(agent.agent);
            let check = is_picked.then(|| {
                design::icon("check", ladder.icon_row)
                    .flex_none()
                    .text_color(theme.foreground)
            });
            let row = choice(
                format!("desk-tidier-{}", agent.agent),
                face.flex_none(),
                agent.name.clone(),
                is_on,
                ladder,
                theme,
            )
            .aria_selected(is_picked)
            .children(check);
            items.item(at, row, Role::ListBoxOption)
        });
        let rows: Vec<_> = rows.collect();
        (list.build().flex().flex_col())
            .children(rows)
            .children(nobody)
    }

    fn nobody_to_ask(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let says = match self.listed_tidiers() {
            Listed::Reading => {
                let agents = design::coming("desk-tidiers-reading", words::READING, ladder, theme);
                let agents = agents.names(design::Lead::Face, design::placeholder::ROWS);
                return agents.build().into_any_element();
            }
            Listed::Refused(refused) => {
                let again = cx.listener(|view, _: &ClickEvent, _, cx| view.read_tidiers_again(cx));
                let why = design::sentence(refused);
                return design::refused(TIDIERS, why, ladder, theme, again).into_any_element();
            }
            Listed::Agents(_) if self.named_tidier().is_some() => {
                says!("No agent by that name", "그 이름의 에이전트가 없습니다")
            }
            Listed::Agents(_) => says!(
                "There is no agent you can ask",
                "요청할 에이전트가 없습니다"
            ),
        };
        design::row("desk-tidiers-none", ladder, theme)
            .border_b_0()
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .aria_label(says)
            .aria_value(says)
            .child(design::row_caption(says, ladder, theme))
            .into_any_element()
    }

    fn popover_foot(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let says = self.tidier_says();
        let words = design::one_line(div().min_w_0(), ladder)
            .text_type(ladder.body)
            .text_color(theme.muted)
            .child(says.clone());
        let chevron = design::icon("chevron-down", ladder.icon_row)
            .flex_none()
            .text_color(theme.muted);
        let who =
            div()
                .id(WHO)
                .max_w_full()
                .min_w_0()
                .mr_auto()
                .flex()
                .items_center()
                .gap(space::SM)
                .on_click(cx.listener(|view, _: &ClickEvent, window, cx| {
                    view.ask_who(Then::Write, window, cx)
                }))
                .child(design::lead(self.tidier_face(ladder, theme)))
                .child(words)
                .child(chevron);
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(space::SM)
            .pl(space::LG)
            .pr(space::SM)
            .py(space::SM)
            .border_t_1()
            .border_color(theme.border)
            .child(pressable(who, says))
            .child(self.go(ladder, theme, cx).small())
    }

    fn go(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> design::Button<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<>> {
        let go = cx.listener(|view, _: &ClickEvent, window, cx| view.tidy_as_written(window, cx));
        design::button(GO, words::TIDY, ladder, theme, go).kind(design::Kind::Primary)
    }

    fn tidier_face(&self, ladder: &Ladder, theme: &Theme) -> AnyElement {
        match self.tidier() {
            Some(agent) => {
                let wearer = self.accounts.faces().of(agent);
                design::face(wearer, ladder.avatar_inline, theme).into_any_element()
            }
            None => design::icon("bot", ladder.icon_sheet)
                .text_color(theme.muted)
                .into_any_element(),
        }
    }

    fn tidier_says(&self) -> String {
        match self.tidier() {
            Some(agent) => {
                let agent = self.agent_name(agent);
                says!(
                    format!("{agent} tidies"),
                    format!("{} 정리", particle::subject(&agent))
                )
            }
            None => says!("Pick who tidies", "누가 정리할지 고르기").to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::stepped;

    #[test]
    fn the_arrows_go_from_the_line_into_what_was_said_and_back() {
        assert_eq!(stepped(None, true, 3), Some(0));
        assert_eq!(stepped(Some(1), true, 3), Some(2));
        assert_eq!(stepped(Some(2), true, 3), Some(2), "the last stays");
        assert_eq!(stepped(Some(0), false, 3), None, "back to the line");
        assert_eq!(stepped(None, true, 0), None, "nothing was said yet");
    }
}
