//! The call screen: the rooms to call before a call; then the header with the call's state, the
//! cost line, what a live call is at, one live timeline of every step, the debug events, and the
//! bar of controls.
use view::design::{Kind, Ladder, Nav, Tone};
use view::methods::AudioKind;
use view::prelude::*;
use view::{Div, FontWeight, Input, Stateful};

use crate::talk::{Moment, Row, Step};
use crate::{Language, Stage, Voice, clock, dollars};
use huddle_contract::words::Line;

const WORKING_LINES: view::Rems = view::design::rem(36.);

fn stage_status(voice: &Voice, theme: &Theme) -> Stateful<Div> {
    let (word, tone) = match &voice.stage {
        Stage::Idle => ("Ready".to_owned(), Tone::Quiet),
        Stage::Offering => ("Calling".to_owned(), Tone::Quiet),
        Stage::Connecting => ("Connecting".to_owned(), Tone::Quiet),
        Stage::Live if voice.reconnecting => ("Reconnecting".to_owned(), Tone::Warning),
        Stage::Live if !voice.speaker_problem.is_empty() => {
            (voice.speaker_problem.clone(), Tone::Warning)
        }
        Stage::Live => (live_line(voice), Tone::Good),
        Stage::Ending => ("Hanging up".to_owned(), Tone::Warning),
        Stage::Ended(_) => ("Ended".to_owned(), Tone::Quiet),
    };
    let waits = match &voice.stage {
        Stage::Offering | Stage::Connecting | Stage::Ending => true,
        Stage::Live => voice.reconnecting,
        Stage::Idle | Stage::Ended(_) => false,
    };
    let status = design::status("voice-state", word.clone(), tone, theme);
    match waits {
        true => design::spinner_after(status, word, theme),
        false => status,
    }
}

fn doing(word: &'static str, theme: &Theme) -> AnyElement {
    design::gleams(div().id(word).child(word), theme.foreground, theme).into_any_element()
}

fn live_line(voice: &Voice) -> String {
    let billed = clock(voice.talk.billed_ms);
    format!("Live · {billed} · {}", dollars(voice.call_cents()))
}

fn budget_status(left: f64, budget: f64, theme: &Theme) -> Option<Stateful<Div>> {
    let out = left <= 0.;
    let low = left < budget / 5.;
    match (out, low) {
        (true, _) => Some(design::status(
            "voice-left-state",
            "Out",
            Tone::Danger,
            theme,
        )),
        (false, true) => Some(design::status(
            "voice-left-state",
            "Low",
            Tone::Warning,
            theme,
        )),
        (false, false) => None,
    }
}

