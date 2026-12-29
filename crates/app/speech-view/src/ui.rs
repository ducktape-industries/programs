//! The call screen: the rooms to call before a call; then the header with the call's state, the
//! cost line, what a live call is at, one live timeline of every step, the debug events, and the
//! bar of controls.
use view::design::{Further, Kind, Ladder, Nav, Tone};
use view::methods::AudioKind;
use view::prelude::*;
use view::{Div, FontWeight, Input, Stateful, relative};

use crate::call::{Call, Outputs, Stage};
use crate::talk::{Moment, Row, Step};
use crate::{Budget, Language, Voice, cents, clock, dollars};
use huddle_contract::words::Line;

const WORKING_LINES: view::Rems = view::design::rem(36.);
const WORDS_IN_A_CALL: view::Rems = view::design::rem(160.);
const BAR_IN_ONE: f32 = 560.;
const SHORT: f32 = 430.;
const SHORT_UNDER_A_FINGER: f32 = 540.;

fn stage_words(call: Option<&Call>) -> (String, Tone) {
    let Some(call) = call else {
        return (say!(ready).to_owned(), Tone::Quiet);
    };
    match &call.stage {
        Stage::Offering => (say!(calling).to_owned(), Tone::Quiet),
        Stage::Connecting => (say!(connecting).to_owned(), Tone::Quiet),
        Stage::Live if call.reconnecting => (say!(reconnecting).to_owned(), Tone::Warning),
        Stage::Live if !call.speaker_problem.is_empty() => {
            (call.speaker_problem.clone(), Tone::Warning)
        }
        Stage::Live => (live_line(call), Tone::Good),
        Stage::Ending => (say!(hanging_up).to_owned(), Tone::Warning),
        Stage::Ended(_) => (say!(ended).to_owned(), Tone::Quiet),
    }
}

fn stage_status(call: Option<&Call>, theme: &Theme) -> Stateful<Div> {
    let (word, tone) = stage_words(call);
    let waits = call.is_some_and(|call| match call.stage {
        Stage::Offering | Stage::Connecting | Stage::Ending => true,
        Stage::Live => call.reconnecting,
        Stage::Ended(_) => false,
    });
    let status = design::status("voice-state", word, tone, theme);
    match waits {
        true => design::spinner_after(status, theme),
        false => status,
    }
}

fn doing(id: &'static str, says: &'static str, theme: &Theme) -> AnyElement {
    design::gleams(div().id(id).child(says), theme.foreground, theme).into_any_element()
}

fn call_cents(call: Option<&Call>) -> f64 {
    call.map_or(0., |call| cents(call.talk.billed_ms))
}

fn live_line(call: &Call) -> String {
    let billed = clock(call.talk.billed_ms);
    say!(
        live_billed_call,
        billed,
        call = dollars(call_cents(Some(call)))
    )
}

fn budget_status(left: f64, budget: f64, theme: &Theme) -> Option<Stateful<Div>> {
    let out = left <= 0.;
    let low = left < budget / 5.;
    match (out, low) {
        (true, _) => Some(design::status(
            "voice-left-state",
            say!(out),
            Tone::Danger,
            theme,
        )),
        (false, true) => Some(design::status(
            "voice-left-state",
            say!(low),
            Tone::Warning,
            theme,
        )),
        (false, false) => None,
    }
}

