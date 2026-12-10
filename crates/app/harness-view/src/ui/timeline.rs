//! Each recorded frame is drawn in place with its sender and unassociated payload.
use harness::{Body, Forming, Frame, Partial, Said};
use view::design::Ladder;
use view::design::{fonts, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::{copy_chip, fold, opened};
use crate::read::{Roster, Transcript};
use crate::timeline;
use crate::words::{
    author, flow_failed, flow_words, frame_meta, mentions, size_words, stop_words, usage_words,
};
use crate::{Agents, Sheet};

pub(crate) fn transcript(
    view: &Agents,
    shown: &Transcript,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let (theme, ladder) = (*theme, *ladder);
    let rows = view.rows_for(&shown.thread);
    view.forget_drawn();
    rows.set_scroll_handler(cx.listener(|view, event, _, cx| {
        view.transcript_scrolled(event, cx);
    }));
    list(
        "thread-transcript",
        rows,
        cx.processor(move |view, index: usize, _window, cx| {
            let drawn = row(view, index as u64 + 1, cx, &theme, &ladder);
            view.read_wanted(cx);
            drawn
        }),
    )
    .with_sizing_behavior(ListSizingBehavior::Auto)
    .flex_1()
    .min_h(px(0.))
    .w_full()
}

fn row(
    view: &Agents,
    seq: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(Some(shown)) = view.transcript.ready() else {
        return div().into_any_element();
    };
    let agent = view.agent_name(shown.thread.agent);
    if seq > shown.thread.frames {
        let Some(partial) = &shown.partial else {
            return div().into_any_element();
        };
        return partial_row(partial, &agent, theme, ladder).into_any_element();
    }
    view.drew(seq);
    if seq < shown.from {
        view.want_earlier(seq);
        return reading(seq, theme, ladder);
    }
    if seq >= shown.next() {
        view.want_later(seq);
        return reading(seq, theme, ladder);
    }
    let Some(frame) = shown.frames.iter().find(|frame| frame.seq == seq) else {
        return div().into_any_element();
    };
    let roster = view.roster.ready();
    entry_row(view, frame, shown, roster, &agent, cx, theme, ladder)
}

fn reading(seq: u64, theme: &Theme, ladder: &Ladder) -> AnyElement {
    small("Reading…", theme, ladder)
        .id(SharedString::from(format!("entry-{seq}-reading")))
        .px(space::SM)
        .py(space::XS)
        .into_any_element()
}

fn small(words: impl Into<SharedString>, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(words.into())
}

#[allow(clippy::too_many_arguments)]
fn entry(
    seq: u64,
    head: Vec<AnyElement>,
    meta: Option<AnyElement>,
    held: impl IntoElement,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let facts = ladder.touch.then(|| {
        cx.listener(move |view: &mut Agents, event: &ClickEvent, _, cx| {
            if let ClickEvent::Touch(touch) = event
                && touch.long_press
            {
                view.show_sheet(Some(Sheet::Frame(seq)), cx);
            }
        })
    });
    div()
        .id(SharedString::from(format!("entry-{seq}")))
        .w_full()
        .min_w_0()
        .flex()
        .gap(space::LG)
        .px(match ladder.touch {
            true => space::BLOCK,
            false => space::SM,
        })
        .py(space::LG)
        .border_b_1()
        .border_color(theme.border)
        .when_some(facts, |entry, facts| {
            entry
                .min_h(ladder.hit)
                .role(Role::Group)
                .focusable()
                .on_click(facts)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::XS)
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .items_baseline()
                        .gap(space::SM)
                        .children(head)
                        .child(div().flex_1())
                        .children(meta),
                )
                .child(held),
        )
}