impl Voice {
    fn cost(&self, ladder: &Ladder, theme: &Theme, touch: bool) -> Div {
        let this_call = design::figure(
            "voice-this-call",
            "This call (voice audio)",
            dollars(self.call_cents()),
            ladder,
            theme,
        );
        let spent = self.spent_cents();
        let budget = self
            .spent
            .as_ref()
            .and_then(|spent| spent.budget_cents)
            .map(|cents| cents as f64);
        let mut cells = vec![this_call.into_any_element()];
        let mut under = None;
        match (spent, budget) {
            (Some(spent), Some(budget)) => {
                let left = budget - spent;
                let reading = format!("{} of {}", dollars(spent), dollars(budget));
                let share = match budget > 0. {
                    true => (spent / budget) as f32,
                    false => 1.,
                };
                let left_figure = design::figure(
                    "voice-left",
                    "Left",
                    format!("≈ {}", dollars(left.max(0.))),
                    ladder,
                    theme,
                );
                let spent_figure =
                    design::figure("voice-spent", "Spent", reading.clone(), ladder, theme);
                if !touch {
                    cells.push(spent_figure.into_any_element());
                }
                let left_cell = div()
                    .flex()
                    .items_start()
                    .gap(design::space::SM)
                    .child(left_figure)
                    .children(budget_status(left, budget, theme));
                cells.push(left_cell.into_any_element());
                let meter_reading = match touch {
                    true => reading,
                    false => String::new(),
                };
                under = Some(design::meter(
                    "voice-meter",
                    "Spent of the top-up",
                    meter_reading,
                    share,
                    ladder,
                    theme,
                ));
            }
            (Some(spent), None) => {
                cells.push(
                    design::figure("voice-spent", "Spent", dollars(spent), ladder, theme)
                        .into_any_element(),
                );
            }
            (None, _) => {}
        }
        design::section(theme)
            .child(design::figures(cells, ladder))
            .children(under)
            .child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child("Counts calls made in voice only, at $0.05 a minute of audio."),
            )
    }

    fn rooms_list(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let mut list = div().flex().flex_col();
        let unread = self
            .unread_row(ladder, theme, cx)
            .map(|row| div().p(design::space::BLOCK).child(row));
        let Some(rooms) = self.rooms() else {
            return list;
        };
        if rooms.rows().is_empty() {
            if let Some(unread) = unread {
                return list.child(unread);
            }
            let words = match rooms.is_loading() {
                true => "Reading the agents you can call…",
                false => "No agents to call yet: write to an agent first, then call them here.",
            };
            return list.child(
                div()
                    .p(design::space::BLOCK)
                    .child(design::quiet(words, theme)),
            );
        }
        list = list.children(unread);
        for agent in rooms.rows() {
            let (room, name) = (agent.room.clone(), agent.name.clone());
            let chosen = room.clone();
            let pick = cx.listener(move |view: &mut Voice, _: &ClickEvent, _, cx| {
                view.choose(chosen.clone(), cx)
            });
            let id = SharedString::from(format!("room-{room}"));
            let row = design::row(id, ladder, theme)
                .role(Role::Button)
                .focusable()
                .aria_label(format!("Talk with {name}"))
                .cursor_pointer()
                .on_click(pick)
                .child(div().font_weight(FontWeight::MEDIUM).child(name));
            list = list.child(row);
        }
        let press = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.more_rooms(cx));
        let more = || {
            let button = design::button("voice-more-agents", "Show more", ladder, theme, press);
            let button = button.kind(Kind::Outline).small();
            div().p(design::space::BLOCK).child(button)
        };
        list.children(rooms.goes_on().then(more))
    }

    fn unread_row(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let problem = crate::sentence(self.unread()?);
        let again = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.read_again(cx));
        let said = format!("Couldn't read who these rooms are with: {problem}");
        Some(
            div()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .child(div().flex_1().min_w_0().child(design::quiet(said, theme)))
                .child(
                    design::button("voice-read-again", "Try again", ladder, theme, again)
                        .kind(Kind::Outline)
                        .small(),
                ),
        )
    }

    fn step(
        &self,
        at: usize,
        row: &Row,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let agent = self.agent_name();
        let (who, body): (String, AnyElement) = match &row.step {
            Step::Asked { ask, .. } => {
                let open =
                    cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.open_thread(cx));
                let thread = div().flex_none().child(design::icon_button(
                    SharedString::from(format!("voice-thread-{at}")),
                    "↗",
                    "Open in thread",
                    ladder,
                    theme,
                    open,
                ));
                let body = div()
                    .flex()
                    .items_start()
                    .gap(design::space::SM)
                    .child(design::status(
                        SharedString::from(format!("voice-asked-{at}")),
                        "Asked",
                        Tone::Quiet,
                        theme,
                    ))
                    .child(div().flex_1().min_w_0().child(ask.clone()))
                    .child(thread);
                (agent, body.into_any_element())
            }
            Step::Answered { first, rest } => {
                let unfolded = self.unfolded.contains(&at);
                let unfold =
                    cx.listener(move |view: &mut Voice, _: &ClickEvent, _, cx| view.unfold(at, cx));
                let mut words = div()
                    .flex()
                    .flex_col()
                    .gap(design::space::XS)
                    .child(first.clone());
                if unfolded {
                    words = words.child(rest.clone());
                }
                if !rest.is_empty() {
                    let label = match unfolded {
                        true => "Show less",
                        false => "Show the whole answer",
                    };
                    words = words.child(
                        div().flex().child(
                            design::button(
                                SharedString::from(format!("voice-unfold-{at}")),
                                label,
                                ladder,
                                theme,
                                unfold,
                            )
                            .kind(Kind::Quiet)
                            .small(),
                        ),
                    );
                }
                let body = div()
                    .flex()
                    .items_start()
                    .gap(design::space::SM)
                    .child(design::status(
                        SharedString::from(format!("voice-answered-{at}")),
                        "Answered",
                        Tone::Good,
                        theme,
                    ))
                    .child(words.flex_1().min_w_0());
                (agent, body.into_any_element())
            }
            Step::Problem { what, sentence } => {
                let body = div()
                    .flex()
                    .items_start()
                    .gap(design::space::SM)
                    .child(design::status(
                        SharedString::from(format!("voice-problem-{at}")),
                        what.clone(),
                        Tone::Danger,
                        theme,
                    ))
                    .child(div().flex_1().min_w_0().child(sentence.clone()));
                (String::new(), body.into_any_element())
            }
            Step::Ended { reason } => {
                let body = div()
                    .flex()
                    .items_start()
                    .gap(design::space::SM)
                    .child(design::status(
                        SharedString::from(format!("voice-ended-{at}")),
                        "Call ended",
                        Tone::Quiet,
                        theme,
                    ))
                    .child(div().flex_1().min_w_0().child(reason.clone()));
                (String::new(), body.into_any_element())
            }
        };
        grid_row(
            SharedString::from(format!("voice-step-{at}")),
            Some(row.at_ms),
            who,
            body,
            ladder,
            theme,
            self.touch,
        )
    }

    fn said(&self, index: usize, line: &Line, ladder: &Ladder, theme: &Theme) -> AnyElement {
        grid_row(
            SharedString::from(format!("voice-said-{index}")),
            Some(line.start_ms),
            self.who_said(&line.who),
            div().child(line.text.clone()).into_any_element(),
            ladder,
            theme,
            self.touch,
        )
    }

    fn working_row(&self, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
        let activity = self.working()?;
        let running = activity.tools.items.iter().find(|tool| {
            matches!(
                tool.state,
                harness_contract::CallState::Showing
                    | harness_contract::CallState::Relaying
                    | harness_contract::CallState::Writing
            )
        });
        let detail: AnyElement = match (&activity.state, running) {
            (harness_contract::ActivityState::Answering, _) => div()
                .max_h(WORKING_LINES)
                .overflow_hidden()
                .child(format!("writing: {}", activity.text))
                .into_any_element(),
            (_, Some(tool)) => design::mono(tool.name.clone()).into_any_element(),
            (harness_contract::ActivityState::Retrying, None) => doing("retrying", theme),
            (harness_contract::ActivityState::Waiting, None) => doing("waiting", theme),
            _ => doing("thinking", theme),
        };
        let body = div()
            .flex()
            .items_start()
            .gap(design::space::SM)
            .child(design::status(
                "voice-working-state",
                "Working",
                Tone::Warning,
                theme,
            ))
            .child(div().flex_1().min_w_0().child(detail));
        Some(grid_row(
            "voice-working".into(),
            None,
            self.agent_name(),
            body.into_any_element(),
            ladder,
            theme,
            self.touch,
        ))
    }

    fn timeline(&mut self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let moments = self.talk.timeline();
        let working = self.working_row(ladder, theme).is_some();
        let count = moments.len() + usize::from(working);
        let state = self.timeline_state(count);
        state.set_scroll_handler(cx.listener(
            |view: &mut Voice, event: &view::ListScrollEvent, _, cx| {
                let at_live = event.is_following_tail || event.visible_range.end >= event.count;
                view.timeline_scrolled(at_live, cx);
            },
        ));
        let (ladder_copy, theme_copy) = (*ladder, *theme);
        let list = view::list(
            "voice-timeline",
            state,
            cx.processor(move |view: &mut Voice, index: usize, _window, cx| {
                match moments.get(index) {
                    Some(Moment::Said(line)) => view.said(index, line, &ladder_copy, &theme_copy),
                    Some(Moment::Step(at, row)) => {
                        view.step(*at, row, &ladder_copy, &theme_copy, cx)
                    }
                    None => view
                        .working_row(&ladder_copy, &theme_copy)
                        .unwrap_or_else(|| div().into_any_element()),
                }
            }),
        )
        .flex_1();
        let jump = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.jump_to_live(cx));
        div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(list)
            .when(self.scrolled_up, |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom(design::space::SM)
                        .right(design::space::BLOCK)
                        .child(
                            design::button("voice-jump", "Jump to live", ladder, theme, jump)
                                .kind(Kind::Quiet),
                        ),
                )
            })
    }

    fn debug_area(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut area = div()
            .id("voice-debug-events")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(design::space::XXS)
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .border_t_1()
            .border_color(theme.border);
        let ids = [
            ("Session", self.session.clone()),
            ("OpenAI session", self.live.clone()),
            ("Room", self.room.clone()),
            ("Thread", self.root.map(|root| root.to_string())),
        ];
        for (label, value) in ids {
            let Some(value) = value else {
                continue;
            };
            area = area.child(
                div()
                    .flex()
                    .gap(design::space::SM)
                    .text_type(ladder.caption)
                    .child(
                        div()
                            .w(design::widths::LABEL)
                            .text_color(theme.muted)
                            .child(label),
                    )
                    .child(design::mono(value)),
            );
        }
        for (at, raw) in self.talk.raw.iter().enumerate() {
            let direction = match raw.sent {
                true => "sent",
                false => "received",
            };
            let open = self.unfolded.contains(&(usize::MAX - at));
            let unfold = cx.listener(move |view: &mut Voice, _: &ClickEvent, _, cx| {
                view.unfold(usize::MAX - at, cx)
            });
            let line = div()
                .id(SharedString::from(format!("voice-raw-{at}")))
                .role(Role::Button)
                .focusable()
                .aria_expanded(open)
                .cursor_pointer()
                .on_click(unfold)
                .text_type(ladder.caption)
                .child(design::mono(format!("{direction} {}", raw.kind())));
            area = area.child(line);
            if open {
                area = area.child(
                    div()
                        .text_type(ladder.caption)
                        .text_color(theme.muted)
                        .child(design::mono(raw.text.clone()).whitespace_normal()),
                );
            }
        }
        area
    }

    fn controls(&self, ladder: &Ladder, theme: &Theme, touch: bool, cx: &mut Context<Self>) -> Div {
        let idle = matches!(self.stage, Stage::Idle | Stage::Ended(_));
        let pick = cx.processor(|view: &mut Voice, index: usize, _window, cx| {
            if let Some(language) = Language::ALL.get(index) {
                view.pick_language(*language, cx);
            }
        });
        let choices = Language::ALL.map(|language| {
            (
                ElementId::from(SharedString::from(format!("voice-language-{language:?}"))),
                SharedString::from(language.label()),
            )
        });
        let picked = Language::ALL
            .iter()
            .position(|language| *language == self.language);
        let language = div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child("Reply in"),
            )
            .child(design::segmented(
                "voice-language",
                "Reply in",
                ladder,
                theme,
                picked,
                choices,
                pick,
            ));
        let output = match (&self.outputs, idle) {
            (Some(_), false) => Some(self.output_choice(ladder, theme, cx)),
            _ => None,
        };
        let mut buttons = div().flex().items_center().gap(design::space::SM);
        let callable = self.other().and_then(|other| self.is_agent(other));
        if idle && callable.is_none() {
            buttons = buttons.children(self.unread_row(ladder, theme, cx));
        }
        if idle && callable == Some(false) {
            let name = self.agent_name();
            let person = format!("{name} isn't an agent: Voice calls agents only.");
            buttons = buttons.child(design::quiet(person, theme));
        } else if let Some(barred) = self.barred_words().filter(|_| idle) {
            buttons = buttons.child(design::quiet(barred, theme));
        } else if idle && callable == Some(true) {
            let talk = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.start(cx));
            buttons = buttons
                .child(design::button("talk", "Talk", ladder, theme, talk).kind(Kind::Primary));
        } else if !idle {
            let mute = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.mute(cx));
            let hang_up = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.hang_up(cx));
            let muted = match self.muted {
                true => "Unmute",
                false => "Mute",
            };
            buttons = buttons
                .child(design::button("mute", muted, ladder, theme, mute).kind(Kind::Outline))
                .child(
                    design::button("hang-up", "Hang up", ladder, theme, hang_up)
                        .kind(Kind::Primary),
                );
        }
        let debug = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.toggle_debug(cx));
        let switch = design::switch(
            "voice-debug",
            "Debug",
            self.debug,
            true,
            ladder,
            theme,
            debug,
        );
        let switch = div()
            .flex()
            .items_center()
            .gap(design::space::XS)
            .child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child("Debug"),
            )
            .child(switch);
        let bar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(design::space::LG)
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .border_t_1()
            .border_color(theme.border);
        match touch {
            true => div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(design::space::BLOCK)
                        .py(design::space::XS)
                        .child(language),
                )
                .children(output.map(|output| {
                    div()
                        .px(design::space::BLOCK)
                        .py(design::space::XS)
                        .child(output)
                }))
                .child(bar.child(buttons).child(switch)),
            false => div().child(
                bar.child(language)
                    .children(output)
                    .child(buttons)
                    .child(switch),
            ),
        }
    }

    fn output_choice(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let pick = cx.processor(|view: &mut Voice, index: usize, _window, cx| {
            view.pick_output(index == 1, cx);
        });
        let choices = [
            ("voice-output-speaker", "Speaker"),
            ("voice-output-earpiece", "Earpiece"),
        ]
        .map(|(id, label)| {
            (
                ElementId::from(SharedString::from(id)),
                SharedString::from(label),
            )
        });
        let picked = self
            .outputs
            .as_ref()
            .and_then(|outputs| match outputs.plays_on {
                Some(AudioKind::Speaker) => Some(0),
                Some(AudioKind::Earpiece) => Some(1),
                _ => None,
            });
        div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child("Plays on"),
            )
            .child(design::segmented(
                "voice-output",
                "Plays on",
                ladder,
                theme,
                picked,
                choices,
                pick,
            ))
    }

    fn budget_sheet(
        &mut self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let field = self.budget_field().clone();
        let input = Input::new("voice-budget", &field, "Top-up, in dollars").placeholder("10.00");
        let problem = self.budget_problem.clone();
        let close = cx.listener(|view: &mut Voice, _: &(), _, cx| view.close_budget(cx));
        let cancel = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.close_budget(cx));
        let save = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.save_budget(cx));
        let cancel = design::button("voice-budget-cancel", "Cancel", ladder, theme, cancel);
        let save =
            design::button("voice-budget-save", "Save", ladder, theme, save).kind(Kind::Primary);
        let verbs = match self.touch {
            true => design::form_verbs(cancel, save),
            false => div()
                .flex()
                .justify_end()
                .gap(design::space::SM)
                .child(cancel)
                .child(save),
        };
        design::sheet("voice-budget-sheet", "Budget", ladder, theme)
            .on_dismiss(close)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(design::space::LG)
                    .p(design::space::BLOCK)
                    .child(
                        design::field(input, ladder, theme)
                            .label("Top-up, in dollars")
                            .when_some(problem, design::Field::problem),
                    )
                    .child(verbs),
            )
            .into_any_element()
    }
}