impl Voice {
    fn cost(&self, call: Option<&Call>, ladder: &Ladder, theme: &Theme, touch: bool) -> Div {
        let this_call = design::figure(
            "voice-this-call",
            say!(this_call_voice_audio),
            dollars(call_cents(call)),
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
                let reading = say!(
                    spent_of_budget,
                    spent = dollars(spent),
                    budget = dollars(budget)
                );
                let share = match budget > 0. {
                    true => (spent / budget) as f32,
                    false => 1.,
                };
                let left_figure = design::figure(
                    "voice-left",
                    say!(left),
                    format!("≈ {}", dollars(left.max(0.))),
                    ladder,
                    theme,
                );
                let spent_figure =
                    design::figure("voice-spent", say!(spent), reading.clone(), ladder, theme);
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
                    say!(spent_of_top_up),
                    meter_reading,
                    share,
                    ladder,
                    theme,
                ));
            }
            (Some(spent), None) => {
                cells.push(
                    design::figure("voice-spent", say!(spent), dollars(spent), ladder, theme)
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
                    .child(say!(counts_calls_made_in_voice)),
            )
    }

    fn rooms_list(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let mut list = div().flex().flex_col();
        let unread = self
            .unread_row(ladder, theme, cx)
            .map(|row| div().p(design::space::BLOCK).child(row));
        if let Some(nobody) = self.nobody() {
            let screen = nobody.screen(
                "voice-nobody",
                "audio-lines",
                say!(agents_you_can_call),
                ladder,
                theme,
                cx,
            );
            return list.flex_1().child(screen);
        }
        let read = self.rooms().filter(|rooms| !rooms.rows().is_empty());
        let Some(rooms) = read else {
            if let Some(unread) = unread {
                return list.child(unread);
            }
            let is_reading = self.rooms().is_none_or(|rooms| rooms.is_loading());
            if is_reading {
                let agents = design::coming(
                    "voice-reading",
                    say!(reading_agents_you_can_call),
                    ladder,
                    theme,
                );
                let agents = agents.names(design::Lead::Nothing, design::placeholder::PAGE);
                return list.child(agents.build());
            }
            let none = design::quiet(say!(no_agents_to_call_yet), theme);
            return list.child(div().p(design::space::BLOCK).child(none));
        };
        let is_said_below = matches!(rooms.further(), Further::Refused(_));
        list = list.children(unread.filter(|_| !is_said_below));
        for agent in rooms.rows() {
            let (room, name) = (agent.room.clone(), agent.name.clone());
            let chosen = room.clone();
            let pick = cx.listener(move |view: &mut Voice, _: &ClickEvent, _, cx| {
                view.choose(chosen.clone(), cx)
            });
            let id = SharedString::from(format!("room-{room}"));
            let row = design::row(id, ladder, theme);
            let row = design::focus_shown(row, theme, |style| style)
                .role(Role::Button)
                .focusable()
                .aria_label(say!(name_talk_by_voice, name))
                .on_click(pick)
                .child(div().font_weight(FontWeight::MEDIUM).child(name));
            list = list.child(row);
        }
        let press = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.more_rooms(cx));
        let name = ("voice-more-agents", say!(agents_in_text));
        list.children(design::show_more(
            rooms.further(),
            name,
            ladder,
            theme,
            press,
        ))
    }

    fn unread_row(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let said = self.unread_words()?;
        let again = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.read_again(cx));
        Some(
            div()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .child(div().flex_1().min_w_0().child(design::quiet(said, theme)))
                .child(
                    design::button("voice-read-again", say!(try_again), ladder, theme, again)
                        .kind(Kind::Outline)
                        .small(),
                ),
        )
    }

    fn step(
        &self,
        call: &Call,
        at: usize,
        row: &Row,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let agent = self.name(call.with.agent);
        let has_controls = matches!(row.step, Step::Asked { .. } | Step::Answered { .. });
        let at_ms = clock(row.at_ms);
        let heard = match &row.step {
            Step::Asked { ask, .. } => say!(asked_agent_at_ms_ask, agent, at_ms, ask),
            Step::Answered { first, .. } => say!(agent_answered_at_ms_first, agent, at_ms, first),
            Step::Problem { what, sentence } => format!("{what}: {sentence}, {at_ms}"),
            Step::Ended { reason } => say!(call_ended_reason_at_ms, reason, at_ms),
        };
        let (who, body): (String, AnyElement) = match &row.step {
            Step::Asked { ask, .. } => {
                let open =
                    cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.open_thread(cx));
                let thread = design::icon_button(
                    SharedString::from(format!("voice-thread-{at}")),
                    design::icon("arrow-up-right", ladder.icon_row),
                    say!(open_in_thread),
                    ladder,
                    theme,
                    open,
                );
                let leads = self.thread_link();
                let thread = div()
                    .id(SharedString::from(format!("voice-thread-{at}-at")))
                    .flex_none()
                    .child(thread)
                    .when_some(leads, |thread, link| thread.resource(link));
                let body = div()
                    .flex()
                    .items_start()
                    .gap(design::space::SM)
                    .child(design::status(
                        SharedString::from(format!("voice-asked-{at}")),
                        say!(asked),
                        Tone::Quiet,
                        theme,
                    ))
                    .child(div().flex_1().min_w_0().child(ask.clone()))
                    .child(thread);
                (agent, body.into_any_element())
            }
            Step::Answered { first, rest } => {
                let unfolded = call.unfolded.contains(&at);
                let unfold = cx.listener(move |view: &mut Voice, _: &ClickEvent, _, cx| {
                    view.on_call(cx, |call, cx| call.unfold(at, cx));
                });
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
                        true => say!(show_less),
                        false => say!(show_whole_answer),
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
                            .small()
                            .flush(),
                        ),
                    );
                }
                let body = div()
                    .flex()
                    .items_start()
                    .gap(design::space::SM)
                    .child(design::status(
                        SharedString::from(format!("voice-answered-{at}")),
                        say!(answered),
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
                        say!(call_ended),
                        Tone::Quiet,
                        theme,
                    ))
                    .child(div().flex_1().min_w_0().child(reason.clone()));
                (String::new(), body.into_any_element())
            }
        };
        let row = grid_row(
            SharedString::from(format!("voice-step-{at}")),
            Some(row.at_ms),
            who,
            body,
            ladder,
            theme,
            cx.touch(),
        );
        match has_controls {
            true => row.role(Role::Group).aria_label(heard).into_any_element(),
            false => design::read_as(row, heard).into_any_element(),
        }
    }

    pub(crate) fn who_said(&self, call: &Call, who: &[u64]) -> String {
        if who.is_empty() {
            return say!(someone).to_owned();
        }
        let name = |account: &u64| match *account == call.with.me {
            true => say!(you).to_owned(),
            false => self.name(*account),
        };
        who.iter().map(name).collect::<Vec<_>>().join(", ")
    }

    fn said(
        &self,
        call: &Call,
        index: usize,
        line: &Line,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let who = self.who_said(call, &line.who);
        let heard = format!("{who}, {}: {}", clock(line.start_ms), line.text);
        let row = grid_row(
            SharedString::from(format!("voice-said-{index}")),
            Some(line.start_ms),
            who,
            div().child(line.text.clone()).into_any_element(),
            ladder,
            theme,
            cx.touch(),
        );
        design::read_as(row, heard).into_any_element()
    }

    fn working_row(
        &self,
        call: &Call,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let activity = call.working()?;
        let running = activity.tools.items.iter().find(|tool| {
            matches!(
                tool.state,
                harness_contract::CallState::Showing
                    | harness_contract::CallState::Relaying
                    | harness_contract::CallState::Writing
            )
        });
        let writes = call.written().map(|text| {
            div()
                .max_h(WORKING_LINES)
                .overflow_hidden()
                .child(say!(writing_text, text))
                .into_any_element()
        });
        let does = || match (&activity.state, running) {
            (_, Some(tool)) => design::mono(tool.name.clone()).into_any_element(),
            (harness_contract::ActivityState::Retrying, None) => {
                doing("retrying", say!(retrying), theme)
            }
            (harness_contract::ActivityState::Waiting, None) => {
                doing("waiting", say!(waiting), theme)
            }
            _ => doing("thinking", say!(thinking_in_text), theme),
        };
        let detail: AnyElement = writes.unwrap_or_else(does);
        let body = div()
            .flex()
            .items_start()
            .gap(design::space::SM)
            .child(design::status(
                "voice-working-state",
                say!(working),
                Tone::Warning,
                theme,
            ))
            .child(div().flex_1().min_w_0().child(detail));
        let row = grid_row(
            "voice-working".into(),
            None,
            self.name(call.with.agent),
            body.into_any_element(),
            ladder,
            theme,
            cx.touch(),
        );
        Some(row.into_any_element())
    }

    fn timeline(
        &self,
        call: Option<&Call>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some((call, timeline)) = call.and_then(|call| Some((call, call.timeline.as_ref()?)))
        else {
            return div().flex_1().min_h(px(0.));
        };
        let (moments, list) = (timeline.moments.clone(), timeline.list.clone());
        let (ladder_copy, theme_copy) = (*ladder, *theme);
        let row = cx.processor(move |view: &mut Voice, index: usize, _window, cx| {
            let (ladder, theme) = (&ladder_copy, &theme_copy);
            let Some(call) = view.shown() else {
                return div().into_any_element();
            };
            match moments.get(index) {
                Some(Moment::Said(line)) => view.said(&call, index, line, ladder, theme, cx),
                Some(Moment::Step(at, row)) => view.step(&call, *at, row, ladder, theme, cx),
                None => view
                    .working_row(&call, ladder, theme, cx)
                    .unwrap_or_else(|| div().into_any_element()),
            }
        });
        let list = view::list("voice-timeline", list, row).flex_1();
        let jump = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| {
            view.on_call(cx, Call::jump_to_live);
        });
        div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(list)
            .when(call.scrolled_up, |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom(design::space::SM)
                        .right(design::space::BLOCK)
                        .child(
                            design::button("voice-jump", say!(jump_to_live), ladder, theme, jump)
                                .kind(Kind::Quiet),
                        ),
                )
            })
    }

    fn debug_area(
        &self,
        call: Option<&Call>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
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
            (
                "voice-debug-session",
                say!(session),
                call.and_then(|call| call.session.clone()),
            ),
            (
                "voice-debug-live",
                say!(openai_session),
                call.and_then(|call| call.live.clone()),
            ),
            (
                "voice-debug-room",
                say!(room),
                call.map_or(self.room.clone(), |call| Some(call.with.room.clone())),
            ),
            (
                "voice-debug-thread",
                say!(thread),
                call.and_then(|call| Some(call.root?.to_string())),
            ),
        ];
        for (id, label, value) in ids {
            let Some(value) = value else {
                continue;
            };
            area = area.child(
                div()
                    .flex()
                    .items_center()
                    .gap(design::space::SM)
                    .text_type(ladder.caption)
                    .child(
                        div()
                            .w(design::widths::LABEL)
                            .flex_none()
                            .text_color(theme.muted)
                            .child(label),
                    )
                    .child(
                        design::value_to_copy(id, label, value, ladder, theme)
                            .mono()
                            .copies(&self.copied, |view: &mut Voice| &mut view.copied, cx),
                    ),
            );
        }
        let Some(call) = call else {
            return area;
        };
        for (at, raw) in call.talk.raw.iter().enumerate() {
            let direction = match raw.sent {
                true => say!(sent),
                false => say!(received),
            };
            let open = call.unfolded.contains(&(usize::MAX - at));
            let unfold = cx.listener(move |view: &mut Voice, _: &ClickEvent, _, cx| {
                view.on_call(cx, |call, cx| call.unfold(usize::MAX - at, cx));
            });
            let line = div()
                .id(SharedString::from(format!("voice-raw-{at}")))
                .role(Role::Button)
                .focusable()
                .aria_expanded(open)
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

    fn controls(
        &self,
        call: Option<&Call>,
        ladder: &Ladder,
        theme: &Theme,
        touch: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ongoing = call.filter(|call| call.ongoing());
        let idle = ongoing.is_none();
        let bar_wraps = cx.measure(|size| size.width < px(BAR_IN_ONE));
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
            .map(|line| design::wraps(line, ladder))
            .items_center()
            .gap(design::space::SM)
            .child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(say!(reply_in)),
            )
            .child(design::segmented(
                "voice-language",
                say!(reply_in),
                ladder,
                theme,
                picked,
                choices,
                pick,
            ));
        let outputs = ongoing.and_then(|call| call.outputs.as_ref());
        let output = outputs.map(|outputs| {
            output_choice(outputs, ladder, theme, cx).map(|line| design::wraps(line, ladder))
        });
        let mut buttons = div().min_w_0().flex().items_center().gap(design::space::SM);
        let callable = self.other().and_then(|other| self.is_agent(other));
        if idle && callable.is_none() {
            buttons = buttons.children(self.unread_row(ladder, theme, cx));
        }
        if idle && callable == Some(false) {
            let name = self.agent_name();
            let person = say!(name_isnt_agent_voice_calls, name);
            buttons = buttons.child(design::quiet(person, theme));
        } else if let Some(barred) = self.barred_words().filter(|_| idle) {
            buttons = buttons.child(design::quiet(barred, theme));
        } else if idle && callable == Some(true) {
            let talk = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.start(cx));
            buttons = buttons
                .child(design::button("talk", say!(talk), ladder, theme, talk).kind(Kind::Primary));
        } else if let Some(call) = ongoing {
            let mute = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.mute(cx));
            let hang_up = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| {
                view.on_call(cx, Call::hang_up);
            });
            let muted = match call.muted {
                true => say!(unmute),
                false => say!(mute),
            };
            buttons = buttons
                .child(design::button("mute", muted, ladder, theme, mute).kind(Kind::Outline))
                .child(
                    design::button("hang-up", say!(hang_up), ladder, theme, hang_up)
                        .kind(Kind::Primary),
                );
        }
        let calls = ongoing.is_some() || callable == Some(true);
        let who_can_read = calls.then(|| self.who_can_read_line(call, theme)).flatten();
        let debug = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.toggle_debug(cx));
        let switch = design::switch(
            "voice-debug",
            say!(debug),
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
                    .child(say!(debug)),
            )
            .child(switch);
        let bar = div()
            .id("voice-bar")
            .flex()
            .when(bar_wraps, |bar| bar.flex_wrap())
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
                .children(who_can_read)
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
            false => div().children(who_can_read).child(
                bar.child(language)
                    .children(output)
                    .child(buttons)
                    .child(switch),
            ),
        }
    }

    fn budget_sheet(
        &self,
        budget: &Budget,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let submit = cx.listener(|view: &mut Voice, _: &(), _, cx| view.save_budget(cx));
        let input = Input::new(
            "voice-budget-amount",
            &budget.field,
            say!(top_up_in_dollars),
        )
        .placeholder("10.00")
        .on_submit(submit);
        let problem = budget.problem.clone();
        let close = cx.listener(|view: &mut Voice, _: &(), _, cx| view.close_budget(cx));
        let cancel = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.close_budget(cx));
        let save = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.save_budget(cx));
        let cancel = design::button("voice-budget-cancel", say!(cancel), ladder, theme, cancel)
            .kind(Kind::Quiet);
        let save = design::button("voice-budget-save", say!(save), ladder, theme, save)
            .kind(Kind::Primary);
        let verbs = design::form_verbs(cancel, save);
        design::sheet("voice-budget-sheet", say!(budget), ladder, theme)
            .on_dismiss(close)
            .child(design::sheet_title(
                "voice-budget-head",
                say!(budget),
                ladder,
                theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(design::space::LG)
                    .p(design::space::BLOCK)
                    .child(
                        design::field(input, ladder, theme)
                            .label(say!(top_up_in_dollars))
                            .when_some(problem, design::Field::problem),
                    )
                    .child(verbs),
            )
            .into_any_element()
    }
}

