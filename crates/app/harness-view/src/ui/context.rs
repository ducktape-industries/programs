//! What fills a conversation's context, beside its transcript: one bar of where the window goes,
//! the tokens by kind and by tool, and its largest frames, each opening beside it on a click.
use harness_contract::{ContextKind, ContextReport, FrameShare};
use view::design::{Ladder, Presses, Rows, space};
use view::prelude::*;
use view::{Div, Stateful};

use super::tokens::short;
use super::{flow, part_head};
use crate::Agents;
use crate::context::State;
use crate::walked::List;

const PANEL: &str = "context-panel";

struct Part {
    key: &'static str,
    label: &'static str,
    tokens: u64,
    kinds: Vec<(ContextKind, u64)>,
}

fn kind_words(kind: ContextKind) -> &'static str {
    match kind {
        ContextKind::Summary => "summary",
        ContextKind::Post => "messages heard",
        ContextKind::Light => "light messages",
        ContextKind::Reply => "replies",
        ContextKind::Thinking => "thinking",
        ContextKind::Call => "tool calls",
        ContextKind::Result => "tool results",
    }
}

fn part_of(kind: ContextKind) -> usize {
    match kind {
        ContextKind::Summary => 1,
        ContextKind::Post | ContextKind::Light => 2,
        ContextKind::Reply | ContextKind::Thinking | ContextKind::Call => 3,
        ContextKind::Result => 4,
    }
}

fn parts(report: &ContextReport) -> Vec<Part> {
    let part = |key, label, tokens| Part {
        key,
        label,
        tokens,
        kinds: Vec::new(),
    };
    let mut parts = vec![
        part("start", "System prompt and tools", report.start),
        part("summary", "Summary", 0),
        part("heard", "Messages heard", 0),
        part("turns", "Its own turns", 0),
        part("results", "Tool results", 0),
        part("other", "Not accounted for", report.other),
    ];
    for share in &report.kinds {
        let part = &mut parts[part_of(share.kind)];
        part.tokens += share.tokens;
        part.kinds.push((share.kind, share.tokens));
    }
    parts
}

fn percent(tokens: u64, total: u64) -> String {
    format!("{:.0}%", tokens as f64 * 100. / total.max(1) as f64)
}

fn bar(parts: &[Part], theme: &Theme) -> Stateful<Div> {
    div()
        .id("context-bar")
        .flex()
        .w_full()
        .h(px(10.))
        .overflow_hidden()
        .bg(theme.border)
        .children(
            parts
                .iter()
                .enumerate()
                .filter(|(_, part)| part.tokens > 0)
                .map(|(layer, part)| {
                    let mut shown = div().h_full().bg(design::shade(theme, layer));
                    shown.style().flex_grow = Some(part.tokens as f32);
                    shown
                }),
        )
}

fn breakdown(ladder: &Ladder) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(space::SM)
        .min_h(ladder.row)
        .text_type(ladder.secondary)
}

fn note(words: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    flow()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(words.into())
}

fn part_row(
    layer: usize,
    part: &Part,
    total: u64,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let detail = part
        .kinds
        .iter()
        .filter(|(_, tokens)| *tokens > 0)
        .map(|(kind, tokens)| format!("{} {}", kind_words(*kind), short(*tokens)))
        .collect::<Vec<_>>();
    div()
        .id(SharedString::from(format!("context-{}", part.key)))
        .flex()
        .flex_col()
        .child(
            breakdown(ladder)
                .child(
                    flow()
                        .flex()
                        .items_center()
                        .gap(space::SM)
                        .child(
                            div()
                                .flex_none()
                                .size(design::rem(10.))
                                .bg(design::shade(theme, layer)),
                        )
                        .child(flow().child(part.label)),
                )
                .child(flow().text_color(theme.muted).child(format!(
                    "{} · {}",
                    short(part.tokens),
                    percent(part.tokens, total)
                ))),
        )
        .when(detail.len() > 1, |row| {
            row.child(note(detail.join(" · "), ladder, theme))
        })
}

fn tool_row(
    id: ElementId,
    tool: &harness_contract::ToolShare,
    total: u64,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    breakdown(ladder)
        .id(id)
        .child(flow().child(tool.tool.clone()))
        .child(flow().text_color(theme.muted).child(format!(
            "{} · {} · {}",
            design::plural(tool.frames, "frame", "frames"),
            short(tool.tokens),
            percent(tool.tokens, total)
        )))
}

fn frame_id(frame: &FrameShare) -> SharedString {
    SharedString::from(format!("payload-context-{}", frame.seq))
}

