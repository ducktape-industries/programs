//! Desktop conversation: status, waiting input and timeline beside the selected detail.
use view::FontWeight;
use view::design::Ladder;
use view::design::{space, text};
use view::prelude::*;

use super::{
    back, caption, closed_badge, current_badge, meter, no_node, opened, panel, state_badge,
    thread_gone, timeline, toggler, waiting,
};
use crate::read::Transcript;
use crate::waits::armed_words;
use crate::words::{
    Called, closes, context_short, context_words, conversation_label, first_line, held_author,
    held_rest, mentions, opened_words, quoted, status, usage_words, waiting_words,
};
use crate::{Agents, Arm};

pub(super) fn render(
    view: &Agents,
    id: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let shown = view.transcript.ready().and_then(Option::as_ref);
    let label = match shown {
        Some(shown) => view.agent_name(shown.thread.agent),
        None => "Agents".to_owned(),
    };
    let back = back("thread-back", label, cx, theme, ladder);
    let body = match (
        waiting("thread", &view.transcript, cx, theme, ladder),
        shown,
    ) {
        (Some(waiting), _) => waiting,
        (None, None) => thread_gone(id, theme, ladder).into_any_element(),
        (None, Some(shown)) => {
            let transcript = thread(view, shown, cx, theme, ladder);
            let detail = super::payload::body(view, cx, theme, ladder).or_else(|| {
                opened(view, crate::context::OPEN, false)
                    .then(|| super::context::panel(view, cx, theme, ladder))
            });
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .flex()
                .gap(space::BLOCK)
                .child(transcript)
                .children(detail.map(|detail| {
                    div()
                        .id("payload-panel")
                        .flex_1()
                        .max_w(rems(24.))
                        .min_w_0()
                        .overflow_y_scroll()
                        .border_l_1()
                        .border_color(theme.border)
                        .child(div().p(space::LG).child(detail))
                }))
                .into_any_element()
        }
    };
    div()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(div().flex().child(back))
        .child(body)
        .into_any_element()
}

fn thread(
    view: &Agents,
    shown: &Transcript,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let called = view.called();
    let row = &shown.thread;
    let id = row.id;
    let manages = view.me == Some(row.manager);
    let current = shown
        .setup
        .as_ref()
        .is_some_and(|setup| setup.current == Some(id));
    let opening = shown.opening.as_ref();
    let opened = opening.and_then(|opening| opening.offered(&view.chain));
    let arm = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.arming = Some(Arm::Close(id));
        cx.notify();
    });
    let head = div()
        .flex()
        .flex_wrap()
        .items_start()
        .justify_between()
        .gap(space::LG)
        .child(
            div()
                .min_w_0()
                .max_w_full()
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(space::SM)
                        .child(
                            design::heading(
                                "thread-place",
                                conversation_label(row, called),
                                1,
                                theme,
                            )
                            .min_w_0()
                            .max_w_full(),
                        )
                        .when(current, |head| {
                            head.child(current_badge("thread-current", theme, ladder))
                        }),
                )
                .children(shown.topic.as_ref().map(|topic| {
                    div()
                        .id("thread-topic")
                        .text_color(theme.muted)
                        .child(quoted(topic))
                }))
                .child(caption(opened_words(shown, called), theme)),
        )
        .child(
            div()
                .flex()
                .min_w_0()
                .max_w_full()
                .flex_wrap()
                .items_center()
                .gap(space::SM)
                .children(opened.map(|(label, link)| {
                    design::button(
                        "thread-open",
                        label,
                        ladder,
                        theme,
                        move |_, _, cx: &mut App| cx.host().open_link(&link),
                    )
                    .kind(design::Kind::Outline)
                }))
                .when(manages && !row.closed, |head| {
                    head.child(
                        design::button("thread-close", "Close…", ladder, theme, arm)
                            .kind(design::Kind::Quiet),
                    )
                }),
        );
    let reached = shown.reach();
    let serving = crate::words::serving_of(view, shown.thread.agent);
    let summary = div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(head)
        .children(closing(view, shown, cx, theme, ladder))
        .child(strip(view, shown, cx, theme, ladder))
        .children(reached.zip(serving).and_then(|(reached, serving)| {
            no_node("thread-no-node", reached.provider, serving, theme)
        }))
        .children(shown.setup.as_ref().and_then(|setup| {
            setup.configured.problem(&setup.path).map(|problem| {
                panel("thread-problem", theme.danger_soft, theme)
                    .child(div().font_weight(FontWeight::MEDIUM).child(problem))
            })
        }))
        .children(held(shown, called, theme));
    timeline::conversation(summary, view, shown, cx, theme, ladder)
}

