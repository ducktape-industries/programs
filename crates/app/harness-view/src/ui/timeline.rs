//! Each recorded frame is drawn in place with its sender and unassociated payload.
use harness::{Body, Forming, Frame, Partial, Said};
use view::design::Ladder;
use view::design::{fonts, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::{agent_face, copy_chip, fold, opened, toggler};
use crate::read::{Roster, Transcript};
use crate::timeline;
use crate::words::{
    author, first_line, flow_failed, flow_words, frame_meta, mentions, size_words, stop_words,
    usage_words,
};
use crate::{Agents, Picture, Sheet};

const AVATAR: f32 = 24.;

pub(crate) fn transcript(
    view: &Agents,
    shown: &Transcript,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let (theme, ladder) = (*theme, *ladder);
    let rows = view.rows_for(&shown.thread);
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
        let picture = view.picture(shown.thread.agent, cx);
        return partial_row(partial, &agent, picture, theme, ladder).into_any_element();
    }
    if seq < shown.from {
        view.want_from(seq);
        return reading(seq, theme, ladder);
    }
    if seq >= shown.next() {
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
    face: Div,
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
        .child(face)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::XS)
                .child(
                    div()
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
            .font_weight(FontWeight::MEDIUM)
            .child(name)
            .into_any_element(),
        small(what, theme, ladder).into_any_element(),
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
        Body::Post { .. } | Body::Light { .. } => {
            let (Body::Post { author: who, text } | Body::Light { author: who, text }) =
                &frame.body
            else {
                return div().into_any_element();
            };
            let name = author(who, roster);
            let picture = view.author_picture(&frame.body, cx);
            let face = design::avatar_with(&name, picture, px(AVATAR), theme);
            let meta = meta(frame.seq, frame_meta(frame), cx);
            let role = match who {
                program::Principal::Root => "System",
                _ => "User",
            };
            let head = said_by(name, role.into(), frame.time, theme, ladder);
            let text = div().child(mentions(text, roster));
            entry(frame.seq, face, head, meta, text, cx, theme, ladder).into_any_element()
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
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(saids)
                .children(usage);
            entry(
                frame.seq,
                agent_face(
                    agent,
                    view.picture(shown.thread.agent, cx),
                    px(AVATAR),
                    theme,
                ),
                head,
                meta,
                held,
                cx,
                theme,
                ladder,
            )
            .into_any_element()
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
            let face = design::avatar("harness", px(AVATAR), theme);
            let text = wrapped_mono(&frame.body.text(), theme, ladder);
            entry(frame.seq, face, head, meta, text, cx, theme, ladder).into_any_element()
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
            let face = design::avatar("harness", px(AVATAR), theme);
            let text = div().child(frame.body.text());
            entry(frame.seq, face, head, meta, text, cx, theme, ladder)
                .bg(theme.danger_soft)
                .into_any_element()
        }
        Body::Result { .. }
        | Body::Receipt { .. }
        | Body::Arrived { .. }
        | Body::Refused { .. } => {
            let (tool, call, what) = match &frame.body {
                Body::Result { tool, call, .. } => (tool.clone(), call, "result"),
                Body::Refused { tool, call, .. } => (tool.clone(), call, "refused"),
                Body::Receipt { tool, call, .. } => (tool.clone(), call, "accepted"),
                Body::Arrived { tool, call, .. } => (tool.clone(), call, "arrived"),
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
            let face = design::avatar(&tool, px(AVATAR), theme);
            let text = result_part(view, frame, shown, cx, theme, ladder);
            entry(frame.seq, face, head, meta, text, cx, theme, ladder).into_any_element()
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
        Said::Text(text) => div().child(text.clone()).into_any_element(),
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
        Said::ToolUse { id, name, input } => div()
            .child(small(format!("Tool call · {name} · {id}"), theme, ladder))
            .child(wrapped_mono(input, theme, ladder))
            .into_any_element(),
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
        Said::ServerToolUse { id, name, input } => div()
            .child(small(
                format!("Server tool call · {name} · {id}"),
                theme,
                ladder,
            ))
            .child(wrapped_mono(input, theme, ladder))
            .into_any_element(),
        Said::ServerToolResult(block) => div()
            .child(small("Server tool result", theme, ladder))
            .child(wrapped_mono(block, theme, ladder))
            .into_any_element(),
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
    let (text, failed, refused) = match &frame.body {
        Body::Result { text, failed, .. } => (text.clone(), *failed, false),
        Body::Refused { problem, .. } => (problem.clone(), true, true),
        Body::Arrived { text, failed, .. } => (text.clone(), *failed, false),
        Body::Receipt { .. } => (frame.body.text(), false, false),
        _ => (String::new(), false, false),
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
    let key = format!("all-{}", frame.seq);
    let whole = view.open.contains(&key);
    let label = match refused {
        true => "Refused".to_owned(),
        false => format!("Result · {}", size_words(&text)),
    };
    let mono = |words: &str| {
        wrapped_mono(words, theme, ladder).when(failed, |words| words.text_color(theme.danger))
    };
    let body = match whole {
        true => mono(&text).into_any_element(),
        false => mono(&first_line(&text))
            .id(SharedString::from(key.clone()))
            .truncate()
            .when(ladder.touch, |line| line.min_h(ladder.hit))
            .cursor_pointer()
            .role(Role::Button)
            .aria_expanded(false)
            .focusable()
            .on_click(toggler(key.clone(), cx))
            .map(|line| design::pressed(line, ladder))
            .into_any_element(),
    };
    let less = whole.then(|| {
        div().flex().child(
            design::button(
                SharedString::from(format!("{key}-less")),
                "Show less",
                ladder,
                theme,
                toggler(key.clone(), cx),
            )
            .kind(design::Kind::Quiet),
        )
    });
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(small(label, theme, ladder))
                .children(withheld),
        )
        .child(body)
        .children(less)
}

fn partial_row(
    partial: &Partial,
    agent: &str,
    picture: Picture,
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
        .flex()
        .gap(space::LG)
        .px(match ladder.touch {
            true => space::BLOCK,
            false => space::SM,
        })
        .py(space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(agent_face(agent, picture, px(AVATAR), theme))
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
        .p(space::SM)
        .bg(theme.surface)
        .font_family(fonts::FAMILY_MONO)
        .text_type(ladder.code)
        .child(text.to_owned())
}
