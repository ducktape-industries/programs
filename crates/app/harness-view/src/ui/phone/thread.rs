//! Phone conversation frames, expandable diagnostics and per-frame details.
use harness_contract::Body;
use view::FontWeight;
use view::design::{Ladder, space};
use view::prelude::*;

use super::agent::confirm_card;
use super::parts::{actions, fact, notice, scroller};
use crate::read::Transcript;
use crate::ui::{closed_badge, meter, state_badge, thread_gone, timeline as drawn, waiting};
use crate::waits::armed_words;
use crate::words::{
    all_tokens, closes, context_words, conversation_label, first_line, frame_meta, full,
    held_author, held_rest, mentions, no_node_words, quoted, snapshot_words, status, usage_words,
    waiting_words,
};
use crate::{Agents, Arm, Screen, Sheet, links};

const METER: f32 = 80.;

pub(super) fn page(
    view: &Agents,
    id: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let shown = view.transcript.ready().and_then(Option::as_ref);
    let called = view.called();
    let title = match shown {
        Some(shown) => conversation_label(&shown.thread, called),
        None => format!("Conversation {id}"),
    };
    let mut page = super::page("thread-page", title, view, cx, theme, ladder);
    if let Some(shown) = shown {
        page = page.caption(heading_caption(view, shown)).trailing(actions(
            "thread-actions",
            Sheet::Thread,
            cx,
            theme,
            ladder,
        ));
    }
    let body = match (
        waiting("thread", &view.transcript, cx, theme, ladder),
        shown,
    ) {
        (Some(waiting), _) => waiting,
        (None, None) => thread_gone(id, theme, ladder).into_any_element(),
        (None, Some(shown)) => thread(view, shown, cx, theme, ladder),
    };
    page.child(scroller("thread-scroll").child(body))
        .into_any_element()
}

fn heading_caption(view: &Agents, shown: &Transcript) -> String {
    let agent = view.agent_name(shown.thread.agent);
    let current = shown
        .setup
        .as_ref()
        .is_some_and(|setup| setup.current == Some(shown.thread.id));
    match (shown.thread.closed, current) {
        (true, _) => format!("{agent} · closed"),
        (false, true) => format!("{agent} · current conversation"),
        (false, false) => format!("{agent} · open"),
    }
}

fn thread(
    view: &Agents,
    shown: &Transcript,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let details = crate::ui::opened(view, "thread-details", false);
    let called = view.called();
    let serving = crate::words::serving_of(view, shown.thread.agent);
    let stopped = shown.reach().and(serving).and_then(no_node_words);
    let problem = shown
        .setup
        .as_ref()
        .and_then(|setup| setup.configured.problem(&setup.path));
    let held = (!shown.held.is_empty()).then(|| {
        div()
            .flex()
            .flex_col()
            .child(design::section_head(
                "thread-held",
                "Waiting · follow when the turn ends",
                ladder,
                theme,
            ))
            .children(shown.held.iter().enumerate().map(|(index, body)| {
                let who = held_author(body, called);
                design::row(format!("held-{index}"), ladder, theme)
                    .min_h(ladder.row_tall)
                    .child(design::face(
                        view.author_face(body, cx),
                        ladder.avatar,
                        theme,
                    ))
                    .child(
                        design::row_words(crate::ui::flow().text_type(ladder.body).child(who))
                            .child(
                                crate::ui::flow()
                                    .text_type(ladder.caption)
                                    .text_color(theme.muted)
                                    .child(first_line(&mentions(&body.text(), called))),
                            ),
                    )
            }))
            .children(held_rest(shown).map(|rest| {
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(rest)
            }))
    });
    let topic = shown.topic.as_ref().map(|topic| {
        div()
            .id("thread-topic")
            .px(space::BLOCK)
            .py(space::SM)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(quoted(topic))
    });
    let summary = div()
        .flex()
        .flex_col()
        .children(topic)
        .child(strip(shown, serving, theme, ladder))
        .child(crate::ui::fold(
            "thread-details".into(),
            details,
            div().child("Status details"),
            None,
            cx,
            theme,
            ladder,
        ))
        .children(
            waiting_words(shown)
                .filter(|(_, lost)| details || *lost)
                .map(|(words, lost)| notice("thread-wait", words, lost, theme, ladder)),
        )
        .when(details, |page| {
            page.children(
                armed_words(shown, view.called(), &view.waits)
                    .map(|words| notice("thread-armed", words, false, theme, ladder)),
            )
        })
        .children(stopped.map(|words| notice("thread-no-node", words, true, theme, ladder)))
        .children(problem.map(|problem| notice("thread-problem", problem, true, theme, ladder)))
        .children(held);
    drawn::conversation(summary, view, shown, cx, theme, ladder)
}