fn said_by(
    name: String,
    what: String,
    time: u64,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    vec![
        div()
            .min_w_0()
            .max_w_full()
            .whitespace_normal()
            .font_weight(FontWeight::MEDIUM)
            .child(name)
            .into_any_element(),
        small(what, theme, ladder)
            .min_w_0()
            .max_w_full()
            .whitespace_normal()
            .into_any_element(),
        small(design::clock(time), theme, ladder).into_any_element(),
    ]
}

#[allow(clippy::too_many_arguments)]
fn entry_row(
    view: &Agents,
    frame: &Frame,
    shown: &Transcript,
    roster: Option<&Roster>,
    agent: &str,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let meta = |seq: u64, words: String, cx: &mut Context<Agents>| {
        (!ladder.touch).then(|| {
            copy_chip(
                SharedString::from(format!("meta-{seq}")),
                words.clone(),
                words,
                cx,
                theme,
                ladder,
            )
            .into_any_element()
        })
    };
    match &frame.body {
        #[allow(deprecated)]
        Body::Post { .. } | Body::Light { .. } => {
            let (Body::Post { author: who, text } | Body::Light { author: who, text }) =
                &frame.body
            else {
                return div().into_any_element();
            };
            let name = author(who, roster);
            let meta = meta(frame.seq, frame_meta(frame), cx);
            let role = match who {
                program::Principal::Root => "System",
                _ => "User",
            };
            let head = said_by(name, role.into(), frame.time, theme, ladder);
            let text = div()
                .min_w_0()
                .w_full()
                .whitespace_normal()
                .child(mentions(text, roster));
            entry(frame.seq, head, meta, text, cx, theme, ladder).into_any_element()
        }
        Body::Heard { items } => {
            let who = items.first().map_or(program::Principal::Root, |told| {
                told.envelope.author.clone()
            });
            let name = author(&who, roster);
            let meta = meta(frame.seq, frame_meta(frame), cx);
            let head = said_by(name, "User".into(), frame.time, theme, ladder);
            let text = div()
                .min_w_0()
                .w_full()
                .whitespace_normal()
                .child(mentions(&frame.body.text(), roster));
            entry(frame.seq, head, meta, text, cx, theme, ladder).into_any_element()
        }
        Body::Harness { .. } => {
            let name = author(&program::Principal::Root, roster);
            let meta = meta(frame.seq, frame_meta(frame), cx);
            let head = said_by(name, "System".into(), frame.time, theme, ladder);
            let text = div()
                .min_w_0()
                .w_full()
                .whitespace_normal()
                .child(mentions(&frame.body.text(), roster));
            entry(frame.seq, head, meta, text, cx, theme, ladder).into_any_element()
        }
        Body::Turn { .. } => {
            let Body::Turn {
                said, stop, usage, ..
            } = &frame.body
            else {
                return div().into_any_element();
            };
            let meta = meta(frame.seq, frame_meta(frame), cx);
            let head = said_by(
                agent.to_owned(),
                format!("Assistant · {}", stop_words(*stop)),
                frame.time,
                theme,
                ladder,
            );
            let saids = said
                .iter()
                .enumerate()
                .map(|(index, said)| said_block(view, frame.seq, index, said, cx, theme, ladder))
                .collect::<Vec<_>>();
            let usage = (!ladder.touch).then(|| {
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.faint)
                    .child(usage_words(usage))
            });
            let held = div()
                .min_w_0()
                .w_full()
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(saids)
                .children(usage);
            entry(frame.seq, head, meta, held, cx, theme, ladder).into_any_element()
        }
        Body::Compaction { .. } => {
            let meta = meta(frame.seq, frame_meta(frame), cx);
            let head = said_by(
                "harness".into(),
                "System · summary".into(),
                frame.time,
                theme,
                ladder,
            );
            let text = wrapped_mono(&frame.body.text(), theme, ladder);
            entry(frame.seq, head, meta, text, cx, theme, ladder).into_any_element()
        }
        Body::Notice { .. } => {
            let meta = meta(frame.seq, frame_meta(frame), cx);
            let head = said_by(
                "harness".into(),
                "System · notice".into(),
                frame.time,
                theme,
                ladder,
            );
            let text = div().child(frame.body.text());
            entry(frame.seq, head, meta, text, cx, theme, ladder)
                .bg(theme.danger_soft)
                .into_any_element()
        }
        Body::Result { .. }
        | Body::Read { .. }
        | Body::Receipt { .. }
        | Body::Arrived { .. }
        | Body::Refused { .. } => {
            let (tool, call, what) = match &frame.body {
                Body::Result { tool, call, .. } => (tool.clone(), call, "result"),
                Body::Refused { tool, call, .. } => (tool.clone(), call, "refused"),
                Body::Receipt { tool, call, .. } => (tool.clone(), call, "accepted"),
                Body::Arrived { tool, call, .. } | Body::Read { tool, call, .. } => {
                    (tool.clone(), call, "arrived")
                }
                _ => return div().into_any_element(),
            };
            let meta = meta(frame.seq, frame_meta(frame), cx);
            let head = said_by(
                tool.clone(),
                format!("System · {what} · {call}"),
                frame.time,
                theme,
                ladder,
            );
            let text = result_part(view, frame, shown, cx, theme, ladder);
            entry(frame.seq, head, meta, text, cx, theme, ladder).into_any_element()
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn said_block(
    view: &Agents,
    seq: u64,
    index: usize,
    said: &Said,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match said {
        Said::Text(text) => div()
            .min_w_0()
            .w_full()
            .whitespace_normal()
            .child(text.clone())
            .into_any_element(),
        Said::Thinking { text, .. } => {
            let key = format!("thinking-{seq}-{index}");
            let open = opened(view, &key, false);
            let line = fold(
                key,
                open,
                small("Thinking", theme, ladder),
                Some(design::plural(text.chars().count() as u64, "char", "chars")),
                cx,
                theme,
                ladder,
            );
            div()
                .flex()
                .flex_col()
                .child(line)
                .when(open, |thinking| {
                    thinking.child(div().text_color(theme.muted).child(text.clone()))
                })
                .into_any_element()
        }
        Said::RedactedThinking(_) => small("Thinking, redacted", theme, ladder).into_any_element(),
        Said::ToolUse { id, name, input } => super::payload::row(
            format!("call-{seq}-{index}"),
            format!("Tool call · {name} · {id}"),
            super::payload::Raw::Text(input),
            false,
            cx,
            theme,
            ladder,
        ),
        Said::Cited { text, citations } => {
            let sources = timeline::cited_sources(citations);
            let named = (!sources.is_empty())
                .then(|| small(format!("Sources: {}", sources.join(", ")), theme, ladder));
            div()
                .flex()
                .flex_col()
                .child(div().child(text.clone()))
                .children(named)
                .into_any_element()
        }
        Said::ServerToolUse { id, name, input } => super::payload::row(
            format!("server-call-{seq}-{index}"),
            format!("Server tool call · {name} · {id}"),
            super::payload::Raw::Text(input),
            false,
            cx,
            theme,
            ladder,
        ),
        Said::ServerToolResult(block) => super::payload::row(
            format!("server-result-{seq}-{index}"),
            "Server tool result".into(),
            super::payload::Raw::Text(block),
            false,
            cx,
            theme,
            ladder,
        ),
    }
}

fn result_part(
    view: &Agents,
    frame: &Frame,
    shown: &Transcript,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let read = match &frame.body {
        Body::Read { blob, .. } => Some(*blob),
        _ => None,
    };
    let (text, failed, refused, sized) = match &frame.body {
        Body::Result { text, failed, .. } => (text.clone(), *failed, false, true),
        Body::Read { blob, .. } => {
            let kept = view.read_result(blob, cx);
            (kept.words().to_owned(), kept.failed(), false, kept.landed())
        }
        Body::Refused { problem, .. } => (problem.clone(), true, true, false),
        Body::Arrived { text, failed, .. } => (text.clone(), *failed, false, true),
        Body::Receipt { .. } => (frame.body.text(), false, false, true),
        _ => (String::new(), false, false, false),
    };
    let withheld = shown
        .withheld
        .iter()
        .find(|withheld| withheld.seq == frame.seq)
        .map(|withheld| {
            design::badge(
                SharedString::from(format!("frame-{}-withheld", frame.seq)),
                format!(
                    "Read in parts · {}",
                    design::plural(withheld.size, "byte", "bytes")
                ),
                ladder,
                theme.agent,
                theme.agent_soft,
            )
        });
    let label = match (refused, sized, failed) {
        (true, _, _) => "Refused".to_owned(),
        (false, false, true) => "Failed result".to_owned(),
        (false, false, false) => "Result".to_owned(),
        (false, true, true) => format!("Failed result · {}", size_words(&text)),
        (false, true, false) => format!("Result · {}", size_words(&text)),
    };
    div()
        .min_w_0()
        .w_full()
        .flex()
        .flex_col()
        .gap(space::XS)
        .when(failed, |body| body.text_color(theme.danger))
        .children(withheld)
        .child(super::payload::row(
            format!("result-{}", frame.seq),
            label,
            match read {
                Some(blob) => super::payload::Raw::Read(&text, blob),
                None => super::payload::Raw::Text(&text),
            },
            failed,
            cx,
            theme,
            ladder,
        ))
}

fn partial_row(
    partial: &Partial,
    agent: &str,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let forming = match partial.forming {
        Forming::Kept { .. } => partial.said.len().checked_sub(1),
        Forming::Nothing | Forming::Skipped { .. } => None,
    };
    let (words, so_far) = flow_words(partial);
    let blocks = partial.said.iter().enumerate().map(|(index, said)| {
        let key = format!("partial-{index}");
        partial_block(key, said, forming == Some(index), theme, ladder)
    });
    let head = div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap(space::SM)
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(agent.to_owned()),
        )
        .child(
            small(words, theme, ladder)
                .when(flow_failed(partial), |words| words.text_color(theme.danger)),
        )
        .child(small(
            "Assistant · streaming · not recorded yet",
            theme,
            ladder,
        ));
    div()
        .id("thread-partial")
        .w_full()
        .min_w_0()
        .flex()
        .gap(space::LG)
        .px(match ladder.touch {
            true => space::BLOCK,
            false => space::SM,
        })
        .py(space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::XS)
                .child(head)
                .children(blocks)
                .children(so_far.map(|so_far| small(so_far, theme, ladder))),
        )
}