fn grid_row(
    id: SharedString,
    at_ms: Option<u64>,
    who: String,
    body: AnyElement,
    ladder: &Ladder,
    theme: &Theme,
    touch: bool,
) -> AnyElement {
    let time = at_ms.map(clock).unwrap_or_default();
    if touch {
        let said_by = match (time.is_empty(), who.is_empty()) {
            (false, false) => format!("{time} · {who}"),
            (false, true) => time,
            (true, _) => who,
        };
        return div()
            .id(id)
            .w_full()
            .flex()
            .flex_col()
            .gap(design::space::XXS)
            .px(design::space::BLOCK)
            .py(design::space::XS)
            .child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(said_by),
            )
            .child(div().w_full().min_w_0().child(body))
            .into_any_element();
    }
    div()
        .id(id)
        .w_full()
        .flex()
        .items_start()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::XS)
        .child(
            div()
                .flex_none()
                .w(design::widths::NUMBER)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(design::mono(time)),
        )
        .child(
            div()
                .flex_none()
                .w(design::widths::LABEL)
                .text_color(theme.muted)
                .child(who),
        )
        .child(div().flex_1().min_w_0().child(body))
        .into_any_element()
}

impl Render for Voice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        self.touch = touch;
        let ladder = &design::ladder(touch);
        let title = match (self.picked(), &self.huddle) {
            (true, Some(_)) => format!("Voice in the huddle · with {}", self.agent_name()),
            (true, None) => format!("Voice · with {}", self.agent_name()),
            (false, _) => "Voice".to_owned(),
        };
        let budget = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.open_budget(cx));
        let owns_budget = self.owns_budget();
        let mut body = div().flex_1().min_h(px(0.)).flex().flex_col();
        match self.picked() {
            false => body = body.child(self.rooms_list(ladder, &theme, cx)),
            true => {
                body = body
                    .child(self.cost(ladder, &theme, touch))
                    .children(self.at().map(|at| crate::orb::orb(at, ladder, &theme)))
                    .child(self.timeline(ladder, &theme, cx))
                    .when(self.debug, |el| {
                        el.child(self.debug_area(ladder, &theme, cx))
                    })
                    .child(self.controls(ladder, &theme, touch, cx));
            }
        }
        let caption = match &self.stage {
            Stage::Live if self.reconnecting => "Reconnecting".to_owned(),
            Stage::Live if !self.speaker_problem.is_empty() => self.speaker_problem.clone(),
            Stage::Live => live_line(self),
            Stage::Ended(_) => "Ended".to_owned(),
            Stage::Idle => "Ready".to_owned(),
            Stage::Offering => "Calling".to_owned(),
            Stage::Connecting => "Connecting".to_owned(),
            Stage::Ending => "Hanging up".to_owned(),
        };
        let screen: AnyElement = match touch {
            true => design::page("voice-page", title, Nav::Child, ladder, &theme)
                .caption(caption)
                .when(owns_budget, |page| {
                    page.trailing(
                        design::button("voice-budget", "Budget", ladder, &theme, budget)
                            .kind(Kind::Quiet)
                            .small(),
                    )
                })
                .child(body)
                .into_any_element(),
            false => {
                let header = design::page_header("voice-header", title, ladder, &theme)
                    .state(stage_status(self, &theme))
                    .when(owns_budget, |header| {
                        header.action(
                            design::button("voice-budget", "Budget", ladder, &theme, budget)
                                .kind(Kind::Outline),
                        )
                    });
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(body)
                    .into_any_element()
            }
        };
        let sheet = match self.budgeting {
            true => Some(self.budget_sheet(ladder, &theme, cx)),
            false => None,
        };
        div()
            .id("voice")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(screen)
            .children(sheet)
    }
}