fn strip(
    shown: &Transcript,
    serving: Option<usize>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let row = &shown.thread;
    let window = shown.reach().and_then(|reached| reached.window.tokens());
    let threshold = shown.threshold();
    let status = status(shown, serving);
    let failing = !row.closed && shown.failing.is_some();
    let badge = match status.state {
        Some(state) => state_badge("thread-state", state, theme, ladder),
        None => closed_badge("thread-state", theme, ladder),
    };
    let tail = |words: String| {
        div()
            .flex_none()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(words)
    };
    let (words, meter, fill) = (
        status.words,
        meter(row.context, window, threshold, METER, theme),
        full(row.context, window).map(|pct| tail(format!("{pct}%"))),
    );
    div()
        .id("thread-strip")
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .min_h(ladder.control)
        .px(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .bg(match failing {
            true => theme.warning_soft,
            false => theme.surface,
        })
        .child(badge)
        .children(crate::ui::failing_badge(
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
                .text_type(ladder.small)
                .font_weight(FontWeight::MEDIUM)
                .when(failing, |words| words.text_color(theme.warning))
                .child(words),
        )
        .children(meter)
        .children(fill)
}

pub(super) fn usage(
    view: &Agents,
    id: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let shown = view.transcript.ready().and_then(Option::as_ref);
    let called = view.called();
    let mut page = super::page("usage-page", "Usage and context", view, cx, theme, ladder);
    if let Some(shown) = shown {
        page = page.caption(conversation_label(&shown.thread, called));
    }
    let body =
        match (
            waiting("thread", &view.transcript, cx, theme, ladder),
            shown,
        ) {
            (Some(waiting), _) => waiting,
            (None, None) => thread_gone(id, theme, ladder).into_any_element(),
            (None, Some(shown)) => {
                let row = &shown.thread;
                let window = shown.reach().and_then(|reached| reached.window.tokens());
                let threshold = shown.threshold();
                let summaries = shown.tally.summaries;
                let newest = view.turns.newest.ready().into_iter().flatten();
                let turns = newest.filter_map(|frame| match &frame.body {
                    Body::Turn { usage, .. } => Some((frame, usage)),
                    _ => None,
                });
                let heading = format!("Turns in the last {} frames", crate::turns::FRAMES_READ);
                div()
                    .flex()
                    .flex_col()
                    .child(fact(
                        "thread-context",
                        "Context",
                        div()
                            .flex()
                            .flex_col()
                            .gap(space::XS)
                            .child(context_words(row.context, window))
                            .children(meter(row.context, window, threshold, METER * 2., theme)),
                        theme,
                        ladder,
                    ))
                    .child(fact(
                        "thread-usage",
                        "Tokens",
                        usage_words(&shown.tally.usage),
                        theme,
                        ladder,
                    ))
                    .child(fact(
                        "thread-summaries",
                        "Summaries",
                        design::plural(summaries, "summary", "summaries"),
                        theme,
                        ladder,
                    ))
                    .child(
                        div()
                            .px(space::BLOCK)
                            .py(space::LG)
                            .child(crate::ui::context::panel(view, cx, theme, ladder)),
                    )
                    .child(design::section_head("usage-turns", heading, ladder, theme))
                    .children(
                        view::keyed(turns, |(frame, _)| format!("turn-{}", frame.seq)).map(
                            |(id, (frame, usage))| {
                                design::row(id, ladder, theme).min_h(ladder.row_tall).child(
                                    design::row_words(design::row_title(
                                        format!("#{} · {}", frame.seq, design::clock(frame.time)),
                                        ladder,
                                        theme,
                                    ))
                                    .child(design::row_caption(usage_words(usage), ladder, theme)),
                                )
                            },
                        ),
                    )
                    .into_any_element()
            }
        };
    page.child(scroller("usage-scroll").child(body))
        .into_any_element()
}

fn short_link(link: &str) -> String {
    match link
        .strip_prefix("duck://")
        .and_then(|rest| rest.split_once('/'))
    {
        Some((_, tail)) => format!("duck://…/{tail}"),
        None => link.to_owned(),
    }
}

pub(super) fn sheet(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let shown = view.transcript.ready().and_then(Option::as_ref)?;
    match view.sheet? {
        Sheet::Thread => Some(actions_sheet(view, shown, cx, theme, ladder)),
        Sheet::Frame(seq) => facts_sheet(view, shown, seq, cx, theme, ladder),
        Sheet::Agent => None,
    }
}

fn actions_sheet(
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
    let dismiss = cx.listener(|view: &mut Agents, _: &(), _, cx| view.show_sheet(None, cx));
    let head = design::sheet_head("thread-sheet-head", theme)
        .child(
            div()
                .text_type(ladder.title)
                .child(conversation_label(row, called)),
        )
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(format!(
                    "{} · {} · opened at block {}",
                    view.agent_name(row.agent),
                    design::plural(row.frames, "frame", "frames"),
                    design::grouped(row.opened)
                )),
        );
    let body = match view.arming == Some(Arm::Close(id)) {
        true => {
            let confirm = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.act(Arm::Close(id), cx)
            });
            let cancel = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| {
                view.arming = None;
                cx.notify();
            });
            confirm_card(
                "thread-closing",
                closes(shown),
                design::form_verbs(
                    design::button("thread-close-cancel", "Cancel", ladder, theme, cancel)
                        .kind(design::Kind::Quiet),
                    design::button(
                        "thread-close-confirm",
                        "Close conversation",
                        ladder,
                        theme,
                        confirm,
                    )
                    .kind(design::Kind::Primary)
                    .busy(view.acting.is_some()),
                ),
                theme,
                ladder,
            )
            .into_any_element()
        }
        false => {
            let opening = shown.opening.as_ref();
            let opened = opening.and_then(|opening| opening.offered(&view.chain));
            let link = links::work_link(&view.chain, row.agent, &row.place);
            let usage = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.go(Screen::Usage(id), cx)
            });
            let arm = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.arming = Some(Arm::Close(id));
                cx.notify();
            });
            let total = all_tokens(&shown.tally.usage);
            div()
                .flex()
                .flex_col()
                .children(opened.map(|(label, link)| {
                    design::sheet_row(
                        "thread-sheet-open",
                        label,
                        ladder,
                        theme,
                        move |_, _, cx: &mut App| cx.host().open_link(&link),
                    )
                    .icon("message-square")
                }))
                .children(link.map(|link| {
                    let copied = link.clone();
                    let copy = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                        view.copy(copied.clone(), cx)
                    });
                    design::sheet_row("thread-sheet-copy", "Copy link", ladder, theme, copy)
                        .icon(match view.just_copied(&link) {
                            true => design::DONE,
                            false => "link",
                        })
                        .hint(short_link(&link))
                }))
                .child(
                    design::sheet_row(
                        "thread-sheet-usage",
                        "Usage and context",
                        ladder,
                        theme,
                        usage,
                    )
                    .icon("info")
                    .hint(format!("{} tokens", design::grouped(total))),
                )
                .when(manages && !row.closed, |rows| {
                    rows.child(
                        design::sheet_row(
                            "thread-sheet-close",
                            "Close conversation",
                            ladder,
                            theme,
                            arm,
                        )
                        .icon("x")
                        .hint("second press confirms")
                        .danger(),
                    )
                })
                .into_any_element()
        }
    };
    design::sheet("thread-sheet", "Conversation actions", ladder, theme)
        .on_dismiss(dismiss)
        .child(
            div()
                .flex()
                .flex_col()
                .pb(space::BLOCK)
                .child(head)
                .child(body),
        )
        .into_any_element()
}