fn partial_block(
    key: String,
    said: &Said,
    _forming: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match said {
        Said::Text(text) | Said::Cited { text, .. } => div()
            .id(SharedString::from(key))
            .child(text.clone())
            .into_any_element(),
        Said::ServerToolResult(block) => wrapped_mono(block, theme, ladder)
            .id(SharedString::from(key))
            .into_any_element(),
        Said::Thinking { text, .. } => div()
            .id(SharedString::from(key))
            .flex()
            .flex_col()
            .child(small("Thinking", theme, ladder))
            .child(div().text_color(theme.muted).child(text.clone()))
            .into_any_element(),
        Said::RedactedThinking(_) => small("Thinking, redacted", theme, ladder).into_any_element(),
        Said::ToolUse { id, name, input } | Said::ServerToolUse { id, name, input } => div()
            .id(SharedString::from(key))
            .child(small(format!("Tool call · {name} · {id}"), theme, ladder))
            .child(wrapped_mono(input, theme, ladder))
            .into_any_element(),
    }
}

fn wrapped_mono(text: &str, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .min_w_0()
        .w_full()
        .whitespace_normal()
        .p(space::SM)
        .bg(theme.surface)
        .font_family(fonts::FAMILY_MONO)
        .text_type(ladder.code)
        .child(text.to_owned())
}