impl Voice {
    fn in_call(
        &self,
        call: Option<&Call>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        match call.filter(|call| call.ongoing()) {
            Some(call) => self.called(call, ladder, theme, cx),
            None => self.picking(ladder, theme, cx),
        }
    }

    fn who_can_read_line(&self, call: Option<&Call>, theme: &Theme) -> Option<Stateful<Div>> {
        let said = self.who_can_read_a_call(call)?;
        let line = div()
            .id("voice-who-can-read")
            .flex_none()
            .px(design::space::BLOCK)
            .py(design::space::XS);
        Some(line.child(design::quiet(said, theme)))
    }

    fn picking(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let line = |said: String| {
            div()
                .px(design::space::BLOCK)
                .py(design::space::XS)
                .child(design::quiet(said, theme))
        };
        div()
            .flex_initial()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(line(say!(who_should_join_this_call).to_owned()))
            .children(self.who_can_read_line(None, theme))
            .children(self.barred_words().map(line))
            .child(
                div()
                    .id("voice-picking")
                    .flex_initial()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .child(self.rooms_list(ladder, theme, cx)),
            )
    }

    fn called(&self, call: &Call, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let state = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .min_h(ladder.row)
            .px(design::space::BLOCK)
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.name(call.with.agent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(stage_status(Some(call), theme)),
            );
        let said = (call.timeline.as_ref()).is_some_and(|timeline| !timeline.moments.is_empty());
        let words = said.then(|| {
            div()
                .flex_initial()
                .h(WORDS_IN_A_CALL)
                .min_h(px(0.))
                .flex()
                .flex_col()
                .child(self.timeline(Some(call), ladder, theme, cx))
        });
        div()
            .flex_initial()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .child(state)
            .children(self.who_can_read_line(Some(call), theme))
            .children(words)
    }
}