fn frame_row(
    at: usize,
    frame: &FrameShare,
    made: &Rows,
    total: u64,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let seq = frame.seq;
    let what = match &frame.tool {
        Some(tool) => format!("{} · {tool}", kind_words(frame.kind)),
        None => kind_words(frame.kind).to_owned(),
    };
    let used = format!("{} · {}", short(frame.tokens), percent(frame.tokens, total));
    let heard = design::heard([format!("Frame {seq}"), what.clone(), used.clone()]);
    let row = breakdown(ladder)
        .id(frame_id(frame))
        .cursor_pointer()
        .min_h(ladder.hit)
        .map(|row| design::pressed_row(row, ladder))
        .child(flow().text_color(theme.muted).child(format!("#{seq}")))
        .child(flow().child(what))
        .child(
            flow()
                .flex()
                .items_center()
                .gap(space::XXS)
                .text_color(theme.muted)
                .child(used)
                .child(design::chevron(ladder, theme)),
        );
    made.option(at, row, false).aria_label(heard)
}

fn largest(
    view: &Agents,
    frames: &[FrameShare],
    total: u64,
    cx: &mut Context<Agents>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    if frames.is_empty() {
        return None;
    }
    let presses = frames.iter().map(|frame| {
        let seq = frame.seq;
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.open_context_frame(seq, cx)
        });
        Presses::of(frame_id(frame)).press(open)
    });
    let presses = presses.collect();
    let (list, made) = view.walks(List::Frames, "Largest frames", presses, cx);
    let rows = frames.iter().enumerate();
    let rows: Vec<_> = rows
        .map(|(at, frame)| frame_row(at, frame, &made, total, ladder, theme))
        .collect();
    Some(list.flex().flex_col().children(rows))
}

fn head(id: &'static str, words: impl Into<SharedString>, ladder: &Ladder) -> Stateful<Div> {
    part_head(id, flow().text_type(ladder.body).child(words.into()))
}

pub(crate) fn panel(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let panel = cx.part(PANEL, move |view, _, cx| {
        let block = div().id(PANEL).flex().flex_col().gap(space::LG).min_w_0();
        match view.talk() {
            Some(talk) => filled(view, block, &talk.context, cx, &theme, &ladder),
            None => block,
        }
    });
    panel.into_any_element()
}

fn filled(
    view: &Agents,
    block: Stateful<Div>,
    state: &State,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let report = match state.report.ready() {
        Some(Some(report)) => report,
        Some(None) => {
            return block
                .child(part_head(
                    "context-head",
                    design::row_title("Context", ladder, theme),
                ))
                .child(design::quiet("Harness holds no such conversation.", theme));
        }
        None => {
            let said = match state.report.failed() {
                Some(error) => {
                    let words = format!("Context not read: {}", error.message);
                    design::quiet(words, theme).into_any_element()
                }
                None => super::placeholders::words("context-reading".into(), theme, ladder)
                    .into_any_element(),
            };
            return block
                .child(part_head(
                    "context-head",
                    design::row_title("Context", ladder, theme),
                ))
                .child(said);
        }
    };
    let total = report.measured + report.unsent;
    let parts = parts(report);
    let mut legend = div().flex().flex_col().gap(space::XS);
    for (layer, part) in parts.iter().enumerate() {
        if part.tokens > 0 {
            legend = legend.child(part_row(layer, part, total, ladder, theme));
        }
    }
    let mut summary = format!(
        "{} since frame {}",
        design::plural(report.calls, "model call", "model calls"),
        report.from
    );
    if report.unsent > 0 {
        summary.push_str(&format!(
            "; about {} arrived after the last one",
            short(report.unsent)
        ));
    }
    let mut tools = div().flex().flex_col().gap(space::XS);
    let shared = report.tools.iter().filter(|tool| tool.tokens > 0);
    for (id, tool) in view::keyed(shared, |tool| format!("context-tool-{}", tool.tool)) {
        tools = tools.child(tool_row(id, tool, total, ladder, theme));
    }
    let largest = largest(view, &report.largest, total, cx, ladder, theme);
    block
        .child(
            div()
                .flex()
                .flex_col()
                .gap(space::XS)
                .child(head(
                    "context-head",
                    format!("Context · {}", short(total)),
                    ladder,
                ))
                .child(note(summary, ladder, theme)),
        )
        .child(bar(&parts, theme))
        .child(legend)
        .when(!report.tools.is_empty(), |block| {
            block
                .child(head("context-tools-head", "By tool", ladder))
                .child(tools)
        })
        .when_some(largest, |block, largest| {
            block
                .child(head("context-frames-head", "Largest frames", ladder))
                .child(largest)
        })
        .child(note(
            "Each call's prompt grew by the turn before it and what arrived since; the frames share that growth by size, up to harness's own measure of the context. The system prompt, the summary and what arrived after the last call are estimated from it.",
            ladder,
            theme,
        ))
}