fn strip(
    view: &Agents,
    shown: &Transcript,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let row = &shown.thread;
    let window = shown.reach().and_then(|reached| reached.window.tokens());
    let threshold = shown.threshold();
    let status = status(shown, crate::words::serving_of(view, row.agent));
    let failing = !row.closed && shown.failing.is_some();
    let wait = waiting_words(shown);
    let lost = wait.as_ref().is_some_and(|(_, lost)| *lost);
    let badge = match status.state {
        Some(state) => state_badge("thread-state", state, theme, ladder),
        None => closed_badge("thread-state", theme, ladder),
    };
    let usage_open = opened(view, "usage", false);
    let summaries = shown.tally.summaries;
    let usage = design::button(
        "thread-usage-toggle",
        if usage_open { "Usage ▾" } else { "Usage ▸" },
        ladder,
        theme,
        toggler("usage".into(), cx),
    )
    .kind(design::Kind::Quiet);
    let context_open = opened(view, crate::context::OPEN, false);
    let context = design::button(
        "thread-context-toggle",
        if context_open {
            "Context ▾"
        } else {
            "Context ▸"
        },
        ladder,
        theme,
        cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.toggle_context(cx)),
    )
    .kind(design::Kind::Quiet);
    let line = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::LG)
        .child(badge)
        .children(super::failing_badge(
            "thread-failing",
            shown.failing.as_ref(),
            row.closed,
            theme,
            ladder,
        ))
        .child(
            div()
                .id("thread-asking")
                .min_w_0()
                .max_w_full()
                .font_weight(FontWeight::MEDIUM)
                .child(status.words),
        )
        .child(caption(status.caption, theme).min_w_0().max_w_full())
        .children(meter(row.context, window, threshold, 96., theme))
        .child(
            caption(context_short(row.context, window), theme)
                .min_w_0()
                .max_w_full(),
        )
        .child(context)
        .child(usage);
    div()
        .id("thread-strip")
        .flex()
        .flex_col()
        .gap(space::XS)
        .min_h(px(36.))
        .justify_center()
        .px(space::LG)
        .py(space::XXS)
        .border_1()
        .border_color(theme.border)
        .bg(if failing || lost {
            theme.warning_soft
        } else {
            theme.surface
        })
        .child(line)
        .children(wait.map(|(words, lost)| {
            caption(words, theme)
                .id("thread-wait")
                .pb(space::XS)
                .when(lost, |words| words.text_color(theme.warning))
        }))
        .children(
            armed_words(shown, view.called(), &view.waits)
                .map(|words| caption(words, theme).id("thread-armed").pb(space::XS)),
        )
        .when(usage_open, |strip| {
            strip.child(
                div()
                    .id("thread-usage")
                    .flex()
                    .flex_wrap()
                    .gap(space::SM)
                    .pb(space::XS)
                    .text_size(text::CAPTION)
                    .text_color(theme.muted)
                    .child(super::flow().child(usage_words(&shown.tally.usage)))
                    .child(super::flow().child(design::plural(summaries, "summary", "summaries")))
                    .child(super::flow().child(context_words(row.context, window))),
            )
        })
}

fn closing(
    view: &Agents,
    shown: &Transcript,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    let id = shown.thread.id;
    if view.arming != Some(Arm::Close(id)) {
        return None;
    }
    let confirm =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(Arm::Close(id), cx));
    let cancel = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| {
        view.arming = None;
        cx.notify();
    });
    Some(
        panel("thread-closing", theme.danger_soft, theme)
            .child(closes(shown))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(space::SM)
                    .child(
                        design::button("thread-close-cancel", "Cancel", ladder, theme, cancel)
                            .kind(design::Kind::Outline),
                    )
                    .child(
                        design::button(
                            "thread-close-confirm",
                            "Close conversation",
                            ladder,
                            theme,
                            confirm,
                        )
                        .kind(design::Kind::Primary)
                        .enabled(view.acting.is_none()),
                    ),
            ),
    )
}

fn held(shown: &Transcript, called: Called, theme: &Theme) -> Option<impl IntoElement + use<>> {
    if shown.held.is_empty() {
        return None;
    }
    let lines = shown.held.iter().enumerate().map(|(index, body)| {
        div()
            .id(SharedString::from(format!("held-{index}")))
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(
                super::flow()
                    .font_weight(FontWeight::MEDIUM)
                    .child(held_author(body, called)),
            )
            .child(super::flow().child(first_line(&mentions(&body.text(), called))))
    });
    let rest = held_rest(shown).map(|rest| caption(rest, theme));
    Some(
        panel("thread-held", theme.surface, theme)
            .child(caption("Waiting · they follow when the turn ends", theme))
            .children(lines)
            .children(rest),
    )
}