fn output_choice(
    outputs: &Outputs,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Voice>,
) -> Div {
    let pick = cx.processor(|view: &mut Voice, index: usize, _window, cx| {
        view.on_call(cx, |call, cx| call.pick_output(index == 1, cx));
    });
    let choices = [
        ("voice-output-speaker", say!(speaker)),
        ("voice-output-earpiece", say!(earpiece)),
    ]
    .map(|(id, label)| {
        (
            ElementId::from(SharedString::from(id)),
            SharedString::from(label),
        )
    });
    let picked = match outputs.plays_on {
        Some(AudioKind::Speaker) => Some(0),
        Some(AudioKind::Earpiece) => Some(1),
        _ => None,
    };
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(say!(plays_on)),
        )
        .child(design::segmented(
            "voice-output",
            say!(plays_on),
            ladder,
            theme,
            picked,
            choices,
            pick,
        ))
}

fn grid_row(
    id: SharedString,
    at_ms: Option<u64>,
    who: String,
    body: AnyElement,
    ladder: &Ladder,
    theme: &Theme,
    touch: bool,
) -> Stateful<Div> {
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
            .child(div().w_full().min_w_0().child(body));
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
}

impl Render for Voice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &window.ladder();
        let shown = self.shown();
        let call = shown.as_deref();
        if self.in_a_call() {
            let voice = div()
                .id("voice")
                .relative()
                .w_full()
                .flex()
                .flex_col()
                .bg(theme.background)
                .text_color(theme.foreground)
                .child(self.in_call(call, ladder, &theme, cx))
                .children(crate::heard::told(self, call, cx));
            return fitted(voice, |size, style| style.max_h(size.height)).into_any_element();
        }
        let with = match call {
            Some(call) => Some((call.with.huddle.is_some(), self.name(call.with.agent))),
            None if self.nobody().is_some() => None,
            None => (self.picked()).then(|| (self.huddle.is_some(), self.agent_name())),
        };
        let title = match &with {
            Some((true, agent)) => say!(voice_in_huddle_with_agent, agent),
            Some((false, agent)) => say!(voice_with_agent, agent),
            None => say!(speech).to_owned(),
        };
        let budget = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.open_budget(cx));
        let owns_budget = self.owns_budget();
        let mut body = div().flex_1().min_h(px(0.)).flex().flex_col();
        match with {
            None => body = body.child(self.rooms_list(ladder, &theme, cx)),
            Some(_) => {
                let least = match touch {
                    true => SHORT_UNDER_A_FINGER,
                    false => SHORT,
                };
                let is_short = cx.measure(move |size| size.height < px(least));
                let at = call.and_then(Call::at);
                let cost = self.cost(call, ladder, &theme, touch);
                let orb = at.map(|at| crate::orb::orb(at, ladder, &theme));
                let timeline = self.timeline(call, ladder, &theme, cx);
                let debug = (self.debug).then(|| self.debug_area(call, ladder, &theme, cx));
                let controls = self.controls(call, ladder, &theme, touch, cx);
                body = match is_short {
                    false => body
                        .child(cost)
                        .children(orb)
                        .child(timeline)
                        .children(debug)
                        .child(controls),
                    true => {
                        let tall = |part: AnyElement| {
                            div().flex().flex_col().h(WORDS_IN_A_CALL).child(part)
                        };
                        let words = call.map(|_| tall(timeline.into_any_element()));
                        let debug = debug.map(|debug| tall(debug.into_any_element()));
                        let scrolled = div()
                            .id("voice-above")
                            .flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .child(cost)
                                    .children(orb)
                                    .children(words)
                                    .children(debug),
                            );
                        let below = div()
                            .id("voice-below")
                            .flex_none()
                            .max_h(relative(0.6))
                            .overflow_y_scroll()
                            .child(controls);
                        body.child(scrolled).child(below)
                    }
                };
            }
        }
        let nowhere = self.nowhere.as_deref().map(|route| {
            let dismiss = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| {
                view.nowhere = None;
                cx.notify();
            });
            design::opens_nothing(route, ladder, &theme, dismiss)
        });
        let screen: AnyElement = match touch {
            true => design::page("voice-page", title, Nav::Child, ladder, &theme)
                .over_content(nowhere)
                .when(self.nobody().is_none(), |page| {
                    page.caption(stage_words(call).0)
                })
                .when(owns_budget, |page| {
                    page.trailing(
                        design::button("voice-budget", say!(budget), ladder, &theme, budget)
                            .kind(Kind::Quiet)
                            .small(),
                    )
                })
                .child(body)
                .into_any_element(),
            false => {
                let header = design::page_header("voice-header", title, ladder, &theme)
                    .when(self.nobody().is_none(), |header| {
                        header.state(stage_status(call, &theme))
                    })
                    .when(owns_budget, |header| {
                        header.action(
                            design::button("voice-budget", say!(budget), ladder, &theme, budget)
                                .kind(Kind::Outline),
                        )
                    });
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(header)
                    .children(nowhere)
                    .child(body)
                    .into_any_element()
            }
        };
        let sheet =
            (self.budget.as_ref()).map(|budget| self.budget_sheet(budget, ladder, &theme, cx));
        div()
            .id("voice")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(screen)
            .children(sheet)
            .children(crate::heard::told(self, call, cx))
            .into_any_element()
    }
}