fn facts_sheet(
    view: &Agents,
    shown: &Transcript,
    seq: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let frame = shown.frames.iter().find(|frame| frame.seq == seq)?;
    let (title, facts) = facts(frame);
    let dismiss = cx.listener(|view: &mut Agents, _: &(), _, cx| view.show_sheet(None, cx));
    let rows = facts
        .into_iter()
        .enumerate()
        .map(|(index, (label, value))| {
            let copied = value.clone();
            let copy = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.copy(copied.clone(), cx)
            });
            design::sheet_row(format!("fact-{index}"), label, ladder, theme, copy)
                .icon(match view.just_copied(&value) {
                    true => design::DONE,
                    false => "copy",
                })
                .hint(value)
        });
    Some(
        design::sheet("frame-sheet", "Entry facts", ladder, theme)
            .on_dismiss(dismiss)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .pb(space::BLOCK)
                    .child(design::sheet_title(
                        "frame-sheet-head",
                        title,
                        ladder,
                        theme,
                    ))
                    .children(rows),
            )
            .into_any_element(),
    )
}

fn facts(frame: &harness_contract::Frame) -> (String, Vec<(String, String)>) {
    let mut facts = vec![
        ("Frame".to_owned(), format!("#{}", frame.seq)),
        ("Block".to_owned(), design::grouped(frame.height)),
        (
            "Time".to_owned(),
            format!("{}, {}", design::clock(frame.time), design::day(frame.time)),
        ),
    ];
    if let Body::Turn { config, usage, .. } = &frame.body {
        facts.push(("Configuration".to_owned(), snapshot_words(config)));
        facts.push(("Tokens".to_owned(), usage_words(usage)));
    }
    if let Body::Result { call, .. }
    | Body::Read { call, .. }
    | Body::Refused { call, .. }
    | Body::Receipt { call, .. }
    | Body::Arrived { call, .. } = &frame.body
    {
        facts.push(("Call".to_owned(), call.clone()));
    }
    (frame_meta(frame), facts)
}
